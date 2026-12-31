#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appearance;
mod controls;
mod dpi;
mod editor;
mod engine;
mod export;
mod folder;
#[cfg(test)]
mod follow_test;
mod gallery;
mod pictures;
mod playback;
mod preferences;
mod projects;
mod pronunciation;
mod saving;
mod script;
mod storage;
#[cfg(test)]
mod test_roster;
mod tuning;
#[cfg(test)]
mod tuning_audio_check;
#[cfg(test)]
mod voice_audit;

use appearance::*;
use eframe::egui::{self, Align, Color32, Key, Layout, RichText, Stroke, Ui};
use playback::{Event, Player};
use saving::Saving;
use script::{PlayRange, Script};
use serde_json::Value;

const APP_NAME: &str = "보이보 한국어 생성기";

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([992., 666.])
            .with_min_inner_size(dpi::MIN_SIZE)
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            dpi::install(cc);
            setup(&cc.egui_ctx);
            Ok(Box::new(Reader::new(
                cc.egui_ctx.clone(),
                Player::new(cc.egui_ctx.clone()),
                playback::devices(),
            )))
        }),
    )
}

struct Voice {
    name: String,
    original: String,
    cohort: Option<u8>,
    uuid: String,
    modes: Vec<(String, u32)>,
}

fn voices(data: &Value) -> Vec<Voice> {
    // Localized names and cohorts are display metadata only. /speakers supplies the roster.
    // Cohorts follow https://voicevox.hiroshiba.jp/dormitory/
    let labels: Value = serde_json::from_str(include_str!("../assets/ko.json")).unwrap();
    let mut items = Vec::new();
    for voice in data.as_array().into_iter().flatten() {
        let (Some(name), Some(uuid)) = (voice["name"].as_str(), voice["speaker_uuid"].as_str())
        else {
            continue;
        };
        if name.trim().is_empty() || uuid.trim().is_empty() {
            continue;
        }
        let modes: Vec<_> = voice["styles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| {
                !matches!(
                    s["type"].as_str(),
                    Some("sing" | "frame_decode" | "singing_teacher")
                )
            })
            .filter_map(|s| {
                let style = s["name"].as_str()?;
                Some((
                    labels["styles"][style].as_str().unwrap_or(style).to_owned(),
                    u32::try_from(s["id"].as_u64()?).ok()?,
                ))
            })
            .collect();
        if !modes.is_empty() {
            let label = &labels["names"][name];
            items.push(Voice {
                name: label["ko"].as_str().unwrap_or(name).to_owned(),
                original: name.to_owned(),
                cohort: label["cohort"].as_u64().and_then(|n| u8::try_from(n).ok()),
                uuid: uuid.to_owned(),
                modes,
            });
        }
    }
    items.sort_by(|a, b| (a.name != "즌다몬", &a.name).cmp(&(b.name != "즌다몬", &b.name)));
    items
}

struct Reader {
    files: projects::Projects,
    gallery: gallery::Gallery,
    player: Player,
    voices: Vec<Voice>,
    devices: Vec<String>,
    script: Script,
    tuning_open: bool,
    device: usize,
    status: String,
    error: bool,
    busy: bool,
    saving: Saving,
    count: usize,
    playing_rows: Vec<usize>,
    focus: bool,
    reveal: bool,
}

impl Reader {
    fn new(ctx: egui::Context, player: Player, devices: Vec<String>) -> Self {
        let files = projects::Projects::startup();
        let device = files.defaults.device(&devices);
        let tuning_open = files.defaults.expanded();
        Self {
            files,
            player,
            gallery: gallery::Gallery::new(ctx),
            voices: Vec::new(),
            devices,
            script: Script::default(),
            tuning_open,
            device,
            status: String::new(),
            error: false,
            busy: false,
            saving: Saving::default(),
            count: 0,
            playing_rows: Vec::new(),
            focus: true,
            reveal: false,
        }
    }

    fn replace_voices(&mut self, choices: Vec<Voice>) {
        if choices.is_empty() {
            self.error = true;
            self.status = "VOICEVOX에서 낭독용 목소리를 찾지 못했습니다.".into();
            return;
        }
        self.error = false;
        self.status.clear();
        if self.voices.is_empty() {
            // Resolve saved speaker UUID and style against this installation.
            self.files.defaults.blank(&mut self.script, &choices);
        } else {
            for row in self.script.all_rows_mut() {
                let old = &self.voices[row.voice];
                let id = old.modes[row.mode].1;
                row.voice = choices.iter().position(|v| v.uuid == old.uuid).unwrap_or(0);
                row.mode = choices[row.voice]
                    .modes
                    .iter()
                    .position(|m| m.1 == id)
                    .unwrap_or(0);
            }
        }
        self.voices = choices;
    }

    fn update_status(&mut self) {
        self.gallery.library.receive();
        while let Some(event) = self.player.poll() {
            match event {
                Event::Voices(data) => {
                    self.replace_voices(voices(&data));
                    if !self.error {
                        self.gallery
                            .library
                            .load(&self.voices, self.script.current().voice);
                    }
                }
                Event::Playing(n) => self.follow(n),
                Event::Saving(n) => self.status = format!("저장 중   {n} / {}", self.count),
                Event::Saved(files) => {
                    self.busy = false;
                    self.saving.running = false;
                    self.saving.success = true;
                    self.status = format!("WAV {}개 저장 완료", files.len());
                }
                Event::Finished(result) => {
                    self.busy = false;
                    self.playing_rows.clear();
                    self.saving.running = false;
                    self.error = result.is_err();
                    self.status = result.err().unwrap_or_default();
                }
            }
        }
        self.receive_folder();
    }

    fn follow(&mut self, number: usize) {
        // Playing is reported when a cue reaches the front of the output
        // queue, even when the next cue has already been synthesized.
        let Some(&index) = self.playing_rows.get(number.wrapping_sub(1)) else {
            return;
        };
        self.script.selected = index;
        self.focus = true;
        self.reveal = true;
        self.status = format!("{}번 대사 재생 중", index + 1);
        if self.count > 1 {
            self.status
                .push_str(&format!("    {number} / {}", self.count));
        }
    }

    fn stop(&mut self) {
        self.player.stop();
        self.playing_rows.clear();
        self.busy = false;
        self.error = false;
        self.saving.running = false;
        self.saving.success = false;
        self.status.clear();
        self.focus = true;
    }

    fn on_edit(&mut self) {
        if self.busy && !self.saving.running {
            self.stop();
            self.focus = false;
        }
        if self.error || self.saving.success {
            self.status.clear();
            self.saving.success = false;
            self.error = false;
        }
    }

    fn play(&mut self, range: PlayRange) {
        if self.voices.is_empty()
            || self.files.blocked()
            || self.saving.running
            || self.saving.open
            || self.saving.pending.is_some()
        {
            return;
        }
        self.stop();
        let (rows, lines): (Vec<_>, Vec<_>) = self.script.playlist(&self.voices, range).unzip();
        if lines.is_empty() {
            self.status = "대사를 입력해 주세요.".into();
            self.error = true;
            return;
        }
        self.count = lines.len();
        self.playing_rows = rows;
        let output = (self.device > 0).then(|| self.devices[self.device].clone());
        self.player.start(lines, output);
        self.status = "음성 만드는 중".into();
        self.busy = true;
    }

    fn footer(&mut self, ui: &mut Ui) {
        let compact = ui.available_width() < 660.;
        ui.spacing_mut().item_spacing.x = if compact { 6. } else { 9. };
        if compact {
            ui.spacing_mut().button_padding.x = 5.;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (title, tint) = if self.saving.running {
                ("저장 취소", INK)
            } else if self.busy {
                ("■   정지   Esc", INK)
            } else {
                (
                    if compact {
                        "▶   재생"
                    } else {
                        "▶   재생   Enter"
                    },
                    TEAL,
                )
            };
            if ui
                .add_sized(
                    [if compact && !self.busy { 84. } else { 130. }, 42.],
                    egui::Button::new(bold(title, 16.).color(Color32::WHITE))
                        .fill(tint)
                        .stroke(Stroke::NONE)
                        .corner_radius(8),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if self.busy {
                    "Esc로 중지"
                } else {
                    "선택한 대사만 재생   Enter"
                })
                .clicked()
            {
                if self.busy {
                    self.stop()
                } else {
                    self.play(PlayRange::Current)
                }
            }
            if !self.busy {
                if ui
                    .add_sized(
                        [if compact { 109. } else { 124. }, 42.],
                        egui::Button::new(bold("여기부터 재생", 15.)),
                    )
                    .on_hover_text("선택한 대사부터 마지막까지 재생")
                    .clicked()
                {
                    self.play(PlayRange::FromHere);
                }
                if ui
                    .add_sized(
                        [if compact { 80. } else { 95. }, 42.],
                        egui::Button::new(bold("전체 재생", 15.)),
                    )
                    .on_hover_text("첫 대사부터 마지막까지 재생")
                    .clicked()
                {
                    self.play(PlayRange::All);
                }
                if ui
                    .add_sized(
                        [if compact { 80. } else { 99. }, 42.],
                        egui::Button::new(bold("WAV 저장", 15.).color(TEAL)),
                    )
                    .on_hover_text("Ctrl + E")
                    .clicked()
                {
                    self.open_save();
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if self.status.is_empty() {
                    let width = ui.available_width().min(260.);
                    if egui::ComboBox::from_id_salt("device")
                        .width(width)
                        .height(200.)
                        .truncate()
                        .show_index(ui, &mut self.device, self.devices.len(), |i| {
                            self.devices[i].clone()
                        })
                        .on_hover_text(format!("출력 장치  {}", self.devices[self.device]))
                        .changed()
                    {
                        self.files
                            .defaults
                            .remember_device(&self.devices, self.device);
                        self.focus = true;
                    }
                } else {
                    let color = if self.error { RED } else { TEAL };
                    if self.saving.success
                        && ui
                            .add(egui::Button::new(
                                RichText::new("폴더 열기").size(14.).color(TEAL),
                            ))
                            .clicked()
                    {
                        self.open_saved_folder();
                    }
                    if (self.error || self.saving.success)
                        && ui
                            .add(egui::Button::new("×").frame(false))
                            .on_hover_text("닫기")
                            .clicked()
                    {
                        self.stop();
                    }
                    ui.add(
                        egui::Label::new(RichText::new(&self.status).size(15.).color(color))
                            .truncate(),
                    )
                    .on_hover_text(&self.status);
                }
            });
        });
    }

    fn connection_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() - 94.).max(0.) * 0.5);
                if self.error {
                    ui.label(bold("목소리 목록을 불러올 수 없습니다", 19.));
                    ui.add_space(2.);
                    ui.label(RichText::new(&self.status).size(16.).color(MUTED));
                    ui.add_space(10.);
                    let retry = ui.add_sized(
                        [126., 40.],
                        egui::Button::new(bold("다시 연결", 16.).color(Color32::WHITE))
                            .fill(TEAL)
                            .stroke(Stroke::NONE)
                            .corner_radius(8),
                    );
                    if retry.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.status.clear();
                        self.error = false;
                        self.player.load_voices();
                        ctx.request_repaint();
                    }
                } else {
                    ui.add_space(15.);
                    ui.add(egui::Spinner::new().size(28.).color(TEAL));
                    ui.add_space(8.);
                    ui.label(
                        RichText::new("VOICEVOX에서 목소리를 불러오는 중")
                            .size(16.)
                            .color(MUTED),
                    );
                }
            });
        });
    }

    fn draw(&mut self, ctx: &egui::Context) {
        self.update_status();
        if self.voices.is_empty() {
            self.connection_screen(ctx);
            return;
        }
        self.project_ui(ctx);
        let modal = self.files.blocked()
            || self.gallery.open
            || self.saving.open
            || self.saving.pending.is_some();
        if !modal && self.busy && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.stop();
        }
        let row = self.script.active();
        if self
            .gallery
            .sidebar(ctx, &self.voices[row.voice], &mut row.mode)
        {
            self.on_edit();
            self.remember_voice();
            self.focus = true;
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(PAPER)
                    .inner_margin(egui::Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                self.editor(ui);
                ui.add_space(6.);
                let voice_index = self.script.current().voice;
                let was_open = self.tuning_open;
                let (focus, changed) = controls::tuning(
                    ui,
                    &mut self.script,
                    &self.voices[voice_index],
                    &mut self.tuning_open,
                );
                if changed {
                    self.on_edit();
                    self.mark_changed();
                    if self.script.scope != script::Scope::Sentence {
                        self.files.defaults.remember_tuning(&self.script);
                    }
                }
                if self.tuning_open != was_open {
                    self.files.defaults.remember_expanded(self.tuning_open);
                }
                self.focus |= focus;
                ui.add_space(8.);
                self.footer(ui);
            });
        if self.gallery.open {
            let row = self.script.current();
            if let Some(i) = self.gallery.choose(
                ctx,
                &self.voices,
                row.voice,
                row.mode,
                &mut self.files.defaults,
            ) {
                if self.script.current().voice != i {
                    self.on_edit();
                    self.script.active().voice = i;
                    self.script.active().mode = 0;
                    self.remember_voice();
                }
            }
            if !self.gallery.open {
                self.focus = true;
                ctx.request_repaint();
            }
        }
        if self.saving.open {
            self.save_dialog(ctx);
        }
        self.project_end(ctx);
    }
}

impl eframe::App for Reader {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

#[cfg(test)]
mod ui_tests;

#[cfg(test)]
mod voice_metadata_tests {
    #[test]
    fn cohorts_follow_original_names_and_leave_unknown_voices_available() {
        for (name, label, cohort) in [
            ("ずんだもん", "즌다몬", Some(1)),
            ("小夜/SAYO", "사요", Some(6)),
            ("†聖騎士 紅桜†", "성기사 베니자쿠라", Some(7)),
            ("‡聖騎士 紅桜‡", "성기사 베니자쿠라", Some(7)),
            ("ブイブイ・コバコ", "브이브이 코바코", Some(12)),
            ("新キャラ", "新キャラ", None),
        ] {
            let roster = super::voices(&serde_json::json!([{
                "name": name, "speaker_uuid": "test-voice",
                "styles": [{"name": "ノーマル", "id": 901}]
            }]));
            assert_eq!(roster.len(), 1);
            assert_eq!(roster[0].name, label);
            assert_eq!(roster[0].cohort, cohort);
            assert_eq!(roster[0].modes, [("기본".into(), 901)]);
        }
    }
}
