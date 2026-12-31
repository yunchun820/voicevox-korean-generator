//! Portable voice settings and editable dialogues. Voice indices and egui
//! widget IDs belong to the current session and never go into a saved file.
use crate::{
    script::{Cue, Overrides, Scope, Script},
    Voice,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub global: Overrides,
    pub characters: HashMap<String, Overrides>,
}

impl Preset {
    pub fn from_script(script: &Script) -> Self {
        Self {
            global: script.global,
            characters: script
                .characters
                .iter()
                .filter(|(_, settings)| **settings != Overrides::default())
                .map(|(uuid, settings)| (uuid.clone(), *settings))
                .collect(),
        }
    }

    pub fn apply(&self, script: &mut Script) {
        script.global = self.global;
        script.characters.clone_from(&self.characters);
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_settings(self.global)?;
        for (uuid, settings) in &self.characters {
            if uuid.trim().is_empty() {
                return Err("캐릭터 설정에 식별자가 없습니다.".into());
            }
            validate_settings(*settings)?;
        }
        Ok(())
    }
}

fn validate_settings(values: Overrides) -> Result<(), String> {
    for (label, value, range) in [
        ("속도", values.speed, 0.5..=2.0),
        ("억양", values.intonation, 0.0..=2.0),
        ("음높이", values.pitch, -0.15..=0.15),
        ("음량", values.volume, 0.0..=2.0),
        ("시작 여백", values.pre, 0.0..=1.5),
        ("끝 여백", values.post, 0.0..=1.5),
        ("쉼 길이", values.pause, 0.0..=3.5),
    ] {
        if value.is_some_and(|v| !range.contains(&v)) {
            return Err(format!("{label} 설정이 허용 범위를 벗어났습니다."));
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCue {
    text: String,
    speaker_uuid: String,
    style_id: u32,
    character: String,
    style: String,
    settings: Overrides,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "schema", deny_unknown_fields)]
enum Document {
    #[serde(rename = "voicevox-reader/preset/1")]
    Preset { preset: Preset },
    #[serde(rename = "voicevox-reader/dialogue/1")]
    Dialogue {
        preset: Preset,
        scope: Scope,
        selected: usize,
        rows: Vec<SavedCue>,
    },
}

fn read_document(path: &Path) -> Result<Document, String> {
    let bytes = fs::read(path).map_err(|e| format!("파일을 읽을 수 없습니다. {e}"))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    serde_json::from_slice(bytes)
        .map_err(|_| "파일이 손상되었거나 지원하지 않는 형식입니다.".into())
}

/// Keep the previous file intact if serialization, flushing or replacement
/// fails. A sibling temp file keeps the final rename on the same filesystem.
pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let save_error = |e: io::Error| format!("파일을 저장할 수 없습니다. {e}");
    let directory = path.parent().ok_or("저장할 파일 이름이 없습니다.")?;
    fs::create_dir_all(directory).map_err(save_error)?;
    let (temp, file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = directory.join(format!(".vvread-{}-{id}.tmp", std::process::id()));
        match File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(save_error(e)),
        }
    };
    let result = (|| {
        let mut writer = BufWriter::new(file);
        serde_json::to_writer_pretty(&mut writer, value).map_err(io::Error::other)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        drop(writer);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map_err(save_error)
}

pub fn save_preset(path: &Path, preset: &Preset) -> Result<(), String> {
    preset.validate()?;
    write_json(
        path,
        &Document::Preset {
            preset: preset.clone(),
        },
    )
}

pub fn load_preset(path: &Path) -> Result<Preset, String> {
    let Document::Preset { preset } = read_document(path)? else {
        return Err("대화 파일입니다. 대화 열기를 이용해 주세요.".into());
    };
    preset.validate()?;
    Ok(preset)
}

pub fn save_dialogue(path: &Path, script: &Script, voices: &[Voice]) -> Result<(), String> {
    let preset = Preset::from_script(script);
    preset.validate()?;
    if script.selected >= script.rows.len() {
        return Err("선택한 대사를 찾을 수 없습니다.".into());
    }
    let mut rows = Vec::with_capacity(script.rows.len());
    for row in &script.rows {
        validate_settings(row.settings)?;
        let voice = voices
            .get(row.voice)
            .filter(|v| !v.uuid.is_empty())
            .ok_or("캐릭터의 식별자를 확인할 수 없습니다.")?;
        let (style, style_id) = voice
            .modes
            .get(row.mode)
            .ok_or("캐릭터의 스타일을 확인할 수 없습니다.")?;
        rows.push(SavedCue {
            text: row.text.clone(),
            speaker_uuid: voice.uuid.clone(),
            style_id: *style_id,
            character: voice.name.clone(),
            style: style.clone(),
            settings: row.settings,
        });
    }
    write_json(
        path,
        &Document::Dialogue {
            preset,
            scope: script.scope,
            selected: script.selected,
            rows,
        },
    )
}

pub fn load_dialogue(path: &Path, script: &mut Script, voices: &[Voice]) -> Result<(), String> {
    let Document::Dialogue {
        preset,
        scope,
        selected,
        rows,
    } = read_document(path)?
    else {
        return Err("음성 설정 파일입니다. 설정 불러오기를 이용해 주세요.".into());
    };
    preset.validate()?;
    if selected >= rows.len() {
        return Err("대화에 저장된 대사 위치가 올바르지 않습니다.".into());
    }
    let mut cues = Vec::with_capacity(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        let number = index + 1;
        validate_settings(row.settings).map_err(|e| format!("{number}번 대사의 {e}"))?;
        let voice = voices
            .iter()
            .position(|v| !v.uuid.is_empty() && v.uuid == row.speaker_uuid)
            .ok_or_else(|| {
                format!(
                    "{number}번 대사에 필요한 ‘{}’ 캐릭터를 찾을 수 없습니다.",
                    row.character
                )
            })?;
        let mode = voices[voice]
            .modes
            .iter()
            .position(|(_, id)| *id == row.style_id)
            .ok_or_else(|| {
                format!(
                    "{number}번 대사에 필요한 {}의 ‘{}’ 스타일이 없습니다.",
                    row.character, row.style
                )
            })?;
        cues.push(Cue {
            text: row.text,
            voice,
            mode,
            settings: row.settings,
            ..Cue::default()
        });
    }
    // Resolve the entire roster first so a failed open never erases edits.
    script.replace_rows(cues, selected);
    script.scope = scope;
    preset.apply(script);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_roster::voices as roster;
    use std::path::PathBuf;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("대화저장-{}-{id}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            for item in fs::read_dir(&self.0).unwrap().flatten() {
                let _ = fs::remove_file(item.path());
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn dialogue_restores_blank_rows_unicode_and_settings_by_stable_ids() {
        let folder = Folder::new();
        let path = folder.0.join("첫 대화.vvread");
        let mut voices = roster();
        let mut script = Script::default();
        script.global.speed = Some(1.25);
        script
            .characters
            .entry(voices[0].uuid.clone())
            .or_default()
            .upspeak = Some(false);
        script.scope = Scope::Sentence;
        script.active().mode = 1;
        script.active().text = "  첫 줄!\n다음 줄 🎤\t  ".into();
        script.active().settings.pitch = Some(-0.15);
        script.add();
        script.add();
        script.active().voice = 1;
        script.active().mode = 0;
        script.active().text = "끝.".into();
        script.selected = 1;
        let before = script.render(&voices, true);
        save_dialogue(&path, &script, &voices).unwrap();
        assert!(load_preset(&path).is_err());
        voices[0].modes.reverse();
        voices.reverse();
        script.delete();
        script.global.speed = None;
        load_dialogue(&path, &mut script, &voices).unwrap();
        assert_eq!(script.rows.len(), 3);
        assert_eq!(script.selected, 1);
        assert!(script.current().text.is_empty());
        assert!(!script.can_restore());
        assert!(script.scope == Scope::Sentence);
        let after = script.render(&voices, true);
        assert_eq!(after.len(), before.len());
        for (a, b) in after.iter().zip(before) {
            assert_eq!(a.speaker, b.speaker);
            assert_eq!(a.text, b.text);
            assert_eq!(a.settings, b.settings);
        }
        script.add();
        assert_eq!(
            script
                .rows
                .iter()
                .filter(|r| r.id == script.current().id)
                .count(),
            1
        );
    }

    #[test]
    fn presets_exclude_dialogue_and_keep_individual_overrides() {
        let folder = Folder::new();
        let path = folder.0.join("목소리.vvtune");
        let mut script = Script::default();
        script.active().text = "비밀 대사".into();
        script.active().settings.pre = Some(0.12);
        script.global.post = Some(0.33);
        script.characters.entry("unused".into()).or_default();
        script.characters.entry("saved".into()).or_default().volume = Some(0.7);
        let preset = Preset::from_script(&script);
        assert_eq!(preset.characters.len(), 1);
        save_preset(&path, &Preset::default()).unwrap();
        save_preset(&path, &preset).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("비밀 대사"));
        let loaded = load_preset(&path).unwrap();
        assert_eq!(loaded, preset);
        script.characters.clear();
        script.global.post = None;
        loaded.apply(&mut script);
        assert_eq!(script.current().text, "비밀 대사");
        assert_eq!(script.current().settings.pre, Some(0.12));
        assert_eq!(Preset::from_script(&script), preset);
        assert!(load_dialogue(&path, &mut script, &roster()).is_err());
        script.global.speed = Some(f64::NAN);
        assert!(save_preset(&path, &Preset::from_script(&script)).is_err());
        assert_eq!(load_preset(&path).unwrap(), preset);
        // A non-string map key makes serialization fail after temp creation.
        let broken = HashMap::from([((1, 2), 3)]);
        assert!(write_json(&path, &broken).is_err());
        assert_eq!(load_preset(&path).unwrap(), preset);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn invalid_dialogue_does_not_replace_current_edits() {
        let folder = Folder::new();
        let path = folder.0.join("검사.vvread");
        let voices = roster();
        let mut script = Script::default();
        script.add();
        save_dialogue(&path, &script, &voices).unwrap();
        let original: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        script.active().text = "수정 중".into();
        script.global.volume = Some(0.45);
        for (pointer, value) in [
            ("/schema", "unsupported/v2".into()),
            ("/selected", 42.into()),
            ("/rows/1/style_id", u32::MAX.into()),
            ("/rows/1/speaker_uuid", "removed".into()),
            ("/rows/1/settings/pause", 3.51.into()),
            ("/preset/global/volume", (-1).into()),
        ] {
            let mut modified = original.clone();
            *modified.pointer_mut(pointer).unwrap() = value;
            write_json(&path, &modified).unwrap();
            assert!(load_dialogue(&path, &mut script, &voices).is_err());
            assert_eq!(script.current().text, "수정 중");
            assert_eq!(script.global.volume, Some(0.45));
            assert_eq!(script.selected, 1);
        }
    }
}
