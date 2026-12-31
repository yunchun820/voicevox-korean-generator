use crate::{engine::Engine, pronunciation::chunks, voices};
use rodio::Decoder;
use std::{collections::BTreeSet, io::Cursor, sync::atomic::AtomicBool};

#[test]
#[ignore = "synthesizes a short sample for every installed VOICEVOX speech style"]
fn live_catalog() {
    let cancel = AtomicBool::new(false);
    let mut engine = Engine::new();
    engine.connect(&cancel).unwrap();
    let data = engine.voices().unwrap();
    let menu = voices(&data);

    // Compare complete groups of style IDs so translated names and menu order
    // cannot mask a missing style or a style assigned to the wrong character.
    let mut expected = Vec::new();
    for speaker in data.as_array().expect("engine speaker array") {
        let mut group = Vec::new();
        for style in speaker["styles"].as_array().expect("speaker styles") {
            if matches!(
                style["type"].as_str(),
                Some("sing" | "frame_decode" | "singing_teacher")
            ) {
                continue;
            }
            group.push(u32::try_from(style["id"].as_u64().expect("numeric style ID")).unwrap());
        }
        if !group.is_empty() {
            group.sort_unstable();
            expected.push(group);
        }
    }
    expected.sort_unstable();
    let mut actual: Vec<_> = menu
        .iter()
        .map(|voice| {
            let mut group: Vec<u32> = voice.modes.iter().map(|mode| mode.1).collect();
            group.sort_unstable();
            group
        })
        .collect();
    actual.sort_unstable();
    assert!(!actual.is_empty(), "no speech voices available");
    assert_eq!(actual, expected, "voice menu differs from /speakers");
    let unique: BTreeSet<u32> = actual.iter().flatten().copied().collect();
    assert_eq!(
        unique.len(),
        actual.iter().map(Vec::len).sum::<usize>(),
        "duplicate style IDs"
    );

    let sample = chunks("안녕");
    assert_eq!(sample.len(), 1);
    let mut failures = Vec::new();
    let mut tested = 0;
    for (index, voice) in menu.iter().enumerate() {
        // Bound model residency on an engine started by the test. A separately
        // running engine is never terminated by Engine::shutdown().
        if index > 0 && index % 12 == 0 {
            engine.shutdown();
            // Let the engine's child process release its socket and discard
            // the old server's pool of HTTP keep-alive connections.
            std::thread::sleep(std::time::Duration::from_secs(2));
            engine = Engine::new();
            engine.connect(&cancel).unwrap();
        }
        for mode in &voice.modes {
            let id = mode.1;
            let result = engine
                .synthesize(&sample[0], id, Default::default(), &cancel)
                .and_then(|bytes| {
                    let wav = bytes.ok_or("empty synthesis")?;
                    let audio = Decoder::new_wav(Cursor::new(wav)).map_err(|e| e.to_string())?;
                    let peak = audio.map(i16::unsigned_abs).max().unwrap_or_default();
                    if peak <= 32 {
                        return Err(format!("empty or silent WAV, peak {peak}"));
                    }
                    Ok(())
                });
            if let Err(error) = result {
                failures.push(format!("{} / {} (ID {id}): {error}", voice.name, mode.0));
            }
            tested += 1;
        }
        println!(
            "{} / {} styles tested, {} failures",
            tested,
            unique.len(),
            failures.len()
        );
    }
    assert_eq!(tested, unique.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    println!(
        "{} characters and {tested} non-silent speech styles verified",
        menu.len()
    );
}
