use crate::{
    appearance::*,
    folder::{self, Kind},
    preferences::Defaults,
    storage::{self, Preset},
    Reader,
};
use eframe::egui::{
    self, Align, Button, Color32, Key, Layout, Modifiers, RichText, ViewportCommand,
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
enum Command {
    New,
    Open,
    Save,
    SaveAs,
    LoadSettings,
    SaveSettings,
    Export,
}
#[derive(Clone)]
enum Next {
    New,
    Open(PathBuf),
    Close,
}
enum Pick {
    Save(Option<Next>),
    Open,
    LoadSettings,
    SaveSettings,
}
struct Pending {
    pick: Pick,
    rx: mpsc::Receiver<Result<Option<PathBuf>, String>>,
}
#[derive(Default)]
pub struct Projects {
    pub defaults: Defaults,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    action: Option<Command>,
    pending: Option<Pending>,
    confirm: Option<Next>,
    error: Option<String>,
    notification: Option<(String, Instant)>,
    title: String,
    closing: bool,
    preset_dir: Option<PathBuf>,
    dialogue_dir: Option<PathBuf>,
}

impl Projects {
    pub fn startup() -> Self {
        let mut files = Self::default();
        match Defaults::startup() {
            Ok(defaults) => files.defaults = defaults,
            Err(e) => {
                files.error = Some(format!(
                    "{e}\n기본 설정으로 시작합니다. 기존 파일은 유지됩니다."
                ))
            }
        }
        files
    }
    pub fn blocked(&self) -> bool {
        self.confirm.is_some() || self.pending.is_some() || self.error.is_some()
    }
    fn name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "새 대화".into())
    }

    fn pick(&mut self, ctx: &egui::Context, pick: Pick) {
        let (kind, save) = match pick {
            Pick::Save(_) => (Kind::Dialogue, true),
            Pick::Open => (Kind::Dialogue, false),
            Pick::LoadSettings => (Kind::Preset, false),
            Pick::SaveSettings => (Kind::Preset, true),
        };
        let initial = match kind {
            Kind::Dialogue => self.dialogue_dir.clone(),
            Kind::Preset => self.preset_dir.clone(),
        };
        let stem = matches!(pick, Pick::Save(_)).then(|| self.name());
        let (tx, rx) = mpsc::channel();
        self.pending = Some(Pending { pick, rx });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(folder::file(
                kind,
                save,
                initial.as_deref(),
                stem.as_deref(),
            ));
            ctx.request_repaint();
        });
    }

    fn notice(&mut self, msg: impl Into<String>) {
        self.notification = Some((msg.into(), Instant::now()));
    }

    fn toolbar(&mut self, ctx: &egui::Context, enabled: bool) -> Option<Command> {
        let mut command = None;
        let title = format!(
            "{}{} - {}",
            if self.dirty { "*" } else { "" },
            self.name(),
            crate::APP_NAME
        );
        if self.title != title {
            self.title = title;
            ctx.send_viewport_cmd(ViewportCommand::Title(self.title.clone()));
        }
        if enabled {
            for (key, modifiers, action) in [
                (Key::S, Modifiers::CTRL | Modifiers::SHIFT, Command::SaveAs),
                (Key::S, Modifiers::CTRL, Command::Save),
                (Key::O, Modifiers::CTRL, Command::Open),
                (Key::N, Modifiers::CTRL, Command::New),
                (Key::E, Modifiers::CTRL, Command::Export),
            ] {
                if ctx.input_mut(|input| input.consume_key(modifiers, key)) {
                    command = Some(action);
                    break;
                }
            }
        }
        egui::TopBottomPanel::top("files")
            .show_separator_line(false)
            .exact_height(42.)
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(egui::Margin::symmetric(12, 3)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    ui.spacing_mut().button_padding = egui::vec2(9., 5.);
                    ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
                    ui.visuals_mut().widgets.hovered.bg_stroke = egui::Stroke::NONE;
                    ui.visuals_mut().widgets.active.bg_stroke = egui::Stroke::NONE;
                    for (cmd, title, tip) in [
                        (Command::New, "새 대화", "Ctrl + N"),
                        (Command::Open, "대화 열기", "Ctrl + O"),
                        (Command::Save, "대화 저장", "Ctrl + S"),
                        (Command::SaveAs, "다른 이름으로 저장", "Ctrl + Shift + S"),
                        (
                            Command::LoadSettings,
                            "설정 불러오기",
                            "전체와 캐릭터별 음성 설정을 불러옵니다",
                        ),
                        (
                            Command::SaveSettings,
                            "설정 저장",
                            "전체와 캐릭터별 음성 설정을 파일로 저장합니다",
                        ),
                    ] {
                        if matches!(cmd, Command::LoadSettings) {
                            ui.add_space(7.);
                            ui.separator();
                            ui.add_space(7.);
                        }
                        let text = if matches!(cmd, Command::Save) {
                            bold(title, 15.).color(TEAL)
                        } else {
                            RichText::new(title).size(15.).color(INK)
                        };
                        if ui
                            .add_enabled(enabled, Button::new(text))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            command = Some(cmd);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((msg, when)) = &self.notification {
                            let left = Duration::from_secs(3).saturating_sub(when.elapsed());
                            if !left.is_zero() {
                                ctx.request_repaint_after(left);
                                ui.add(
                                    egui::Label::new(RichText::new(msg).color(TEAL).size(14.))
                                        .truncate(),
                                );
                                return;
                            }
                        }
                        self.notification = None;
                        if self.dirty {
                            ui.label(RichText::new("수정 중").color(TEAL).size(14.));
                            ui.add_space(6.);
                        }
                        if let Some(path) = &self.path {
                            ui.add(
                                egui::Label::new(RichText::new(self.name()).color(MUTED).size(14.))
                                    .truncate(),
                            )
                            .on_hover_text(path.display().to_string());
                        }
                    });
                });
            });
        command
    }
}

impl Reader {
    pub fn mark_changed(&mut self) {
        self.files.notification = None;
        self.files.dirty = self.files.path.is_some()
            || self.script.rows.len() > 1
            || !self.script.current().text.is_empty()
            || self.script.current().settings != Default::default();
    }

    pub fn remember_voice(&mut self) {
        let row = self.script.current();
        self.files
            .defaults
            .remember_speaker(&self.voices[row.voice], row.mode);
        self.mark_changed();
    }

    fn apply_next(&mut self, ctx: &egui::Context, next: Next) -> Result<(), String> {
        match next {
            Next::New => {
                self.files.defaults.blank(&mut self.script, &self.voices);
                self.files.path = None;
                self.files.notification = None;
            }
            Next::Open(path) => {
                storage::load_dialogue(&path, &mut self.script, &self.voices)?;
                self.files.dialogue_dir = path.parent().map(Path::to_path_buf);
                self.files.path = Some(path);
                self.files.notice("대화를 열었습니다");
            }
            Next::Close => {
                self.files.defaults.flush()?;
                self.files.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return Ok(());
            }
        }
        self.stop();
        self.files.dirty = false;
        self.reveal = true;
        Ok(())
    }
    fn request_next(&mut self, ctx: &egui::Context, next: Next) -> Result<(), String> {
        if self.files.dirty {
            self.files.confirm = Some(next);
            Ok(())
        } else {
            self.apply_next(ctx, next)
        }
    }

    fn save_to(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        after: Option<Next>,
    ) -> Result<(), String> {
        storage::save_dialogue(&path, &self.script, &self.voices)?;
        self.files.dirty = false;
        self.files.dialogue_dir = path.parent().map(Path::to_path_buf);
        self.files.path = Some(path);
        self.files.notice("대화 저장 완료");
        if let Some(next) = after {
            self.apply_next(ctx, next)?;
        }
        Ok(())
    }

    fn save_current(&mut self, ctx: &egui::Context, after: Option<Next>) -> Result<(), String> {
        if let Some(path) = self.files.path.clone() {
            self.save_to(ctx, path, after)
        } else {
            self.files.pick(ctx, Pick::Save(after));
            Ok(())
        }
    }

    fn finish_pick(&mut self, ctx: &egui::Context) -> Result<(), String> {
        let Some(pending) = self.files.pending.as_ref() else {
            return Ok(());
        };
        let result = match pending.rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(_) => Err("파일 선택 창을 열 수 없습니다.".into()),
        };
        let pick = self.files.pending.take().unwrap().pick;
        self.focus = true;
        let Some(path) = result? else {
            return Ok(());
        };
        match pick {
            Pick::Open => self.request_next(ctx, Next::Open(path))?,
            Pick::Save(after) => self.save_to(ctx, path, after)?,
            Pick::LoadSettings => {
                let preset = storage::load_preset(&path)?;
                if preset != Preset::from_script(&self.script) {
                    preset.apply(&mut self.script);
                    self.mark_changed();
                }
                self.files.defaults.remember_tuning(&self.script);
                self.files.preset_dir = path.parent().map(Path::to_path_buf);
                self.files.notice("설정을 불러왔습니다");
            }
            Pick::SaveSettings => {
                storage::save_preset(&path, &Preset::from_script(&self.script))?;
                self.files.preset_dir = path.parent().map(Path::to_path_buf);
                self.files.notice("설정 저장 완료");
            }
        }
        Ok(())
    }

    fn command(&mut self, ctx: &egui::Context, cmd: Command) -> Result<(), String> {
        if self.busy && !self.saving.running {
            self.stop();
        }
        self.focus = true;
        match cmd {
            Command::New => self.request_next(ctx, Next::New)?,
            Command::Open => self.files.pick(ctx, Pick::Open),
            Command::Save => self.save_current(ctx, None)?,
            Command::SaveAs => self.files.pick(ctx, Pick::Save(None)),
            Command::LoadSettings => self.files.pick(ctx, Pick::LoadSettings),
            Command::SaveSettings => self.files.pick(ctx, Pick::SaveSettings),
            Command::Export => self.open_save(),
        }
        Ok(())
    }

    fn project_modal(&mut self, ctx: &egui::Context) -> Result<(), String> {
        if !self.files.blocked() {
            return Ok(());
        }
        let mut choice = None;
        let modal = egui::Modal::new("project-confirm".into())
            .backdrop_color(Color32::from_black_alpha(75))
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(22)
                    .corner_radius(12),
            )
            .show(ctx, |ui| {
                if self.files.pending.is_some() {
                    ui.label("파일 선택 중");
                    return;
                }
                ui.set_width(404.);
                if let Some(e) = &self.files.error {
                    ui.label(bold("파일 확인", 18.));
                    ui.add_space(6.);
                    ui.label(e);
                } else {
                    ui.label(bold("변경한 대화를 저장할까요?", 18.));
                    ui.add_space(6.);
                    ui.add(
                        egui::Label::new(RichText::new(self.files.name()).color(MUTED)).truncate(),
                    );
                }
                ui.add_space(14.);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.files.error.is_some() {
                        if ui.button("확인").clicked() {
                            choice = Some(0);
                        }
                        return;
                    }
                    if ui
                        .add_sized(
                            [86., 38.],
                            Button::new(bold("저장", 15.).color(Color32::WHITE)).fill(TEAL),
                        )
                        .clicked()
                    {
                        choice = Some(1);
                    }
                    if ui.button("저장 안 함").clicked() {
                        choice = Some(2);
                    }
                    if ui.button("취소").clicked() {
                        choice = Some(0);
                    }
                });
            });
        if self.files.pending.is_some() {
            return Ok(());
        }
        if modal.should_close() && choice.is_none() {
            choice = Some(0);
        }
        if let Some(button) = choice {
            self.focus = true;
            if self.files.error.take().is_none() {
                if let Some(next) = self.files.confirm.take() {
                    match button {
                        1 => self.save_current(ctx, Some(next))?,
                        2 => self.apply_next(ctx, next)?,
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    pub fn project_ui(&mut self, ctx: &egui::Context) {
        if let Err(e) = self.finish_pick(ctx) {
            self.files.error = Some(e);
        }
        let enabled = !self.files.blocked()
            && !self.gallery.open
            && !self.saving.open
            && self.saving.pending.is_none()
            && !self.saving.running;
        let command = self.files.toolbar(ctx, enabled);
        if ctx.input(|i| i.viewport().close_requested()) && !self.files.closing {
            if self.files.blocked() || self.saving.pending.is_some() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            } else if self.files.dirty {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.gallery.open = false;
                self.saving.open = false;
                if self.busy && !self.saving.running {
                    self.stop();
                }
                self.files.confirm = Some(Next::Close);
            } else if let Err(e) = self.files.defaults.flush() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.files.error = Some(e);
            }
        } else {
            self.files.action = command;
        }
    }

    pub fn project_end(&mut self, ctx: &egui::Context) {
        // Numeric editors commit when they lose focus. Save only after that
        // pass so clicking Save also captures the value just typed.
        if let Some(cmd) = self.files.action.take() {
            if let Err(e) = self.command(ctx, cmd) {
                self.files.error = Some(e);
            }
            ctx.request_repaint();
        }
        if let Err(e) = self.files.defaults.tick(ctx) {
            self.files.error = Some(e);
        }
        if let Err(e) = self.project_modal(ctx) {
            self.files.error = Some(e);
        }
    }
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
