//! Synthetic voices used by tests that do not require an installed engine.
use crate::{playback::Player, Reader, Voice};
use eframe::egui;

pub fn voices() -> Vec<Voice> {
    vec![
        Voice {
            name: "시험 하나".into(),
            original: "テスト一".into(),
            cohort: Some(1),
            uuid: "test-speaker-1".into(),
            // Exercise the scrolling style menu as well as its first two items.
            modes: (1..=6).map(|i| (format!("유형 {i}"), 900 + i)).collect(),
        },
        Voice {
            name: "시험 둘".into(),
            original: "テスト二".into(),
            cohort: Some(2),
            uuid: "test-speaker-2".into(),
            modes: vec![("유형 1".into(), 911)],
        },
    ]
}

pub fn offline_reader(ctx: egui::Context) -> Reader {
    let mut reader = Reader::new(ctx, Player::offline(), vec!["기본".into()]);
    assert!(reader.voices.is_empty());
    reader.replace_voices(voices());
    reader
}
