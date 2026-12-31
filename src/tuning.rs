use serde_json::Value;

/// Snapshot taken at Play. A long read keeps its settings across engine calls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSettings {
    pub speed: f64,
    pub intonation: f64,
    pub pitch: f64,
    pub volume: f64,
    pub pause: f64,
    pub pre: f64,
    pub post: f64,
    pub upspeak: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            speed: 1.,
            intonation: 1.,
            pitch: 0.,
            volume: 1.,
            pause: 1.,
            pre: 0.1,
            post: 0.1,
            upspeak: true,
        }
    }
}

impl VoiceSettings {
    pub fn for_chunk(mut self, index: usize, total: usize) -> Self {
        // Leading/trailing silence belongs to the whole text. Preserve the
        // original short intervals between consecutive VOICEVOX requests.
        if index > 0 {
            self.pre = Self::default().pre;
        }
        if index + 1 < total {
            self.post = Self::default().post;
        }
        self
    }

    pub fn apply(self, query: &mut Value) {
        query["speedScale"] = self.speed.into();
        query["intonationScale"] = self.intonation.into();
        query["pitchScale"] = self.pitch.into();
        query["volumeScale"] = self.volume.into();
        query["pauseLengthScale"] = self.pause.into();
        query["prePhonemeLength"] = self.pre.into();
        query["postPhonemeLength"] = self.post.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tuning_preserves_moras_and_output_format() {
        let mut query = json!({
            "accent_phrases":[{"moras":[{"text":"ル", "vowel_length":0.02}]}],
            "outputSamplingRate":24000,"pauseLength":null
        });
        let original = query.clone();
        let settings = VoiceSettings {
            speed: 1.2,
            intonation: 1.45,
            pitch: -0.07,
            volume: 0.6,
            pause: 1.7,
            pre: 0.35,
            post: 0.6,
            upspeak: false,
        };
        settings.for_chunk(0, 1).apply(&mut query);
        assert_eq!(query["speedScale"], 1.2);
        assert_eq!(query["intonationScale"], 1.45);
        assert_eq!(query["pitchScale"], -0.07);
        assert_eq!(query["volumeScale"], 0.6);
        assert_eq!(query["pauseLengthScale"], 1.7);
        assert_eq!(query["prePhonemeLength"], 0.35);
        assert_eq!(query["postPhonemeLength"], 0.6);
        for key in ["accent_phrases", "outputSamplingRate", "pauseLength"] {
            assert_eq!(query[key], original[key]);
        }
        assert_eq!(
            settings.for_chunk(0, 3),
            VoiceSettings {
                post: 0.1,
                ..settings
            }
        );
        assert_eq!(
            settings.for_chunk(1, 3),
            VoiceSettings {
                pre: 0.1,
                post: 0.1,
                ..settings
            }
        );
        assert_eq!(
            settings.for_chunk(2, 3),
            VoiceSettings {
                pre: 0.1,
                ..settings
            }
        );
    }
}
