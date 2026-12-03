//! Audio output choices of the standalone app (`config.json` key `audio`): driver, device, sample
//! rate and buffer, chosen on the Configurações page (`nord-gui/src/settings`). Kept as text and
//! plain numbers, so a device that is unplugged or a driver missing from a build only falls back
//! to the system default and never makes the file unreadable (D129).

use serde::{Deserialize, Serialize};

/// Saved audio output. Every field absent means "the system default".
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioOutput {
    /// Driver (cpal host) name as the system reports it: `WASAPI`, `ASIO`, `ALSA`, `CoreAudio`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    /// Output device name as the driver reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Sample rate in Hz.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_u32"
    )]
    pub sample_rate: Option<u32>,
    /// Device buffer in frames (`--audio-buffer` on the command line still wins).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient_u32"
    )]
    pub buffer: Option<u32>,
}

impl AudioOutput {
    /// `true` when nothing is chosen (the file then leaves the key out).
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A value that is not a positive whole number reads as absent.
fn lenient_u32<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n > 0))
}

/// Latency of one device buffer in milliseconds.
pub fn buffer_ms(frames: u32, sample_rate: u32) -> f32 {
    if sample_rate == 0 {
        return 0.0;
    }
    frames as f32 * 1000.0 / sample_rate as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user_config::UserConfig;

    #[test]
    fn audio_choices_round_trip_and_default_is_left_out() {
        let empty = serde_json::to_string(&UserConfig::default()).unwrap();
        assert!(!empty.contains("audio"));
        let cfg = UserConfig {
            audio: AudioOutput {
                driver: Some("ASIO".into()),
                device: Some("Placa USB".into()),
                sample_rate: Some(48_000),
                buffer: Some(256),
            },
            ..Default::default()
        };
        let text = serde_json::to_string(&cfg).unwrap();
        let back: UserConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back, cfg);
        assert!(!back.audio.is_default());
    }

    #[test]
    fn bad_numbers_read_as_absent_and_keep_the_rest() {
        let cfg: UserConfig = serde_json::from_str(
            r#"{"sound_folder":"x","audio":{"device":"D","sample_rate":"fast","buffer":0}}"#,
        )
        .unwrap();
        assert_eq!(cfg.sound_folder.as_deref(), Some("x"));
        assert_eq!(cfg.audio.device.as_deref(), Some("D"));
        assert_eq!((cfg.audio.sample_rate, cfg.audio.buffer), (None, None));
    }

    #[test]
    fn buffer_latency_in_ms() {
        assert!((buffer_ms(256, 48_000) - 5.333).abs() < 1e-3);
        assert_eq!(buffer_ms(256, 0), 0.0);
    }
}
