//! Read character art from the installed engine, independently of audio playback.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

const INFO: &str = "http://127.0.0.1:50021/speaker_info";
const RESOURCE: &str = "http://127.0.0.1:50021/_resources/";
const MAX_IMAGE: usize = 4 * 1024 * 1024;
const MAX_INFO: usize = 24 * 1024 * 1024;

#[derive(Default)]
struct Artwork {
    portrait: Option<Vec<u8>>,
    icons: HashMap<u32, Vec<u8>>,
    portraits: HashMap<u32, Vec<u8>>,
}

fn get(request: ureq::Request, limit: usize) -> Option<Vec<u8>> {
    let response = request.timeout(Duration::from_secs(3)).call().ok()?;
    if response.status() != 200 {
        return None;
    }
    let mut data = Vec::new();
    response
        .into_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() <= limit).then_some(data)
}

fn is_resource(url: &str) -> bool {
    url.strip_prefix(RESOURCE)
        .is_some_and(|key| key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn png(data: Vec<u8>) -> Option<Vec<u8>> {
    // Reject implausible dimensions before the decoder allocates a pixel buffer.
    if !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") || data.len() > MAX_IMAGE {
        return None;
    }
    let width = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
    (width > 0 && height > 0 && width.checked_mul(height)? <= 4096 * 1024).then_some(data)
}

/// Pass a no-redirect agent. Only image fields are read. Older engines may
/// return embedded base64 instead of local resource URLs.
fn fetch(http: &ureq::Agent, speaker_uuid: &str, cancel: &AtomicBool) -> Artwork {
    let mut art = Artwork::default();
    if speaker_uuid.is_empty() || cancel.load(Ordering::Relaxed) {
        return art;
    }
    let request = http
        .get(INFO)
        .query("speaker_uuid", speaker_uuid)
        .query("resource_format", "url");
    let Some(info) =
        get(request, MAX_INFO).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return art;
    };
    let image = |field: &Value| {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let value = field.as_str()?;
        if is_resource(value) {
            png(get(http.get(value), MAX_IMAGE)?)
        } else if value.starts_with("iVBORw0KGgo") && value.len() <= MAX_IMAGE.div_ceil(3) * 4 {
            png(STANDARD.decode(value).ok()?)
        } else {
            None
        }
    };
    art.portrait = image(&info["portrait"]);
    for style in info["style_infos"].as_array().into_iter().flatten() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Some(id) = style["id"].as_u64().and_then(|n| u32::try_from(n).ok()) else {
            continue;
        };
        if let Some(icon) = image(&style["icon"]) {
            art.icons.insert(id, icon);
        }
        if let Some(portrait) = image(&style["portrait"]) {
            art.portraits.insert(id, portrait);
        }
    }
    art
}

#[derive(Default)]
pub struct Images {
    portrait: Option<TextureHandle>,
    icons: HashMap<u32, TextureHandle>,
    portraits: HashMap<u32, TextureHandle>,
}

impl Images {
    fn decode(ctx: &Context, uuid: &str, art: Artwork) -> Self {
        let texture = |bytes: Vec<u8>| {
            let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .ok()?
                .into_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let pixels = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            let options =
                TextureOptions::LINEAR.with_mipmap_mode(Some(eframe::egui::TextureFilter::Linear));
            Some(ctx.load_texture(uuid, pixels, options))
        };
        let textures = |map: HashMap<u32, Vec<u8>>| {
            map.into_iter()
                .filter_map(|(id, bytes)| Some((id, texture(bytes)?)))
                .collect()
        };
        Self {
            portrait: art.portrait.and_then(texture),
            icons: textures(art.icons),
            portraits: textures(art.portraits),
        }
    }

    pub fn icon(&self, style: u32) -> Option<&TextureHandle> {
        self.icons
            .get(&style)
            .or_else(|| self.icons.values().next())
    }

    pub fn portrait(&self, style: u32) -> Option<&TextureHandle> {
        self.portraits
            .get(&style)
            .or(self.portrait.as_ref())
            .or_else(|| self.icon(style))
    }
}

// One background loader so choosing a character never blocks typing or audio.
pub struct Library {
    loaded: HashMap<String, Images>,
    sender: mpsc::Sender<String>,
    replies: mpsc::Receiver<(String, Images)>,
    cancel: Arc<AtomicBool>,
}

impl Library {
    pub fn new(ctx: Context) -> Self {
        let (sender, requests) = mpsc::channel::<String>();
        let (results, replies) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let closed = cancel.clone();
        std::thread::spawn(move || {
            let http = ureq::AgentBuilder::new().redirects(0).build();
            while let Ok(uuid) = requests.recv() {
                if closed.load(Ordering::Relaxed) {
                    break;
                }
                let art = fetch(&http, &uuid, &closed);
                if closed.load(Ordering::Relaxed) {
                    break;
                }
                let images = Images::decode(&ctx, &uuid, art);
                if results.send((uuid, images)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            loaded: HashMap::new(),
            sender,
            replies,
            cancel,
        }
    }

    // Request only UUIDs returned by /speakers, with the selected character first.
    pub fn load(&self, voices: &[crate::Voice], selected: usize) {
        if let Some(first) = voices.get(selected) {
            let _ = self.sender.send(first.uuid.clone());
        }
        for (i, voice) in voices.iter().enumerate() {
            if i != selected {
                let _ = self.sender.send(voice.uuid.clone());
            }
        }
    }

    pub fn receive(&mut self) {
        self.loaded.extend(self.replies.try_iter());
    }

    pub fn get(&self, voice: &crate::Voice) -> Option<&Images> {
        self.loaded.get(&voice.uuid)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "validates PNGs in the installed Windows engine"]
    fn installed_gallery() {
        use std::time::Instant;
        let ctx = Context::default();
        let player = crate::playback::Player::new(ctx.clone());
        let mut reader = crate::Reader::new(ctx, player, vec!["기본".into()]);
        assert!(reader.voices.is_empty());
        let deadline = Instant::now() + Duration::from_secs(150);
        while Instant::now() < deadline {
            reader.update_status();
            assert!(!reader.error, "{}", reader.status);
            if !reader.voices.is_empty()
                && reader.gallery.library.loaded.len() == reader.voices.len()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let roster = &reader.voices;
        assert!(!roster.is_empty());
        assert_eq!(reader.gallery.library.loaded.len(), roster.len());
        let mut counts = std::collections::BTreeMap::new();
        for voice in roster {
            *counts.entry(voice.cohort).or_insert(0usize) += 1;
        }
        println!("Characters per cohort: {counts:?}");
        let mut icons = 0;
        let mut costumes = 0;
        for voice in roster {
            let ids: Vec<_> = voice.modes.iter().map(|m| m.1).collect();
            let images = reader.gallery.library.get(voice).unwrap();
            assert!(images.portrait.is_some(), "no portrait for {}", voice.name);
            for id in ids {
                assert!(
                    images.icons.contains_key(&id),
                    "no icon for {} {id}",
                    voice.name
                );
                icons += 1;
            }
            costumes += images.portraits.len();
        }
        println!(
            "{} portraits, {icons} style icons, {costumes} alternate portraits",
            roster.len()
        );
    }

    #[test]
    fn accepts_only_local_engine_image_paths() {
        let valid = format!("{RESOURCE}{}", "ab01".repeat(16));
        assert!(is_resource(&valid));
        for invalid in [
            valid.replace("127.0.0.1", "example.com"),
            valid.replace(":50021/", ":50022/"),
            valid.replace("/_resources/", "/_resources/../"),
            format!("{valid}?other"),
            format!("{RESOURCE}{}", "z".repeat(64)),
            format!("{RESOURCE}abc"),
        ] {
            assert!(!is_resource(&invalid));
        }
    }

    #[test]
    fn skips_audio_and_oversize_or_truncated_images() {
        assert!(png(b"RIFF".to_vec()).is_none());
        let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        assert!(png(header.clone()).is_none());
        header.extend(256_u32.to_be_bytes());
        header.extend(u32::MAX.to_be_bytes());
        assert!(png(header).is_none());
    }
}
