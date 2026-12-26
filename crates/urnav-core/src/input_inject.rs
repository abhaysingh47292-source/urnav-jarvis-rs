//! Cross-platform real input injection for Skyfall/Freefall tab & window actions:
//! - Linux Wayland/X11 chain: `ydotool` (auto-detecting `ydotoold` socket in `/run/user/$UID`,
//!   `/tmp`, `/run`) -> `wtype` (Wayland virtual keyboard) -> `xdotool` (X11).
//!   (Caller may also supply a live `org.freedesktop.portal.RemoteDesktop` session in `urnav-platform-linux`.)
//! - Windows: native Win32 `SendInput` behind `#[cfg(target_os = "windows")]`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
    pub key: String,
}

impl KeyCombo {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty key combo".into());
        }
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut super_key = false;
        let mut key: Option<String> = None;

        for part in trimmed.split('+').map(str::trim).filter(|s| !s.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                "super" | "meta" | "win" | "cmd" => super_key = true,
                other => key = Some(other.to_string()),
            }
        }
        let key = key.ok_or_else(|| format!("missing non-modifier key in '{raw}'"))?;
        Ok(Self {
            ctrl,
            shift,
            alt,
            super_key,
            key,
        })
    }

    pub fn display_label(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl { parts.push("Ctrl".into()); }
        if self.alt { parts.push("Alt".into()); }
        if self.shift { parts.push("Shift".into()); }
        if self.super_key { parts.push("Super".into()); }
        parts.push(match self.key.as_str() {
            "return" | "enter" => "Enter".into(),
            "tab" => "Tab".into(),
            "left" => "Left".into(),
            "right" => "Right".into(),
            "up" => "Up".into(),
            "down" => "Down".into(),
            "escape" | "esc" => "Esc".into(),
            k if k.starts_with('f') && k.len() <= 3 => k.to_ascii_uppercase(),
            k => k.to_ascii_uppercase(),
        });
        parts.join("+")
    }
}

/// Sends a real key shortcut combo (e.g. `"Ctrl+W"`, `"Ctrl+Shift+T"`, `"Alt+F4"`).
pub fn send_hotkey(raw: &str) -> Result<String, String> {
    let combo = KeyCombo::parse(raw)?;
    let label = combo.display_label();

    #[cfg(target_os = "linux")]
    {
        linux_send_hotkey(&combo).map(|backend| format!("Sent {label} via {backend}"))
    }
    #[cfg(target_os = "windows")]
    {
        win_send_hotkey(&combo).map(|_| format!("Sent {label} via SendInput"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err(format!("Input injection unsupported on this OS for {label}"))
    }
}

/// Types real text into the currently focused window.
pub fn send_type_text(text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Ok("No text to type".into());
    }
    #[cfg(target_os = "linux")]
    {
        linux_type_text(text).map(|b| format!("Typed {} chars via {b}", text.chars().count()))
    }
    #[cfg(target_os = "windows")]
    {
        win_type_text(text).map(|_| format!("Typed {} chars via SendInput", text.chars().count()))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Text injection unsupported on this OS".into())
    }
}

/// Moves the real OS mouse cursor to display coordinates `(x, y)`.
pub fn send_move_mouse(x: i32, y: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux_move_mouse(x, y).map(|b| format!("Moved cursor to ({x}, {y}) via {b}"))
    }
    #[cfg(target_os = "windows")]
    {
        win_move_mouse(x, y).map(|_| format!("Moved cursor to ({x}, {y}) via SetCursorPos"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Cursor movement unsupported on this OS".into())
    }
}

/// Clicks at display coordinates `(x, y)`.
pub fn send_click(x: i32, y: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux_click_btn(x, y, "0xC0", "1", 1).map(|b| format!("Clicked ({x}, {y}) via {b}"))
    }
    #[cfg(target_os = "windows")]
    {
        win_click(x, y).map(|_| format!("Clicked ({x}, {y}) via SendInput"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Pointer injection unsupported on this OS".into())
    }
}

/// Right-clicks at display coordinates `(x, y)`.
pub fn send_right_click(x: i32, y: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux_click_btn(x, y, "0xC1", "3", 1).map(|b| format!("Right-clicked ({x}, {y}) via {b}"))
    }
    #[cfg(target_os = "windows")]
    {
        win_right_click(x, y).map(|_| format!("Right-clicked ({x}, {y}) via SendInput"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Pointer injection unsupported on this OS".into())
    }
}

/// Double-clicks at display coordinates `(x, y)`.
pub fn send_double_click(x: i32, y: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux_click_btn(x, y, "0xC0", "1", 2).map(|b| format!("Double-clicked ({x}, {y}) via {b}"))
    }
    #[cfg(target_os = "windows")]
    {
        win_click(x, y)?;
        win_click(x, y).map(|_| format!("Double-clicked ({x}, {y}) via SendInput"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Pointer injection unsupported on this OS".into())
    }
}

/// Smoothly drags with the left mouse button from `(x1, y1)` to `(x2, y2)`.
pub fn send_drag(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux_drag(x1, y1, x2, y2).map(|b| format!("Dragged ({x1},{y1}) -> ({x2},{y2}) via {b}"))
    }
    #[cfg(target_os = "windows")]
    {
        win_drag(x1, y1, x2, y2).map(|_| format!("Dragged ({x1},{y1}) -> ({x2},{y2}) via SendInput"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Drag unsupported on this OS".into())
    }
}

/// Scrolls by `(dx, dy)` wheel notches (positive `dy` scrolls down).
pub fn send_scroll(dx: i32, dy: i32) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux_scroll(dx, dy).map(|b| format!("Scrolled ({dx}, {dy}) via {b}"))
    }
    #[cfg(target_os = "windows")]
    {
        let _ = dx;
        win_scroll(dy).map(|_| format!("Scrolled ({dx}, {dy}) via SendInput"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Scroll injection unsupported on this OS".into())
    }
}

#[cfg(target_os = "linux")]
fn find_ydotool_socket() -> Option<String> {
    if let Ok(sock) = std::env::var("YDOTOOL_SOCKET")
        && std::path::Path::new(&sock).exists()
    {
        return Some(sock);
    }
    if let Ok(rt) = std::env::var("XDG_RUNTIME_DIR") {
        let p = format!("{rt}/.ydotool_socket");
        if std::path::Path::new(&p).exists() {
            return Some(p);
        }
    }
    for cand in ["/tmp/.ydotool_socket", "/run/ydotool_socket"] {
        if std::path::Path::new(cand).exists() {
            return Some(cand.into());
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn linux_evdev_code(key: &str) -> Option<u16> {
    let code = match key.to_ascii_lowercase().as_str() {
        "escape" | "esc" => 1,
        "1" => 2, "2" => 3, "3" => 4, "4" => 5, "5" => 6, "6" => 7, "7" => 8, "8" => 9, "9" => 10, "0" => 11,
        "minus" | "-" => 12, "equal" | "=" => 13, "backspace" => 14, "tab" => 15,
        "q" => 16, "w" => 17, "e" => 18, "r" => 19, "t" => 20, "y" => 21, "u" => 22, "i" => 23, "o" => 24, "p" => 25,
        "return" | "enter" => 28,
        "a" => 30, "s" => 31, "d" => 32, "f" => 33, "g" => 34, "h" => 35, "j" => 36, "k" => 37, "l" => 38,
        "z" => 44, "x" => 45, "c" => 46, "v" => 47, "b" => 48, "n" => 49, "m" => 50,
        "space" => 57,
        "f1" => 59, "f2" => 60, "f3" => 61, "f4" => 62, "f5" => 63, "f6" => 64,
        "f7" => 65, "f8" => 66, "f9" => 67, "f10" => 68, "f11" => 87, "f12" => 88,
        "home" => 102, "up" => 103, "pageup" => 104, "left" => 105, "right" => 106,
        "end" => 107, "down" => 108, "pagedown" => 109, "delete" | "del" => 111,
        _ => return None,
    };
    Some(code)
}

#[cfg(target_os = "linux")]
fn linux_send_hotkey(combo: &KeyCombo) -> Result<&'static str, String> {
    use std::process::{Command, Stdio};

    // 1. ydotool (works reliably on KDE KWin Wayland when ydotoold is running)
    if let Some(sock) = find_ydotool_socket()
        && let Some(main_code) = linux_evdev_code(&combo.key)
    {
        let mut seq = Vec::new();
        let mut mods = Vec::new();
        if combo.ctrl { mods.push(29u16); }      // KEY_LEFTCTRL
        if combo.alt { mods.push(56u16); }       // KEY_LEFTALT
        if combo.shift { mods.push(42u16); }     // KEY_LEFTSHIFT
        if combo.super_key { mods.push(125u16); } // KEY_LEFTMETA
        for &m in &mods { seq.push(format!("{m}:1")); }
        seq.push(format!("{main_code}:1"));
        seq.push(format!("{main_code}:0"));
        for &m in mods.iter().rev() { seq.push(format!("{m}:0")); }

        if let Ok(status) = Command::new("ydotool")
            .env("YDOTOOL_SOCKET", sock)
            .arg("key")
            .args(&seq)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            && status.success()
        {
            return Ok("ydotool");
        }
    }

    // 2. wtype (wlroots / Sway / Hyprland)
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut cmd = Command::new("wtype");
        if combo.ctrl { cmd.args(["-M", "ctrl"]); }
        if combo.alt { cmd.args(["-M", "alt"]); }
        if combo.shift { cmd.args(["-M", "shift"]); }
        if combo.super_key { cmd.args(["-M", "logo"]); }
        cmd.args(["-k", &wtype_key_name(&combo.key)]);
        if combo.super_key { cmd.args(["-m", "logo"]); }
        if combo.shift { cmd.args(["-m", "shift"]); }
        if combo.alt { cmd.args(["-m", "alt"]); }
        if combo.ctrl { cmd.args(["-m", "ctrl"]); }
        if let Ok(st) = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status()
            && st.success()
        {
            return Ok("wtype");
        }
    }

    // 3. xdotool (X11 fallback)
    if std::env::var_os("DISPLAY").is_some() {
        let mut parts = Vec::new();
        if combo.ctrl { parts.push("ctrl"); }
        if combo.alt { parts.push("alt"); }
        if combo.shift { parts.push("shift"); }
        if combo.super_key { parts.push("super"); }
        let xkey = wtype_key_name(&combo.key);
        let arg = if parts.is_empty() {
            xkey
        } else {
            format!("{}+{xkey}", parts.join("+"))
        };
        if let Ok(st) = Command::new("xdotool")
            .args(["key", "--clearmodifiers", &arg])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            && st.success()
        {
            return Ok("xdotool");
        }
    }

    Err("Grant RemoteDesktop permission or install/start ydotool (or wtype / xdotool)".into())
}

#[cfg(target_os = "linux")]
fn wtype_key_name(key: &str) -> String {
    match key.to_ascii_lowercase().as_str() {
        "return" | "enter" => "Return".into(),
        "tab" => "Tab".into(),
        "escape" | "esc" => "Escape".into(),
        "backspace" => "BackSpace".into(),
        "delete" | "del" => "Delete".into(),
        "left" => "Left".into(),
        "right" => "Right".into(),
        "up" => "Up".into(),
        "down" => "Down".into(),
        "space" => "space".into(),
        k if k.starts_with('f') && k.len() <= 3 => k.to_ascii_uppercase(),
        k => k.to_string(),
    }
}

#[cfg(target_os = "linux")]
fn linux_type_text(text: &str) -> Result<&'static str, String> {
    use std::process::{Command, Stdio};
    if let Some(sock) = find_ydotool_socket()
        && let Ok(st) = Command::new("ydotool")
            .env("YDOTOOL_SOCKET", sock)
            .args(["type", "--", text])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st.success()
    {
        return Ok("ydotool");
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && let Ok(st) = Command::new("wtype")
            .args(["--", text])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st.success()
    {
        return Ok("wtype");
    }
    if std::env::var_os("DISPLAY").is_some()
        && let Ok(st) = Command::new("xdotool")
            .args(["type", "--clearmodifiers", "--", text])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st.success()
    {
        return Ok("xdotool");
    }
    Err("Grant RemoteDesktop permission or install/start ydotool (or wtype / xdotool)".into())
}

#[cfg(target_os = "linux")]
pub fn encode_ydotool_event(ev_type: u16, code: u16, value: i32) -> [u8; 8] {
    let mut buf = [0u8; 8];
    buf[0..2].copy_from_slice(&ev_type.to_le_bytes());
    buf[2..4].copy_from_slice(&code.to_le_bytes());
    buf[4..8].copy_from_slice(&value.to_le_bytes());
    buf
}

#[cfg(target_os = "linux")]
fn open_ydotool_dgram() -> Option<std::os::unix::net::UnixDatagram> {
    let sock_path = find_ydotool_socket()?;
    let dg = std::os::unix::net::UnixDatagram::unbound().ok()?;
    dg.connect(sock_path).ok()?;
    Some(dg)
}

#[cfg(target_os = "linux")]
fn yd_send(dg: &std::os::unix::net::UnixDatagram, ev_type: u16, code: u16, value: i32) {
    let _ = dg.send(&encode_ydotool_event(ev_type, code, value));
}

#[cfg(target_os = "linux")]
fn yd_sync(dg: &std::os::unix::net::UnixDatagram) {
    yd_send(dg, 0, 0, 0); // EV_SYN, SYN_REPORT
}

/// Generates small constant-velocity relative deltas `(dx, dy)` summing EXACTLY to `(tx, ty)`.
/// Keeps per-event motion `<= max_step` so `libinput` adaptive pointer acceleration stays linear!
pub fn plan_linear_rel_steps(tx: i32, ty: i32, max_step: i32) -> Vec<(i32, i32)> {
    let step_cap = max_step.max(1);
    let max_axis = tx.abs().max(ty.abs());
    if max_axis == 0 {
        return Vec::new();
    }
    let n = max_axis.unsigned_abs().div_ceil(step_cap.unsigned_abs()) as i32;
    let mut out = Vec::with_capacity(n as usize);
    let (mut acc_x, mut acc_y) = (0i32, 0i32);
    for i in 1..=n {
        let nx = ((tx as i64 * i as i64) / n as i64) as i32;
        let ny = ((ty as i64 * i as i64) / n as i64) as i32;
        let dx = nx - acc_x;
        let dy = ny - acc_y;
        if dx != 0 || dy != 0 {
            out.push((dx, dy));
        }
        acc_x = nx;
        acc_y = ny;
    }
    out
}

/// Anchors cursor at top-left `(0, 0)` and glides smoothly in micro-steps to `(x, y)` directly
/// over `ydotoold`'s 8-byte `UnixDatagram` socket (zero child-process spam!).
#[cfg(target_os = "linux")]
fn yd_move_absolute_smooth(dg: &std::os::unix::net::UnixDatagram, x: i32, y: i32) {
    // Slam deterministically to (0, 0)
    for _ in 0..3 {
        yd_send(dg, 2, 0, -4000); // EV_REL, REL_X
        yd_send(dg, 2, 1, -4000); // EV_REL, REL_Y
        yd_sync(dg);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    std::thread::sleep(std::time::Duration::from_millis(6));
    // Micro-steps <= 4px keep libinput pointer acceleration in its flat 1:1 linear zone
    // so clicks land directly on links, buttons, and video thumbnails!
    for (dx, dy) in plan_linear_rel_steps(x.max(0), y.max(0), 4) {
        if dx != 0 {
            yd_send(dg, 2, 0, dx);
        }
        if dy != 0 {
            yd_send(dg, 2, 1, dy);
        }
        yd_sync(dg);
        std::thread::sleep(std::time::Duration::from_micros(550));
    }
    std::thread::sleep(std::time::Duration::from_millis(12));
}

#[cfg(target_os = "linux")]
fn yd_drag_smooth(dg: &std::os::unix::net::UnixDatagram, x1: i32, y1: i32, x2: i32, y2: i32) {
    yd_move_absolute_smooth(dg, x1, y1);
    yd_send(dg, 1, 0x110, 1); // EV_KEY, BTN_LEFT down
    yd_sync(dg);
    std::thread::sleep(std::time::Duration::from_millis(60));
    for (dx, dy) in plan_linear_rel_steps(x2 - x1, y2 - y1, 5) {
        if dx != 0 {
            yd_send(dg, 2, 0, dx);
        }
        if dy != 0 {
            yd_send(dg, 2, 1, dy);
        }
        yd_sync(dg);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    yd_send(dg, 1, 0x110, 0); // EV_KEY, BTN_LEFT up
    yd_sync(dg);
}

#[cfg(target_os = "linux")]
fn linux_move_mouse(x: i32, y: i32) -> Result<&'static str, String> {
    use std::process::{Command, Stdio};
    if let Some(dg) = open_ydotool_dgram() {
        yd_move_absolute_smooth(&dg, x, y);
        return Ok("ydotoold-direct");
    }
    if let Some(sock) = find_ydotool_socket()
        && let Ok(st) = Command::new("ydotool")
            .env("YDOTOOL_SOCKET", &sock)
            .args(["mousemove", "--absolute", "-x", &x.to_string(), "-y", &y.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st.success()
    {
        return Ok("ydotool");
    }
    if std::env::var_os("DISPLAY").is_some()
        && let Ok(st) = Command::new("xdotool")
            .args(["mousemove", &x.to_string(), &y.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st.success()
    {
        return Ok("xdotool");
    }
    Err("Grant RemoteDesktop permission or start ydotoold (or install xdotool)".into())
}

#[cfg(target_os = "linux")]
fn linux_click_btn(x: i32, y: i32, ydo_code: &str, xdo_btn: &str, repeat: u32) -> Result<&'static str, String> {
    use std::process::{Command, Stdio};
    if let Some(dg) = open_ydotool_dgram() {
        yd_move_absolute_smooth(&dg, x, y);
        let btn_code = if ydo_code.ends_with("1") { 0x111u16 } else { 0x110u16 }; // BTN_RIGHT / BTN_LEFT
        for i in 0..repeat.max(1) {
            yd_send(&dg, 1, btn_code, 1);
            yd_sync(&dg);
            std::thread::sleep(std::time::Duration::from_millis(28));
            yd_send(&dg, 1, btn_code, 0);
            yd_sync(&dg);
            if i + 1 < repeat {
                std::thread::sleep(std::time::Duration::from_millis(45));
            }
        }
        return Ok("ydotoold-direct");
    }
    if let Some(sock) = find_ydotool_socket()
        && let Ok(st1) = Command::new("ydotool")
            .env("YDOTOOL_SOCKET", &sock)
            .args(["mousemove", "--absolute", "-x", &x.to_string(), "-y", &y.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st1.success()
    {
        std::thread::sleep(std::time::Duration::from_millis(35));
        let mut cmd = Command::new("ydotool");
        cmd.env("YDOTOOL_SOCKET", &sock).arg("click");
        if repeat > 1 {
            cmd.args(["-r", &repeat.to_string(), "-D", "40"]);
        }
        cmd.arg(ydo_code).stdout(Stdio::null()).stderr(Stdio::null());
        if let Ok(st2) = cmd.status()
            && st2.success()
        {
            return Ok("ydotool");
        }
    }
    if std::env::var_os("DISPLAY").is_some() {
        let mut cmd = Command::new("xdotool");
        cmd.args(["mousemove", &x.to_string(), &y.to_string(), "click"]);
        if repeat > 1 {
            cmd.args(["--repeat", &repeat.to_string(), "--delay", "45"]);
        }
        cmd.arg(xdo_btn).stdout(Stdio::null()).stderr(Stdio::null());
        if let Ok(st) = cmd.status()
            && st.success()
        {
            return Ok("xdotool");
        }
    }
    Err("Grant RemoteDesktop permission or start ydotoold (or install xdotool)".into())
}

#[cfg(target_os = "linux")]
fn linux_drag(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<&'static str, String> {
    if let Some(dg) = open_ydotool_dgram() {
        yd_drag_smooth(&dg, x1, y1, x2, y2);
        return Ok("ydotoold-direct");
    }
    Err("Start ydotoold for Wayland drag gestures".into())
}

#[cfg(target_os = "linux")]
fn linux_scroll(dx: i32, dy: i32) -> Result<&'static str, String> {
    use std::process::{Command, Stdio};
    let steps_y = dy.clamp(-20, 20);
    let steps_x = dx.clamp(-20, 20);
    if steps_y == 0 && steps_x == 0 {
        return Ok("noop");
    }
    if let Some(dg) = open_ydotool_dgram() {
        if steps_y != 0 {
            yd_send(&dg, 2, 8, -steps_y); // EV_REL, REL_WHEEL
        }
        if steps_x != 0 {
            yd_send(&dg, 2, 6, steps_x); // EV_REL, REL_HWHEEL
        }
        yd_sync(&dg);
        return Ok("ydotoold-direct");
    }
    if let Some(sock) = find_ydotool_socket()
        && steps_y != 0
        && let Ok(st) = Command::new("ydotool")
            .env("YDOTOOL_SOCKET", &sock)
            .args(["mousemove", "-w", "-y", &(-steps_y).to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        && st.success()
    {
        return Ok("ydotool");
    }
    if std::env::var_os("DISPLAY").is_some() && steps_y != 0 {
        let btn = if steps_y > 0 { "5" } else { "4" };
        let count = steps_y.unsigned_abs().to_string();
        if let Ok(st) = Command::new("xdotool")
            .args(["click", "--repeat", &count, btn])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            && st.success()
        {
            return Ok("xdotool");
        }
    }
    Err("Grant RemoteDesktop permission or install/start ydotool / xdotool".into())
}

#[cfg(target_os = "windows")]
mod win32_send_input {
    use super::KeyCombo;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MouseInput {
        pub dx: i32,
        pub dy: i32,
        pub mouse_data: u32,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct KeybdInput {
        pub w_vk: u16,
        pub w_scan: u16,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    pub union InputUnion {
        pub mi: MouseInput,
        pub ki: KeybdInput,
    }

    #[repr(C)]
    pub struct Input {
        pub r#type: u32,
        pub u: InputUnion,
    }

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
    }

    fn is_extended_vk(vk: u16) -> bool {
        matches!(vk, 0x21..=0x28 | 0x2D | 0x2E)
    }

    fn vk_of(key: &str) -> Option<u16> {
        let k = key.to_ascii_lowercase();
        let vk = match k.as_str() {
            "backspace" => 0x08, "tab" => 0x09, "return" | "enter" => 0x0D,
            "escape" | "esc" => 0x1B, "space" => 0x20,
            "pageup" | "pgup" => 0x21, "pagedown" | "pgdn" => 0x22,
            "end" => 0x23, "home" => 0x24,
            "left" => 0x25, "up" => 0x26, "right" => 0x27, "down" => 0x28,
            "printscreen" => 0x2C, "insert" | "ins" => 0x2D, "delete" | "del" => 0x2E,
            "f1" => 0x70, "f2" => 0x71, "f3" => 0x72, "f4" => 0x73, "f5" => 0x74,
            "f6" => 0x75, "f7" => 0x76, "f8" => 0x77, "f9" => 0x78, "f10" => 0x79,
            "f11" => 0x7A, "f12" => 0x7B,
            "semicolon" | ";" => 0xBA, "equal" | "=" => 0xBB, "comma" | "," => 0xBC,
            "minus" | "-" => 0xBD, "period" | "." => 0xBE, "slash" | "/" => 0xBF,
            "[" => 0xDB, "\\" => 0xDC, "]" => 0xDD, "quote" | "'" => 0xDE,
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0];
                if ch.is_ascii_alphanumeric() { ch.to_ascii_uppercase() as u16 } else { return None; }
            }
            _ => return None,
        };
        Some(vk)
    }

    fn kb_input(vk: u16, scan: u16, flags: u32) -> Input {
        Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion { ki: KeybdInput { w_vk: vk, w_scan: scan, dw_flags: flags, time: 0, dw_extra_info: 0 } },
        }
    }

    pub fn send_hotkey(combo: &KeyCombo) -> Result<(), String> {
        let main_vk = vk_of(&combo.key).ok_or_else(|| format!("unsupported Win32 key '{}'", combo.key))?;
        let ext = if is_extended_vk(main_vk) { KEYEVENTF_EXTENDEDKEY } else { 0 };
        let mut events = Vec::new();
        let mut mods = Vec::new();
        if combo.ctrl { mods.push(0x11u16); } // VK_CONTROL
        if combo.alt { mods.push(0x12u16); }  // VK_MENU
        if combo.shift { mods.push(0x10u16); } // VK_SHIFT
        if combo.super_key { mods.push(0x5Bu16); } // VK_LWIN
        for &m in &mods { events.push(kb_input(m, 0, 0)); }
        events.push(kb_input(main_vk, 0, ext));
        events.push(kb_input(main_vk, 0, ext | KEYEVENTF_KEYUP));
        for &m in mods.iter().rev() { events.push(kb_input(m, 0, KEYEVENTF_KEYUP)); }
        let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
        if sent as usize != events.len() {
            return Err(format!("Win32 SendInput sent {sent}/{} key events", events.len()));
        }
        Ok(())
    }

    pub fn send_type_text(text: &str) -> Result<(), String> {
        let mut events = Vec::with_capacity(text.len() * 2);
        for unit in text.encode_utf16() {
            events.push(kb_input(0, unit, KEYEVENTF_UNICODE));
            events.push(kb_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
        if sent as usize != events.len() {
            return Err(format!("Win32 SendInput typing sent {sent}/{} events", events.len()));
        }
        Ok(())
    }

    pub fn send_click(x: i32, y: i32) -> Result<(), String> {
        // Position cursor directly first — never emit MOUSEEVENTF_MOVE|MOUSEEVENTF_ABSOLUTE with (0,0)!
        if unsafe { SetCursorPos(x, y) } == 0 {
            return Err("Win32 SetCursorPos failed".into());
        }
        let events = [
            Input { r#type: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_LEFTDOWN, time: 0, dw_extra_info: 0 } } },
            Input { r#type: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_LEFTUP, time: 0, dw_extra_info: 0 } } },
        ];
        let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
        if sent as usize != events.len() {
            return Err("Win32 SendInput click failed".into());
        }
        Ok(())
    }

    pub fn send_drag(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<(), String> {
        if unsafe { SetCursorPos(x1, y1) } == 0 {
            return Err("Win32 SetCursorPos failed".into());
        }
        let down = [Input { r#type: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_LEFTDOWN, time: 0, dw_extra_info: 0 } } }];
        if unsafe { SendInput(1, down.as_ptr(), std::mem::size_of::<Input>() as i32) } == 0 {
            return Err("Win32 SendInput drag down failed".into());
        }
        let (mut cx, mut cy) = (x1, y1);
        std::thread::sleep(std::time::Duration::from_millis(40));
        for (dx, dy) in super::plan_linear_rel_steps(x2 - x1, y2 - y1, 8) {
            cx += dx;
            cy += dy;
            let _ = unsafe { SetCursorPos(cx, cy) };
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        let up = [Input { r#type: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_LEFTUP, time: 0, dw_extra_info: 0 } } }];
        if unsafe { SendInput(1, up.as_ptr(), std::mem::size_of::<Input>() as i32) } == 0 {
            return Err("Win32 SendInput drag up failed".into());
        }
        Ok(())
    }

    pub fn send_move_mouse(x: i32, y: i32) -> Result<(), String> {
        if unsafe { SetCursorPos(x, y) } == 0 {
            return Err("Win32 SetCursorPos failed".into());
        }
        Ok(())
    }

    pub fn send_right_click(x: i32, y: i32) -> Result<(), String> {
        const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
        const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
        let _ = unsafe { SetCursorPos(x, y) };
        let events = [
            Input { r#type: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_RIGHTDOWN, time: 0, dw_extra_info: 0 } } },
            Input { r#type: INPUT_MOUSE, u: InputUnion { mi: MouseInput { dx: 0, dy: 0, mouse_data: 0, dw_flags: MOUSEEVENTF_RIGHTUP, time: 0, dw_extra_info: 0 } } },
        ];
        let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
        if sent == 0 {
            return Err("Win32 SendInput right-click failed".into());
        }
        Ok(())
    }

    pub fn send_scroll(dy: i32) -> Result<(), String> {
        const MOUSEEVENTF_WHEEL: u32 = 0x0800;
        let delta = (-dy.clamp(-20, 20) * 120) as u32;
        let events = [Input {
            r#type: INPUT_MOUSE,
            u: InputUnion {
                mi: MouseInput { dx: 0, dy: 0, mouse_data: delta, dw_flags: MOUSEEVENTF_WHEEL, time: 0, dw_extra_info: 0 },
            },
        }];
        let sent = unsafe { SendInput(1, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
        if sent == 0 {
            return Err("Win32 SendInput scroll failed".into());
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn win_send_hotkey(combo: &KeyCombo) -> Result<(), String> { win32_send_input::send_hotkey(combo) }
#[cfg(target_os = "windows")]
fn win_type_text(text: &str) -> Result<(), String> { win32_send_input::send_type_text(text) }
#[cfg(target_os = "windows")]
fn win_move_mouse(x: i32, y: i32) -> Result<(), String> { win32_send_input::send_move_mouse(x, y) }
#[cfg(target_os = "windows")]
fn win_click(x: i32, y: i32) -> Result<(), String> { win32_send_input::send_click(x, y) }
#[cfg(target_os = "windows")]
fn win_drag(x1: i32, y1: i32, x2: i32, y2: i32) -> Result<(), String> { win32_send_input::send_drag(x1, y1, x2, y2) }
#[cfg(target_os = "windows")]
fn win_right_click(x: i32, y: i32) -> Result<(), String> { win32_send_input::send_right_click(x, y) }
#[cfg(target_os = "windows")]
fn win_scroll(dy: i32) -> Result<(), String> { win32_send_input::send_scroll(dy) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tab_and_window_combos() {
        let cw = KeyCombo::parse("Ctrl+W").unwrap();
        assert!(cw.ctrl && !cw.shift && cw.key == "w");
        assert_eq!(cw.display_label(), "Ctrl+W");

        let cst = KeyCombo::parse("ctrl+shift+tab").unwrap();
        assert!(cst.ctrl && cst.shift && cst.key == "tab");
        assert_eq!(cst.display_label(), "Ctrl+Shift+Tab");

        let af4 = KeyCombo::parse("Alt+F4").unwrap();
        assert!(af4.alt && af4.key == "f4");
        assert_eq!(af4.display_label(), "Alt+F4");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn evdev_codes_cover_browser_shortcuts() {
        assert_eq!(linux_evdev_code("w"), Some(17));
        assert_eq!(linux_evdev_code("t"), Some(20));
        assert_eq!(linux_evdev_code("r"), Some(19));
        assert_eq!(linux_evdev_code("tab"), Some(15));
        assert_eq!(linux_evdev_code("f4"), Some(62));
        assert_eq!(linux_evdev_code("left"), Some(105));
        assert_eq!(linux_evdev_code("right"), Some(106));
    }

    #[test]
    fn linear_rel_steps_sum_exactly_with_bounded_velocity() {
        let steps = plan_linear_rel_steps(960, 540, 6);
        assert!(steps.iter().all(|(dx, dy)| dx.abs() <= 6 && dy.abs() <= 6));
        let sum_x: i32 = steps.iter().map(|(dx, _)| *dx).sum();
        let sum_y: i32 = steps.iter().map(|(_, dy)| *dy).sum();
        assert_eq!((sum_x, sum_y), (960, 540));

        #[cfg(target_os = "linux")]
        {
            let pkt = encode_ydotool_event(2, 0, -4);
            assert_eq!(pkt.len(), 8);
            assert_eq!(u16::from_le_bytes([pkt[0], pkt[1]]), 2);
            assert_eq!(u16::from_le_bytes([pkt[2], pkt[3]]), 0);
            assert_eq!(i32::from_le_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]), -4);
        }
    }
}
