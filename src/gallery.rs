use crate::{appearance::*, pictures::Library, preferences::Defaults, Voice};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Key, Layout,
    Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui, Vec2,
};
use std::collections::BTreeMap;

const MINT: Color32 = Color32::from_rgb(230, 245, 238);

pub fn picture(ui: &Ui, tex: &TextureHandle, area: Rect) {
    let size = tex.size_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let dst = Rect::from_center_size(area.center(), size * scale);
    ui.painter().image(
        tex.id(),
        dst,
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}

fn standardize(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '・' | '·'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn matches(voice: &Voice, term: &str) -> bool {
    term.is_empty()
        || standardize(&voice.name).contains(term)
        || standardize(&voice.original).contains(term)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
enum Cohort {
    #[default]
    All,
    Favorites,
    Number(u8),
    Other,
}

impl Cohort {
    fn title(self) -> String {
        match self {
            Self::All => "전체".into(),
            Self::Favorites => "즐겨찾기".into(),
            Self::Number(n) => format!("{n}기"),
            Self::Other => "기타".into(),
        }
    }
}

// Index the engine's roster without reordering the voice IDs used by the script.
fn groups(voices: &[Voice]) -> BTreeMap<Cohort, Vec<usize>> {
    let mut by_cohort = BTreeMap::<Cohort, Vec<usize>>::new();
    for (index, voice) in voices.iter().enumerate() {
        let cohort = voice.cohort.map_or(Cohort::Other, Cohort::Number);
        by_cohort.entry(cohort).or_default().push(index);
    }
    by_cohort
}

fn filter_bar(ui: &mut Ui, groups: &BTreeMap<Cohort, Vec<usize>>, active: &mut Cohort) -> bool {
    let before = *active;
    let width = ui.available_width();
    let favorites_width = if width < 760. { 82. } else { 92. };
    let cell = ((width - favorites_width) / (groups.len() + 1) as f32).min(70.);
    let (bar, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
    let p = ui.painter();
    p.hline(bar.x_range(), bar.bottom(), Stroke::new(1.0_f32, BORDER));
    let mut left = bar.left();
    for cohort in [Cohort::All, Cohort::Favorites]
        .into_iter()
        .chain(groups.keys().copied())
    {
        let tab_width = if cohort == Cohort::Favorites {
            favorites_width
        } else {
            cell
        };
        let rect = Rect::from_min_size(pos2(left, bar.top()), vec2(tab_width, bar.height()));
        left += tab_width;
        let response = ui
            .interact(rect, egui::Id::new(("cohort-tab", cohort)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            *active = cohort;
        }
        let current = cohort == *active;
        if response.hovered() || response.has_focus() {
            p.rect_filled(rect.shrink2(vec2(2., 3.)), 6, MINT);
        }
        if current {
            p.hline(
                (rect.left() + 4.)..=(rect.right() - 4.),
                rect.bottom(),
                Stroke::new(2.5_f32, TEAL),
            );
        }
        let font = if current {
            FontId::new(16., egui::FontFamily::Name("bold".into()))
        } else {
            FontId::proportional(15.)
        };
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            cohort.title(),
            font,
            if current { TEAL } else { MUTED },
        );
    }
    before != *active
}

fn draw_star(painter: &egui::Painter, center: egui::Pos2, filled: bool, hovered: bool) {
    let gold = Color32::from_rgb(190, 123, 9);
    if hovered {
        painter.circle_filled(center, 13., Color32::from_rgb(255, 242, 206));
    }
    let points: Vec<_> = (0..10)
        .map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / 10.;
            let radius = if i % 2 == 0 { 8.7 } else { 4.4 };
            center + vec2(angle.sin(), -angle.cos()) * radius
        })
        .collect();
    if filled {
        // Triangulate the concave star around its centre.
        let mut mesh = egui::Mesh::default();
        let color = Color32::from_rgb(250, 185, 45);
        mesh.colored_vertex(center, color);
        for &point in &points {
            mesh.colored_vertex(point, color);
        }
        for i in 0..10 {
            mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
    let outline = if filled || hovered {
        gold
    } else {
        Color32::from_rgb(133, 150, 153)
    };
    painter.add(egui::Shape::closed_line(
        points,
        Stroke::new(1.4_f32, outline),
    ));
}

pub struct Gallery {
    pub library: Library,
    pub open: bool,
    filter: Cohort,
    search: String,
    opening: bool,
}

impl Gallery {
    pub fn new(ctx: Context) -> Self {
        Self {
            library: Library::new(ctx),
            open: false,
            filter: Cohort::All,
            search: String::new(),
            opening: false,
        }
    }

    pub fn show_voices(&mut self) {
        self.open = true;
        self.opening = true;
        if self.filter != Cohort::Favorites {
            self.filter = Cohort::All;
        }
        self.search.clear();
    }

    pub fn sidebar(&mut self, ctx: &Context, voice: &Voice, mode: &mut usize) -> bool {
        let width = (ctx.screen_rect().width() * 0.24).clamp(195., 270.);
        egui::SidePanel::left("speaker")
            .exact_width(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(MINT))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let button = Rect::from_center_size(
                    pos2(rect.center().x, rect.bottom() - 118.),
                    vec2(width - 28., 42.),
                );
                let art = Rect::from_min_max(
                    rect.min + vec2(10., 4.),
                    pos2(rect.right() - 10., button.top() - 9.),
                );
                let response = ui
                    .allocate_rect(
                        Rect::from_min_max(rect.min, button.right_bottom()),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if let Some(texture) = self
                    .library
                    .get(voice)
                    .and_then(|a| a.portrait(voice.modes[*mode].1))
                {
                    picture(ui, texture, art);
                } else {
                    ui.painter().text(
                        art.center(),
                        Align2::CENTER_CENTER,
                        &voice.name,
                        FontId::proportional(18.),
                        MUTED,
                    );
                }
                let p = ui.painter();
                p.rect_filled(button, 9, Color32::WHITE);
                let active = response.hovered() || response.has_focus();
                p.rect_stroke(
                    button,
                    9,
                    Stroke::new(1.0_f32, if active { TEAL } else { BORDER }),
                    StrokeKind::Inside,
                );
                let center = button.center();
                for x in [0., 8.] {
                    for y in [-7., 1.] {
                        p.rect_filled(
                            Rect::from_min_size(
                                pos2(button.left() + 13. + x, center.y + y),
                                Vec2::splat(6.),
                            ),
                            1,
                            TEAL,
                        );
                    }
                }
                let space = button.width() - 58.;
                let size = (space / voice.name.chars().count().max(1) as f32).clamp(12., 18.);
                p.text(
                    center + vec2(3., 0.),
                    Align2::CENTER_CENTER,
                    &voice.name,
                    FontId::proportional(size),
                    INK,
                );
                let tip = pos2(button.right() - 18., center.y + 2.5);
                for dx in [-5., 5.] {
                    p.line_segment([tip + vec2(dx, -5.), tip], Stroke::new(1.7_f32, MUTED));
                }
                if response.clicked() {
                    self.show_voices();
                }
                response.on_hover_text("목소리 선택");
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(Rect::from_min_size(
                        button.left_bottom() + vec2(0., 14.),
                        vec2(button.width(), 64.),
                    )),
                    |ui| self.styles(ui, voice, mode, button.width()),
                )
                .inner
            })
            .inner
    }

    pub fn styles(&self, ui: &mut Ui, voice: &Voice, mode: &mut usize, width: f32) -> bool {
        let previous = *mode;
        let art = self.library.get(voice);
        let row = |ui: &Ui, rect: Rect, index: usize| {
            let (label, id) = &voice.modes[index];
            let center = pos2(rect.left() + 22., rect.center().y);
            let texture = art.and_then(|a| a.icon(*id));
            if let Some(tex) = texture {
                picture(ui, tex, Rect::from_center_size(center, Vec2::splat(29.)));
            }
            let left = if texture.is_some() { 44. } else { 11. };
            let size =
                ((rect.width() - left - 23.) / label.chars().count().max(1) as f32).clamp(12., 16.);
            ui.painter().text(
                pos2(rect.left() + left, center.y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(size),
                INK,
            );
        };
        ui.allocate_ui_with_layout(vec2(width, 58.), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.label(RichText::new("스타일").size(15.).color(MUTED));
            let combo = egui::ComboBox::from_id_salt("style")
                .width(width)
                .height(190.)
                .selected_text(" ")
                .show_ui(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    for i in 0..voice.modes.len() {
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(width - 10., 39.), Sense::click());
                        if *mode == i || resp.hovered() || resp.has_focus() {
                            ui.painter().rect_filled(
                                rect,
                                5,
                                if *mode == i { MINT } else { PAPER },
                            );
                        }
                        row(ui, rect, i);
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            *mode = i;
                        }
                    }
                });
            row(ui, combo.response.rect, *mode);
        });
        previous != *mode
    }

    fn tile(
        &self,
        ui: &Ui,
        rect: Rect,
        voice: &Voice,
        mode: Option<usize>,
        defaults: &mut Defaults,
    ) -> bool {
        if !ui.is_rect_visible(rect) {
            return false;
        }
        let response = ui
            .interact(
                rect,
                egui::Id::new(("voice-tile", &voice.uuid)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let p = ui.painter();
        let current = mode.is_some();
        if current || response.hovered() || response.has_focus() {
            p.rect_filled(rect, 10, if current { MINT } else { PAPER });
        }
        let face =
            Rect::from_center_size(pos2(rect.center().x, rect.top() + 39.), Vec2::splat(68.));
        let style = voice.modes[mode.unwrap_or(0)].1;
        if let Some(tex) = self.library.get(voice).and_then(|a| a.icon(style)) {
            picture(ui, tex, face);
        } else {
            p.circle_filled(face.center(), 30., PAPER);
            p.text(
                face.center(),
                Align2::CENTER_CENTER,
                voice.name.chars().next().unwrap_or('?'),
                FontId::proportional(22.),
                MUTED,
            );
        }
        let size = ((rect.width() - 6.) / voice.name.chars().count().max(1) as f32).clamp(12., 15.);
        p.text(
            pos2(rect.center().x, rect.bottom() - 15.),
            Align2::CENTER_CENTER,
            &voice.name,
            FontId::proportional(size),
            if current { TEAL } else { INK },
        );

        // The smaller button is registered last so it takes precedence over
        // the face. Starring never changes the current row or closes the picker.
        let star_area = Rect::from_min_size(rect.right_top() + vec2(-29., 1.), Vec2::splat(28.));
        let star = ui
            .interact(
                star_area,
                egui::Id::new(("favorite-star", &voice.uuid)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let was_favorite = defaults.is_favorite(&voice.uuid);
        let toggled = star.clicked();
        if toggled {
            defaults.toggle_favorite(&voice.uuid);
            ui.ctx().request_repaint();
        }
        draw_star(
            p,
            star_area.center(),
            was_favorite != toggled,
            star.hovered() || star.has_focus(),
        );
        star.on_hover_text(if was_favorite {
            "즐겨찾기 해제"
        } else {
            "즐겨찾기에 추가"
        });
        !toggled && response.clicked()
    }

    pub fn choose(
        &mut self,
        ctx: &Context,
        voices: &[Voice],
        selected: usize,
        mode: usize,
        defaults: &mut Defaults,
    ) -> Option<usize> {
        let width = (ctx.screen_rect().width() - 80.).min(900.);
        let max_height = (ctx.screen_rect().height() - 160.).clamp(170., 540.);
        let height = if max_height >= 405. {
            (max_height / 135.).floor() * 135. - 4.
        } else {
            max_height
        };
        let opening = self.opening;
        if opening
            && self.filter == Cohort::Favorites
            && !voices.iter().any(|v| defaults.is_favorite(&v.uuid))
        {
            self.filter = Cohort::All;
        }
        let mut roster = groups(voices);
        let mut choice = None;
        let mut close = false;
        let mut enter = false;
        let mut reset_scroll = self.opening;
        let modal = egui::Modal::new("voice-gallery".into())
            .backdrop_color(Color32::from_black_alpha(80))
            .frame(
                Frame::new()
                    .fill(Color32::WHITE)
                    .corner_radius(14)
                    .inner_margin(18),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                let mut count = Rect::NOTHING;
                let mut search_id = egui::Id::NULL;
                ui.horizontal(|ui| {
                    ui.label(bold("목소리 선택", 19.));
                    count = ui.allocate_exact_size(vec2(66., 28.), Sense::hover()).0;
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized(
                                [34., 34.],
                                egui::Button::new(RichText::new("×").size(23.)).frame(false),
                            )
                            .on_hover_text("닫기")
                            .clicked()
                        {
                            close = true;
                        }
                        let search = ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .id_salt("name-filter")
                                .hint_text("이름 검색")
                                .margin(8)
                                .desired_width(210.),
                        );
                        search_id = search.id;
                        if self.opening {
                            search.request_focus();
                            self.opening = false;
                        }
                        reset_scroll |= search.changed();
                        enter = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    });
                });
                if filter_bar(ui, &roster, &mut self.filter) {
                    reset_scroll = true;
                    ui.memory_mut(|m| m.request_focus(search_id));
                }
                ui.add_space(3.);
                let term = standardize(&self.search);
                if self.filter == Cohort::Favorites {
                    // Only the connected VOICEVOX roster can supply a visible item.
                    let marked = voices
                        .iter()
                        .enumerate()
                        .filter(|(_, voice)| defaults.is_favorite(&voice.uuid))
                        .map(|(i, _)| i)
                        .collect();
                    roster.clear();
                    roster.insert(Cohort::Favorites, marked);
                }
                let empty_favorites = roster.get(&Cohort::Favorites).is_some_and(Vec::is_empty);
                roster.retain(|cohort, indices| {
                    if self.filter != Cohort::All && *cohort != self.filter {
                        return false;
                    }
                    indices.retain(|&idx| matches(&voices[idx], &term));
                    !indices.is_empty()
                });
                let total = roster.values().map(Vec::len).sum::<usize>();
                ui.painter().text(
                    count.left_center(),
                    Align2::LEFT_CENTER,
                    format!("{total}명"),
                    FontId::proportional(15.),
                    TEAL,
                );
                let found: Vec<_> = roster.into_iter().collect();
                if enter {
                    choice = found
                        .first()
                        .and_then(|(_, indices)| indices.first())
                        .copied();
                }
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("faces")
                    .min_scrolled_height(height)
                    .max_height(height)
                    .auto_shrink([false, false]);
                if reset_scroll {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show(ui, |ui| {
                    if found.is_empty() {
                        let (area, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), height),
                            Sense::hover(),
                        );
                        ui.painter().text(
                            area.center(),
                            Align2::CENTER_CENTER,
                            if empty_favorites {
                                "전체 탭에서 캐릭터 오른쪽 위의 별을 눌러 추가하세요."
                            } else {
                                "검색 결과가 없습니다"
                            },
                            FontId::proportional(16.),
                            MUTED,
                        );
                        return;
                    }
                    let available = ui.available_width() - 10.;
                    let columns = (available / 110.).floor().clamp(1., 7.) as usize;
                    // Pack adjacent small cohorts on one line. A larger cohort
                    // wraps under its own heading on narrow windows.
                    let mut rest = found.as_slice();
                    while !rest.is_empty() {
                        let mut n = 1;
                        let mut members = rest[0].1.len();
                        while n < rest.len() && members + rest[n].1.len() <= columns {
                            members += rest[n].1.len();
                            n += 1;
                        }
                        let (band, tail) = rest.split_at(n);
                        rest = tail;
                        let gap = 14.;
                        let cell = ((available - gap * (n - 1) as f32)
                            / members.min(columns) as f32)
                            .min(153.);
                        let heading = if self.filter == Cohort::All { 26. } else { 0. };
                        let rows = members.div_ceil(columns);
                        let (line, _) = ui.allocate_exact_size(
                            vec2(available, heading + 101. * rows as f32 + 2.),
                            Sense::hover(),
                        );
                        let mut x = line.left();
                        for (group, ids) in band {
                            let width = cell * ids.len().min(columns) as f32;
                            if heading > 0. {
                                let y = line.top() + 12.;
                                let title = ui.painter().text(
                                    pos2(x + 6., y),
                                    Align2::LEFT_CENTER,
                                    group.title(),
                                    FontId::new(15., egui::FontFamily::Name("bold".into())),
                                    TEAL,
                                );
                                ui.painter().hline(
                                    (title.right() + 10.)..=(x + width - 6.),
                                    y,
                                    Stroke::new(1.0_f32, BORDER),
                                );
                            }
                            for (j, &i) in ids.iter().enumerate() {
                                let rect = Rect::from_min_size(
                                    pos2(
                                        x + cell * (j % columns) as f32 + 3.,
                                        line.top() + heading + (j / columns) as f32 * 101.,
                                    ),
                                    vec2(cell - 6., 101.),
                                );
                                if opening && i == selected {
                                    ui.scroll_to_rect_animation(
                                        Rect::from_min_max(rect.min - vec2(0., heading), rect.max),
                                        None,
                                        egui::style::ScrollAnimation::none(),
                                    );
                                }
                                if self.tile(
                                    ui,
                                    rect,
                                    &voices[i],
                                    (selected == i).then_some(mode),
                                    defaults,
                                ) {
                                    choice = Some(i);
                                }
                            }
                            x += width + gap;
                        }
                    }
                });
            });
        if close || choice.is_some() || modal.should_close() {
            self.open = false;
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Id, Modifiers, PointerButton, Pos2, RawInput};

    #[test]
    fn cohort_tabs_keep_engine_indices_and_allow_search_on_small_screens() {
        let ctx = Context::default();
        crate::setup(&ctx);
        let voices: Vec<_> = (0..=12)
            .rev()
            .map(|number| Voice {
                name: format!("시험 {number}"),
                original: format!("test {number}"),
                uuid: format!("sample-{number}"),
                cohort: (number > 0).then_some(number),
                modes: vec![("테스트".into(), number as u32)],
            })
            .collect();
        let order: Vec<_> = groups(&voices).into_values().flatten().collect();
        assert_eq!(order, [11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 12]);
        let mut gallery = Gallery::new(ctx.clone());
        gallery.show_voices();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(784., 520.));
        let frame = |gallery: &mut Gallery, events| {
            let mut choice = None;
            let input = RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                choice = gallery
                    .choose(ctx, &voices, 0, 0, &mut Defaults::default())
                    .or(choice);
            });
            choice
        };
        let click = |gallery: &mut Gallery, id: Id| {
            let rect = ctx.read_response(id).expect("visible item").interact_rect;
            assert!(rect.is_positive() && screen.contains_rect(rect));
            let pos = rect.center();
            let mouse = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(gallery, vec![Event::PointerMoved(pos)]);
            frame(gallery, vec![mouse(true)]);
            frame(gallery, vec![mouse(false)])
        };
        for _ in 0..4 {
            frame(&mut gallery, vec![]);
        }
        for group in [Cohort::Other, Cohort::All, Cohort::Number(12)] {
            assert_eq!(click(&mut gallery, Id::new(("cohort-tab", group))), None);
            frame(&mut gallery, vec![]);
            assert_eq!(gallery.filter, group);
        }
        frame(&mut gallery, vec![Event::Text("test 1".into())]);
        frame(&mut gallery, vec![]);
        assert_eq!(gallery.search, "test 1");
        assert_eq!(
            click(&mut gallery, Id::new(("voice-tile", &voices[0].uuid))),
            Some(0)
        );
        assert!(!gallery.open);
        gallery.show_voices();
        assert_eq!(gallery.filter, Cohort::All);
        assert!(gallery.search.is_empty());
    }
    #[test]
    fn star_clicks_filter_without_assigning_the_voice_or_closing_the_picker() {
        let ctx = Context::default();
        crate::setup(&ctx);
        let mut r = crate::test_roster::offline_reader(ctx.clone());
        r.script.active().mode = 1;
        r.script.active().text = "대사 유지".into();
        let id = r.voices[1].uuid.clone();
        let star = Id::new(("favorite-star", &id));
        let face = Id::new(("voice-tile", &id));
        let all = Id::new(("cohort-tab", Cohort::All));
        let favorites = Id::new(("cohort-tab", Cohort::Favorites));
        let second = Id::new(("cohort-tab", Cohort::Number(2)));
        let frame = |r: &mut crate::Reader, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(784., 520.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| r.draw(ctx));
        };
        let position = |id| {
            ctx.read_response(id)
                .expect("expected visible widget")
                .interact_rect
                .center()
        };
        let click = |r: &mut crate::Reader, id| {
            let pos = position(id);
            frame(r, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    r,
                    vec![Event::PointerButton {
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
        r.gallery.show_voices();
        for _ in 0..5 {
            frame(&mut r, vec![]);
        }
        assert!(
            position(all).x < position(favorites).x && position(favorites).x < position(second).x
        );
        click(&mut r, favorites);
        assert!(ctx.read_response(star).is_none());
        click(&mut r, second);
        click(&mut r, star);
        assert!(r.gallery.open && r.files.defaults.is_favorite(&id));
        assert!(!r.files.dirty);
        assert_eq!((r.script.current().voice, r.script.current().mode), (0, 1));
        click(&mut r, favorites);
        assert!(ctx
            .read_response(Id::new(("voice-tile", &r.voices[0].uuid)))
            .is_none());
        assert!(ctx.read_response(face).is_some());
        frame(&mut r, vec![Event::Text("둘".into())]);
        assert_eq!(r.gallery.search, "둘");
        click(&mut r, face);
        assert!(!r.gallery.open);
        assert_eq!(r.script.current().voice, 1);
        r.gallery.show_voices();
        for _ in 0..4 {
            frame(&mut r, vec![]);
        }
        assert_eq!(r.gallery.filter, Cohort::Favorites);
        assert!(r.gallery.search.is_empty());
        click(&mut r, star);
        assert!(r.gallery.open && !r.files.defaults.is_favorite(&id));
        assert!(ctx.read_response(face).is_none());
        assert_eq!(r.script.current().voice, 1);
        assert_eq!(r.script.current().text, "대사 유지");
        click(&mut r, all);
        assert!(ctx.read_response(face).is_some());
    }
}
