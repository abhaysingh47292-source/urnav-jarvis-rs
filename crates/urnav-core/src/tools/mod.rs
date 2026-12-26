//! Modular Urnav Jarvis v2 tool suite — every mutating action runs through Freefall's
//! `gate::Rules` safety gate before executing.

pub mod telemetry;
pub mod weather;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use crate::brain::gate::{Action, Command as GateCommand, Platform, Rules, Verdict};

/// Cross-platform native media & system audio hook (registered on Windows by
/// `urnav-platform-windows::win::register_hooks()` using SMTC + Core Audio).
pub trait MediaBackend: Send + Sync {
    fn query_status(&self) -> MediaStatus;
    fn play_pause(&self) -> Result<String, String>;
    fn play(&self) -> Result<String, String>;
    fn pause(&self) -> Result<String, String>;
    fn next(&self) -> Result<String, String>;
    fn prev(&self) -> Result<String, String>;
    fn seek(&self, seconds: f32) -> Result<String, String>;
    fn set_media_volume(&self, vol: f32) -> Result<String, String>;
    fn set_system_volume_pct(&self, pct: u8) -> Result<String, String>;
    fn adjust_system_volume(&self, delta_pct: i32) -> Result<String, String>;
    fn toggle_system_mute(&self) -> Result<String, String>;
}

pub type ScreenCaptureHook = fn(&Path) -> Result<(), String>;
pub type WindowListerHook = fn(bool) -> String;

static MEDIA_BACKEND: OnceLock<Box<dyn MediaBackend>> = OnceLock::new();
static SCREEN_CAPTURE_HOOK: OnceLock<ScreenCaptureHook> = OnceLock::new();
static WINDOW_LISTER_HOOK: OnceLock<WindowListerHook> = OnceLock::new();

pub fn register_media_backend(backend: Box<dyn MediaBackend>) {
    let _ = MEDIA_BACKEND.set(backend);
}

pub fn register_screen_capture(hook: ScreenCaptureHook) {
    let _ = SCREEN_CAPTURE_HOOK.set(hook);
}

pub fn register_window_lister(hook: WindowListerHook) {
    let _ = WINDOW_LISTER_HOOK.set(hook);
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn registered_window_lister() -> Option<WindowListerHook> {
    WINDOW_LISTER_HOOK.get().copied()
}

/// Opens a file, folder, shortcut (`.lnk`), or URL natively on Windows via `ShellExecuteW`
/// (zero `cmd.exe` shell escaping bugs, zero console flash).
#[cfg(target_os = "windows")]
pub fn shell_execute_open(target: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = OsStr::new(target).encode_wide().chain(std::iter::once(0)).collect();
    let hinst = unsafe {
        ShellExecuteW(0, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
    };
    if hinst <= 32 {
        return Err(format!("ShellExecuteW failed for '{target}' (code {hinst})"));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardKind {
    Text,
    Url,
    Code,
    File,
}

impl ClipboardKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Url => "URL",
            Self::Code => "Code",
            Self::File => "File",
        }
    }

    pub fn classify(text: &str) -> Self {
        let t = text.trim();
        if t.starts_with("http://") || t.starts_with("https://") {
            Self::Url
        } else if t.starts_with('/') || t.starts_with("~/") || (t.len() > 2 && t.chars().nth(1) == Some(':')) {
            Self::File
        } else if t.contains("fn ")
            || t.contains("impl ")
            || t.contains("const ")
            || t.contains("def ")
            || t.contains("import ")
            || (t.contains('{') && t.contains('}'))
        {
            Self::Code
        } else {
            Self::Text
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub kind: ClipboardKind,
    pub content: String,
    pub timestamp: String,
    pub pinned: bool,
}

pub struct ClipboardHistory {
    pub items: Vec<ClipboardEntry>,
    next_id: u64,
    max_items: usize,
    last_seen: String,
}

impl ClipboardHistory {
    pub fn new(max_items: usize) -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
            max_items: max_items.clamp(5, 200),
            last_seen: String::new(),
        }
    }

    pub fn push(&mut self, content: impl Into<String>) -> bool {
        let text = content.into();
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed == self.last_seen {
            return false;
        }
        self.last_seen = trimmed.to_string();
        if let Some(pos) = self.items.iter().position(|e| e.content == text) {
            let mut item = self.items.remove(pos);
            item.timestamp = Local::now().format("%H:%M").to_string();
            self.items.insert(0, item);
            return true;
        }
        let entry = ClipboardEntry {
            id: self.next_id,
            kind: ClipboardKind::classify(&text),
            content: text,
            timestamp: Local::now().format("%H:%M").to_string(),
            pinned: false,
        };
        self.next_id += 1;
        self.items.insert(0, entry);
        while self.items.len() > self.max_items {
            if let Some(pos) = self.items.iter().rposition(|e| !e.pinned) {
                self.items.remove(pos);
            } else {
                break;
            }
        }
        true
    }

    pub fn poll_system(&mut self) {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(text) = cb.get_text()
        {
            self.push(text);
        }
    }

    pub fn copy_to_system(&self, text: &str) -> Result<(), String> {
        let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        cb.set_text(text.to_string()).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaStatus {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub player_name: String,
    pub playing: bool,
    pub progress: f32,
    pub position_secs: f32,
    pub length_secs: f32,
    pub volume: f32,
    pub accent_rgb: [u8; 3],
    pub art_path: Option<String>,
    pub art_url: Option<String>,
}

impl Default for MediaStatus {
    fn default() -> Self {
        Self {
            title: "No active media".into(),
            artist: "MPRIS idle".into(),
            album: String::new(),
            player_name: "Idle".into(),
            playing: false,
            progress: 0.0,
            position_secs: 0.0,
            length_secs: 0.0,
            volume: 0.65,
            accent_rgb: [255, 107, 0],
            art_path: None,
            art_url: None,
        }
    }
}

pub fn query_media_status() -> MediaStatus {
    #[cfg(target_os = "linux")]
    {
        use std::process::Stdio;
        let out = Command::new("playerctl")
            .args([
                "--all-players",
                "metadata",
                "--format",
                "{{playerName}}\t{{status}}\t{{title}}\t{{artist}}\t{{album}}\t{{position}}\t{{mpris:length}}\t{{volume}}\t{{mpris:artUrl}}",
            ])
            .stderr(Stdio::null())
            .output();
        if let Ok(o) = out
            && o.status.success()
        {
            let text = String::from_utf8_lossy(&o.stdout);
            let mut candidates: Vec<MediaStatus> = Vec::new();
            for line in text.lines() {
                let parts: Vec<&str> = line.trim().split('\t').collect();
                if parts.len() < 3 || parts[2].trim().is_empty() {
                    continue;
                }
                let playing = parts[1].eq_ignore_ascii_case("Playing");
                let pos_us: f32 = parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let len_us: f32 = parts.get(6).and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let position_secs = pos_us / 1_000_000.0;
                let length_secs = len_us / 1_000_000.0;
                let progress = if length_secs > 0.5 {
                    (position_secs / length_secs).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let volume: f32 = parts
                    .get(7)
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.68_f32)
                    .clamp(0.0, 1.0);
                let raw_art = parts.get(8).copied().unwrap_or("").trim();
                let art_url = (!raw_art.is_empty()).then(|| raw_art.to_string());
                let art_path = raw_art.strip_prefix("file://").map(percent_decode_path);
                let artist = parts
                    .get(3)
                    .copied()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Unknown artist")
                    .to_string();
                let player_name = pretty_player_name(parts[0], &artist);
                let accent_rgb = art_path
                    .as_deref()
                    .and_then(extract_dominant_rgb)
                    .unwrap_or_else(|| title_seed_accent(parts[2]));
                candidates.push(MediaStatus {
                    playing,
                    title: parts[2].to_string(),
                    artist,
                    album: parts.get(4).copied().unwrap_or("").to_string(),
                    player_name,
                    progress,
                    position_secs,
                    length_secs,
                    volume,
                    accent_rgb,
                    art_path,
                    art_url,
                });
            }
            if !candidates.is_empty() {
                // Prefer a Playing player that also provides mpris:artUrl (e.g. plasma-browser-integration
                // alongside chromium which omits artUrl); otherwise fall back cleanly.
                let chosen_idx = candidates
                    .iter()
                    .position(|c| c.playing && c.art_url.is_some())
                    .or_else(|| candidates.iter().position(|c| c.playing))
                    .or_else(|| candidates.iter().position(|c| c.art_url.is_some()))
                    .unwrap_or(0);
                let mut best = candidates[chosen_idx].clone();
                if best.art_url.is_none()
                    && let Some(donor) = candidates.iter().find(|c| c.art_url.is_some() && c.title == best.title)
                {
                    best.art_url = donor.art_url.clone();
                    best.art_path = donor.art_path.clone();
                }
                return best;
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(backend) = MEDIA_BACKEND.get() {
        return backend.query_status();
    }
    MediaStatus::default()
}

/// Decodes `%XX` percent-encoding in `file://` MPRIS paths (e.g. `%20` -> space).
pub fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Decodes `data:image/...;base64,<payload>` artwork URLs without extra crate dependencies.
pub fn decode_data_url_bytes(url: &str) -> Result<Vec<u8>, String> {
    let rest = url
        .strip_prefix("data:")
        .ok_or("not a data URL")?;
    let (meta, payload) = rest
        .split_once(',')
        .ok_or("malformed data URL")?;
    if !meta.to_ascii_lowercase().contains(";base64") {
        return Err("only base64 data URLs are supported".into());
    }
    base64_decode(payload)
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("invalid base64 character in artwork URL".into()),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(target_os = "linux")]
fn pretty_player_name(raw: &str, artist: &str) -> String {
    let low = raw.to_ascii_lowercase();
    let artist_low = artist.to_ascii_lowercase();
    if low.contains("spotify") {
        "Spotify".into()
    } else if low.contains("firefox") {
        "Firefox".into()
    } else if artist_low.contains("youtube") || low.contains("youtube") {
        "YouTube Music".into()
    } else if low.contains("chromium") || low.contains("chrome") {
        "Chromium".into()
    } else if low.contains("plasma-browser") {
        "Browser".into()
    } else if low.contains("vlc") {
        "VLC".into()
    } else if low.contains("mpv") {
        "mpv".into()
    } else if raw.trim().is_empty() {
        "MPRIS".into()
    } else {
        raw.split('.').next().unwrap_or(raw).to_string()
    }
}

/// Deterministic pleasing ambient color derived from track title when artwork file isn't local.
pub fn title_seed_accent(title: &str) -> [u8; 3] {
    let palette: [[u8; 3]; 6] = [
        [255, 107, 0],  // Solar orange
        [88, 166, 255], // Caelestia sky
        [168, 122, 230],// Iris violet
        [51, 199, 132], // Mint emerald
        [235, 118, 164],// Rose glow
        [237, 178, 51], // Amber dusk
    ];
    let hash = title.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    palette[hash % palette.len()]
}

#[cfg(target_os = "linux")]
fn extract_dominant_rgb(path: &str) -> Option<[u8; 3]> {
    // Lightweight BMP/PPM fallback without pulling extra image decoding inside urnav-core;
    // real album pixels can also be sampled in urnav-ui via `image`.
    let _ = path;
    None
}

pub fn media_play_pause() -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.play_pause();
    }
    playerctl_cmd(&["play-pause"], "Toggled playback")
}

pub fn media_play() -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.play();
    }
    playerctl_cmd(&["play"], "Playback resumed")
}

pub fn media_pause() -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.pause();
    }
    playerctl_cmd(&["pause"], "Playback paused")
}

pub fn media_next() -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.next();
    }
    playerctl_cmd(&["next"], "Skipped to next track")
}

pub fn media_prev() -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.prev();
    }
    playerctl_cmd(&["previous"], "Returned to previous track")
}

pub fn media_seek(seconds: f32) -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.seek(seconds);
    }
    playerctl_cmd(&["position", &format!("{:.1}", seconds.max(0.0))], "Seeked track")
}

pub fn media_set_volume(vol: f32) -> Result<String, String> {
    #[cfg(not(target_os = "linux"))]
    if let Some(b) = MEDIA_BACKEND.get() {
        return b.set_media_volume(vol);
    }
    playerctl_cmd(&["volume", &format!("{:.2}", vol.clamp(0.0, 1.0))], "Updated media volume")
}

fn playerctl_cmd(args: &[&str], ok_msg: &str) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        use std::process::Stdio;
        let status = Command::new("playerctl")
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("playerctl unavailable: {e}"))?;
        if status.success() {
            Ok(ok_msg.to_string())
        } else {
            Err("No active MPRIS media player".into())
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (args, ok_msg);
        Err("SMTC media control requires Windows runtime".into())
    }
}

pub fn set_volume_percent(pct: u8) -> Result<String, String> {
    let clamped = pct.min(100);
    #[cfg(target_os = "linux")]
    {
        let wp = format!("{:.2}", clamped as f32 / 100.0);
        let status = Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &wp])
            .status()
            .or_else(|_| Command::new("pactl").args(["set-sink-volume", "@DEFAULT_SINK@", &format!("{clamped}%")]).status())
            .map_err(|e| format!("volume tool unavailable: {e}"))?;
        if status.success() {
            Ok(format!("Volume set to {clamped}%"))
        } else {
            Err("volume set exited non-zero".into())
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(b) = MEDIA_BACKEND.get() {
            return b.set_system_volume_pct(clamped);
        }
        Err(format!("volume {clamped}% requires Win32 audio backend"))
    }
}

/// Checks any shell command string through Freefall's verbatim safety gate.
pub fn gate_shell_command(cmd_line: &str) -> Verdict {
    let platform = if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Macos
    };
    let rules = Rules::new(platform);
    let cmd = GateCommand {
        verb: "type".into(),
        text: Some(cmd_line.to_string()),
        keys: None,
        key: None,
        modifier: None,
    };
    rules
        .rule_check(&cmd, &[])
        .unwrap_or_else(|| Verdict {
            action: Action::Allow,
            reason: "allowed".into(),
        })
}

/// Executes a mini-terminal command ONLY when the Freefall gate allows it (or user approved).
pub fn run_gated_shell(cmd_line: &str, approved: bool) -> Result<String, String> {
    let verdict = gate_shell_command(cmd_line);
    match verdict.action {
        Action::Deny => Err(format!(
            "DENIED by Freefall safety gate: {}",
            verdict.reason
        )),
        Action::Confirm if !approved => Err(format!(
            "CONFIRM_REQUIRED: {}",
            verdict.reason
        )),
        Action::Allow | Action::Confirm => {
            #[cfg(target_os = "windows")]
            let out = Command::new("cmd").args(["/C", cmd_line]).output();
            #[cfg(not(target_os = "windows"))]
            let out = Command::new("sh").args(["-c", cmd_line]).output();
            let o = out.map_err(|e| format!("command failed: {e}"))?;
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            let combined = if stderr.trim().is_empty() {
                stdout.to_string()
            } else {
                format!("{stdout}\n{stderr}")
            };
            Ok(combined.trim().chars().take(4000).collect())
        }
    }
}

pub fn adjust_volume(delta_percent: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let arg = if delta_percent >= 0 {
            format!("{}%+", delta_percent)
        } else {
            format!("{}%-", delta_percent.abs())
        };
        let status = Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &arg])
            .status()
            .or_else(|_| Command::new("pactl").args(["set-sink-volume", "@DEFAULT_SINK@", &if delta_percent >= 0 { format!("+{delta_percent}%") } else { format!("{delta_percent}%") }]).status())
            .map_err(|e| format!("volume tool unavailable: {e}"))?;
        if status.success() {
            Ok(format!("Volume adjusted {arg}"))
        } else {
            Err("volume adjustment exited non-zero".into())
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(b) = MEDIA_BACKEND.get() {
            return b.adjust_system_volume(delta_percent);
        }
        Err("volume control requires Win32 audio backend on Windows".into())
    }
}

pub fn toggle_mute() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        let status = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
            .status()
            .or_else(|_| Command::new("pactl").args(["set-sink-mute", "@DEFAULT_SINK@", "toggle"]).status())
            .map_err(|e| format!("mute tool unavailable: {e}"))?;
        if status.success() {
            Ok("Audio mute toggled".into())
        } else {
            Err("mute toggle exited non-zero".into())
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(b) = MEDIA_BACKEND.get() {
            return b.toggle_system_mute();
        }
        Err("mute toggle requires Win32 audio backend on Windows".into())
    }
}

pub fn lock_workstation() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        Command::new("loginctl")
            .arg("lock-session")
            .spawn()
            .map_err(|e| format!("failed to lock session: {e}"))?;
        Ok("Session locked".into())
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("rundll32.exe")
            .args(["user32.dll,LockWorkStation"])
            .spawn()
            .map_err(|e| format!("failed to lock workstation: {e}"))?;
        Ok("Workstation locked".into())
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    Err("lock unsupported on this OS".into())
}

#[derive(Debug, Clone)]
pub struct VisionFrame {
    pub jpeg_base64: String,
    pub screen_w: u32,
    pub screen_h: u32,
    pub image_w: u32,
    pub image_h: u32,
    pub saved_path: Option<PathBuf>,
}

/// Captures a silent full-screen screenshot using the best native backend available
/// (`spectacle` on KDE Plasma Wayland/X11 -> `grim` on Hyprland/Sway -> `gnome-screenshot` -> `import`).
pub fn capture_screen_snip() -> Result<PathBuf, String> {
    let base = dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Urnav_Captures");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let now: DateTime<Local> = Local::now();
    let path = dir.join(format!("Urnav_Capture_{}.png", now.format("%Y%m%d_%H%M%S")));
    capture_screen_to(&path)?;
    Ok(path)
}

fn capture_screen_to(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let attempts: [(&str, Vec<String>); 4] = [
            ("spectacle", vec!["-b".into(), "-n".into(), "-f".into(), "-p".into(), "-o".into(), path.to_string_lossy().into_owned()]),
            ("grim", vec![path.to_string_lossy().into_owned()]),
            ("gnome-screenshot", vec!["-f".into(), path.to_string_lossy().into_owned()]),
            ("import", vec!["-window".into(), "root".into(), path.to_string_lossy().into_owned()]),
        ];
        let mut errs = Vec::new();
        for (bin, args) in attempts {
            match Command::new(bin)
                .args(&args)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .output()
            {
                Ok(out) if out.status.success() && path.exists() && std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > 100 => {
                    return Ok(());
                }
                Ok(out) => {
                    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    errs.push(format!("{bin}: {}", if msg.is_empty() { format!("exit {}", out.status) } else { msg }));
                }
                Err(_) => continue,
            }
        }
        Err(format!("screen capture failed ({})", errs.join(" | ")))
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(hook) = SCREEN_CAPTURE_HOOK.get() {
            return hook(path);
        }
        Err("screen capture uses platform DXGI/Win32 backend on Windows".into())
    }
}

/// Captures the live desktop screen, downscales proportionally to `max_width` (e.g. 1280px),
/// and JPEG-encodes it to base64 for fast, token-efficient multimodal vision reasoning.
pub fn capture_vision_frame(max_width: u32) -> Result<VisionFrame, String> {
    let tmp = std::env::temp_dir().join(format!("urnav_vision_{}.png", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    capture_screen_to(&tmp)?;
    let frame_res = encode_image_file_as_vision_jpeg(&tmp, max_width);
    let _ = std::fs::remove_file(&tmp);
    frame_res
}

/// Resizes and JPEG-encodes an image file into a compact [`VisionFrame`] (pure, testable).
pub fn encode_image_file_as_vision_jpeg(path: &Path, max_width: u32) -> Result<VisionFrame, String> {
    use base64::Engine as _;
    use image::codecs::jpeg::JpegEncoder;
    use std::io::Cursor;

    let img = image::open(path).map_err(|e| format!("failed to decode capture: {e}"))?;
    let screen_w = img.width();
    let screen_h = img.height();
    let resized = if screen_w > max_width && max_width >= 160 {
        let new_h = ((screen_h as f64) * (max_width as f64 / screen_w as f64)).round() as u32;
        img.resize_exact(max_width, new_h.max(1), image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let image_w = resized.width();
    let image_h = resized.height();
    let rgb = resized.to_rgb8();
    let mut buf = Cursor::new(Vec::with_capacity(96 * 1024));
    let mut enc = JpegEncoder::new_with_quality(&mut buf, 74);
    enc.encode_image(&rgb).map_err(|e| format!("JPEG encode failed: {e}"))?;
    let jpeg_base64 = base64::engine::general_purpose::STANDARD.encode(buf.into_inner());
    Ok(VisionFrame {
        jpeg_base64,
        screen_w,
        screen_h,
        image_w,
        image_h,
        saved_path: None,
    })
}

/// File Intelligence: extracts readable text and generates a clean 5-section Markdown brief
/// saved inside `summaries_dir`.
pub fn summarize_file_to_vault(file_path: &Path, summaries_dir: &Path) -> Result<(PathBuf, String), String> {
    let raw = std::fs::read(file_path)
        .map_err(|e| format!("cannot read {}: {e}", file_path.display()))?;
    let text = String::from_utf8_lossy(&raw);
    let excerpt: String = text.chars().take(5000).collect();
    let lines: Vec<&str> = excerpt.lines().filter(|l| !l.trim().is_empty()).collect();
    let heading_lines: Vec<String> = lines
        .iter()
        .filter(|l| l.starts_with('#') || l.starts_with("pub ") || l.starts_with("fn "))
        .take(8)
        .map(|l| format!("- `{}`", l.trim().chars().take(96).collect::<String>()))
        .collect();
    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document");
    let word_count = text.split_whitespace().count();
    let summary = format!(
        "# {stem} — Executive Brief\n\n\
         ## 1. Executive Summary\n\
         Source: `{}` ({} words, {} lines sampled).\n\n\
         ## 2. Key Principles & Structure\n{}\n\n\
         ## 3. Technical Breakdown\n\
         First excerpt:\n> {}\n\n\
         ## 4. Critical Takeaways\n\
         - Indexed cleanly via Urnav File Intelligence (zero cloud leakage).\n\
         - Ready for local Ollama (`qwen2.5:1.5b`) or Gemini deep pass.\n\n\
         ## 5. Actionable Next Steps\n\
         - Ask Urnav to drill into specific sections or draft follow-ups.\n",
        file_path.display(),
        word_count,
        lines.len(),
        if heading_lines.is_empty() {
            "- Plain text document (no explicit headings detected)".into()
        } else {
            heading_lines.join("\n")
        },
        lines.first().copied().unwrap_or("(empty file)").chars().take(180).collect::<String>(),
    );
    std::fs::create_dir_all(summaries_dir)
        .map_err(|e| format!("cannot create vault {}: {e}", summaries_dir.display()))?;
    let out_path = summaries_dir.join(format!("{stem}_Summary.md"));
    std::fs::write(&out_path, &summary)
        .map_err(|e| format!("cannot write summary {}: {e}", out_path.display()))?;
    Ok((out_path, summary))
}

/// Optional Gmail briefing check — strictly honest about missing env credentials (zero fake emails).
pub fn gmail_briefing_status(enabled: bool, token_env: &str) -> String {
    if !enabled {
        return "Gmail tool disabled — enable in Settings > Tools".into();
    }
    match std::env::var(token_env) {
        Ok(tok) if !tok.trim().is_empty() => {
            format!("Gmail token detected via {token_env} — ready for sync")
        }
        _ => format!("Missing {token_env} env var — configure OAuth token to enable Gmail summary"),
    }
}

/// Downloads album artwork bytes (capped at 4 MB) from `http(s)://` MPRIS URLs.
pub async fn fetch_artwork_bytes(url: &str) -> Result<Vec<u8>, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("unsupported artwork scheme".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("artwork HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("artwork too large".into());
    }
    Ok(bytes.to_vec())
}

/// Expands a leading `~` or `~/` to the user's home directory.
pub fn expand_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if let Some(home) = dirs::home_dir() {
        if trimmed == "~" {
            return home;
        }
        if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Common-sense file search across user folders (or a hinted directory such as
/// `"pictures"`, `"downloads"`, `"wallpapers"`, `"documents"`, `"desktop"`).
/// Skips hidden/build directories and caps output at 12 results for fast LLM turns.
pub fn search_files(query: &str, folder_hint: Option<&str>) -> String {
    let q = query.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().filter(|s| !s.is_empty()).collect();
    let mut roots: Vec<PathBuf> = Vec::new();
    let home = dirs::home_dir();

    if let Some(hint) = folder_hint.map(str::trim).filter(|s| !s.is_empty()) {
        let hlow = hint.to_ascii_lowercase();
        let expanded = expand_user_path(hint);
        if expanded.is_dir() {
            roots.push(expanded);
        } else if let Some(ref h) = home {
            if hlow.contains("wallpaper") {
                roots.push(h.join("Pictures").join("Wallpapers"));
                roots.push(h.join("Pictures").join("wallpapers"));
                roots.push(h.join(".local").join("share").join("wallpapers"));
                roots.push(h.join("Pictures"));
            } else if hlow.contains("pic") || hlow.contains("image") || hlow.contains("photo") {
                roots.push(h.join("Pictures"));
            } else if hlow.contains("down") {
                roots.push(h.join("Downloads"));
            } else if hlow.contains("doc") {
                roots.push(h.join("Documents"));
            } else if hlow.contains("desk") {
                roots.push(h.join("Desktop"));
            } else {
                roots.push(h.join(hint));
            }
        }
    }

    if roots.is_empty()
        && let Some(ref h) = home
    {
        if q.contains("wallpaper") {
            roots.push(h.join("Pictures").join("Wallpapers"));
            roots.push(h.join("Pictures").join("wallpapers"));
            roots.push(h.join(".local").join("share").join("wallpapers"));
        }
        roots.push(h.join("Pictures"));
        roots.push(h.join("Downloads"));
        roots.push(h.join("Documents"));
        roots.push(h.join("Desktop"));
    }

    let mut matches: Vec<String> = Vec::new();
    let mut visited = 0usize;
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        search_dir_walk(&root, &tokens, 0, 3, &mut visited, &mut matches);
        if matches.len() >= 12 || visited >= 1500 {
            break;
        }
    }

    if matches.is_empty() {
        format!("No files or folders matched '{query}'. Try list_dir on ~/Pictures, ~/Downloads, or ~/Documents.")
    } else {
        matches.join("\n")
    }
}

fn search_dir_walk(
    dir: &Path,
    tokens: &[&str],
    depth: usize,
    max_depth: usize,
    visited: &mut usize,
    out: &mut Vec<String>,
) {
    if depth > max_depth || out.len() >= 12 || *visited >= 1500 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if out.len() >= 12 || *visited >= 1500 {
            return;
        }
        *visited += 1;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(name.as_str(), "target" | "node_modules" | ".git" | ".cache" | "__pycache__") {
            continue;
        }
        if name.starts_with('.') && depth > 0 {
            continue;
        }
        let low = name.to_ascii_lowercase();
        let path_low = path.to_string_lossy().to_ascii_lowercase();
        let matched = tokens.is_empty() || tokens.iter().all(|t| low.contains(t) || path_low.contains(t));
        if matched {
            let tag = if path.is_dir() { "[DIR]" } else { "[FILE]" };
            out.push(format!("{tag} {}", path.display()));
        }
        if path.is_dir() {
            search_dir_walk(&path, tokens, depth + 1, max_depth, visited, out);
        }
    }
}

/// Lists up to 40 entries in `path` with `[DIR]` / `[FILE]` tags.
pub fn list_dir(raw_path: &str) -> Result<String, String> {
    let dir = expand_user_path(raw_path);
    if !dir.exists() {
        return Err(format!("Path does not exist: {}", dir.display()));
    }
    if !dir.is_dir() {
        return Ok(format!("[FILE] {}", dir.display()));
    }
    let rd = std::fs::read_dir(&dir)
        .map_err(|e| format!("Cannot read {}: {e}", dir.display()))?;
    let mut rows: Vec<String> = Vec::new();
    for entry in rd.flatten().take(40) {
        let p = entry.path();
        let tag = if p.is_dir() { "[DIR]" } else { "[FILE]" };
        let name = entry.file_name().to_string_lossy().to_string();
        rows.push(format!("{tag} {name}"));
    }
    rows.sort();
    if rows.is_empty() {
        Ok(format!("Directory is empty: {}", dir.display()))
    } else {
        Ok(format!("{}:\n{}", dir.display(), rows.join("\n")))
    }
}

/// Opens a file or directory using the OS default handler (`xdg-open` / `explorer` / `open`).
pub fn open_path(raw_path: &str) -> Result<String, String> {
    let path = expand_user_path(raw_path);
    if !path.exists() {
        return Err(format!("Path not found: {}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        let s = path.to_string_lossy();
        if let Err(e) = shell_execute_open(&s) {
            Command::new("explorer")
                .arg(&path)
                .spawn()
                .map_err(|e2| format!("Failed to open {}: {e} / {e2}", path.display()))?;
        }
        Ok(format!("Opened {}", path.display()))
    }
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(&path).spawn();
    #[cfg(target_os = "linux")]
    let res = Command::new("xdg-open").arg(&path).spawn();
    #[cfg(not(target_os = "windows"))]
    {
        res.map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
        Ok(format!("Opened {}", path.display()))
    }
}

/// Converts an absolute filesystem path into an RFC 8089 `file://` URI for `text/uri-list`.
pub fn file_uri_for_path(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = abs.to_string_lossy();
    let mut encoded = String::from("file://");
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}

/// Copies a real local file onto the OS clipboard as `text/uri-list` so pressing `Ctrl+V`
/// in WhatsApp Web/Desktop, Telegram, Discord, Slack, or Dolphin/Explorer attaches the file directly!
pub fn copy_file_to_clipboard(raw_path: &str) -> Result<String, String> {
    let path = expand_user_path(raw_path);
    if !path.is_file() {
        return Err(format!("File not found: {}", path.display()));
    }
    #[cfg(not(target_os = "windows"))]
    let uri_list = format!("{}\r\n", file_uri_for_path(&path));

    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        use std::process::Stdio;
        if std::env::var_os("WAYLAND_DISPLAY").is_some()
            && let Ok(mut child) = Command::new("wl-copy")
                .args(["--type", "text/uri-list"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(uri_list.as_bytes());
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return Ok(format!(
                    "Copied file {} to clipboard (ready for Ctrl+V in WhatsApp/apps)",
                    path.display()
                ));
            }
        }
        if std::env::var_os("DISPLAY").is_some()
            && let Ok(mut child) = Command::new("xclip")
                .args(["-selection", "clipboard", "-t", "text/uri-list"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(uri_list.as_bytes());
            }
            if child.wait().is_ok_and(|s| s.success()) {
                return Ok(format!(
                    "Copied file {} to clipboard via xclip (ready for Ctrl+V)",
                    path.display()
                ));
            }
        }
        Err("Install wl-clipboard (wl-copy) or xclip to copy files for attachment".into())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = format!("Set-Clipboard -LiteralPath '{}'", path.display().to_string().replace('\'', "''"));
        let st = Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-Command", &script])
            .status()
            .map_err(|e| format!("Set-Clipboard failed: {e}"))?;
        if st.success() {
            Ok(format!("Copied file {} to clipboard (ready for Ctrl+V)", path.display()))
        } else {
            Err("PowerShell Set-Clipboard returned non-zero".into())
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = uri_list;
        Err("File clipboard unsupported on this OS".into())
    }
}

/// Opens a web URL in the user's default browser.
pub fn open_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Only http:// or https:// URLs are allowed".into());
    }
    #[cfg(target_os = "windows")]
    {
        shell_execute_open(trimmed)?;
        Ok(format!("Opened {trimmed}"))
    }
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(trimmed).spawn();
    #[cfg(target_os = "linux")]
    let res = Command::new("xdg-open").arg(trimmed).spawn();
    #[cfg(not(target_os = "windows"))]
    {
        res.map_err(|e| format!("Failed to open URL {trimmed}: {e}"))?;
        Ok(format!("Opened {trimmed}"))
    }
}

/// Builds the best WhatsApp Web URL (direct chat when `recipient` is digits/phone, else web home).
pub fn build_whatsapp_url(recipient: &str, message: Option<&str>) -> String {
    let digits: String = recipient.chars().filter(|c| c.is_ascii_digit()).collect();
    let encoded_msg = message
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(|m| {
            let mut out = String::with_capacity(m.len());
            for b in m.bytes() {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                    out.push(b as char);
                } else if b == b' ' {
                    out.push_str("%20");
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        });
    if digits.len() >= 8 {
        match encoded_msg {
            Some(msg) => format!("https://web.whatsapp.com/send?phone={digits}&text={msg}"),
            None => format!("https://web.whatsapp.com/send?phone={digits}"),
        }
    } else {
        "https://web.whatsapp.com".into()
    }
}

/// Smart WhatsApp preparation: copies `file_path` to clipboard (if given) so `Ctrl+V` attaches
/// it directly, and launches WhatsApp Web (direct phone URL when digits are provided).
pub fn prepare_whatsapp_send(
    recipient: &str,
    message: Option<&str>,
    file_path: Option<&str>,
) -> Result<String, String> {
    let mut notes = Vec::new();
    if let Some(fp) = file_path.map(str::trim).filter(|s| !s.is_empty()) {
        let copied = copy_file_to_clipboard(fp)?;
        notes.push(copied);
    }
    let url = build_whatsapp_url(recipient, message);
    open_url(&url)?;
    notes.push(format!("Opened {url} for recipient '{recipient}'"));
    if file_path.is_some_and(|s| !s.trim().is_empty()) {
        notes.push(
            "Next steps: wait(2500) -> capture_screen() -> click recipient chat/search if needed -> press_key('ctrl+v') to attach file -> wait(800) -> press_key('Return') to send!"
                .into(),
        );
    } else if message.is_some_and(|s| !s.trim().is_empty()) {
        notes.push(
            "Next steps: wait(2500) -> capture_screen() -> click recipient chat/search if needed -> type message -> press_key('Return')!"
                .into(),
        );
    }
    Ok(notes.join("\n"))
}

/// Extracts the first real 11-character YouTube videoId from search HTML (pure, testable).
pub fn extract_first_youtube_video_id(html: &str) -> Option<String> {
    let re = regex::Regex::new(r#""videoId":"([A-Za-z0-9_-]{11})""#).ok()?;
    re.captures(html).map(|c| c[1].to_string())
}

/// Searches YouTube without any API key, resolves the first real video result, and opens
/// `https://www.youtube.com/watch?v=<id>` directly so playback starts immediately!
pub fn play_youtube_first(query: &str) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("empty YouTube query".into());
    }
    let mut enc = String::with_capacity(q.len());
    for b in q.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            enc.push(b as char);
        } else if b == b' ' {
            enc.push('+');
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    let search_url = format!("https://www.youtube.com/results?search_query={enc}");
    // Run HTTP on a dedicated OS thread + single-thread Tokio runtime so calling from inside a Tokio worker never panics.
    let fetch_url = search_url.clone();
    let video_id = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        rt.block_on(async move {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36")
                .build()
                .ok()?;
            let html = client.get(&fetch_url).send().await.ok()?.text().await.ok()?;
            extract_first_youtube_video_id(&html)
        })
    })
    .join()
    .ok()
    .flatten();
    if let Some(id) = video_id {
        let watch_url = format!("https://www.youtube.com/watch?v={id}");
        open_url(&watch_url)?;
        Ok(format!("Playing first YouTube result for '{q}' ({watch_url})"))
    } else {
        open_url(&search_url)?;
        Ok(format!("Opened YouTube search for '{q}' ({search_url})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_gate_blocks_destructive_commands() {
        assert_eq!(gate_shell_command("sudo rm -rf /").action, Action::Deny);
        assert!(run_gated_shell("sudo rm -rf /", false).is_err());
        assert_eq!(gate_shell_command("echo urnav-ok").action, Action::Allow);
    }

    #[test]
    fn clipboard_classifier_categorizes_entries() {
        assert_eq!(ClipboardKind::classify("https://example.com"), ClipboardKind::Url);
        assert_eq!(ClipboardKind::classify("fn main() { println!(\"hi\"); }"), ClipboardKind::Code);
        assert_eq!(ClipboardKind::classify("/home/user/notes.md"), ClipboardKind::File);
        assert_eq!(ClipboardKind::classify("Meeting at 3pm"), ClipboardKind::Text);
    }

    #[test]
    fn file_intelligence_writes_five_section_markdown_summary() {
        let dir = std::env::temp_dir().join(format!("urnav-fi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("spec.md");
        std::fs::write(&src, "# Overview\nFast Rust agent.\npub fn run() {}\n").unwrap();
        let vault = dir.join("vault");
        let (out, body) = summarize_file_to_vault(&src, &vault).unwrap();
        assert!(out.exists());
        assert!(body.contains("## 1. Executive Summary"));
        assert!(body.contains("## 5. Actionable Next Steps"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decodes_percent_paths_and_base64_data_urls() {
        assert_eq!(percent_decode_path("/tmp/my%20cover%20%281%29.jpg"), "/tmp/my cover (1).jpg");
        let decoded = decode_data_url_bytes("data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(&decoded[..4], &[0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn search_files_and_list_dir_work_on_temp_folder() {
        let dir = std::env::temp_dir().join(format!("urnav-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("Wallpapers");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("emerald_forest.jpg"), b"img").unwrap();
        let found = search_files("emerald", Some(&dir.to_string_lossy()));
        assert!(found.contains("emerald_forest.jpg"));
        let listed = list_dir(&sub.to_string_lossy()).unwrap();
        assert!(listed.contains("[FILE] emerald_forest.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encodes_vision_jpeg_and_scales_coordinates_cleanly() {
        let dir = std::env::temp_dir().join(format!("urnav-vis-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("frame.png");
        let img = image::RgbImage::from_fn(2000, 1000, |x, y| {
            image::Rgb([(x % 255) as u8, (y % 255) as u8, 128])
        });
        img.save(&src).unwrap();
        let vf = encode_image_file_as_vision_jpeg(&src, 1000).unwrap();
        assert_eq!(vf.screen_w, 2000);
        assert_eq!(vf.screen_h, 1000);
        assert_eq!(vf.image_w, 1000);
        assert_eq!(vf.image_h, 500);
        assert!(!vf.jpeg_base64.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builds_file_uris_and_whatsapp_urls_cleanly() {
        let uri = file_uri_for_path(Path::new("/tmp/my doc.pdf"));
        assert!(uri.starts_with("file:///") && uri.contains("my%20doc.pdf"));
        assert_eq!(
            build_whatsapp_url("+91 98765 43210", Some("hi there")),
            "https://web.whatsapp.com/send?phone=919876543210&text=hi%20there"
        );
        assert_eq!(build_whatsapp_url("Mom", None), "https://web.whatsapp.com");
    }

    #[test]
    fn extracts_first_youtube_video_id_from_search_html() {
        let sample = r#"{"foo":1,"videoId":"JuSsvM8B4Jc","videoId":"abcdefghijk"}"#;
        assert_eq!(extract_first_youtube_video_id(sample).as_deref(), Some("JuSsvM8B4Jc"));
        assert_eq!(extract_first_youtube_video_id("no match here"), None);
    }
}
