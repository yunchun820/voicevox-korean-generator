use crate::{engine::Engine, export, pronunciation::chunks, tuning::VoiceSettings};
use eframe::egui;
use rodio::{
    cpal::{self, traits::HostTrait},
    Decoder, DeviceTrait, OutputStream, Sink,
};
use std::{
    io::Cursor,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub fn devices() -> Vec<String> {
    let mut names = vec!["Windows 기본 장치".into()];
    if let Ok(devices) = cpal::default_host().output_devices() {
        names.extend(devices.filter_map(|device| device.name().ok()));
    }
    names
}

pub enum Event {
    Voices(serde_json::Value),
    Playing(usize),
    Saving(usize),
    Saved(Vec<PathBuf>),
    Finished(Result<(), String>),
}

/// A snapshot of a line with all character and line overrides applied.
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub speaker: u32,
    pub name: String,
    pub style: String,
    pub settings: VoiceSettings,
}

enum Action {
    LoadVoices,
    Play(Option<String>),
    Save(PathBuf, export::Mode),
}

struct Job {
    id: u64,
    lines: Vec<Line>,
    action: Action,
    cancel: Arc<AtomicBool>,
}

pub struct Player {
    commands: mpsc::Sender<Option<Job>>,
    events: mpsc::Receiver<(u64, Event)>,
    generation: u64,
    current: Arc<AtomicBool>,
    closing: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Player {
    #[cfg(test)]
    pub fn offline() -> Self {
        Self {
            commands: mpsc::channel().0,
            events: mpsc::channel().1,
            generation: 0,
            current: Arc::new(AtomicBool::new(false)),
            closing: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }

    pub fn new(ctx: egui::Context) -> Self {
        let (commands, requests) = mpsc::channel::<Option<Job>>();
        let (notify, events) = mpsc::channel();
        let closing = Arc::new(AtomicBool::new(false));
        let closed = closing.clone();
        let worker = thread::spawn(move || {
            let send = |id, event| {
                let _ = notify.send((id, event));
                ctx.request_repaint();
            };
            let mut engine = Engine::new();
            while let Ok(Some(job)) = requests.recv() {
                if closed.load(Ordering::Relaxed) {
                    break;
                }
                if job.cancel.load(Ordering::Relaxed) {
                    continue;
                }
                let event = match engine.connect(&job.cancel) {
                    Err(error) => Event::Finished(Err(error)),
                    Ok(()) => match job.action {
                        Action::LoadVoices => match engine.voices() {
                            Ok(data) => Event::Voices(data),
                            Err(error) => Event::Finished(Err(error)),
                        },
                        Action::Play(output) => Event::Finished(read(
                            &engine,
                            &job.lines,
                            output.as_deref(),
                            &job.cancel,
                            |index| send(job.id, Event::Playing(index)),
                        )),
                        Action::Save(directory, mode) => match export::save(
                            &engine,
                            &job.lines,
                            &directory,
                            mode,
                            &job.cancel,
                            |index| send(job.id, Event::Saving(index)),
                        ) {
                            Ok(files) => Event::Saved(files),
                            Err(error) => Event::Finished(Err(error)),
                        },
                    },
                };
                send(job.id, event);
            }
        });
        let mut player = Self {
            commands,
            events,
            generation: 0,
            current: Arc::new(AtomicBool::new(false)),
            closing,
            worker: Some(worker),
        };
        player.load_voices();
        player
    }

    pub fn load_voices(&mut self) {
        self.submit(Vec::new(), Action::LoadVoices);
    }

    pub fn start(&mut self, lines: Vec<Line>, output: Option<String>) {
        self.submit(lines, Action::Play(output));
    }

    pub fn save(&mut self, lines: Vec<Line>, directory: PathBuf, mode: export::Mode) {
        self.submit(lines, Action::Save(directory, mode));
    }

    fn submit(&mut self, lines: Vec<Line>, action: Action) {
        self.stop();
        self.current = Arc::new(AtomicBool::new(false));
        let _ = self.commands.send(Some(Job {
            id: self.generation,
            lines,
            action,
            cancel: self.current.clone(),
        }));
    }

    pub fn stop(&mut self) {
        self.current.store(true, Ordering::Relaxed);
        self.generation += 1;
    }

    pub fn poll(&self) -> Option<Event> {
        // A previous generation may have finished while the next one started.
        self.events
            .try_iter()
            .find_map(|(id, event)| (id == self.generation).then_some(event))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
        self.stop();
        let _ = self.commands.send(None);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn read(
    engine: &Engine,
    lines: &[Line],
    output: Option<&str>,
    cancel: &AtomicBool,
    mut playing: impl FnMut(usize),
) -> Result<(), String> {
    if lines.is_empty() {
        return Err("읽을 수 있는 문장을 입력해 주세요.".into());
    }
    let host = cpal::default_host();
    let device = match output {
        Some(name) => host
            .output_devices()
            .ok()
            .and_then(|mut devices| devices.find(|d| d.name().as_deref().ok() == Some(name))),
        None => host.default_output_device(),
    }
    .ok_or("출력 장치를 찾을 수 없습니다. 다른 장치를 선택해 주세요.")?;
    let (_stream, handle) = OutputStream::try_from_device(&device)
        .map_err(|_| "출력 장치를 열 수 없습니다. 다른 장치를 선택해 주세요.")?;
    let sink =
        Sink::try_new(&handle).map_err(|_| "재생할 수 없습니다. 출력 장치를 확인해 주세요.")?;
    #[cfg(test)]
    sink.set_volume(0.0);
    let stopped = || cancel.load(Ordering::Relaxed);
    for (line_index, line) in lines.iter().enumerate() {
        if stopped() {
            break;
        }
        let number = line_index + 1;
        let mut started = false;
        let parts = chunks(&line.text);
        for (index, part) in parts.iter().enumerate() {
            if stopped() {
                break;
            }
            let settings = line.settings.for_chunk(index, parts.len());
            let Some(wav) = engine.synthesize(part, line.speaker, settings, cancel)? else {
                continue;
            };
            let audio =
                Decoder::new_wav(Cursor::new(wav)).map_err(|_| "합성 음성을 읽을 수 없습니다.")?;
            if stopped() {
                break;
            }
            sink.append(audio);
            // Keep one chunk queued ahead even across voice changes. Only
            // report the new line once its first chunk reaches the front.
            while sink.len() >= 2 && !stopped() {
                thread::sleep(Duration::from_millis(20));
            }
            if !started && !stopped() {
                started = true;
                playing(number);
            }
        }
        if !started && !stopped() {
            return Err(format!("{number}번째 대사에 읽을 내용이 없습니다."));
        }
    }
    while !sink.empty() && !stopped() {
        thread::sleep(Duration::from_millis(20));
    }
    if stopped() {
        sink.stop();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    #[test]
    fn unavailable_engine_and_empty_replies_keep_the_menu_closed_until_retry() {
        let ctx = egui::Context::default();
        crate::setup(&ctx);
        let mut player = Player::offline();
        let (tx, rx) = mpsc::channel();
        player.events = rx;
        let (commands, requests) = mpsc::channel();
        player.commands = commands;
        let mut reader = crate::Reader::new(ctx.clone(), player, vec!["기본".into()]);
        for reply in [
            Event::Finished(Err("VOICEVOX를 찾지 못했습니다.".into())),
            Event::Voices(serde_json::json!([])),
        ] {
            tx.send((reader.player.generation, reply)).unwrap();
            let _ = ctx.run(egui::RawInput::default(), |ctx| reader.draw(ctx));
            assert!(reader.error && reader.voices.is_empty());
            reader.play(crate::script::PlayRange::All);
            reader.open_save();
            assert!(!reader.busy && !reader.saving.open && !reader.gallery.open);
            let event = |pressed| egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let input = egui::RawInput {
                events: vec![event(true), event(false)],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| reader.draw(ctx));
            let job = requests.try_recv().unwrap().unwrap();
            assert!(matches!(job.action, Action::LoadVoices));
            assert!(!reader.error && reader.voices.is_empty());
        }
        reader.replace_voices(crate::test_roster::voices());
        let _ = ctx.run(egui::RawInput::default(), |ctx| reader.draw(ctx));
        assert!(!reader.error && !reader.voices.is_empty());
    }

    #[test]
    fn changing_jobs_cancels_the_previous_one_and_ignores_late_events() {
        let mut player = Player::offline();
        let (tx, rx) = mpsc::channel();
        player.events = rx;
        player.start(Vec::new(), None);
        let previous = player.generation;
        let cancelled = player.current.clone();
        player.save(Vec::new(), PathBuf::new(), export::Mode::Combined);
        assert!(cancelled.load(Ordering::Relaxed));
        tx.send((previous, Event::Playing(1))).unwrap();
        tx.send((0, Event::Voices(serde_json::json!([])))).unwrap();
        tx.send((previous, Event::Finished(Ok(())))).unwrap();
        tx.send((player.generation, Event::Saving(1))).unwrap();
        assert!(matches!(player.poll(), Some(Event::Saving(1))));
        tx.send((player.generation, Event::Saved(Vec::new())))
            .unwrap();
        player.stop();
        assert!(player.poll().is_none());
    }

    #[test]
    #[ignore = "uses installed VOICEVOX and a muted Windows output stream"]
    fn live_reader() {
        let mut engine = Engine::new();
        let cancel = Arc::new(AtomicBool::new(false));
        engine.connect(&cancel).unwrap();
        let voices = crate::voices(&engine.voices().unwrap());
        assert_eq!(voices[0].name, "즌다몬");
        assert_eq!(voices[0].modes[0].1, 3);
        println!(
            "{} speakers, {} styles",
            voices.len(),
            voices.iter().map(|v| v.modes.len()).sum::<usize>()
        );
        let text = "안녕하세요. 한국어 발음을 확인합니다. 국물과 계란, 설날과 신라를 읽어요. "
            .repeat(3)
            + "\n마지막 문장입니다.";
        let parts = chunks(&text);
        assert!(parts.len() >= 3);
        for part in parts {
            let wav = engine
                .synthesize(
                    &part,
                    3,
                    VoiceSettings {
                        speed: 1.2,
                        ..Default::default()
                    },
                    &cancel,
                )
                .unwrap()
                .unwrap();
            let audio = Decoder::new_wav(Cursor::new(wav)).unwrap();
            let rate = audio.sample_rate();
            let samples: Vec<i16> = audio.collect();
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!(peak > 32);
            println!(
                "{} kana, {rate} Hz, {} frames, peak {peak}",
                part.kana.chars().count(),
                samples.len()
            );
        }
        let lines = [
            Line {
                text: "첫 번째 대사입니다.\n안녕하세요.".into(),
                speaker: 3,
                name: voices[0].name.clone(),
                style: voices[0].modes[0].0.clone(),
                settings: VoiceSettings {
                    speed: 1.1,
                    intonation: 0.7,
                    ..Default::default()
                },
            },
            Line {
                text: "반갑습니다!".into(),
                speaker: voices[1].modes[0].1,
                name: voices[1].name.clone(),
                style: voices[1].modes[0].0.clone(),
                settings: VoiceSettings {
                    pitch: 0.04,
                    volume: 0.8,
                    ..Default::default()
                },
            },
        ];
        let mut progress = Vec::new();
        read(&engine, &lines, None, &cancel, |i| progress.push(i)).unwrap();
        assert_eq!(progress, [1, 2]);
    }
}
