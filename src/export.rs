//! Stream the same PCM as playback. Publish only finalized files, without
//! replacing older exports or requiring a working audio output device.
use crate::{
    engine::Engine,
    playback::Line,
    pronunciation::{chunks, Part},
    tuning::VoiceSettings,
};
use hound::{SampleFormat, WavReader, WavWriter};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufWriter},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Separate,
    Combined,
}

pub fn example(lines: &[Line], mode: Mode) -> String {
    if lines.is_empty() {
        return String::new();
    }
    mode.filename(1, lines, 255)
}

impl Mode {
    fn first_number(directory: &Path) -> Result<u64, String> {
        let mut highest = 0;
        for entry in fs::read_dir(directory).map_err(folder_error)? {
            let name = entry.map_err(folder_error)?.file_name();
            let name = name.to_string_lossy();
            if let Some((number, tail)) = name.split_once('_') {
                if number.len() >= 3 && tail.to_ascii_lowercase().ends_with(".wav") {
                    highest = highest.max(number.parse::<u32>().unwrap_or_default());
                }
            }
        }
        Ok(u64::from(highest) + 1)
    }

    fn filename(self, number: u64, group: &[Line], limit: usize) -> String {
        let mut name = format!("{number:03}_");
        match self {
            Self::Separate => {
                let line = &group[0];
                name.push_str(&clean(&line.name));
                name.push('_');
                name.push_str(&clean(&line.style));
                name.push('_');
                name.push_str(&clean(&line.text));
            }
            Self::Combined => {
                let mut seen = HashSet::new();
                for line in group {
                    if seen.insert(&line.name) {
                        if seen.len() > 1 {
                            name.push('_');
                        }
                        name.push_str(&clean(&line.name));
                    }
                }
            }
        }
        // Truncate only the filename, including room for the extension. Keep
        // complete scalar values even when they occupy two UTF-16 code units.
        let mut used = ".wav".len();
        let stem: String = name
            .chars()
            .take_while(|c| {
                used += if cfg!(windows) {
                    c.len_utf16()
                } else {
                    c.len_utf8()
                };
                used <= limit
            })
            .collect();
        format!("{}.wav", stem.trim_end_matches([' ', '.', '_']))
    }
}

fn clean(text: &str) -> String {
    let mut result = String::new();
    for c in text.trim().chars().take(255) {
        if c.is_control() || c.is_whitespace() {
            if !result.ends_with(' ') {
                result.push(' ');
            }
        } else if r#"<>:"/\|?*"#.contains(c) {
            // All of the reserved ASCII characters have full-width forms.
            result.push(char::from_u32(u32::from(c) + 0xfee0).unwrap());
        } else {
            result.push(c);
        }
    }
    result
}

#[cfg(windows)]
fn filename_limit(directory: &Path) -> Result<usize, String> {
    use std::os::windows::ffi::OsStrExt;
    let length = directory.as_os_str().encode_wide().count();
    let available = 259usize.saturating_sub(length + 1).min(255);
    if available < 32 {
        return Err("저장 경로가 너무 깁니다. 더 짧은 폴더를 선택해 주세요.".into());
    }
    Ok(available)
}

#[cfg(not(windows))]
fn filename_limit(_: &Path) -> Result<usize, String> {
    Ok(255)
}

fn folder_error(err: io::Error) -> String {
    format!("폴더에 저장할 수 없습니다. {err}")
}

// While preparing the batch, guards own only files created by this job.
// If synthesis, writing or publication fails, they discard the batch.
struct Pending(PathBuf);

impl Pending {
    fn create(directory: &Path) -> Result<(Self, File), String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = directory.join(format!(".vv-{}-{id}.tmp", std::process::id()));
            match File::create_new(&path) {
                Ok(file) => return Ok((Self(path), file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(folder_error(e)),
            }
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

// std::fs::rename would overwrite a file created while we were synthesizing.
#[cfg(windows)]
fn publish(from: &Path, to: &Path) -> io::Result<()> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::MoveFileW};
    // SAFETY: both NUL-terminated buffers remain alive for this synchronous call.
    unsafe { MoveFileW(&HSTRING::from(from), &HSTRING::from(to)) }.map_err(Into::into)
}

#[cfg(not(windows))]
fn publish(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    if let Err(e) = fs::remove_file(from) {
        let _ = fs::remove_file(to);
        return Err(e);
    }
    Ok(())
}

fn write_error(err: hound::Error) -> String {
    format!("WAV를 저장할 수 없습니다. {err}")
}

fn append<'a>(
    file: &'a File,
    writer: &mut Option<WavWriter<BufWriter<&'a File>>>,
    wav: &[u8],
) -> Result<(), String> {
    const INVALID: &str = "합성 음성의 WAV 형식을 확인할 수 없습니다.";
    let reader = WavReader::new(wav).map_err(|_| INVALID)?;
    let spec = reader.spec();
    if spec.sample_format != SampleFormat::Int
        || spec.bits_per_sample != 16
        || spec.sample_rate == 0
        || reader.len() == 0
    {
        return Err(INVALID.into());
    }
    if writer.is_none() {
        *writer = Some(WavWriter::new(BufWriter::new(file), spec).map_err(write_error)?);
    }
    let out = writer.as_mut().unwrap();
    if out.spec() != spec {
        return Err("음성마다 채널 수나 샘플링 주파수가 달라 합칠 수 없습니다.".into());
    }
    // hound uses 32-bit RIFF sizes. Do not wrap its counters on long scripts.
    let sample_count = u64::from(out.len()) + u64::from(reader.len());
    if sample_count * 2 + 68 > u64::from(u32::MAX) {
        return Err("WAV 파일 하나가 4GB를 넘습니다. 대사를 나눠 저장해 주세요.".into());
    }
    for sample in reader.into_samples::<i16>() {
        out.write_sample(sample.map_err(|_| INVALID)?)
            .map_err(write_error)?;
    }
    Ok(())
}

pub fn save(
    engine: &Engine,
    lines: &[Line],
    directory: &Path,
    mode: Mode,
    cancel: &AtomicBool,
    progress: impl Fn(usize),
) -> Result<Vec<PathBuf>, String> {
    save_with(
        lines,
        directory,
        mode,
        cancel,
        progress,
        |part, speaker, settings| engine.synthesize(part, speaker, settings, cancel),
    )
}

fn save_with(
    lines: &[Line],
    directory: &Path,
    mode: Mode,
    cancel: &AtomicBool,
    progress: impl Fn(usize),
    render: impl Fn(&Part, u32, VoiceSettings) -> Result<Option<Vec<u8>>, String>,
) -> Result<Vec<PathBuf>, String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("저장이 취소됐습니다.")
        } else {
            Ok(())
        }
    };
    check()?;
    if lines.is_empty() {
        return Err("저장할 대사가 없습니다.".into());
    }
    let limit = filename_limit(directory)?;
    let first = Mode::first_number(directory)?;
    let group_size = if mode == Mode::Combined {
        lines.len()
    } else {
        1
    };
    let mut paths = Vec::new();
    let mut pending = Vec::new();
    let mut number = 0;
    for (index, group) in lines.chunks(group_size).enumerate() {
        check()?;
        let (temp, file) = Pending::create(directory)?;
        let mut writer = None;
        for line in group {
            number += 1;
            progress(number);
            let parts = chunks(&line.text);
            let mut rendered = false;
            for (i, part) in parts.iter().enumerate() {
                check()?;
                let settings = line.settings.for_chunk(i, parts.len());
                let wav = render(part, line.speaker, settings)
                    .map_err(|e| format!("{number}번째 대사 합성 실패. {e}"))?;
                check()?;
                if let Some(bytes) = wav {
                    append(&file, &mut writer, &bytes)?;
                    rendered = true;
                }
            }
            if !rendered {
                return Err(format!("{number}번째 대사에 읽을 내용이 없습니다."));
            }
        }
        writer.unwrap().finalize().map_err(write_error)?;
        file.sync_all().map_err(folder_error)?;
        pending.push(temp);
        paths.push(directory.join(mode.filename(first + index as u64, group, limit)));
    }
    for (temp, path) in pending.iter_mut().zip(&paths) {
        check()?;
        publish(&temp.0, path).map_err(folder_error)?;
        temp.0.clone_from(path);
    }
    for temp in &mut pending {
        temp.0.clear();
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, io::Cursor};

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("낭독검사-{}-{id}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            for entry in fs::read_dir(&self.0).unwrap().flatten() {
                let _ = fs::remove_file(entry.path());
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn lines() -> Vec<Line> {
        vec![
            Line {
                name: "즌다몬".into(),
                style: "기본".into(),
                speaker: 3,
                text: "안녕하세요?".into(),
                settings: VoiceSettings {
                    speed: 1.2,
                    ..Default::default()
                },
            },
            Line {
                name: "사요".into(),
                style: "기본".into(),
                speaker: 46,
                text: "안녕!\n반가워요.".into(),
                settings: VoiceSettings {
                    pitch: 0.07,
                    intonation: 0.65,
                    pre: 0.35,
                    post: 0.2,
                    ..Default::default()
                },
            },
        ]
    }

    fn fake(speaker: u32, rate: u32) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut writer = WavWriter::new(&mut bytes, spec).unwrap();
        writer.write_sample(speaker as i16).unwrap();
        writer.finalize().unwrap();
        bytes.into_inner()
    }

    fn samples(path: &Path) -> Vec<i16> {
        let reader = WavReader::open(path).unwrap();
        assert_eq!(reader.spec().sample_rate, 24000);
        reader
            .into_samples::<i16>()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn filenames_keep_order_and_sanitize_dialogue_only_on_disk() {
        let mut script = lines();
        script.push(script[0].clone());
        assert_eq!(example(&script, Mode::Combined), "001_즌다몬_사요.wav");
        assert_eq!(
            example(&script, Mode::Separate),
            "001_즌다몬_기본_안녕하세요？.wav"
        );
        assert_eq!(clean(" <a>|\n \t:\\/*?\" "), "＜a＞｜ ：＼／＊？＂");
        script[0].text = "한😀".repeat(600);
        let file = Mode::Separate.filename(9999, &script, 55);
        assert!(file.encode_utf16().count() <= 55);
        assert!(file.ends_with(".wav"));
        assert_eq!(script[0].text.chars().count(), 1200);
    }

    #[test]
    fn concatenates_pcm_and_increments_sequence_without_overwriting() {
        let folder = Folder::new();
        let script = lines();
        let cancel = AtomicBool::new(false);
        let run = |mode| {
            let progress = Cell::new(0);
            let call = Cell::new(0);
            let expected = [
                (3, script[0].settings),
                (46, script[1].settings.for_chunk(0, 2)),
                (46, script[1].settings.for_chunk(1, 2)),
            ];
            let paths = save_with(
                &script,
                &folder.0,
                mode,
                &cancel,
                |i| progress.set(i),
                |_, id, settings| {
                    assert_eq!((id, settings), expected[call.get()]);
                    call.set(call.get() + 1);
                    Ok(Some(fake(id, 24000)))
                },
            )
            .unwrap();
            assert_eq!(progress.get(), 2);
            assert_eq!(call.get(), 3);
            paths
        };
        let first = run(Mode::Separate);
        assert_eq!(samples(&first[0]), vec![3]);
        assert_eq!(samples(&first[1]), vec![46, 46]);
        assert_eq!(
            run(Mode::Separate)[0],
            folder.0.join("003_즌다몬_기본_안녕하세요？.wav")
        );
        let both = run(Mode::Combined);
        assert_eq!(both, vec![folder.0.join("005_즌다몬_사요.wav")]);
        assert_eq!(samples(&both[0]), vec![3, 46, 46]);
        assert_eq!(run(Mode::Combined)[0], folder.0.join("006_즌다몬_사요.wav"));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 6);
    }

    #[test]
    fn cancellation_format_errors_and_conflicts_do_not_publish_partial_batches() {
        let folder = Folder::new();
        let script = lines();
        let cancel = AtomicBool::new(false);
        for invalid in [None, Some(vec![1, 2, 3])] {
            let result = save_with(
                &script,
                &folder.0,
                Mode::Separate,
                &cancel,
                |_| {},
                |_, id, _| {
                    Ok(if id == 3 {
                        Some(fake(id, 24000))
                    } else {
                        invalid.clone()
                    })
                },
            );
            assert!(result.is_err());
            assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
        }
        let run = |mode, step: &dyn Fn(u32)| {
            save_with(
                &script,
                &folder.0,
                mode,
                &cancel,
                |_| {},
                |_, id, _| {
                    step(id);
                    Ok(Some(fake(id, if id == 3 { 24000 } else { 48000 })))
                },
            )
        };
        assert!(run(Mode::Combined, &|_| {}).is_err());
        assert!(run(Mode::Separate, &|id| cancel
            .store(id == 46, Ordering::Relaxed))
        .is_err());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
        cancel.store(false, Ordering::Relaxed);
        let existing = folder.0.join(Mode::Separate.filename(2, &script[1..], 255));
        assert!(run(Mode::Separate, &|_| fs::write(&existing, b"prior").unwrap()).is_err());
        assert_eq!(fs::read(&existing).unwrap(), b"prior");
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    #[ignore = "uses installed VOICEVOX to export temporary WAVs, without playback"]
    fn live_export() {
        let folder = Folder::new();
        let script = lines();
        let cancel = AtomicBool::new(false);
        let mut engine = Engine::new();
        engine.connect(&cancel).unwrap();
        let run = |mode| save(&engine, &script, &folder.0, mode, &cancel, |_| {}).unwrap();
        let separate = run(Mode::Separate);
        let combined = run(Mode::Combined);
        assert_eq!(separate.len(), 2);
        assert_eq!(combined.len(), 1);
        assert_eq!(
            separate[0],
            folder.0.join("001_즌다몬_기본_안녕하세요？.wav")
        );
        assert_eq!(
            separate[1],
            folder.0.join("002_사요_기본_안녕! 반가워요.wav")
        );
        assert_eq!(combined[0], folder.0.join("003_즌다몬_사요.wav"));
        let mut expected = Vec::new();
        for file in separate {
            let pcm = samples(&file);
            assert!(pcm.iter().any(|s| s.unsigned_abs() > 32));
            println!("{} {} samples", file.display(), pcm.len());
            expected.extend(pcm);
        }
        let actual = samples(&combined[0]);
        println!("{} {} samples", combined[0].display(), actual.len());
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual == expected,
            "combined PCM differs from the separate files"
        );
    }
}
