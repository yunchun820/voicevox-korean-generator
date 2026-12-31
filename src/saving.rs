use crate::{
    appearance::*,
    export::{self, Mode},
    folder,
    playback::Line,
    Reader,
};
use eframe::egui::{self, Align, Button, Color32, Layout, RichText};
use std::{path::PathBuf, sync::mpsc};

#[derive(Clone, Copy, PartialEq, Default)]
enum Selection {
    #[default]
    Separate,
    Combined,
    Current,
}

pub struct Pending {
    lines: Vec<Line>,
    mode: Mode,
    receiver: mpsc::Receiver<Result<Option<PathBuf>, String>>,
}

#[derive(Default)]
pub struct Saving {
    pub open: bool,
    pub running: bool,
    pub success: bool,
    pub pending: Option<Pending>,
    directory: Option<PathBuf>,
    choice: Selection,
}

impl Reader {
    pub fn open_save(&mut self) {
        if self.voices.is_empty() || self.saving.pending.is_some() || self.busy {
            return;
        }
        self.stop();
        if self.script.rows.iter().all(|r| r.text.trim().is_empty()) {
            self.error = true;
            self.status = "저장할 대사를 입력해 주세요.".into();
            return;
        }
        if self.saving.choice == Selection::Current && self.script.current().text.trim().is_empty()
        {
            self.saving.choice = Selection::Separate;
        }
        self.saving.open = true;
        self.focus = false;
    }

    pub fn save_dialog(&mut self, ctx: &egui::Context) {
        let count = self
            .script
            .rows
            .iter()
            .filter(|r| !r.text.trim().is_empty())
            .count();
        let mut accept = false;
        let mut cancel = false;
        let mut mode = Mode::Separate;
        let mut lines = Vec::new();
        let dialog = egui::Modal::new("export".into())
            .backdrop_color(Color32::from_black_alpha(80))
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(23)
                    .corner_radius(13),
            )
            .show(ctx, |ui| {
                ui.set_width(432.);
                ui.label(bold("WAV 저장", 19.));
                ui.add_space(9.);
                ui.spacing_mut().icon_width = 17.;
                ui.spacing_mut().item_spacing.y = 4.;
                for (choice, title) in [
                    (Selection::Separate, format!("대사별로 저장   {count}개")),
                    (Selection::Combined, "하나로 합쳐 저장".to_owned()),
                    (
                        Selection::Current,
                        format!("선택한 대사만 저장   {}번", self.script.selected + 1),
                    ),
                ] {
                    ui.add_enabled_ui(
                        choice != Selection::Current
                            || !self.script.current().text.trim().is_empty(),
                        |ui| {
                            ui.radio_value(&mut self.saving.choice, choice, title);
                        },
                    );
                }
                ui.add_space(10.);
                ui.label(RichText::new("파일명 예시").size(14.).color(MUTED));
                mode = if self.saving.choice == Selection::Combined {
                    Mode::Combined
                } else {
                    Mode::Separate
                };
                lines = self
                    .script
                    .render(&self.voices, self.saving.choice != Selection::Current);
                let example = export::example(&lines, mode);
                ui.add(egui::Label::new(RichText::new(&example).color(TEAL)).truncate())
                    .on_hover_text(example);
                ui.add_space(16.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    accept = ui
                        .add_sized(
                            [145., 40.],
                            Button::new(bold("저장 폴더 선택", 16.).color(Color32::WHITE))
                                .fill(TEAL),
                        )
                        .clicked();
                    cancel = ui.add_sized([78., 40.], Button::new("취소")).clicked();
                });
            });
        if accept {
            self.saving.open = false;
            self.status = "저장 폴더 선택 중".into();
            let (sender, receiver) = mpsc::channel();
            self.saving.pending = Some(Pending {
                lines,
                mode,
                receiver,
            });
            let initial = self.saving.directory.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = sender.send(folder::choose(initial.as_deref()));
                ctx.request_repaint();
            });
        } else if cancel || dialog.should_close() {
            self.saving.open = false;
            self.focus = true;
        }
    }

    pub fn receive_folder(&mut self) {
        let Some(pending) = &self.saving.pending else {
            return;
        };
        let result = match pending.receiver.try_recv() {
            Ok(res) => res,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("저장 폴더를 선택할 수 없습니다.".into()),
        };
        let pending = self.saving.pending.take().unwrap();
        self.focus = true;
        self.status.clear();
        match result {
            Ok(Some(path)) => {
                self.count = pending.lines.len();
                self.saving.directory = Some(path.clone());
                self.saving.running = true;
                self.error = false;
                self.busy = true;
                self.status = "WAV 준비 중".into();
                self.player.save(pending.lines, path, pending.mode);
            }
            Ok(None) => {}
            Err(error) => {
                self.error = true;
                self.status = error;
            }
        }
    }

    pub fn open_saved_folder(&mut self) {
        if let Some(path) = &self.saving.directory {
            if !path.is_dir()
                || std::process::Command::new("explorer.exe")
                    .arg(path)
                    .spawn()
                    .is_err()
            {
                self.saving.success = false;
                self.error = true;
                self.status = "저장 폴더를 열 수 없습니다.".into();
            }
        }
    }
}
