use crate::{
    appearance::*,
    script::{Overrides, Scope, Script},
    Voice,
};
use eframe::egui::{
    self, vec2, Align, Align2, Button, CursorIcon, FontId, Layout, RichText, Sense, Stroke, Ui,
};
use std::ops::RangeInclusive;

const HEADER: f32 = 34.;
const ROW: f32 = 28.;
const GAP: f32 = 7.;

pub fn height(open: bool) -> f32 {
    HEADER + GAP + if open { 4. * (ROW + GAP) } else { 0. }
}

pub fn tuning(ui: &mut Ui, script: &mut Script, voice: &Voice, open: &mut bool) -> (bool, bool) {
    let mut focus = false;
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(12., GAP);
        ui.spacing_mut().button_padding = vec2(5., 3.);
        ui.spacing_mut().interact_size.y = HEADER;
        ui.horizontal(|ui| {
            let (rect, toggle) = ui.allocate_exact_size(vec2(86., HEADER), Sense::click());
            ui.painter().text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                "음성 조절",
                FontId::new(16., egui::FontFamily::Name("bold".into())),
                INK,
            );
            let tip = rect.right_center() + vec2(-9., if *open { -2. } else { 2. });
            for x in [-5., 5.] {
                ui.painter().line_segment(
                    [tip, tip + vec2(x, if *open { 5. } else { -5. })],
                    Stroke::new(1.6_f32, MUTED),
                );
            }
            if toggle.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *open = !*open;
                focus = true;
            }
            if !*open {
                return;
            }
            ui.spacing_mut().item_spacing.x = 4.;
            for (scope, title, hint) in [
                (Scope::Global, "전체", "모든 대사의 기본값".to_owned()),
                (
                    Scope::Character,
                    "캐릭터별",
                    format!("{}의 모든 스타일에 적용", voice.name),
                ),
                (
                    Scope::Sentence,
                    "대사별",
                    format!("{}번 대사에만 적용", script.selected + 1),
                ),
            ] {
                let active = script.scope == scope;
                let tab = Button::new(bold(title, 15.).color(if active { TEAL } else { MUTED }))
                    .frame(active)
                    .fill(if active {
                        egui::Color32::from_rgb(214, 239, 232)
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(7);
                if ui
                    .add_sized(
                        [if scope == Scope::Character { 76. } else { 59. }, 30.],
                        tab,
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(hint)
                    .clicked()
                {
                    script.scope = scope;
                    focus = true;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let scope = script.scope;
                let index = script.selected;
                let (_, values) = script.layer(&voice.uuid);
                let label = if scope == Scope::Global {
                    "기본값 복원"
                } else {
                    "설정 초기화"
                };
                let reset = ui.add_enabled(
                    *values != Overrides::default(),
                    Button::new(RichText::new(label).size(14.).color(TEAL)).frame(false),
                );
                if reset
                    .on_hover_text(match scope {
                        Scope::Global => "전체 기본값을 되돌립니다",
                        Scope::Character => "이 캐릭터가 전체 설정을 따르게 합니다",
                        Scope::Sentence => "이 대사가 캐릭터 설정을 따르게 합니다",
                    })
                    .clicked()
                {
                    *values = Overrides::default();
                    focus = true;
                    changed = true;
                }
                let current = match scope {
                    Scope::Global => String::new(),
                    Scope::Character => voice.name.clone(),
                    Scope::Sentence => format!("{}번 대사", index + 1),
                };
                if !current.is_empty() {
                    ui.add_space(14.);
                    ui.add(
                        egui::Label::new(RichText::new(current).size(14.).color(MUTED)).truncate(),
                    );
                }
            });
        });
        if !*open {
            return;
        }
        let (base, v) = script.layer(&voice.uuid);
        let before = *v;
        ui.spacing_mut().item_spacing.x = 18.;
        ui.spacing_mut().interact_size.y = ROW;
        ui.columns(2, |cols| {
            focus |= parameter(
                &mut cols[0],
                "속도",
                &mut v.speed,
                base.speed,
                0.50..=2.0,
                "배",
                "말하는 속도",
            );
            focus |= parameter(
                &mut cols[1],
                "억양",
                &mut v.intonation,
                base.intonation,
                0.0..=2.0,
                "배",
                "높이면 말의 높낮이 변화가 커집니다",
            );
            focus |= parameter(
                &mut cols[0],
                "음높이",
                &mut v.pitch,
                base.pitch,
                -0.15..=0.15,
                "",
                "목소리 전체의 높이",
            );
            focus |= parameter(
                &mut cols[1],
                "음량",
                &mut v.volume,
                base.volume,
                0.0..=2.0,
                "배",
                "합성하는 목소리의 크기",
            );
            focus |= parameter(
                &mut cols[0],
                "시작 여백",
                &mut v.pre,
                base.pre,
                0.0..=1.5,
                "초",
                "대사를 읽기 전의 무음 길이",
            );
            focus |= parameter(
                &mut cols[1],
                "끝 여백",
                &mut v.post,
                base.post,
                0.0..=1.5,
                "초",
                "대사를 읽은 뒤의 무음 길이",
            );
            focus |= parameter(
                &mut cols[0],
                "쉼 길이",
                &mut v.pause,
                base.pause,
                0.0..=3.5,
                "배",
                "쉼표 등 문장 부호에서 쉬는 시간",
            );
            cols[1].horizontal(|ui| {
                ui.spacing_mut().icon_width = 17.;
                let mut up = v.upspeak.unwrap_or(base.upspeak);
                if ui
                    .checkbox(
                        &mut up,
                        RichText::new("의문문 끝 올리기")
                            .size(15.)
                            .color(if v.upspeak.is_some() { TEAL } else { MUTED }),
                    )
                    .on_hover_text("의문문으로 인식한 문장의 끝음을 올립니다")
                    .changed()
                {
                    v.upspeak = (up != base.upspeak).then_some(up);
                    focus = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    focus |= restore(ui, &mut v.upspeak);
                });
            });
        });
        changed |= *v != before;
    });
    (focus, changed)
}

fn restore<T>(ui: &mut Ui, value: &mut Option<T>) -> bool {
    if value.is_none() {
        return false;
    }
    let (rect, button) = ui.allocate_exact_size(vec2(17., ROW), Sense::click());
    let tint = if button.hovered() { TEAL } else { MUTED };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "×",
        FontId::proportional(19.),
        tint,
    );
    if button
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("이 항목만 되돌리기")
        .clicked()
    {
        *value = None;
        true
    } else {
        false
    }
}

fn parameter(
    ui: &mut Ui,
    name: &str,
    setting: &mut Option<f64>,
    base: f64,
    bounds: RangeInclusive<f64>,
    unit: &str,
    tip: &str,
) -> bool {
    const LABEL: f32 = 60.;
    const FIELD: f32 = 60.;
    const SPACE: f32 = 5.;
    let track = (ui.available_width() - LABEL - FIELD - 17. - 3. * SPACE).max(54.);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE;
        let (rect, resp) = ui.allocate_exact_size(vec2(LABEL, ROW), Sense::hover());
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(15.),
            if setting.is_some() { TEAL } else { MUTED },
        );
        resp.on_hover_text(tip);
        let old = setting.unwrap_or(base);
        let mut value = old;
        let slide = ui
            .scope(|ui| {
                ui.spacing_mut().slider_width = track;
                ui.spacing_mut().slider_rail_height = 4.;
                ui.spacing_mut().interact_size.y = 19.;
                let v = ui.visuals_mut();
                v.selection.bg_fill = TEAL;
                v.widgets.inactive.bg_fill = BORDER;
                for state in [
                    &mut v.widgets.inactive,
                    &mut v.widgets.hovered,
                    &mut v.widgets.active,
                ] {
                    state.fg_stroke = Stroke::new(1.8_f32, TEAL);
                    state.corner_radius = 2.into();
                }
                ui.add(
                    egui::Slider::new(&mut value, bounds.clone())
                        .show_value(false)
                        .smart_aim(false)
                        .step_by(0.01)
                        .fixed_decimals(2)
                        .trailing_fill(true),
                )
            })
            .inner;
        ui.style_mut().drag_value_text_style = egui::TextStyle::Body;
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.));
        ui.spacing_mut().interact_size = vec2(FIELD, ROW);
        ui.spacing_mut().button_padding = vec2(2., 2.);
        let numeric = ui.add(
            egui::DragValue::new(&mut value)
                .range(bounds)
                .fixed_decimals(2)
                .speed(0.01)
                .suffix(unit)
                .update_while_editing(false),
        );
        if value.is_finite() && (old - value).abs() > 1e-6 {
            *setting = ((base - value).abs() > 1e-6).then_some(value);
        }
        restore(ui, setting)
            || slide.drag_stopped()
            || numeric.drag_stopped()
            || (numeric.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
    })
    .inner
}
