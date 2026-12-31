use super::*;
use crate::test_roster::offline_reader;
use egui::{vec2, Modifiers};

#[test]
fn only_speakers_in_the_engine_response_can_appear_in_the_menu() {
    let modes = serde_json::json!([{"id": 713, "name": "test", "type": "talk"}]);
    let data = serde_json::json!([
        {"speaker_uuid":"new-voice", "name":"새 캐릭터", "styles":modes},
        {"speaker_uuid":"song-only", "name":"노래", "styles":[{"id":714, "name":"test", "type":"sing"}]},
        {"name":"식별자 없음", "styles":modes},
        {"speaker_uuid":"no-styles", "name":"빈 목록", "styles":[]}
    ]);
    let roster = voices(&data);
    assert_eq!(roster.len(), 1);
    assert_eq!(roster[0].uuid, "new-voice");
    assert_eq!(roster[0].name, "새 캐릭터");
    assert_eq!(roster[0].modes, [("test".into(), 713)]);
    assert!(voices(&serde_json::json!([])).is_empty());
    assert!(voices(&serde_json::Value::Null).is_empty());
}

#[test]
fn starting_without_a_roster_never_opens_the_gallery() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut reader = Reader::new(ctx.clone(), Player::offline(), vec!["기본".into()]);
    let _ = ctx.run(egui::RawInput::default(), |ctx| reader.draw(ctx));
    assert!(reader.voices.is_empty());
    assert!(!reader.gallery.open);
    assert!(!reader.saving.open);
}

#[test]
fn live_roster_preserves_selection_by_uuid_and_style_id() {
    let mut r = offline_reader(egui::Context::default());
    r.script.active().mode = 1;
    let previous_uuid = r.voices[0].uuid.clone();
    let previous_id = r.voices[0].modes[r.script.current().mode].1;
    let mut live = crate::test_roster::voices();
    live[0].modes.reverse();
    live.reverse();
    r.replace_voices(live);
    assert_eq!(r.voices[r.script.current().voice].uuid, previous_uuid);
    assert_eq!(
        r.voices[r.script.current().voice].modes[r.script.current().mode].1,
        previous_id
    );
}

#[test]
fn picking_a_voice_and_style_keeps_the_editor_text() {
    use egui::{pos2, Event as Input, PointerButton, Pos2};
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut r = offline_reader(ctx.clone());
    r.script.active().text = "이 문장은 그대로".into();
    let frame = |r: &mut Reader, events| {
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(992., 624.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| r.draw(ctx));
    };
    let click = |r: &mut Reader, pos| {
        frame(r, vec![Input::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                r,
                vec![Input::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        frame(r, vec![]);
        frame(r, vec![]);
    };
    frame(&mut r, vec![]);
    frame(&mut r, vec![]);
    click(&mut r, pos2(105., 590.));
    click(&mut r, pos2(100., 428.));
    assert_eq!(
        r.voices[r.script.current().voice].modes[r.script.current().mode].1,
        r.voices[0].modes[1].1
    );
    click(&mut r, pos2(100., 200.));
    assert!(r.gallery.open);
    frame(&mut r, vec![Input::Text("둘".into())]);
    frame(&mut r, vec![]);
    let face = ctx
        .read_response(egui::Id::new(("voice-tile", &r.voices[1].uuid)))
        .unwrap();
    click(&mut r, face.interact_rect.center());
    assert!(!r.gallery.open);
    assert_eq!(
        r.voices[r.script.current().voice].modes[r.script.current().mode].1,
        r.voices[1].modes[0].1
    );
    click(&mut r, pos2(105., 390.));
    frame(&mut r, vec![Input::Text("テスト一".into())]);
    frame(
        &mut r,
        vec![Input::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(!r.gallery.open);
    assert_eq!(
        r.voices[r.script.current().voice].modes[r.script.current().mode].1,
        r.voices[0].modes[0].1
    );
    assert_eq!(r.script.current().text, "이 문장은 그대로");
    assert!(!r.busy);
}
#[test]
fn typing_line_breaks_play_and_stop() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut reader = offline_reader(ctx.clone());
    let frame = |r: &mut Reader, events, modifiers| {
        let input = egui::RawInput {
            events,
            modifiers,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(784., 478.),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| r.draw(ctx));
    };
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(&mut reader, vec![], Modifiers::NONE);
    frame(
        &mut reader,
        vec![egui::Event::Text("첫 문장".into())],
        Modifiers::NONE,
    );
    frame(
        &mut reader,
        vec![key(Key::Enter, Modifiers::SHIFT)],
        Modifiers::SHIFT,
    );
    assert_eq!(reader.script.current().text, "첫 문장\n");
    assert!(!reader.busy);
    frame(
        &mut reader,
        vec![egui::Event::Paste("마지막 문장".into())],
        Modifiers::NONE,
    );
    frame(
        &mut reader,
        vec![key(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(reader.script.current().text, "첫 문장\n마지막 문장");
    assert!(reader.busy);
    frame(
        &mut reader,
        vec![key(Key::Escape, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert!(!reader.busy);
}
#[test]
fn talk_voices_keep_the_engine_style_ids() {
    let choices = voices(&serde_json::json!([
        {"name":"테스트 B", "speaker_uuid":"00000000-0000-4000-8000-000000000002",
            "styles":[{"name":"유형 3","type":"talk","id":911}]},
        {"name":"테스트 A", "speaker_uuid":"00000000-0000-4000-8000-000000000001",
            "styles":[{"name":"유형 1","type":"streaming_talk","id":901},
            {"name":"유형 2","id":902},{"name":"노래","type":"sing","id":999}]}
    ]));
    assert_eq!(choices.len(), 2);
    let first = choices.iter().find(|v| v.name == "테스트 A").unwrap();
    let second = choices.iter().find(|v| v.name == "테스트 B").unwrap();
    assert_eq!(
        first.modes,
        vec![("유형 1".to_string(), 901), ("유형 2".to_string(), 902)]
    );
    assert_eq!(second.modes[0].1, 911);
}

#[test]
fn keyboard_add_select_reorder_and_reset_layer() {
    use crate::script::{Overrides, Scope};
    use egui::{pos2, Event as Input, PointerButton, Pos2};
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut r = offline_reader(ctx.clone());
    let frame = |r: &mut Reader, events: Vec<Input>| {
        let input = egui::RawInput {
            modifiers: events
                .iter()
                .find_map(|e| match e {
                    Input::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default(),
            events,
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(992., 624.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| r.draw(ctx));
    };
    let click = |r: &mut Reader, pos| {
        frame(r, vec![Input::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                r,
                vec![Input::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        frame(r, vec![]);
        frame(r, vec![]);
    };
    frame(&mut r, vec![]);
    frame(&mut r, vec![]);

    let key = |key, modifiers| Input::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    frame(&mut r, vec![Input::Text("앞 문장".into())]);
    frame(&mut r, vec![key(Key::Enter, Modifiers::CTRL)]);
    frame(&mut r, vec![Input::Text("뒤 문장".into())]);
    assert_eq!(r.script.selected, 1);
    assert_eq!(r.script.current().text, "뒤 문장");
    click(&mut r, pos2(550., 136.));
    assert_eq!(r.script.current().text, "앞 문장");
    click(&mut r, pos2(830., 434.));
    let global = r.script.global.intonation.unwrap();
    assert!(global > 1.2);
    click(&mut r, pos2(455., 395.));
    assert!(r.script.scope == Scope::Character);
    click(&mut r, pos2(707., 434.));
    let voice = &r.voices[0].uuid;
    let character = r.script.for_character(voice).intonation;
    assert!(character < 1.);
    click(&mut r, pos2(525., 395.));
    assert!(r.script.scope == Scope::Sentence);
    click(&mut r, pos2(790., 434.));
    assert!(r.script.current().settings.intonation.is_some());
    click(&mut r, pos2(930., 75.));
    assert_eq!(r.script.selected, 1);
    assert_eq!(r.script.current().text, "앞 문장");
    assert_eq!(r.script.rows[0].settings, Overrides::default());
    let l = r.script.render(&r.voices, true);
    assert_eq!(l[0].settings.intonation, character);
    assert_ne!(l[1].settings.intonation, character);
    click(&mut r, pos2(933., 395.));
    assert_eq!(r.script.current().settings, Overrides::default());
    assert_eq!(r.script.global.intonation, Some(global));
    assert_eq!(
        r.script.render(&r.voices, false)[0].settings.intonation,
        character
    );
    click(&mut r, pos2(550., 585.));
    assert!(r.saving.open);
    frame(&mut r, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!r.saving.open);
    assert!(r.saving.pending.is_none());
    click(&mut r, pos2(653., 585.));
    assert!(r.busy);
    assert_eq!(r.count, 2);
    assert_eq!(r.playing_rows, [0, 1]);
    r.stop();
    frame(&mut r, vec![]);
    click(&mut r, pos2(770., 585.));
    assert_eq!(r.playing_rows, [1]);
    r.stop();
    frame(&mut r, vec![]);
    click(&mut r, pos2(555., 133.));
    click(&mut r, pos2(900., 585.));
    assert_eq!(r.playing_rows, [0]);
}

#[test]
fn ranges_skip_blanks_and_stop_on_the_last_played_row() {
    let mut r = offline_reader(egui::Context::default());
    for _ in 1..6 {
        r.script.add();
    }
    for i in [0, 2, 4] {
        r.script.rows[i].text = format!("{}번", i + 1);
    }
    r.script.rows[1].text = "  \n ".into();
    r.script.selected = 1;
    r.play(PlayRange::FromHere);
    assert_eq!(r.playing_rows, [2, 4]);
    r.follow(1);
    assert_eq!(r.script.selected, 2);
    assert!(r.reveal);
    r.follow(2);
    assert_eq!(r.script.selected, 4);
    r.stop();
    r.follow(1);
    assert_eq!(r.script.selected, 4);
    r.play(PlayRange::All);
    assert_eq!(r.playing_rows, [0, 2, 4]);
    r.follow(1);
    assert_eq!(r.script.selected, 0);
    r.play(PlayRange::Current);
    assert_eq!(r.playing_rows, [0]);
    r.script.selected = 5;
    r.play(PlayRange::FromHere);
    assert!(r.error && !r.busy && r.playing_rows.is_empty());
}
