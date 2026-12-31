use super::*;
use crate::test_roster::offline_reader;
use std::fs;

fn chosen(r: &mut Reader, ctx: &egui::Context, pick: Pick, path: Option<PathBuf>) {
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(path)).unwrap();
    r.files.pending = Some(Pending { pick, rx });
    r.finish_pick(ctx).unwrap();
}

#[test]
fn dialogue_protects_unsaved_changes_and_restores_original_inputs() {
    let dir = std::env::temp_dir().join(format!("vv-project-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("한글 대화.vvread");
    let preset = dir.join("설정.vvtune");
    let ctx = egui::Context::default();
    crate::setup(&ctx);
    let mut r = offline_reader(ctx.clone());
    let frame = |r: &mut Reader, key: Option<(Key, Modifiers)>| {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(992., 666.),
            )),
            ..Default::default()
        };
        if let Some((key, modifiers)) = key {
            input.modifiers = modifiers;
            for pressed in [true, false] {
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                });
            }
        }
        let _ = ctx.run(input, |ctx| r.draw(ctx));
    };
    frame(&mut r, None);
    r.script.global.speed = Some(1.23);
    r.script.active().text = "월요일이에요.".into();
    r.script.active().settings.pitch = Some(0.07);
    r.mark_changed();
    chosen(&mut r, &ctx, Pick::SaveSettings, Some(preset.clone()));
    assert!(r.files.dirty);
    chosen(&mut r, &ctx, Pick::Save(None), Some(file.clone()));
    assert!(!r.files.dirty);
    r.script.active().text = "오늘은 화요일이에요.".into();
    r.mark_changed();
    frame(&mut r, Some((Key::N, Modifiers::CTRL)));
    assert!(matches!(r.files.confirm, Some(Next::New)));
    frame(&mut r, None);
    frame(&mut r, Some((Key::Escape, Modifiers::NONE)));
    assert!(!r.files.blocked());
    assert!(r.files.dirty);
    assert_eq!(r.script.current().text, "오늘은 화요일이에요.");
    frame(&mut r, None);
    frame(&mut r, Some((Key::S, Modifiers::CTRL)));
    assert!(!r.files.dirty && !r.saving.open);
    let id = r.script.current().id;
    r.command(&ctx, Command::New).unwrap();
    assert_ne!(id, r.script.current().id);
    assert_eq!(r.script.current().text, "");
    chosen(&mut r, &ctx, Pick::Open, Some(file.clone()));
    assert_eq!(r.script.current().text, "오늘은 화요일이에요.");
    r.script.global.speed = Some(0.7);
    chosen(&mut r, &ctx, Pick::LoadSettings, Some(preset.clone()));
    assert_eq!(r.script.global.speed, Some(1.23));
    assert_eq!(r.script.current().settings.pitch, Some(0.07));
    assert!(r.files.dirty);
    chosen(&mut r, &ctx, Pick::Save(Some(Next::New)), None);
    assert_eq!(r.script.current().text, "오늘은 화요일이에요.");
    frame(&mut r, Some((Key::E, Modifiers::CTRL)));
    assert!(r.saving.open);
    fs::remove_file(file).unwrap();
    fs::remove_file(preset).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn window_close_prompts_before_losing_work() {
    let ctx = egui::Context::default();
    crate::setup(&ctx);
    let mut r = offline_reader(ctx.clone());
    r.script.active().text = "저장 전에 닫기".into();
    r.mark_changed();
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let out = ctx.run(input, |ctx| r.draw(ctx));
    assert!(matches!(r.files.confirm, Some(Next::Close)));
    assert!(out.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .iter()
        .any(|c| matches!(c, ViewportCommand::CancelClose)));
}
