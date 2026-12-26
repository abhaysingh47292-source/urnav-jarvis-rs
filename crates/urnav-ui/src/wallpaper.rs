//! Dynamic 2-Color Wallpaper Palette Extractor & Watcher (`Main` deep base + `Accent` bright highlight).
//!
//! Supported wallpaper sources:
//! - Linux KDE Plasma 6 (`~/.config/plasma-org.kde.plasma.desktop-appletsrc`, resolving package dirs
//!   like `MacGoldenGate/contents/images/*.jpg` or `contents/images_dark/*`)
//! - Linux Hyprland (`hyprctl hyprpaper listactive`) & `swww query`
//! - Linux GNOME (`gsettings get org.gnome.desktop.background picture-uri-dark`)
//! - Windows 11 (`SystemParametersInfoW(SPI_GETDESKWALLPAPER, ...)`)

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperPalette {
    /// Deep, rich tinted base color derived from the wallpaper's dominant hue (WCAG text >= 12:1).
    pub main_rgb: [u8; 3],
    /// Harmonious complementary/analogous bright highlight for active pills, rings, buttons, and glows.
    pub accent_rgb: [u8; 3],
    pub source_path: Option<PathBuf>,
}

impl Default for WallpaperPalette {
    fn default() -> Self {
        Self {
            main_rgb: [15, 22, 34],
            accent_rgb: [96, 178, 255],
            source_path: None,
        }
    }
}

/// Detects the active desktop wallpaper path and derives a harmonious 2-color palette.
pub fn detect_and_extract() -> WallpaperPalette {
    let Some(path) = detect_wallpaper_path() else {
        return WallpaperPalette::default();
    };
    extract_from_path(&path).unwrap_or_else(|_| WallpaperPalette {
        source_path: Some(path),
        ..WallpaperPalette::default()
    })
}

/// Extracts a harmonious 2-color palette directly from an image file on disk.
pub fn extract_from_path(path: &Path) -> Result<WallpaperPalette, String> {
    let img = image::open(path)
        .map_err(|e| format!("failed to decode wallpaper {}: {e}", path.display()))?;
    let small = img.thumbnail_exact(64, 64).to_rgb8();
    let mut pixels: Vec<[f32; 3]> = Vec::with_capacity(64 * 64);
    for p in small.pixels() {
        pixels.push([p[0] as f32, p[1] as f32, p[2] as f32]);
    }
    let mut pal = extract_from_samples(&pixels);
    pal.source_path = Some(path.to_path_buf());
    Ok(pal)
}

/// Pure k-means (k=6, 8 iterations) 2-color derivation (testable without disk images).
pub fn extract_from_samples(pixels: &[[f32; 3]]) -> WallpaperPalette {
    if pixels.is_empty() {
        return WallpaperPalette::default();
    }
    const K: usize = 6;
    let step = (pixels.len() / K).max(1);
    let mut centers: [[f32; 3]; K] = [[0.0; 3]; K];
    for (i, c) in centers.iter_mut().enumerate() {
        *c = pixels[(i * step).min(pixels.len() - 1)];
    }
    let mut counts = [0usize; K];
    for _ in 0..8 {
        let mut sums = [[0.0f32; 3]; K];
        counts = [0usize; K];
        for px in pixels {
            let mut best_k = 0usize;
            let mut best_d = f32::MAX;
            for (k, c) in centers.iter().enumerate() {
                let dr = px[0] - c[0];
                let dg = px[1] - c[1];
                let db = px[2] - c[2];
                let d = dr * dr + dg * dg + db * db;
                if d < best_d {
                    best_d = d;
                    best_k = k;
                }
            }
            sums[best_k][0] += px[0];
            sums[best_k][1] += px[1];
            sums[best_k][2] += px[2];
            counts[best_k] += 1;
        }
        for k in 0..K {
            if counts[k] > 0 {
                let n = counts[k] as f32;
                centers[k] = [sums[k][0] / n, sums[k][1] / n, sums[k][2] / n];
            }
        }
    }

    // Score clusters for Main (dominant mass + moderate chroma, not pure black/white)
    let total = pixels.len() as f32;
    let mut clusters: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(K); // (h, s, l, weight)
    for k in 0..K {
        if counts[k] == 0 {
            continue;
        }
        let (h, s, l) = rgb_to_hsl(
            centers[k][0] / 255.0,
            centers[k][1] / 255.0,
            centers[k][2] / 255.0,
        );
        clusters.push((h, s, l, counts[k] as f32 / total));
    }
    if clusters.is_empty() {
        return WallpaperPalette::default();
    }

    let main_cluster = clusters
        .iter()
        .copied()
        .max_by(|a, b| {
            let sa = a.3 * (0.45 + a.1) * (1.0 - (a.2 - 0.35).abs() * 0.65);
            let sb = b.3 * (0.45 + b.1) * (1.0 - (b.2 - 0.35).abs() * 0.65);
            sa.total_cmp(&sb)
        })
        .unwrap_or(clusters[0]);

    // Derive rich deep Main base tint keeping >= 12:1 contrast against bright text
    let main_h = main_cluster.0;
    let main_s = (main_cluster.1 * 0.85).clamp(0.22, 0.50);
    let main_l = 0.085;
    let main_rgb = hsl_to_rgb(main_h, main_s, main_l);

    // Pick harmonious Accent: prefer a distinct bright/saturated cluster >= 28 deg away,
    // else synthesize a crisp analogous/warm highlight from the dominant hue.
    let accent_candidate = clusters
        .iter()
        .copied()
        .filter(|c| c.1 >= 0.22 && c.2 >= 0.16 && c.2 <= 0.88 && hue_dist(c.0, main_h) >= 28.0)
        .max_by(|a, b| (a.1 * a.3.sqrt()).total_cmp(&(b.1 * b.3.sqrt())));

    let (acc_h, acc_s, acc_l) = match accent_candidate {
        Some((h, s, _l, _)) => (h, s.clamp(0.60, 0.88), 0.64),
        None => {
            let shifted = (main_h + 42.0) % 360.0;
            let s = if main_cluster.1 < 0.12 { 0.58 } else { 0.78 };
            (shifted, s, 0.64)
        }
    };
    let accent_rgb = hsl_to_rgb(acc_h, acc_s, acc_l);

    WallpaperPalette {
        main_rgb,
        accent_rgb,
        source_path: None,
    }
}

/// Watches desktop wallpaper config / file mtime every 5 seconds with near-0% idle CPU.
pub struct WallpaperWatcher {
    last_check: Instant,
    last_sig: (Option<PathBuf>, Option<SystemTime>),
    pub palette: WallpaperPalette,
}

impl Default for WallpaperWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WallpaperWatcher {
    pub fn new() -> Self {
        let path = detect_wallpaper_path();
        let mtime = path.as_deref().and_then(file_mtime);
        let palette = path
            .as_deref()
            .and_then(|p| extract_from_path(p).ok())
            .unwrap_or_default();
        eprintln!(
            "urnav: wallpaper={} palette=(Main #{:02X}{:02X}{:02X}, Accent #{:02X}{:02X}{:02X})",
            palette
                .source_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "default".into()),
            palette.main_rgb[0],
            palette.main_rgb[1],
            palette.main_rgb[2],
            palette.accent_rgb[0],
            palette.accent_rgb[1],
            palette.accent_rgb[2],
        );
        Self {
            last_check: Instant::now(),
            last_sig: (path, mtime),
            palette,
        }
    }

    pub fn force_refresh(&mut self) -> WallpaperPalette {
        self.last_check = Instant::now();
        let path = detect_wallpaper_path();
        let mtime = path.as_deref().and_then(file_mtime);
        self.last_sig = (path.clone(), mtime);
        let pal = path
            .as_deref()
            .and_then(|p| extract_from_path(p).ok())
            .unwrap_or_default();
        eprintln!(
            "urnav: wallpaper refreshed={} palette=(Main #{:02X}{:02X}{:02X}, Accent #{:02X}{:02X}{:02X})",
            pal.source_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "default".into()),
            pal.main_rgb[0],
            pal.main_rgb[1],
            pal.main_rgb[2],
            pal.accent_rgb[0],
            pal.accent_rgb[1],
            pal.accent_rgb[2],
        );
        self.palette = pal.clone();
        pal
    }

    /// Returns `Some(new_palette)` when the active wallpaper changed since last poll.
    pub fn poll_if_due(&mut self) -> Option<WallpaperPalette> {
        if self.last_check.elapsed() < Duration::from_secs(5) {
            return None;
        }
        self.last_check = Instant::now();
        let path = detect_wallpaper_path();
        let mtime = path.as_deref().and_then(file_mtime);
        let sig = (path.clone(), mtime);
        if sig == self.last_sig {
            return None;
        }
        self.last_sig = sig;
        let pal = path
            .as_deref()
            .and_then(|p| extract_from_path(p).ok())
            .unwrap_or_default();
        self.palette = pal.clone();
        Some(pal)
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// Detects the active OS wallpaper file path.
pub fn detect_wallpaper_path() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        if let Some(p) = detect_kde_wallpaper() {
            return Some(p);
        }
        if let Some(p) = detect_hyprpaper_wallpaper() {
            return Some(p);
        }
        if let Some(p) = detect_swww_wallpaper() {
            return Some(p);
        }
        if let Some(p) = detect_gnome_wallpaper() {
            return Some(p);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(p) = detect_windows_wallpaper() {
            return Some(p);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn detect_kde_wallpaper() -> Option<PathBuf> {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let cfg = config_dir.join("plasma-org.kde.plasma.desktop-appletsrc");
    let text = std::fs::read_to_string(cfg).ok()?;
    let mut slide_paths: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(raw) = trimmed.strip_prefix("Image=") {
            let cleaned = raw
                .strip_prefix("file://")
                .unwrap_or(raw)
                .trim()
                .trim_matches('"');
            if cleaned.is_empty() {
                continue;
            }
            let decoded = urnav_core::tools::percent_decode_path(cleaned);
            let p = PathBuf::from(&decoded);
            if let Some(resolved) = resolve_wallpaper_file_or_kde_pkg(&p) {
                return Some(resolved);
            }
        } else if let Some(raw) = trimmed.strip_prefix("SlidePaths=") {
            for part in raw.split(',') {
                let cleaned = part.strip_prefix("file://").unwrap_or(part).trim().trim_matches('"');
                if !cleaned.is_empty() {
                    slide_paths.push(PathBuf::from(urnav_core::tools::percent_decode_path(cleaned)));
                }
            }
        }
    }
    // Slideshow fallback: pick the largest image from the first configured SlidePaths folder
    for sp in slide_paths {
        if let Some(p) = resolve_wallpaper_file_or_kde_pkg(&sp) {
            return Some(p);
        }
    }
    None
}

/// Handles direct image files, KDE wallpaper package directories
/// (e.g. `MacGoldenGate/contents/images/4480x3088.jpg`), and plain slideshow directories.
pub fn resolve_wallpaper_file_or_kde_pkg(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if !path.is_dir() {
        return None;
    }
    for sub in ["contents/images_dark", "contents/images", ""] {
        let dir = if sub.is_empty() { path.to_path_buf() } else { path.join(sub) };
        if !dir.is_dir() {
            continue;
        }
        let mut best: Option<(u64, PathBuf)> = None;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let ep = entry.path();
                let ext = ep
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if best.as_ref().is_none_or(|b| size > b.0) {
                    best = Some((size, ep));
                }
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn detect_hyprpaper_wallpaper() -> Option<PathBuf> {
    let out = std::process::Command::new("hyprctl")
        .args(["hyprpaper", "listactive"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some((_, rhs)) = line.split_once('=') {
            let p = PathBuf::from(rhs.trim());
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn detect_swww_wallpaper() -> Option<PathBuf> {
    let out = std::process::Command::new("swww").arg("query").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some((_, rhs)) = line.split_once("image:") {
            let p = PathBuf::from(rhs.trim());
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn detect_gnome_wallpaper() -> Option<PathBuf> {
    for key in ["picture-uri-dark", "picture-uri"] {
        let out = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.background", key])
            .output()
            .ok()?;
        if !out.status.success() {
            continue;
        }
        let s = String::from_utf8_lossy(&out.stdout);
        let cleaned = s.trim().trim_matches('\'').trim_matches('"');
        let path_s = cleaned.strip_prefix("file://").unwrap_or(cleaned);
        let decoded = urnav_core::tools::percent_decode_path(path_s);
        let p = PathBuf::from(decoded);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn detect_windows_wallpaper() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    unsafe extern "system" {
        fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut u16, f_win_ini: u32) -> i32;
    }
    const SPI_GETDESKWALLPAPER: u32 = 0x0073;
    let mut buf = vec![0u16; 260];
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr(), 0) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let path = PathBuf::from(OsString::from_wide(&buf[..len]));
    path.is_file().then_some(path)
}

fn hue_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let mut h = if (max - r).abs() < 1e-5 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-5 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h % 360.0) / 60.0;
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    [
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_harmonious_two_color_palette_from_emerald_and_gold_samples() {
        let mut samples = Vec::new();
        for _ in 0..80 {
            samples.push([24.0, 92.0, 56.0]); // emerald forest dominant
        }
        for _ in 0..20 {
            samples.push([235.0, 178.0, 58.0]); // warm golden highlight
        }
        let pal = extract_from_samples(&samples);
        assert!(pal.main_rgb[1] >= pal.main_rgb[0], "main should stay forest green-tinted: {:?}", pal.main_rgb);
        assert!(pal.main_rgb[0] < 45 && pal.main_rgb[1] < 55 && pal.main_rgb[2] < 45, "main should stay deep dark");
        assert!(pal.accent_rgb[0] > 180 && pal.accent_rgb[1] > 130, "accent should pick up warm gold: {:?}", pal.accent_rgb);
    }

    #[test]
    fn extracts_synthesized_accent_for_monochrome_wallpaper() {
        let samples = vec![[30.0, 32.0, 36.0]; 100];
        let pal = extract_from_samples(&samples);
        let max_c = pal.accent_rgb[0].max(pal.accent_rgb[1]).max(pal.accent_rgb[2]);
        assert!(max_c >= 160, "accent must stay bright enough for AA readability");
    }

    #[test]
    fn resolves_kde_wallpaper_package_directory() {
        let dir = std::env::temp_dir().join(format!("urnav-wp-pkg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let imgs = dir.join("contents/images");
        std::fs::create_dir_all(&imgs).unwrap();
        let big = imgs.join("3840x2160.jpg");
        std::fs::write(&big, vec![1u8; 2048]).unwrap();
        std::fs::write(imgs.join("thumb.png"), vec![1u8; 100]).unwrap();
        assert_eq!(resolve_wallpaper_file_or_kde_pkg(&dir), Some(big));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
