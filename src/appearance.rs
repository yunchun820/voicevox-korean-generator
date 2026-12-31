use eframe::egui::{
    self, vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText,
    Stroke, TextStyle,
};

pub const PAPER: Color32 = Color32::from_rgb(246, 248, 248);
pub const INK: Color32 = Color32::from_rgb(28, 48, 52);
pub const MUTED: Color32 = Color32::from_rgb(83, 104, 109);
pub const TEAL: Color32 = Color32::from_rgb(0, 119, 98);
pub const BORDER: Color32 = Color32::from_rgb(204, 215, 216);
pub const RED: Color32 = Color32::from_rgb(174, 52, 47);

pub fn bold(text: &str, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, FontFamily::Name("bold".into())))
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        (
            "medium",
            &include_bytes!("../assets/GyeonggiTitle-Medium.ttf")[..],
        ),
        (
            "bold",
            &include_bytes!("../assets/GyeonggiTitle-Bold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data).into());
    }
    let normal = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    normal.insert(0, "medium".into());
    // Cover additional Japanese kanji when the Windows fallback font is available.
    if let Some(font) = std::env::var_os("SystemRoot")
        .and_then(|dir| std::fs::read(std::path::Path::new(&dir).join("Fonts/malgun.ttf")).ok())
    {
        fonts
            .font_data
            .insert("fallback".into(), FontData::from_owned(font).into());
        normal.push("fallback".into());
    }
    let mut heading = normal.clone();
    heading.insert(0, "bold".into());
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), heading);
    ctx.set_fonts(fonts);
    let mut style = egui::Style {
        visuals: egui::Visuals::light(),
        ..Default::default()
    };
    style.visuals.override_text_color = Some(INK);
    style.visuals.panel_fill = PAPER;
    style.visuals.window_fill = Color32::WHITE;
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.selection.bg_fill = Color32::from_rgb(183, 233, 221);
    style.visuals.selection.stroke = Stroke::new(1.5_f32, TEAL);
    style.visuals.text_cursor.stroke = Stroke::new(1.5_f32, TEAL);
    let w = &mut style.visuals.widgets;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.open, &mut w.active] {
        state.corner_radius = CornerRadius::same(7);
        state.bg_fill = Color32::WHITE;
        state.weak_bg_fill = Color32::WHITE;
        state.bg_stroke = Stroke::new(1.0_f32, BORDER);
        state.fg_stroke = Stroke::new(1.5_f32, MUTED);
        state.expansion = 0.0;
    }
    w.hovered.weak_bg_fill = Color32::from_rgb(232, 244, 240);
    w.hovered.bg_stroke.color = TEAL;
    w.active.bg_stroke.color = TEAL;
    w.open.bg_stroke.color = TEAL;
    style.spacing.button_padding = vec2(11.0, 8.0);
    style.spacing.item_spacing = vec2(12.0, 6.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.icon_width = 12.0;
    style.spacing.icon_spacing = 6.0;
    style.spacing.scroll.floating_width = 5.;
    style.spacing.scroll.dormant_handle_opacity = 0.42;
    for t in [TextStyle::Body, TextStyle::Button] {
        style.text_styles.insert(t, FontId::proportional(16.0));
    }
    ctx.set_theme(egui::Theme::Light);
    ctx.set_style_of(egui::Theme::Light, style);
}

pub fn icon() -> egui::IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in -32i32..32 {
        for x in -32i32..32 {
            let corner = (x.abs() - 18).max(0).pow(2) + (y.abs() - 18).max(0).pow(2);
            let line = [(-19, 5), (-10, 13), (0, 19), (10, 10), (19, 5)]
                .into_iter()
                .any(|(center, size)| (x - center).abs() <= 2 && y.abs() <= size);
            let color = if corner > 14 * 14 {
                Color32::TRANSPARENT
            } else if line {
                Color32::WHITE
            } else {
                TEAL
            };
            rgba.extend(color.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
