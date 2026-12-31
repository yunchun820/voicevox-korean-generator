use crate::{appearance::*, controls, gallery, Reader};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Color32, CursorIcon, FontId, Id, Key, Layout,
    Modifiers, Rect, RichText, Sense, Stroke, Ui,
};

#[derive(Clone, Copy)]
enum Edit {
    Add,
    Split,
    Up,
    Down,
    Delete,
    Restore,
}

impl Reader {
    fn change(&mut self, edit: Edit) {
        self.on_edit();
        match edit {
            Edit::Add => self.script.add(),
            Edit::Split => {
                if !self.script.split() {
                    self.status = "줄바꿈이나 마침표 뒤에 공백을 넣어 주세요.".into();
                    self.error = true;
                    self.focus = true;
                    return;
                }
            }
            Edit::Up => self.script.move_by(-1),
            Edit::Down => self.script.move_by(1),
            Edit::Delete => self.script.delete(),
            Edit::Restore => self.script.restore(),
        }
        self.mark_changed();
        self.focus = true;
        self.reveal = true;
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let mut action = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = vec2(7., 5.);
            ui.spacing_mut().item_spacing.x = 6.;
            ui.label(bold("대사", 18.));
            ui.label(bold(&self.script.rows.len().to_string(), 17.).color(TEAL));
            ui.add_space(8.);
            if ui
                .add_sized(
                    [101., 34.],
                    Button::new(bold("＋ 대사 추가", 15.).color(TEAL)),
                )
                .on_hover_text("선택한 대사 아래에 추가  Ctrl + Enter")
                .clicked()
            {
                action = Some(Edit::Add);
            }
            if ui
                .add_enabled(
                    !self.script.current().text.trim().is_empty(),
                    Button::new(RichText::new("문장 나누기").size(15.)).frame(false),
                )
                .on_hover_text("줄바꿈과 문장 부호를 기준으로 대사를 나눕니다")
                .clicked()
            {
                action = Some(Edit::Split);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let number = self.script.selected;
                for (cmd, title, tip, enabled) in [
                    (
                        Edit::Delete,
                        "삭제",
                        "선택한 대사 삭제",
                        self.script.rows.len() > 1 || !self.script.current().text.is_empty(),
                    ),
                    (
                        Edit::Down,
                        "↓",
                        "한 칸 아래로",
                        number + 1 < self.script.rows.len(),
                    ),
                    (Edit::Up, "↑", "한 칸 위로", number > 0),
                    (
                        Edit::Restore,
                        "삭제 취소",
                        "방금 삭제한 대사 복원",
                        self.script.can_restore(),
                    ),
                ] {
                    if matches!(cmd, Edit::Restore) && !enabled {
                        continue;
                    }
                    let size = if matches!(cmd, Edit::Up | Edit::Down) {
                        19.
                    } else {
                        14.
                    };
                    if ui
                        .add_enabled(
                            enabled,
                            Button::new(RichText::new(title).size(size).color(MUTED)).frame(false),
                        )
                        .on_hover_text(tip)
                        .clicked()
                    {
                        action = Some(cmd);
                    }
                }
            });
        });
        if let Some(action) = action {
            self.change(action);
        }
    }

    pub fn editor(&mut self, ui: &mut Ui) {
        let id = |n: u64| Id::new(("reader-input", n));
        let blocked = self.files.blocked()
            || self.gallery.open
            || self.saving.open
            || self.saving.pending.is_some();
        let focused = !blocked && ui.memory(|m| m.has_focus(id(self.script.current().id)));
        let add = focused && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
        let enter = focused
            && !add
            && ui.input_mut(|i| !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::Enter));
        if add {
            self.change(Edit::Add);
        }
        self.toolbar(ui);
        ui.add_space(4.);
        let height = (ui.available_height() - controls::height(self.tuning_open) - 76.).max(77.);
        let mut changed = false;
        let mut selection = None;
        let mut pick_voice = false;
        egui::Frame::new()
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(10)
            .inner_margin(5)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("cues")
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0., 0.);
                        let width = ui.available_width() - 6.;
                        let speaker_width = (width * 0.30).clamp(163., 191.);
                        let single = self.script.rows.len() == 1;
                        for (index, row) in self.script.rows.iter_mut().enumerate() {
                            let active = self.script.selected == index;
                            let voice = &self.voices[row.voice];
                            let (style, style_id) = &voice.modes[row.mode];
                            let shape = ui.painter().add(egui::Shape::Noop);
                            let min_height = if single { height.max(66.) } else { 68. };
                            let line = ui
                                .push_id(row.id, |ui| {
                                    ui.horizontal_top(|ui| {
                                        let (label, button) = ui.allocate_exact_size(
                                            vec2(speaker_width, 66.),
                                            Sense::click(),
                                        );
                                        let p = ui.painter();
                                        let y = label.center().y;
                                        let x = label.left();
                                        let tint = if active || button.hovered() {
                                            TEAL
                                        } else {
                                            INK
                                        };
                                        p.text(
                                            pos2(x + 19., y),
                                            Align2::CENTER_CENTER,
                                            format!("{:02}", index + 1),
                                            FontId::proportional(13.),
                                            if active { TEAL } else { MUTED },
                                        );
                                        let center = pos2(x + 57., y);
                                        if let Some(tex) = self
                                            .gallery
                                            .library
                                            .get(voice)
                                            .and_then(|a| a.icon(*style_id))
                                        {
                                            gallery::picture(
                                                ui,
                                                tex,
                                                Rect::from_center_size(center, vec2(37., 37.)),
                                            );
                                        } else {
                                            p.circle_filled(center, 18., PAPER);
                                            p.text(
                                                center,
                                                Align2::CENTER_CENTER,
                                                voice.name.chars().next().unwrap_or('?'),
                                                FontId::proportional(17.),
                                                tint,
                                            );
                                        }
                                        for (text, cy, max_size, color) in [
                                            (&voice.name, y - 10., 15., tint),
                                            (style, y + 11., 13., MUTED),
                                        ] {
                                            let size = ((speaker_width - 86.)
                                                / text.chars().count().max(1) as f32)
                                                .clamp(10., max_size);
                                            p.with_clip_rect(p.clip_rect().intersect(label)).text(
                                                pos2(x + 82., cy),
                                                Align2::LEFT_CENTER,
                                                text,
                                                FontId::proportional(size),
                                                color,
                                            );
                                        }
                                        if button
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("이 대사의 목소리 선택")
                                            .clicked()
                                        {
                                            selection = Some(index);
                                            pick_voice = true;
                                        }
                                        let field = ui.add(
                                            egui::TextEdit::multiline(&mut row.text)
                                                .id(id(row.id))
                                                .font(FontId::proportional(19.))
                                                .frame(false)
                                                .margin(egui::Margin::symmetric(10, 21))
                                                .desired_width(
                                                    (width - speaker_width - 20.).max(140.),
                                                )
                                                .desired_rows(1)
                                                .min_size(vec2(0., min_height))
                                                .return_key(egui::KeyboardShortcut::new(
                                                    Modifiers::SHIFT,
                                                    Key::Enter,
                                                ))
                                                .hint_text(
                                                    RichText::new("대사를 입력하세요")
                                                        .size(19.)
                                                        .color(Color32::from_rgb(128, 146, 150)),
                                                ),
                                        );
                                        if active && self.focus && !blocked && !pick_voice {
                                            field.request_focus();
                                            self.focus = false;
                                        }
                                        if field.clicked() || field.gained_focus() {
                                            selection = Some(index);
                                        }
                                        changed |= field.changed();
                                    })
                                })
                                .inner
                                .response;
                            let rect =
                                Rect::from_min_size(line.rect.min, vec2(width, line.rect.height()));
                            if active {
                                ui.painter().set(
                                    shape,
                                    egui::Shape::rect_filled(
                                        rect,
                                        6,
                                        Color32::from_rgb(235, 248, 244),
                                    ),
                                );
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        rect.min + vec2(0., 8.),
                                        vec2(3., rect.height() - 16.),
                                    ),
                                    2,
                                    TEAL,
                                );
                                if self.reveal {
                                    if rect.height() > height {
                                        ui.scroll_to_rect(rect, Some(Align::Min));
                                    } else {
                                        line.scroll_to_me(Some(Align::Center));
                                    }
                                    self.reveal = false;
                                }
                            } else if line.hovered() {
                                ui.painter()
                                    .set(shape, egui::Shape::rect_filled(rect, 6, PAPER));
                            }
                            if index > 0 && !active && self.script.selected + 1 != index {
                                ui.painter().hline(
                                    rect.x_range(),
                                    rect.top(),
                                    Stroke::new(1.0_f32, PAPER),
                                );
                            }
                        }
                    });
            });
        if let Some(i) = selection {
            self.script.selected = i;
        }
        if pick_voice {
            self.gallery.show_voices();
        }
        if self.gallery.open && self.busy && !self.saving.running {
            self.stop();
        }
        if changed {
            self.on_edit();
            self.mark_changed();
        }
        if enter {
            self.play(crate::PlayRange::Current);
        }
    }
}
