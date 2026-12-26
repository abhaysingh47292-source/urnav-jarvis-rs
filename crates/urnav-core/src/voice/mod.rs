//! Voice push-to-talk capture, pure-Rust radix-2 FFT spectrum analyzer (driving Atoll's
//! reactive `MusicVisualizer` and listening waveform), and global hotkey binding helpers.

use std::f32::consts::PI;

pub const SPECTRUM_BANDS: usize = 24;
pub const FFT_SIZE: usize = 256;

/// Pure-Rust real-time spectrum analyzer with Atoll's exact 0.85/0.15 exponential smoothing.
#[derive(Debug, Clone)]
pub struct AudioSpectrumAnalyzer {
    bands: [f32; SPECTRUM_BANDS],
    window: [f32; FFT_SIZE],
    phase: f32,
}

impl Default for AudioSpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSpectrumAnalyzer {
    pub fn new() -> Self {
        let mut window = [0.0f32; FFT_SIZE];
        for (i, w) in window.iter_mut().enumerate() {
            // Hann window for clean low-leakage bins
            *w = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE as f32 - 1.0)).cos());
        }
        Self {
            bands: [0.08; SPECTRUM_BANDS],
            window,
            phase: 0.0,
        }
    }

    pub fn bands(&self) -> &[f32; SPECTRUM_BANDS] {
        &self.bands
    }

    /// Feeds PCM16 mono samples (little-endian), runs a 256-point radix-2 FFT,
    /// groups magnitudes into 24 logarithmic-ish bands, and applies Atoll EMA smoothing.
    pub fn push_pcm16(&mut self, samples: &[i16]) {
        if samples.is_empty() {
            self.decay_idle(1.0 / 60.0);
            return;
        }
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        let start = samples.len().saturating_sub(FFT_SIZE);
        for (i, &s) in samples[start..].iter().take(FFT_SIZE).enumerate() {
            re[i] = (s as f32 / 32768.0) * self.window[i];
        }
        fft_in_place(&mut re, &mut im);

        let usable_bins = FFT_SIZE / 2;
        for (band, slot) in self.bands.iter_mut().enumerate() {
            let b0 = (band * band * usable_bins) / (SPECTRUM_BANDS * SPECTRUM_BANDS);
            let b1 = (((band + 1) * (band + 1) * usable_bins) / (SPECTRUM_BANDS * SPECTRUM_BANDS))
                .max(b0 + 1)
                .min(usable_bins);
            let mut sum = 0.0f32;
            for k in b0..b1 {
                sum += (re[k] * re[k] + im[k] * im[k]).sqrt();
            }
            let mag = (sum / (b1 - b0) as f32) * 3.8;
            let norm = mag.clamp(0.05, 1.0);
            // Atoll RealTimeWaveformScrubberView EMA: 0.85 * prev + 0.15 * new
            *slot = 0.85 * *slot + 0.15 * norm;
        }
    }

    /// Smooth synthetic reactive wave while listening/thinking/speaking without a live mic fd.
    pub fn tick_reactive(&mut self, dt: f32, energy: f32) {
        self.phase += dt * 4.2;
        for (i, b) in self.bands.iter_mut().enumerate() {
            let x = i as f32 / SPECTRUM_BANDS as f32;
            let center_weight = 1.0 - (x - 0.5).abs() * 1.35;
            let wave = (self.phase + i as f32 * 0.55).sin() * 0.5 + 0.5;
            let shimmer = (self.phase * 1.73 - i as f32 * 0.91).cos() * 0.5 + 0.5;
            let target = (0.09 + energy * center_weight.max(0.18) * (0.45 * wave + 0.55 * shimmer))
                .clamp(0.06, 1.0);
            *b = 0.82 * *b + 0.18 * target;
        }
    }

    /// Gently settles bars toward resting baseline when quiet.
    pub fn decay_idle(&mut self, dt: f32) {
        let factor = (dt * 6.0).clamp(0.0, 1.0);
        for b in &mut self.bands {
            *b += (0.10 - *b) * factor;
        }
    }

    /// Downsamples the 24 bands to 4 bars for Atoll's compact `AudioSpectrum` pill widget.
    pub fn compact_four_bars(&self) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for (i, slot) in out.iter_mut().enumerate() {
            let slice = &self.bands[i * 6..(i + 1) * 6];
            let avg = slice.iter().sum::<f32>() / slice.len() as f32;
            *slot = avg.clamp(0.35, 1.0);
        }
        out
    }
}

fn fft_in_place(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let n = FFT_SIZE;
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let wlen_r = ang.cos();
        let wlen_i = ang.sin();
        for i in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let u_r = re[i + k];
                let u_i = im[i + k];
                let v_r = re[i + k + len / 2] * wr - im[i + k + len / 2] * wi;
                let v_i = re[i + k + len / 2] * wi + im[i + k + len / 2] * wr;
                re[i + k] = u_r + v_r;
                im[i + k] = u_i + v_i;
                re[i + k + len / 2] = u_r - v_r;
                im[i + k + len / 2] = u_i - v_i;
                let next_wr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = next_wr;
            }
        }
        len <<= 1;
    }
}

/// Parses a human-readable hotkey string such as `"Alt+Space"` or `"Ctrl+Shift+U"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeySpec {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: String,
}

impl HotkeySpec {
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut out = Self {
            alt: false,
            ctrl: false,
            shift: false,
            super_key: false,
            key: String::new(),
        };
        for part in spec.split('+').map(str::trim).filter(|s| !s.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "alt" | "option" => out.alt = true,
                "ctrl" | "control" => out.ctrl = true,
                "shift" => out.shift = true,
                "super" | "meta" | "cmd" | "win" => out.super_key = true,
                k => out.key = k.to_string(),
            }
        }
        if out.key.is_empty() {
            return Err(format!("hotkey '{spec}' is missing a main key"));
        }
        Ok(out)
    }

    pub fn format_display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.super_key {
            parts.push("Super");
        }
        let mut key_cap = self.key.clone();
        if let Some(first) = key_cap.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        parts.push(&key_cap);
        parts.join("+")
    }
}

/// Attempts a real short push-to-talk PCM16 capture on Linux via `pw-record` / `parec`.
/// Returns an honest error string if no recorder tool or microphone is available.
pub fn record_push_to_talk(duration_secs: u64, sample_rate: u32) -> Result<Vec<i16>, String> {
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        let secs = duration_secs.clamp(1, 15);
        let max_bytes = (sample_rate as usize) * 2 * (secs as usize);
        let cmd_out = Command::new("timeout")
            .args([
                &secs.to_string(),
                "pw-record",
                "--raw",
                "--format=s16",
                &format!("--rate={sample_rate}"),
                "--channels=1",
                "-",
            ])
            .output()
            .or_else(|_| {
                Command::new("timeout")
                    .args([
                        &secs.to_string(),
                        "parec",
                        "--format=s16le",
                        &format!("--rate={sample_rate}"),
                        "--channels=1",
                    ])
                    .output()
            })
            .map_err(|e| format!("no audio recorder available (pw-record/parec): {e}"))?;
        let raw = &cmd_out.stdout[..cmd_out.stdout.len().min(max_bytes)];
        if raw.len() < 2 {
            return Err("microphone returned no audio samples".into());
        }
        let samples = raw
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        Ok(samples)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (duration_secs, sample_rate);
        Err("push-to-talk capture backend is Linux pw-record/parec; use Windows WASAPI build on Win11".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_detects_tone_energy_and_clamps_bars() {
        let mut analyzer = AudioSpectrumAnalyzer::new();
        let samples: Vec<i16> = (0..FFT_SIZE)
            .map(|i| ((2.0 * PI * 12.0 * i as f32 / FFT_SIZE as f32).sin() * 24000.0) as i16)
            .collect();
        for _ in 0..8 {
            analyzer.push_pcm16(&samples);
        }
        let max_band = analyzer.bands().iter().copied().fold(0.0f32, f32::max);
        assert!(max_band > 0.25, "expected tone spike, got {max_band}");
        for b in analyzer.compact_four_bars() {
            assert!((0.35..=1.0).contains(&b));
        }
    }

    #[test]
    fn hotkey_spec_parses_alt_space() {
        let hk = HotkeySpec::parse("Alt+Space").unwrap();
        assert!(hk.alt && !hk.ctrl && hk.key == "space");
        assert_eq!(hk.format_display(), "Alt+Space");
    }
}
