//! Audio output choice: which driver (cpal host), device, sample rate and buffer the standalone
//! app opens, from `config.json` `audio` (`nord_core::user_config_audio`). Anything missing or
//! unplugged falls back to the system default with a message, never to silence.

use cpal::traits::{DeviceTrait, HostTrait};
use nord_core::user_config_audio::AudioOutput;

/// Sample rates offered on the settings page, Hz. The device's own list filters them.
pub const RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
/// Buffer sizes offered on the settings page, frames.
pub const BUFFERS: [u32; 6] = [64, 128, 256, 512, 1024, 2048];

/// One output device as the settings page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    /// Sample rates of [`RATES`] the device supports.
    pub rates: Vec<u32>,
    /// Default sample rate.
    pub default_rate: u32,
    /// Buffer range in frames, when the driver reports one.
    pub buffer: Option<(u32, u32)>,
    pub channels: u16,
}

/// Drivers of this build and machine, by name (`WASAPI`, `ASIO` with the `asio` feature).
pub fn driver_names() -> Vec<String> {
    cpal::available_hosts()
        .into_iter()
        .map(|h| h.name().to_string())
        .collect()
}

/// Name of the system default driver.
pub fn default_driver() -> String {
    cpal::default_host().id().name().to_string()
}

fn host_named(name: Option<&str>) -> Result<cpal::Host, String> {
    let Some(name) = name else {
        return Ok(cpal::default_host());
    };
    let id = cpal::available_hosts()
        .into_iter()
        .find(|h| h.name().eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("driver {name} not available in this build"))?;
    cpal::host_from_id(id).map_err(|e| format!("driver {name}: {e}"))
}

/// Rates of `wanted` inside any of the `(min, max)` ranges.
pub fn rates_in(ranges: &[(u32, u32)], wanted: &[u32]) -> Vec<u32> {
    wanted
        .iter()
        .copied()
        .filter(|r| ranges.iter().any(|(lo, hi)| lo <= r && r <= hi))
        .collect()
}

/// The rate to open: the saved one when the device supports it, else its default.
pub fn pick_rate(supported: &[(u32, u32)], saved: Option<u32>, default: u32) -> u32 {
    saved
        .filter(|r| supported.iter().any(|(lo, hi)| lo <= r && r <= hi))
        .unwrap_or(default)
}

/// Output devices of `driver` (`None` = the system default driver).
pub fn list_devices(driver: Option<&str>) -> Result<Vec<DeviceInfo>, String> {
    let host = host_named(driver)?;
    let devices = host.output_devices().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for d in devices {
        let Ok(name) = d.name() else { continue };
        let Ok(def) = d.default_output_config() else {
            continue;
        };
        let ranges: Vec<(u32, u32)> = d
            .supported_output_configs()
            .map(|it| {
                it.map(|c| (c.min_sample_rate().0, c.max_sample_rate().0))
                    .collect()
            })
            .unwrap_or_default();
        let buffer = match def.buffer_size() {
            cpal::SupportedBufferSize::Range { min, max } => Some((*min, *max)),
            cpal::SupportedBufferSize::Unknown => None,
        };
        out.push(DeviceInfo {
            name,
            rates: rates_in(&ranges, &RATES),
            default_rate: def.sample_rate().0,
            buffer,
            channels: def.channels(),
        });
    }
    Ok(out)
}

/// The device and stream config to open for `choice`, with messages for every fallback.
pub fn open_output(
    choice: &AudioOutput,
) -> Result<(cpal::Device, cpal::SupportedStreamConfig, Vec<String>), String> {
    let mut notes = Vec::new();
    let host = match host_named(choice.driver.as_deref()) {
        Ok(h) => h,
        Err(e) => {
            notes.push(format!("{e}; using the system default driver"));
            cpal::default_host()
        }
    };
    let wanted = choice.device.as_deref().and_then(|name| {
        let found = host
            .output_devices()
            .ok()?
            .find(|d| d.name().is_ok_and(|n| n == name));
        if found.is_none() {
            notes.push(format!("device {name} not found; using the default device"));
        }
        found
    });
    let device = wanted
        .or_else(|| host.default_output_device())
        .ok_or("no audio output device found")?;
    let def = device
        .default_output_config()
        .map_err(|e| format!("output config: {e}"))?;
    let rate = match choice.sample_rate {
        None => return Ok((device, def, notes)),
        Some(r) => r,
    };
    let configs: Vec<cpal::SupportedStreamConfigRange> = device
        .supported_output_configs()
        .map(|it| it.collect())
        .unwrap_or_default();
    let ranges: Vec<(u32, u32)> = configs
        .iter()
        .map(|c| (c.min_sample_rate().0, c.max_sample_rate().0))
        .collect();
    let picked = pick_rate(&ranges, Some(rate), def.sample_rate().0);
    if picked != rate {
        notes.push(format!("{rate} Hz not supported; using {picked} Hz"));
        return Ok((device, def, notes));
    }
    let cfg = configs
        .into_iter()
        .filter(|c| c.channels() == def.channels() && c.sample_format() == def.sample_format())
        .find(|c| c.min_sample_rate().0 <= rate && rate <= c.max_sample_rate().0)
        .map(|c| c.with_sample_rate(cpal::SampleRate(rate)))
        .unwrap_or(def);
    Ok((device, cfg, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_follow_the_device_ranges() {
        let ranges = [(44_100, 48_000)];
        assert_eq!(rates_in(&ranges, &RATES), vec![44_100, 48_000]);
        assert_eq!(pick_rate(&ranges, Some(48_000), 44_100), 48_000);
        assert_eq!(pick_rate(&ranges, Some(96_000), 44_100), 44_100);
        assert_eq!(pick_rate(&ranges, None, 48_000), 48_000);
        assert!(rates_in(&[], &RATES).is_empty());
    }

    #[test]
    fn an_unknown_driver_is_reported() {
        assert!(host_named(Some("NoSuchDriver")).is_err());
        assert!(!default_driver().is_empty());
        assert!(driver_names().contains(&default_driver()));
    }

    #[test]
    fn opening_never_fails_on_a_missing_driver_or_device_name() {
        // Without a sound card (CI) opening may fail for want of any device, but a wrong name
        // alone must only add a note.
        let choice = AudioOutput {
            driver: Some("NoSuchDriver".into()),
            device: Some("No such device".into()),
            sample_rate: Some(12_345),
            buffer: None,
        };
        if let Ok((_, _, notes)) = open_output(&choice) {
            assert!(notes.iter().any(|n| n.contains("NoSuchDriver")));
            assert!(notes.iter().any(|n| n.contains("No such device")));
        }
    }
}
