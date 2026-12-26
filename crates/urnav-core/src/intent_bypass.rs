//! Tier 0 — 0ms deterministic intent bypass.
//! Intercepts high-frequency commands BEFORE calling any cloud or local LLM:
//! - App launching (`open <app>`, `launch <app>`, fuzzy `.desktop` matching on Linux & Start Menu/PATH on Windows)
//! - Media controls (`play`, `pause`, `next`, `prev`, `mute`, `volume <0-100>`)
//! - Timers (`timer 10m`, `focus 25m`, `stop timer`, `pause timer`)
//! - Tab switching (`music`, `clock`, `stats`, `clipboard`, `tools`, `notes`, `terminal`, `home`, `settings`)
//! - Screenshots (`screenshot`, `snip`, `capture screen`)

use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BypassAction {
    OpenApp { query: String },
    OpenUrl { label: String, url: String },
    PlayYoutube { query: String },
    Hotkey { label: String, combo: String },
    MediaPlayPause,
    MediaPlay,
    MediaPause,
    MediaNext,
    MediaPrev,
    VolumeMute,
    VolumeSet(u8),
    VolumeDelta(i32),
    TimerStart { label: String, seconds: u64 },
    TimerStop,
    TimerPause,
    SwitchTab(String),
    OpenSettings,
    Screenshot,
}

impl BypassAction {
    /// Returns true when the overlay must collapse/unfocus (~80ms) so input lands in the target app.
    pub fn requires_focus_release(&self) -> bool {
        matches!(self, Self::Hotkey { .. })
    }
}

#[derive(Debug, Clone)]
pub struct BypassOutcome {
    pub action: BypassAction,
    pub message: String,
    pub ok: bool,
}

/// Parses a user command into a 0ms Tier-0 deterministic action, or `None` if it should
/// route to the cloud/local LLM brain.
pub fn parse(raw: &str) -> Option<BypassAction> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    // Skyfall/Freefall tab & window shortcuts (release overlay focus before sending!)
    match lower.as_str() {
        "close tab" | "close this tab" | "close current tab" => {
            return Some(BypassAction::Hotkey { label: "Close Tab".into(), combo: "Ctrl+W".into() });
        }
        "new tab" | "open new tab" | "open a new tab" => {
            return Some(BypassAction::Hotkey { label: "New Tab".into(), combo: "Ctrl+T".into() });
        }
        "reopen tab" | "restore tab" | "undo close tab" => {
            return Some(BypassAction::Hotkey { label: "Reopen Tab".into(), combo: "Ctrl+Shift+T".into() });
        }
        "next tab" | "switch tab" => {
            return Some(BypassAction::Hotkey { label: "Next Tab".into(), combo: "Ctrl+Tab".into() });
        }
        "previous tab" | "prev tab" | "last tab" => {
            return Some(BypassAction::Hotkey { label: "Previous Tab".into(), combo: "Ctrl+Shift+Tab".into() });
        }
        "close window" | "close this window" | "quit app" => {
            return Some(BypassAction::Hotkey { label: "Close Window".into(), combo: "Alt+F4".into() });
        }
        "refresh" | "reload" | "reload page" | "refresh page" => {
            return Some(BypassAction::Hotkey { label: "Reload Page".into(), combo: "Ctrl+R".into() });
        }
        "go back" | "navigate back" => {
            return Some(BypassAction::Hotkey { label: "Go Back".into(), combo: "Alt+Left".into() });
        }
        "go forward" | "navigate forward" | "forward" => {
            return Some(BypassAction::Hotkey { label: "Go Forward".into(), combo: "Alt+Right".into() });
        }
        // Media controls
        "play" | "resume" | "resume music" => return Some(BypassAction::MediaPlay),
        "pause" | "pause music" => return Some(BypassAction::MediaPause),
        "play pause" | "toggle music" | "toggle media" => return Some(BypassAction::MediaPlayPause),
        "next" | "next track" | "skip" | "next song" => return Some(BypassAction::MediaNext),
        "prev" | "previous" | "prev track" | "previous song" | "back" => return Some(BypassAction::MediaPrev),
        "mute" | "unmute" | "toggle mute" => return Some(BypassAction::VolumeMute),
        "vol up" | "volume up" | "louder" => return Some(BypassAction::VolumeDelta(8)),
        "vol down" | "volume down" | "quieter" => return Some(BypassAction::VolumeDelta(-8)),
        "stop timer" | "cancel timer" | "clear timer" | "reset timer" => return Some(BypassAction::TimerStop),
        "pause timer" => return Some(BypassAction::TimerPause),
        "screenshot" | "snip" | "capture screen" | "take screenshot" => return Some(BypassAction::Screenshot),
        "settings" | "open settings" | "config" | "preferences" => return Some(BypassAction::OpenSettings),
        _ => {}
    }

    // Volume <0-100>
    if let Some(rest) = lower.strip_prefix("volume ").or_else(|| lower.strip_prefix("vol "))
        && let Ok(pct) = rest.trim().trim_end_matches('%').parse::<u8>()
    {
        return Some(BypassAction::VolumeSet(pct.min(100)));
    }

    // Tab switching
    for (kw, tab) in [
        ("music", "music"),
        ("player", "music"),
        ("now playing", "music"),
        ("clock", "clock"),
        ("time", "clock"),
        ("weather", "weather"),
        ("forecast", "weather"),
        ("stats", "stats"),
        ("system stats", "stats"),
        ("clipboard", "clipboard"),
        ("timer", "timer"),
        ("tools", "tools"),
        ("notes", "notes"),
        ("terminal", "terminal"),
        ("home", "home"),
    ] {
        if lower == kw || lower == format!("show {kw}") || lower == format!("open {kw}") || lower == format!("go to {kw}") {
            return Some(BypassAction::SwitchTab(tab.to_string()));
        }
    }

    // Timer <N><s|m|h> / focus <N>m
    if let Some(rest) = lower.strip_prefix("timer ").or_else(|| lower.strip_prefix("focus "))
        && let Some(secs) = parse_duration_secs(rest.trim())
    {
        let label = if lower.starts_with("focus ") { "Focus" } else { "Timer" };
        return Some(BypassAction::TimerStart {
            label: label.to_string(),
            seconds: secs,
        });
    }

    // 0ms Instant web search & known site bypass (faster & 100% more accurate than typing into a new tab!)
    if let Some(action) = parse_web_shortcut(&lower) {
        return Some(action);
    }

    // Strict Tier-0 app launching: NEVER greedily hijack files, folders, wallpapers, or natural intent!
    for prefix in ["open ", "launch ", "start "] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let target = rest.trim().trim_matches('"').trim_matches('\'');
            let words: Vec<&str> = target.split_whitespace().collect();
            if !target.is_empty()
                && words.len() <= 2
                && !target.contains(" and ")
                && !target.contains(" then ")
                && !target.contains(',')
                && !target.contains('/')
                && !target.contains('\\')
                && !target.contains('.')
                && !is_file_or_natural_intent(&words)
            {
                return Some(BypassAction::OpenApp {
                    query: target.to_string(),
                });
            }
        }
    }

    None
}

/// Resolves crystal-clear web/search commands into instant `open_url` calls (0ms, zero focus race).
fn parse_web_shortcut(lower: &str) -> Option<BypassAction> {
    let known_sites: &[(&str, &str, &str)] = &[
        ("yt music", "YouTube Music", "https://music.youtube.com"),
        ("youtube music", "YouTube Music", "https://music.youtube.com"),
        ("youtube", "YouTube", "https://www.youtube.com"),
        ("whatsapp web", "WhatsApp Web", "https://web.whatsapp.com"),
        ("whatsapp", "WhatsApp Web", "https://web.whatsapp.com"),
        ("gmail", "Gmail", "https://mail.google.com"),
        ("github", "GitHub", "https://github.com"),
        ("chatgpt", "ChatGPT", "https://chatgpt.com"),
        ("claude", "Claude", "https://claude.ai"),
        ("reddit", "Reddit", "https://www.reddit.com"),
        ("instagram", "Instagram", "https://www.instagram.com"),
        ("spotify web", "Spotify Web", "https://open.spotify.com"),
    ];

    // Instant "play <song/video>" (with or without "on youtube" / "on yt") -> opens & plays the FIRST real track!
    if let Some(rest) = lower.strip_prefix("play ") {
        let stripped = rest
            .strip_suffix(" on youtube music")
            .or_else(|| rest.strip_suffix(" on yt music"))
            .or_else(|| rest.strip_suffix(" on youtube"))
            .or_else(|| rest.strip_suffix(" on yt"))
            .unwrap_or(rest)
            .trim()
            .trim_matches('"')
            .trim_matches('\'');
        let is_media_keyword = matches!(
            stripped,
            "" | "music" | "pause" | "song" | "track" | "audio" | "media" | "next" | "prev" | "previous"
        );
        if !is_media_keyword && stripped.split_whitespace().count() <= 8 {
            return Some(BypassAction::PlayYoutube { query: stripped.to_string() });
        }
    }

    for p in [
        "open new tab and search up ",
        "open new tab and search for ",
        "open new tab and search ",
        "new tab and search up ",
        "new tab and search for ",
        "new tab and search ",
        "new tab search ",
        "search youtube for ",
        "search on youtube for ",
        "search up ",
        "search for ",
        "search ",
        "google ",
    ] {
        if let Some(rest) = lower.strip_prefix(p) {
            let q = rest.trim().trim_matches('"').trim_matches('\'');
            if q.is_empty() || q.contains("file") || q.contains("folder") || q.contains("wallpaper") || q.contains("pdf") {
                return None;
            }
            if p.contains("youtube") {
                return Some(BypassAction::OpenUrl {
                    label: format!("YouTube: {q}"),
                    url: format!("https://www.youtube.com/results?search_query={}", encode_q(q)),
                });
            }
            // If the query itself is a famous web app (e.g. "open new tab and search up yt music"),
            // jump straight to the real site in 5ms!
            for &(alias, name, url) in known_sites {
                if q == alias {
                    return Some(BypassAction::OpenUrl {
                        label: name.to_string(),
                        url: url.to_string(),
                    });
                }
            }
            return Some(BypassAction::OpenUrl {
                label: format!("Search: {q}"),
                url: format!("https://www.google.com/search?q={}", encode_q(q)),
            });
        }
    }

    let stripped = lower
        .strip_prefix("open ")
        .or_else(|| lower.strip_prefix("go to "))
        .or_else(|| lower.strip_prefix("launch "))
        .unwrap_or(lower)
        .trim();
    for &(alias, name, url) in known_sites {
        if stripped == alias {
            return Some(BypassAction::OpenUrl {
                label: name.to_string(),
                url: url.to_string(),
            });
        }
    }
    None
}

fn encode_q(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Returns `true` when an `open ...` target looks like a file, folder, wallpaper, setting,
/// or natural-language request that MUST go to the Smart Freefall Agent instead of app launch.
pub fn is_file_or_natural_intent(words: &[&str]) -> bool {
    const REJECT: &[&str] = &[
        "file", "files", "folder", "folders", "dir", "directory", "path",
        "wallpaper", "wallpapers", "background", "image", "images", "photo", "photos",
        "picture", "pictures", "pic", "pics", "pdf", "doc", "docs", "document", "documents",
        "resume", "cv", "download", "downloads", "desktop", "videos", "video", "audio",
        "search", "find", "locate", "browse", "recent", "latest", "last",
        "set", "change", "update", "setting", "settings", "preference", "preferences",
        "from", "in", "on", "at", "to", "for", "with", "of", "my", "this", "that", "the", "a", "an",
    ];
    words.iter().any(|w| REJECT.contains(w))
}

fn parse_duration_secs(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (num_str, mult) = if let Some(n) = s.strip_suffix("min").or_else(|| s.strip_suffix("mins")).or_else(|| s.strip_suffix('m')) {
        (n.trim(), 60u64)
    } else if let Some(n) = s.strip_suffix("sec").or_else(|| s.strip_suffix("secs")).or_else(|| s.strip_suffix('s')) {
        (n.trim(), 1u64)
    } else if let Some(n) = s.strip_suffix("hr").or_else(|| s.strip_suffix("hrs")).or_else(|| s.strip_suffix('h')) {
        (n.trim(), 3600u64)
    } else {
        (s, 60u64)
    };
    let val: u64 = num_str.parse().ok()?;
    Some((val * mult).clamp(1, 90 * 60))
}

/// Resolves an app query to an executable or desktop launcher command using fuzzy matching.
pub fn resolve_app_command(query: &str) -> Option<(String, Vec<String>)> {
    let q = query.trim().to_ascii_lowercase();
    let alias = match q.as_str() {
        "chrome" | "google chrome" | "browser" => {
            if cfg!(target_os = "windows") {
                Some(vec!["chrome.exe", "msedge.exe", "firefox.exe"])
            } else {
                Some(vec!["google-chrome", "google-chrome-stable", "chromium", "firefox"])
            }
        }
        "edge" | "microsoft edge" => Some(vec!["msedge.exe", "microsoft-edge"]),
        "firefox" => {
            if cfg!(target_os = "windows") {
                Some(vec!["firefox.exe"])
            } else {
                Some(vec!["firefox"])
            }
        }
        "vscode" | "code" | "vs code" => {
            if cfg!(target_os = "windows") {
                Some(vec!["Code.exe", "code.cmd", "code"])
            } else {
                Some(vec!["code", "codium"])
            }
        }
        "term" | "terminal" | "console" => {
            if cfg!(target_os = "windows") {
                Some(vec!["wt.exe", "powershell.exe", "cmd.exe"])
            } else {
                Some(vec!["konsole", "kitty", "alacritty", "gnome-terminal", "wezterm", "xterm"])
            }
        }
        "files" | "file manager" | "explorer" | "dolphin" => {
            if cfg!(target_os = "windows") {
                Some(vec!["explorer.exe"])
            } else {
                Some(vec!["dolphin", "nautilus", "thunar"])
            }
        }
        "calc" | "calculator" => Some(vec!["kcalc", "gnome-calculator", "calc.exe"]),
        "spotify" => Some(vec!["spotify", "Spotify.exe"]),
        "discord" => Some(vec!["discord", "Discord.exe"]),
        "kate" | "editor" | "notepad" => Some(vec!["kate", "gedit", "notepad.exe"]),
        _ => None,
    };

    if let Some(candidates) = alias {
        for bin in candidates {
            if command_exists(bin) {
                return Some((bin.to_string(), Vec::new()));
            }
        }
    }

    if command_exists(&q) {
        return Some((q, Vec::new()));
    }

    #[cfg(target_os = "linux")]
    if let Some((exec, args)) = find_linux_desktop_exec(&q) {
        return Some((exec, args));
    }

    #[cfg(target_os = "windows")]
    if let Some(found) = find_windows_app_shortcut(&q) {
        return Some((found.to_string_lossy().into_owned(), Vec::new()));
    }

    None
}

fn command_exists(bin: &str) -> bool {
    #[cfg(target_os = "windows")]
    let checker = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("where")
            .creation_flags(CREATE_NO_WINDOW)
            .arg(bin)
            .output()
    };
    #[cfg(not(target_os = "windows"))]
    let checker = Command::new("which").arg(bin).output();
    checker.map(|o| o.status.success()).unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn find_windows_app_shortcut(query: &str) -> Option<PathBuf> {
    let mut roots: Vec<(PathBuf, usize)> = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        roots.push((PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs"), 3));
    }
    if let Ok(pd) = std::env::var("PROGRAMDATA") {
        roots.push((PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"), 3));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        roots.push((PathBuf::from(local).join("Programs"), 2));
    }
    for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(pf) = std::env::var(env_key) {
            roots.push((PathBuf::from(pf), 2));
        }
    }
    let mut best: Option<(i32, PathBuf)> = None;
    for (root, max_depth) in roots {
        if root.is_dir() {
            scan_windows_dir(&root, query, 0, max_depth, &mut best);
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(target_os = "windows")]
fn scan_windows_dir(dir: &std::path::Path, query: &str, depth: usize, max_depth: usize, best: &mut Option<(i32, PathBuf)>) {
    if depth > max_depth {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            scan_windows_dir(&p, query, depth + 1, max_depth, best);
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext != "lnk" && ext != "exe" {
            continue;
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        if stem.contains("uninstall") || stem.contains("updater") {
            continue;
        }
        let mut score = if stem == query {
            100
        } else if stem.starts_with(query) {
            70
        } else if stem.contains(query) {
            40
        } else {
            0
        };
        if score == 0 {
            continue;
        }
        if ext == "lnk" {
            score += 5;
        }
        if best.as_ref().is_none_or(|b| score > b.0) {
            *best = Some((score, p));
        }
    }
}

#[cfg(target_os = "linux")]
fn find_linux_desktop_exec(query: &str) -> Option<(String, Vec<String>)> {
    let mut dirs = vec![PathBuf::from("/usr/share/applications")];
    if let Some(data) = dirs::data_dir() {
        dirs.push(data.join("applications"));
    }
    let mut best: Option<(i32, String, Vec<String>)> = None;

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let mut name = String::new();
            let mut exec = String::new();
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("Name=") && name.is_empty() {
                    name = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("Exec=") && exec.is_empty() {
                    exec = v.trim().to_string();
                }
            }
            if exec.is_empty() {
                continue;
            }
            let fname = path.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            let nlow = name.to_ascii_lowercase();
            let score = if nlow == query || fname == query {
                100
            } else if nlow.starts_with(query) || fname.starts_with(query) {
                70
            } else if nlow.contains(query) || fname.contains(query) {
                40
            } else {
                0
            };
            if score == 0 {
                continue;
            }
            let tokens: Vec<String> = exec
                .split_whitespace()
                .filter(|t| !t.starts_with('%'))
                .map(|t| t.trim_matches('"').to_string())
                .collect();
            if let Some((bin, args)) = tokens.split_first() {
                if best.as_ref().is_none_or(|b| score > b.0) {
                    best = Some((score, bin.clone(), args.to_vec()));
                }
            }
        }
    }
    best.map(|(_, bin, args)| (bin, args))
}

/// Launches an app cleanly detached without blocking the UI thread.
pub fn launch_app(query: &str) -> Result<String, String> {
    if let Some((bin, args)) = resolve_app_command(query) {
        #[cfg(target_os = "windows")]
        if args.is_empty() && bin.to_ascii_lowercase().ends_with(".lnk") {
            crate::tools::shell_execute_open(&bin)?;
            return Ok(format!("Launched {bin}"));
        }
        Command::new(&bin)
            .args(&args)
            .spawn()
            .map_err(|e| format!("failed to launch '{bin}': {e}"))?;
        return Ok(format!("Launched {bin}"));
    }
    #[cfg(target_os = "windows")]
    {
        crate::tools::shell_execute_open(query)?;
        return Ok(format!("Launched {query}"));
    }
    #[cfg(not(target_os = "windows"))]
    Err(format!("no installed app matching '{query}' found"))
}

/// Executes system-level bypass actions immediately (UI-side actions like timers & tab switches
/// are applied directly by `IslandApp`).
pub fn execute_system_action(action: &BypassAction) -> BypassOutcome {
    let (ok, message) = match action {
        BypassAction::OpenApp { query } => match launch_app(query) {
            Ok(msg) => (true, msg),
            Err(e) => (false, e),
        },
        BypassAction::OpenUrl { label, url } => match crate::tools::open_url(url) {
            Ok(_) => (true, format!("Opened {label}")),
            Err(e) => (false, e),
        },
        BypassAction::PlayYoutube { query } => match crate::tools::play_youtube_first(query) {
            Ok(msg) => (true, msg),
            Err(e) => (false, e),
        },
        BypassAction::Hotkey { combo, .. } => match crate::input_inject::send_hotkey(combo) {
            Ok(msg) => (true, msg),
            Err(e) => (false, e),
        },
        BypassAction::MediaPlayPause => match crate::tools::media_play_pause() {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::MediaPlay => match crate::tools::media_play() {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::MediaPause => match crate::tools::media_pause() {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::MediaNext => match crate::tools::media_next() {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::MediaPrev => match crate::tools::media_prev() {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::VolumeMute => match crate::tools::toggle_mute() {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::VolumeSet(pct) => match crate::tools::set_volume_percent(*pct) {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::VolumeDelta(delta) => match crate::tools::adjust_volume(*delta) {
            Ok(m) => (true, m),
            Err(e) => (false, e),
        },
        BypassAction::Screenshot => match crate::tools::capture_screen_snip() {
            Ok(p) => (true, format!("Captured {}", p.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => (false, e),
        },
        BypassAction::TimerStart { label, seconds } => {
            (true, format!("{label} started ({}s)", seconds))
        }
        BypassAction::TimerStop => (true, "Timer stopped".into()),
        BypassAction::TimerPause => (true, "Timer paused".into()),
        BypassAction::SwitchTab(tab) => (true, format!("Switched to {tab}")),
        BypassAction::OpenSettings => (true, "Opening settings".into()),
    };
    BypassOutcome {
        action: action.clone(),
        message,
        ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_media_timer_and_tab_commands() {
        assert_eq!(parse("open chrome"), Some(BypassAction::OpenApp { query: "chrome".into() }));
        assert_eq!(parse("launch terminal"), Some(BypassAction::OpenApp { query: "terminal".into() }));
        assert_eq!(parse("open chrome and search rust"), None); // routed to LLM!
        assert_eq!(parse("volume 45"), Some(BypassAction::VolumeSet(45)));
        assert_eq!(parse("next"), Some(BypassAction::MediaNext));
        assert_eq!(parse("timer 10m"), Some(BypassAction::TimerStart { label: "Timer".into(), seconds: 600 }));
        assert_eq!(parse("focus 25m"), Some(BypassAction::TimerStart { label: "Focus".into(), seconds: 1500 }));
        assert_eq!(parse("clock"), Some(BypassAction::SwitchTab("clock".into())));
        assert_eq!(parse("music"), Some(BypassAction::SwitchTab("music".into())));
        assert_eq!(parse("screenshot"), Some(BypassAction::Screenshot));
        assert_eq!(
            parse("close tab"),
            Some(BypassAction::Hotkey { label: "Close Tab".into(), combo: "Ctrl+W".into() })
        );
        assert_eq!(
            parse("open new tab"),
            Some(BypassAction::Hotkey { label: "New Tab".into(), combo: "Ctrl+T".into() })
        );
        assert_eq!(
            parse("reopen tab"),
            Some(BypassAction::Hotkey { label: "Reopen Tab".into(), combo: "Ctrl+Shift+T".into() })
        );
        assert_eq!(
            parse("previous tab"),
            Some(BypassAction::Hotkey { label: "Previous Tab".into(), combo: "Ctrl+Shift+Tab".into() })
        );
        assert_eq!(
            parse("close window"),
            Some(BypassAction::Hotkey { label: "Close Window".into(), combo: "Alt+F4".into() })
        );
        assert_eq!(
            parse("reload"),
            Some(BypassAction::Hotkey { label: "Reload Page".into(), combo: "Ctrl+R".into() })
        );
        assert_eq!(
            parse("go back"),
            Some(BypassAction::Hotkey { label: "Go Back".into(), combo: "Alt+Left".into() })
        );
        assert_eq!(
            parse("go forward"),
            Some(BypassAction::Hotkey { label: "Go Forward".into(), combo: "Alt+Right".into() })
        );
        assert!(parse("close tab").unwrap().requires_focus_release());
    }

    #[test]
    fn rejects_file_folder_wallpaper_and_natural_requests() {
        assert_eq!(parse("open wallpaper from folder"), None);
        assert_eq!(parse("open downloads"), None);
        assert_eq!(parse("open pictures"), None);
        assert_eq!(parse("find my resume pdf"), None);
        assert_eq!(parse("set my wallpaper"), None);
        assert_eq!(parse("open ~/Documents/notes.md"), None);
        assert_eq!(parse("open settings"), Some(BypassAction::OpenSettings));
        assert_eq!(parse("weather"), Some(BypassAction::SwitchTab("weather".into())));
        assert_eq!(
            parse("open new tab and search up yt music"),
            Some(BypassAction::OpenUrl {
                label: "YouTube Music".into(),
                url: "https://music.youtube.com".into(),
            })
        );
        assert_eq!(
            parse("search rust async"),
            Some(BypassAction::OpenUrl {
                label: "Search: rust async".into(),
                url: "https://www.google.com/search?q=rust+async".into(),
            })
        );
        assert_eq!(
            parse("play cornfield chase on youtube"),
            Some(BypassAction::PlayYoutube { query: "cornfield chase".into() })
        );
        assert_eq!(
            parse("play blinding lights"),
            Some(BypassAction::PlayYoutube { query: "blinding lights".into() })
        );
        assert_eq!(parse("play"), Some(BypassAction::MediaPlay));
        assert_eq!(parse("play pause"), Some(BypassAction::MediaPlayPause));
    }

    #[test]
    fn resolves_installed_linux_app_if_present() {
        #[cfg(target_os = "linux")]
        if let Some((bin, _)) = resolve_app_command("chrome") {
            assert!(bin.contains("chrome") || bin.contains("chromium") || bin.contains("firefox"));
        }
    }
}
