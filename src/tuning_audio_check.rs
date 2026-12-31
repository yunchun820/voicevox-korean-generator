use crate::{engine::Engine, pronunciation::chunks, tuning::VoiceSettings};
use rodio::Decoder;
use std::{io::Cursor, sync::atomic::AtomicBool};

fn rms(samples: &[i16]) -> f64 {
    (samples.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

#[test]
#[ignore = "uses installed VOICEVOX, decodes in memory without playback"]
fn live_tuning() {
    let cancel = AtomicBool::new(false);
    let mut engine = Engine::new();
    engine.connect(&cancel).unwrap();
    let parts = chunks("안녕하세요, 오늘은 기분이 어때요?");
    assert_eq!(parts.len(), 1);
    let render = |settings| {
        let wav = engine
            .synthesize(&parts[0], 3, settings, &cancel)
            .unwrap()
            .unwrap();
        let pcm: Vec<i16> = Decoder::new_wav(Cursor::new(wav)).unwrap().collect();
        assert!(rms(&pcm) > 1.0, "empty or silent synthesis");
        pcm
    };

    let base = VoiceSettings::default();
    let normal = render(base);
    let flat = render(VoiceSettings {
        intonation: 0.0,
        ..base
    });
    let high = render(VoiceSettings {
        pitch: 0.10,
        ..base
    });
    assert!(normal != flat, "intonation had no effect");
    assert!(normal != high, "pitch had no effect");

    let quiet = render(VoiceSettings {
        volume: 0.5,
        ..base
    });
    let ratio = rms(&quiet) / rms(&normal);
    assert!((0.4..0.6).contains(&ratio), "half volume RMS ratio {ratio}");
    let paused = render(VoiceSettings { pause: 2.0, ..base });
    assert!(paused.len() > normal.len(), "comma pause did not grow");
    let edges = render(VoiceSettings {
        pre: 0.4,
        post: 0.6,
        ..base
    });
    let faster = render(VoiceSettings { speed: 1.5, ..base });
    let statement = render(VoiceSettings {
        upspeak: false,
        ..base
    });
    assert!(edges.len() > normal.len(), "silence was not extended");
    assert!(faster.len() < normal.len(), "speed had no effect");
    assert!(statement != normal, "question setting had no effect");
    println!(
        "Question {} frames, no upspeak {} frames, faster {} frames, extra silence {} frames",
        normal.len(),
        statement.len(),
        faster.len(),
        edges.len()
    );
    println!(
        "Normal {} samples, longer pause {} samples, half volume RMS ratio {ratio:.3}",
        normal.len(),
        paused.len()
    );
}
