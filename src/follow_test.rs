use crate::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "uses installed VOICEVOX and a muted Windows output stream"]
fn live_follow() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut r = Reader::new(ctx.clone(), Player::new(ctx.clone()), playback::devices());
    let deadline = Instant::now() + Duration::from_secs(135);
    while r.voices.is_empty() && !r.error && Instant::now() < deadline {
        r.update_status();
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(!r.voices.is_empty(), "{}", r.status);
    for _ in 1..10 {
        r.script.add();
    }
    r.script.rows[0].text = "앞 대사는 건너뜁니다.".into();
    r.script.rows[3].text = "안녕하세요.".into();
    r.script.rows[5].text = "  \n ".into();
    r.script.rows[6].text = "반갑습니다.".into();
    r.script.rows[9].text = "마지막입니다.".into();
    r.script.selected = 3;
    let frame = |r: &mut Reader| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(992., 624.),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| r.draw(ctx));
    };
    // egui clips interact_rect to the list viewport. Check the actual text
    // field position so selecting an off-screen row alone cannot pass.
    let visible = |id| {
        ctx.read_response(egui::Id::new(("reader-input", id)))
            .is_some_and(|field| field.interact_rect.contains(field.rect.center()))
    };
    frame(&mut r);
    frame(&mut r);
    assert!(!visible(r.script.rows[9].id));

    r.play(script::PlayRange::FromHere);
    assert!(r.busy);
    let mut selected = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(150);
    while r.busy && Instant::now() < deadline {
        frame(&mut r);
        if selected.last() != Some(&r.script.selected) {
            selected.push(r.script.selected);
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    assert!(!r.busy && !r.error, "{}", r.status);
    assert_eq!(selected, [3, 6, 9]);
    for _ in 0..60 {
        frame(&mut r);
    }
    assert_eq!(r.script.selected, 9);
    assert!(visible(r.script.current().id));
    println!("Selected rows {selected:?} (zero-based), last row scrolled into view");
}
