//! Only reusable preferences live in the user profile. Dialogue text and
//! per-line overrides are written exclusively to a user-chosen .vvread file.
use crate::{
    script::{Cue, Script},
    storage::{self, Preset},
    Voice,
};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    path::PathBuf,
    time::{Duration, Instant},
};

// Keep this separate from Preferences: older readers reject unknown fields.
// The engine supplies names, styles and images. Only stable speaker IDs persist.
#[derive(Default)]
struct Favorites {
    file: Option<PathBuf>,
    ids: BTreeSet<String>,
    pending: Option<Instant>,
    warning: Option<String>,
}

impl Favorites {
    fn load(file: PathBuf) -> Self {
        let ids = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice::<BTreeSet<String>>(&bytes)
                .ok()
                .filter(|ids| ids.iter().all(|id| !id.trim().is_empty())),
            Err(err) if err.kind() == ErrorKind::NotFound => Some(BTreeSet::new()),
            Err(_) => None,
        };
        match ids {
            Some(ids) => Self {
                file: Some(file),
                ids,
                ..Self::default()
            },
            // Leave unreadable data in place. Favorites still work in memory.
            None => Self {
                warning: Some(format!(
                    "즐겨찾기 파일을 읽을 수 없습니다. 이번 실행에서 변경한 즐겨찾기는 저장되지 않습니다.\n{}",
                    file.display()
                )),
                ..Self::default()
            },
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[serde(deny_unknown_fields)]
struct Preferences {
    version: u32,
    preset: Preset,
    speaker: Option<(String, u32)>,
    device: Option<String>,
    expanded: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            preset: Preset::default(),
            speaker: None,
            device: None,
            expanded: true,
        }
    }
}

#[derive(Default)]
pub struct Defaults {
    file: Option<PathBuf>,
    data: Preferences,
    pending: Option<Instant>,
    favorites: Favorites,
}

impl Defaults {
    pub fn startup() -> Result<Self, String> {
        if cfg!(test) {
            return Ok(Self::default());
        }
        let dir = std::env::var_os("LOCALAPPDATA")
            .ok_or("Windows의 설정 저장 위치를 찾을 수 없습니다.")?;
        Self::load(
            PathBuf::from(dir)
                .join("VoicevoxReader")
                .join("preferences.json"),
        )
    }

    fn load(path: PathBuf) -> Result<Self, String> {
        let data: Preferences = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|_| format!("설정 파일 형식이 올바르지 않습니다.\n{}", path.display()))?,
            Err(err) if err.kind() == ErrorKind::NotFound => Preferences::default(),
            Err(err) => return Err(format!("설정 파일을 열 수 없습니다. {err}")),
        };
        if data.version != 1 {
            return Err("다른 버전의 기본 설정 파일입니다.".into());
        }
        data.preset.validate()?;
        Ok(Self {
            favorites: Favorites::load(path.with_file_name("favorites.json")),
            file: Some(path),
            data,
            pending: None,
        })
    }

    pub fn blank(&self, script: &mut Script, voices: &[Voice]) {
        let mut cue = Cue::default();
        if let Some((uuid, style)) = &self.data.speaker {
            if let Some(index) = voices.iter().position(|v| &v.uuid == uuid) {
                cue.voice = index;
                cue.mode = voices[index]
                    .modes
                    .iter()
                    .position(|m| m.1 == *style)
                    .unwrap_or(0);
            }
        }
        script.replace_rows(vec![cue], 0);
        script.scope = Default::default();
        self.data.preset.apply(script);
    }

    pub fn device(&self, devices: &[String]) -> usize {
        self.data
            .device
            .as_ref()
            .and_then(|d| devices.iter().position(|name| name == d))
            .unwrap_or(0)
    }
    pub fn expanded(&self) -> bool {
        self.data.expanded
    }
    pub fn is_favorite(&self, uuid: &str) -> bool {
        self.favorites.ids.contains(uuid)
    }
    pub fn toggle_favorite(&mut self, uuid: &str) {
        if uuid.trim().is_empty() {
            return;
        }
        if !self.favorites.ids.remove(uuid) {
            self.favorites.ids.insert(uuid.to_owned());
        }
        if self.favorites.file.is_some() {
            self.favorites.pending = Some(Instant::now());
        }
    }
    pub fn remember_tuning(&mut self, script: &Script) {
        self.data.preset = Preset::from_script(script);
        self.changed();
    }
    pub fn remember_speaker(&mut self, voice: &Voice, mode: usize) {
        self.data.speaker = Some((voice.uuid.clone(), voice.modes[mode].1));
        self.changed();
    }
    pub fn remember_device(&mut self, devices: &[String], device: usize) {
        self.data.device = (device > 0).then(|| devices[device].clone());
        self.changed();
    }
    pub fn remember_expanded(&mut self, open: bool) {
        self.data.expanded = open;
        self.changed();
    }
    fn changed(&mut self) {
        if self.file.is_some() {
            self.pending = Some(Instant::now());
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if let Some(warning) = self.favorites.warning.take() {
            return Err(warning);
        }
        let Some(last) = self.pending.into_iter().chain(self.favorites.pending).min() else {
            return Ok(());
        };
        let remaining = Duration::from_millis(450).saturating_sub(last.elapsed());
        if remaining.is_zero() {
            self.flush()
        } else {
            ctx.request_repaint_after(remaining);
            Ok(())
        }
    }
    pub fn flush(&mut self) -> Result<(), String> {
        let prefs = match (self.pending.take(), &self.file) {
            (Some(_), Some(path)) => storage::write_json(path, &self.data),
            _ => Ok(()),
        };
        let favorites = match (self.favorites.pending.take(), &self.favorites.file) {
            (Some(_), Some(path)) => storage::write_json(path, &self.favorites.ids)
                .map_err(|error| format!("즐겨찾기 {error}")),
            _ => Ok(()),
        };
        prefs.and(favorites)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_survive_restarts_and_do_not_change_older_preferences() {
        let dir = std::env::temp_dir().join(format!("vvreader-favorites-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("preferences.json");
        let favorites = dir.join("favorites.json");
        let voices = crate::test_roster::voices();
        let first = &voices[0].uuid;
        let second = &voices[1].uuid;
        let mut prefs = Defaults::load(path.clone()).unwrap();
        prefs.remember_expanded(false);
        prefs.flush().unwrap();
        let old_settings = fs::read(&path).unwrap();
        assert!(!favorites.exists());

        let mut prefs = Defaults::load(path.clone()).unwrap();
        assert!(!prefs.expanded());
        assert!(!prefs.is_favorite(first));
        prefs.toggle_favorite(first);
        prefs.toggle_favorite(second);
        assert!(!favorites.exists());
        prefs.flush().unwrap();
        assert_eq!(fs::read(&path).unwrap(), old_settings);

        let mut prefs = Defaults::load(path.clone()).unwrap();
        assert!(prefs.is_favorite(first));
        assert!(prefs.is_favorite(second));
        prefs.blank(&mut Script::default(), &voices[..1]);
        prefs.toggle_favorite(first);
        prefs.favorites.pending = Some(Instant::now() - Duration::from_secs(1));
        prefs.tick(&egui::Context::default()).unwrap();
        let prefs = Defaults::load(path.clone()).unwrap();
        assert!(!prefs.is_favorite(first));
        assert!(prefs.is_favorite(second));
        let saved: Vec<String> = serde_json::from_slice(&fs::read(&favorites).unwrap()).unwrap();
        assert_eq!(saved.as_slice(), std::slice::from_ref(second));
        assert_eq!(fs::read(&path).unwrap(), old_settings);
        fs::remove_file(path).unwrap();
        fs::remove_file(favorites).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn unreadable_favorites_warn_once_and_leave_settings_usable() {
        let dir = std::env::temp_dir().join(format!("vvreader-bad-stars-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("preferences.json");
        let favorites = dir.join("favorites.json");
        fs::write(&favorites, b"broken").unwrap();
        let mut prefs = Defaults::load(path.clone()).unwrap();
        let ctx = egui::Context::default();
        assert!(prefs.tick(&ctx).unwrap_err().contains("즐겨찾기"));
        prefs.tick(&ctx).unwrap();
        prefs.toggle_favorite("test-speaker");
        assert!(prefs.is_favorite("test-speaker"));
        prefs.remember_expanded(false);
        prefs.flush().unwrap();
        assert!(!Defaults::load(path.clone()).unwrap().expanded());
        assert_eq!(fs::read(&favorites).unwrap(), b"broken");
        fs::remove_file(path).unwrap();
        fs::remove_file(favorites).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn restores_defaults_without_retaining_dialogue_text() {
        let voices = crate::test_roster::voices();
        let dir = std::env::temp_dir().join(format!("vvreader-defaults-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("preferences.json");
        let mut defaults = Defaults::load(path.clone()).unwrap();
        let mut script = Script::default();
        script.global.speed = Some(0.75);
        script
            .characters
            .entry(voices[0].uuid.clone())
            .or_default()
            .pitch = Some(0.08);
        script.active().text = "대화 내용은 개인 설정에 남기지 않습니다.".into();
        script.active().settings.volume = Some(0.3);
        defaults.remember_speaker(&voices[0], 1);
        defaults.remember_tuning(&script);
        defaults.remember_expanded(false);
        defaults.remember_device(&["기본".into(), "스피커".into()], 1);
        defaults.flush().unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("대화 내용"));
        let loaded = Defaults::load(path.clone()).unwrap();
        loaded.blank(&mut script, &voices);
        assert_eq!(script.current().mode, 1);
        assert_eq!(script.global.speed, Some(0.75));
        assert_eq!(script.for_character(&voices[0].uuid).pitch, 0.08);
        assert_eq!(script.current().settings.volume, None);
        assert_eq!(script.current().text, "");
        assert!(!loaded.expanded());
        assert_eq!(
            loaded.device(&["기본".into(), "헤드폰".into(), "스피커".into()]),
            2
        );
        assert_eq!(loaded.device(&["기본".into()]), 0);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
