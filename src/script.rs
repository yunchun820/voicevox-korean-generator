use crate::{playback::Line, tuning::VoiceSettings, Voice};
use std::collections::HashMap;

#[derive(Default, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overrides {
    pub speed: Option<f64>,
    pub intonation: Option<f64>,
    pub pitch: Option<f64>,
    pub volume: Option<f64>,
    pub pause: Option<f64>,
    pub pre: Option<f64>,
    pub post: Option<f64>,
    pub upspeak: Option<bool>,
}

impl Overrides {
    pub fn resolve(self, base: VoiceSettings) -> VoiceSettings {
        VoiceSettings {
            speed: self.speed.unwrap_or(base.speed),
            intonation: self.intonation.unwrap_or(base.intonation),
            pitch: self.pitch.unwrap_or(base.pitch),
            volume: self.volume.unwrap_or(base.volume),
            pause: self.pause.unwrap_or(base.pause),
            pre: self.pre.unwrap_or(base.pre),
            post: self.post.unwrap_or(base.post),
            upspeak: self.upspeak.unwrap_or(base.upspeak),
        }
    }
}

#[derive(Clone, Default)]
pub struct Cue {
    pub id: u64,
    pub voice: usize,
    pub mode: usize,
    pub text: String,
    pub settings: Overrides,
}

#[derive(Default, Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Scope {
    #[default]
    Global,
    Character,
    Sentence,
}

#[derive(Clone, Copy)]
pub enum PlayRange {
    All,
    FromHere,
    Current,
}

pub struct Script {
    pub rows: Vec<Cue>,
    pub selected: usize,
    pub scope: Scope,
    pub global: Overrides,
    pub characters: HashMap<String, Overrides>,
    next: u64,
    removed: Option<(usize, Cue, Option<u64>)>,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            rows: vec![Cue::default()],
            selected: 0,
            scope: Scope::Global,
            global: Overrides::default(),
            characters: HashMap::new(),
            next: 1,
            removed: None,
        }
    }
}

impl Script {
    pub fn replace_rows(&mut self, mut rows: Vec<Cue>, selected: usize) {
        // Separate egui text cursor and undo state for each opened document.
        for row in &mut rows {
            row.id = self.next;
            self.next += 1;
        }
        self.rows = rows;
        self.selected = selected;
        self.removed = None;
    }
    pub fn current(&self) -> &Cue {
        &self.rows[self.selected]
    }
    pub fn active(&mut self) -> &mut Cue {
        &mut self.rows[self.selected]
    }
    pub fn all_rows_mut(&mut self) -> impl Iterator<Item = &mut Cue> {
        self.rows
            .iter_mut()
            .chain(self.removed.iter_mut().map(|(_, row, _)| row))
    }

    pub fn for_character(&self, uuid: &str) -> VoiceSettings {
        let base = self.global.resolve(VoiceSettings::default());
        self.characters
            .get(uuid)
            .map_or(base, |values| values.resolve(base))
    }

    pub fn layer(&mut self, uuid: &str) -> (VoiceSettings, &mut Overrides) {
        match self.scope {
            Scope::Global => (VoiceSettings::default(), &mut self.global),
            Scope::Character => (
                self.global.resolve(VoiceSettings::default()),
                self.characters.entry(uuid.to_owned()).or_default(),
            ),
            Scope::Sentence => (self.for_character(uuid), &mut self.active().settings),
        }
    }

    pub fn render(&self, voices: &[Voice], all: bool) -> Vec<Line> {
        let range = if all {
            PlayRange::All
        } else {
            PlayRange::Current
        };
        self.playlist(voices, range).map(|(_, line)| line).collect()
    }

    /// Retain editor row numbers when blank cues are omitted from playback.
    pub fn playlist<'a>(
        &'a self,
        voices: &'a [Voice],
        range: PlayRange,
    ) -> impl Iterator<Item = (usize, Line)> + 'a {
        let indices = match range {
            PlayRange::All => 0..self.rows.len(),
            PlayRange::FromHere => self.selected..self.rows.len(),
            PlayRange::Current => self.selected..self.selected + 1,
        };
        indices.filter_map(|index| {
            let row = &self.rows[index];
            if row.text.trim().is_empty() {
                return None;
            }
            let voice = &voices[row.voice];
            let (style, speaker) = &voice.modes[row.mode];
            Some((
                index,
                Line {
                    text: row.text.clone(),
                    speaker: *speaker,
                    name: voice.name.clone(),
                    style: style.clone(),
                    settings: row.settings.resolve(self.for_character(&voice.uuid)),
                },
            ))
        })
    }

    pub fn add(&mut self) {
        let row = Cue {
            id: self.next,
            voice: self.current().voice,
            mode: self.current().mode,
            ..Default::default()
        };
        self.next += 1;
        self.selected += 1;
        self.rows.insert(self.selected, row);
    }

    pub fn move_by(&mut self, by: isize) {
        if let Some(target) = self
            .selected
            .checked_add_signed(by)
            .filter(|n| *n < self.rows.len())
        {
            self.rows.swap(self.selected, target);
            self.selected = target;
        }
    }

    pub fn delete(&mut self) {
        let old = self.rows.remove(self.selected);
        let placeholder = self.rows.is_empty().then_some(self.next);
        if self.rows.is_empty() {
            self.rows.push(Cue {
                id: self.next,
                voice: old.voice,
                mode: old.mode,
                ..Cue::default()
            });
            self.next += 1;
        }
        self.removed = Some((self.selected, old, placeholder));
        self.selected = self.selected.min(self.rows.len() - 1);
    }

    pub fn can_restore(&self) -> bool {
        self.removed.is_some()
    }
    pub fn restore(&mut self) {
        if let Some((index, row, placeholder)) = self.removed.take() {
            if self.rows.len() == 1
                && self.current().text.is_empty()
                && Some(self.current().id) == placeholder
            {
                self.rows[0] = row;
                self.selected = 0;
            } else {
                self.selected = index.min(self.rows.len());
                self.rows.insert(self.selected, row);
            }
        }
    }

    pub fn split(&mut self) -> bool {
        let row = self.current();
        let parts = sentences(&row.text);
        if parts.len() < 2 {
            return false;
        }
        let mut next = self.next;
        let rows = parts
            .into_iter()
            .map(|text| {
                let cue = Cue {
                    id: next,
                    voice: row.voice,
                    mode: row.mode,
                    text: text.into(),
                    settings: row.settings,
                };
                next += 1;
                cue
            })
            .collect::<Vec<_>>();
        self.next = next;
        self.rows.splice(self.selected..=self.selected, rows);
        true
    }
}

// Only the explicit split command changes row boundaries. Preserve punctuation
// and quoted endings. Do not split decimal points or URLs inside a token.
fn sentences(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    for line in text.lines() {
        let mut start = 0;
        let mut ended = false;
        for (i, c) in line.char_indices() {
            if ended && (c.is_whitespace() || matches!(c, '가'..='힣' | 'あ'..='ヿ' | '一'..='鿿'))
            {
                let part = line[start..i].trim();
                if !part.is_empty() {
                    result.push(part);
                }
                start = i;
            }
            ended = matches!(c, '.' | '?' | '!' | '。' | '！' | '？' | '…')
                || (ended && matches!(c, '"' | '\'' | '”' | '’' | '」' | '』' | ')' | ']'));
        }
        let tail = line[start..].trim();
        if !tail.is_empty() {
            result.push(tail);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn individual_overrides_follow_character_and_cue() {
        let voices = crate::test_roster::voices();
        let mut s = Script::default();
        s.global.pitch = Some(0.06);
        s.global.upspeak = Some(false);
        s.scope = Scope::Character;
        s.layer(&voices[0].uuid).1.intonation = Some(1.33);
        s.active().text = "안녕. 오늘은 어때요?".into();
        s.active().settings.speed = Some(0.88);
        assert!(s.split());
        s.active().settings.upspeak = Some(true);
        s.move_by(1);
        s.add();
        s.active().voice = 1;
        s.active().text = "좋아요.".into();
        s.global.volume = Some(0.55);
        let lines = s.render(&voices, true);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].text, "안녕.");
        assert!(lines[1].settings.upspeak);
        assert!(!lines[0].settings.upspeak);
        assert_eq!(lines[0].settings.intonation, 1.33);
        assert_eq!(lines[1].settings.speed, 0.88);
        assert_eq!(lines[2].settings.speed, 1.);
        assert_eq!(lines[2].settings.intonation, 1.);
        assert!(lines
            .iter()
            .all(|l| l.settings.pitch == 0.06 && l.settings.volume == 0.55));
        s.active().voice = 0;
        s.active().mode = 1;
        assert_eq!(s.render(&voices, false)[0].settings.intonation, 1.33);
        s.scope = Scope::Sentence;
        s.layer(&voices[0].uuid).1.intonation = Some(0.5);
        assert_eq!(s.render(&voices, false)[0].settings.intonation, 0.5);
        *s.layer(&voices[0].uuid).1 = Overrides::default();
        assert_eq!(s.render(&voices, false)[0].settings.intonation, 1.33);
        s.delete();
        s.restore();
        assert_eq!(s.rows.len(), 3);
        assert_eq!(s.current().text, "좋아요.");
    }

    #[test]
    fn punctuation_and_blanks() {
        assert_eq!(
            sentences("뭐야?진짜야!그래."),
            ["뭐야?", "진짜야!", "그래."]
        );
        assert_eq!(
            sentences(" 3.14 맞아?! “네.”\r\n\n마지막 글 https://test.org  "),
            ["3.14 맞아?!", "“네.”", "마지막 글 https://test.org"]
        );
        let mut s = Script::default();
        s.active().text = "한 문장".into();
        assert!(!s.split());
        s.delete();
        assert_eq!(s.current().text, "");
        s.restore();
        assert_eq!(s.current().text, "한 문장");
    }
}
