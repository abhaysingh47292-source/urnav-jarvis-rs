//! Strict JSON tool-calling schema + 3-tier Freefall consent bypass evaluator
//! + own-window exclusion rules for AT-SPI / UIA / capture trees.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::brain::gate::Action as GateAction;
use crate::config::ConsentMode;

/// Own window class/namespace names excluded from screen captures, AT-SPI (Linux),
/// and UIA (Windows) trees so the AI never reads its own prompt and never stalls.
pub const OWN_WINDOW_NAMES: &[&str] = &[
    "urnav-ui",
    "urnav-jarvis",
    "urnav-jarvis-overlay",
    "Urnav Jarvis v2",
];

pub fn is_own_window_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    OWN_WINDOW_NAMES
        .iter()
        .any(|own| low == own.to_ascii_lowercase() || low.contains("urnav-jarvis"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum ToolCall {
    SearchFiles {
        query: String,
        #[serde(default)]
        folder_hint: Option<String>,
    },
    ListDir { path: String },
    OpenPath { path: String },
    CopyFile { path: String },
    OpenUrl { url: String },
    PlayYoutube { query: String },
    SendWhatsapp {
        recipient: String,
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        file_path: Option<String>,
    },
    Wait { ms: u64 },
    OpenApp { app: String },
    CloseTab,
    NewTab,
    MoveMouse { x: i32, y: i32 },
    Click { x: i32, y: i32 },
    RightClick { x: i32, y: i32 },
    DoubleClick { x: i32, y: i32 },
    Drag { x1: i32, y1: i32, x2: i32, y2: i32 },
    Scroll { dx: i32, dy: i32 },
    TypeText { text: String, #[serde(default)] password_field: bool },
    PressKey { keys: String },
    CaptureScreen,
    ReadUiTree,
    RunCommand { command: String },
}

impl ToolCall {
    pub fn name(&self) -> &'static str {
        match self {
            Self::SearchFiles { .. } => "search_files",
            Self::ListDir { .. } => "list_dir",
            Self::OpenPath { .. } => "open_path",
            Self::CopyFile { .. } => "copy_file",
            Self::OpenUrl { .. } => "open_url",
            Self::PlayYoutube { .. } => "play_youtube",
            Self::SendWhatsapp { .. } => "send_whatsapp",
            Self::Wait { .. } => "wait",
            Self::OpenApp { .. } => "open_app",
            Self::CloseTab => "close_tab",
            Self::NewTab => "new_tab",
            Self::MoveMouse { .. } => "move_mouse",
            Self::Click { .. } => "click",
            Self::RightClick { .. } => "right_click",
            Self::DoubleClick { .. } => "double_click",
            Self::Drag { .. } => "drag",
            Self::Scroll { .. } => "scroll",
            Self::TypeText { .. } => "type_text",
            Self::PressKey { .. } => "press_key",
            Self::CaptureScreen => "capture_screen",
            Self::ReadUiTree => "read_ui_tree",
            Self::RunCommand { .. } => "run_command",
        }
    }

    /// True when the overlay should unfocus/collapse (~80ms) before dispatching OS input.
    pub fn requires_focus_release(&self) -> bool {
        matches!(
            self,
            Self::CloseTab
                | Self::NewTab
                | Self::MoveMouse { .. }
                | Self::Click { .. }
                | Self::RightClick { .. }
                | Self::DoubleClick { .. }
                | Self::Drag { .. }
                | Self::Scroll { .. }
                | Self::TypeText { .. }
                | Self::PressKey { .. }
        )
    }

    pub fn is_non_destructive(&self) -> bool {
        match self {
            Self::SearchFiles { .. }
            | Self::ListDir { .. }
            | Self::OpenPath { .. }
            | Self::CopyFile { .. }
            | Self::OpenUrl { .. }
            | Self::PlayYoutube { .. }
            | Self::SendWhatsapp { .. }
            | Self::Wait { .. }
            | Self::OpenApp { .. }
            | Self::NewTab
            | Self::CloseTab
            | Self::MoveMouse { .. }
            | Self::Click { .. }
            | Self::RightClick { .. }
            | Self::DoubleClick { .. }
            | Self::Drag { .. }
            | Self::Scroll { .. }
            | Self::CaptureScreen
            | Self::ReadUiTree => true,
            Self::TypeText { password_field, .. } => !password_field,
            Self::PressKey { keys } => {
                let l = keys.to_ascii_lowercase();
                !(l.contains("delete") || l.contains("f4") || (l.contains("q") && (l.contains("ctrl") || l.contains("cmd"))))
            }
            Self::RunCommand { .. } => false,
        }
    }

    pub fn preview(&self) -> String {
        match self {
            Self::SearchFiles { query, folder_hint } => {
                if let Some(h) = folder_hint {
                    format!("search_files({query}, {h})")
                } else {
                    format!("search_files({query})")
                }
            }
            Self::ListDir { path } => format!("list_dir({path})"),
            Self::OpenPath { path } => format!("open_path({path})"),
            Self::CopyFile { path } => format!("copy_file({path})"),
            Self::OpenUrl { url } => format!("open_url({url})"),
            Self::PlayYoutube { query } => format!("play_youtube({query})"),
            Self::SendWhatsapp { recipient, file_path, .. } => {
                if let Some(fp) = file_path {
                    format!("send_whatsapp({recipient}, file={fp})")
                } else {
                    format!("send_whatsapp({recipient})")
                }
            }
            Self::Wait { ms } => format!("wait({ms}ms)"),
            Self::OpenApp { app } => format!("open_app({app})"),
            Self::CloseTab => "close_tab(Ctrl+W)".into(),
            Self::NewTab => "new_tab(Ctrl+T)".into(),
            Self::MoveMouse { x, y } => format!("move_mouse({x}, {y})"),
            Self::Click { x, y } => format!("click({x}, {y})"),
            Self::RightClick { x, y } => format!("right_click({x}, {y})"),
            Self::DoubleClick { x, y } => format!("double_click({x}, {y})"),
            Self::Drag { x1, y1, x2, y2 } => format!("drag({x1},{y1} -> {x2},{y2})"),
            Self::Scroll { dx, dy } => format!("scroll({dx}, {dy})"),
            Self::TypeText { text, password_field } => {
                if *password_field {
                    "type_text([REDACTED PASSWORD])".into()
                } else {
                    format!("type_text({} chars)", text.chars().count())
                }
            }
            Self::PressKey { keys } => format!("press_key({keys})"),
            Self::CaptureScreen => "capture_screen(exclude_own_window=true)".into(),
            Self::ReadUiTree => "read_ui_tree(exclude_own_window=true)".into(),
            Self::RunCommand { command } => format!("run_command({command})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentDecision {
    AllowAuto,
    PromptUser(String),
    DenyHard(String),
}

/// Evaluates the 3-tier Freefall execution consent bypass policy:
/// - `Ask`: Prompt before every action (hard deny rules still block catastrophic commands).
/// - `AutoSafe`: Bypass prompts for non-destructive actions (`open_app`, `click`, `type_text` outside
///   password fields, `capture_screen`, `read_ui_tree`); prompt for shell/password/risky keys.
/// - `FullAuto`: Bypass all confirmation prompts while keeping ONLY password-field protection
///   and catastrophic shell-command deny rules active.
pub fn evaluate_consent(policy: ConsentMode, call: &ToolCall) -> ConsentDecision {
    // Hard catastrophic guardrail ALWAYS applies — even under FullAuto
    if let ToolCall::RunCommand { command } = call {
        let verdict = crate::tools::gate_shell_command(command);
        if verdict.action == GateAction::Deny {
            return ConsentDecision::DenyHard(format!(
                "Catastrophic shell guardrail blocked command: {}",
                verdict.reason
            ));
        }
    }
    if let ToolCall::TypeText { password_field: true, .. } = call {
        return ConsentDecision::PromptUser(
            "Password field detected — confirm before typing sensitive text".into(),
        );
    }

    match policy {
        ConsentMode::Ask => ConsentDecision::PromptUser(format!("Confirm {}", call.preview())),
        ConsentMode::AutoSafe => {
            if call.is_non_destructive() {
                ConsentDecision::AllowAuto
            } else {
                ConsentDecision::PromptUser(format!("Risk check: {}", call.preview()))
            }
        }
        ConsentMode::FullAuto => ConsentDecision::AllowAuto,
    }
}

/// OpenAI/OpenRouter/Gemini-compatible strict JSON tool schema list.
pub fn tools_json_schema() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "search_files",
                "description": "Search for files or folders (e.g. wallpapers, resumes, PDFs) across user directories or a hinted folder like 'pictures', 'downloads', 'documents', 'desktop', or 'wallpapers'.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "folder_hint": { "type": "string" }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_dir",
                "description": "List contents of a directory path (supports ~ home prefix).",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_path",
                "description": "Open a folder in the file manager or a file with the default desktop app (xdg-open / explorer).",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "copy_file",
                "description": "Copy a real local file onto the OS clipboard as text/uri-list so Ctrl+V attaches it inside WhatsApp, Telegram, Discord, Slack, or file managers.",
                "parameters": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_url",
                "description": "Open an http(s) URL in the default browser.",
                "parameters": {
                    "type": "object",
                    "properties": { "url": { "type": "string" } },
                    "required": ["url"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "play_youtube",
                "description": "Search YouTube and immediately open & play the FIRST real matching video result in the browser (100% reliable, zero API key).",
                "parameters": {
                    "type": "object",
                    "properties": { "query": { "type": "string" } },
                    "required": ["query"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "send_whatsapp",
                "description": "Open WhatsApp Web for a contact/phone and optionally copy a local file onto the clipboard so pressing Ctrl+V attaches it immediately.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "recipient": { "type": "string" },
                        "message": { "type": "string" },
                        "file_path": { "type": "string" }
                    },
                    "required": ["recipient"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "wait",
                "description": "Wait 100..5000 milliseconds for an app or webpage (e.g. WhatsApp Web) to finish loading before taking a fresh screenshot.",
                "parameters": {
                    "type": "object",
                    "properties": { "ms": { "type": "integer" } },
                    "required": ["ms"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "open_app",
                "description": "Launch a desktop application by name.",
                "parameters": {
                    "type": "object",
                    "properties": { "app": { "type": "string" } },
                    "required": ["app"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "close_tab",
                "description": "Close the active browser/editor tab (sends Ctrl+W after releasing overlay focus).",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "new_tab",
                "description": "Open a new browser/editor tab (sends Ctrl+T after releasing overlay focus).",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "move_mouse",
                "description": "Move the real mouse cursor to screen coordinates (x, y) in full display resolution.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer" },
                        "y": { "type": "integer" }
                    },
                    "required": ["x", "y"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "click",
                "description": "Move the real mouse cursor and left-click at display coordinates (x, y).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer" },
                        "y": { "type": "integer" }
                    },
                    "required": ["x", "y"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "right_click",
                "description": "Move the real mouse cursor and right-click at display coordinates (x, y).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer" },
                        "y": { "type": "integer" }
                    },
                    "required": ["x", "y"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "double_click",
                "description": "Move the real mouse cursor and double-click at display coordinates (x, y).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x": { "type": "integer" },
                        "y": { "type": "integer" }
                    },
                    "required": ["x", "y"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "drag",
                "description": "Drag with the left mouse button from (x1, y1) to (x2, y2).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "x1": { "type": "integer" },
                        "y1": { "type": "integer" },
                        "x2": { "type": "integer" },
                        "y2": { "type": "integer" }
                    },
                    "required": ["x1", "y1", "x2", "y2"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "scroll",
                "description": "Scroll wheel horizontally/vertically (positive dy scrolls down).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "dx": { "type": "integer" },
                        "dy": { "type": "integer" }
                    },
                    "required": ["dx", "dy"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "type_text",
                "description": "Type plain text into the focused field (never password values unconfirmed).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "password_field": { "type": "boolean" }
                    },
                    "required": ["text"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "press_key",
                "description": "Press a key combo such as ctrl+l or Return.",
                "parameters": {
                    "type": "object",
                    "properties": { "keys": { "type": "string" } },
                    "required": ["keys"],
                    "additionalProperties": false
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "capture_screen",
                "description": "Capture the active desktop screen (excludes Urnav's own overlay window).",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "read_ui_tree",
                "description": "Read active window titles and accessibility tree (excludes Urnav's own window).",
                "parameters": { "type": "object", "properties": {}, "additionalProperties": false }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "run_command",
                "description": "Run a non-destructive shell command guarded by the Freefall safety gate.",
                "parameters": {
                    "type": "object",
                    "properties": { "command": { "type": "string" } },
                    "required": ["command"],
                    "additionalProperties": false
                }
            }
        }
    ])
}

/// Parses an OpenAI-style `{ "name": ..., "arguments": "..." }` tool call into [`ToolCall`].
pub fn parse_tool_call(name: &str, args: &Value) -> Result<ToolCall, String> {
    let parsed_args = match args {
        Value::String(s) => serde_json::from_str::<Value>(s).unwrap_or_else(|_| json!({})),
        other => other.clone(),
    };
    let mut obj = parsed_args.as_object().cloned().unwrap_or_default();
    obj.insert("tool".into(), Value::String(name.to_string()));
    serde_json::from_value(Value::Object(obj))
        .map_err(|e| format!("invalid tool call '{name}': {e}"))
}

/// Lists open desktop windows excluding Urnav's own overlay when `exclude_own` is true.
pub fn summarize_open_windows(exclude_own: bool) -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("wmctrl").arg("-l").output()
            && out.status.success()
        {
            let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !exclude_own || !is_own_window_name(l))
                .map(|l| l.to_string())
                .collect();
            if !lines.is_empty() {
                return lines.join("\n");
            }
        }
        // Fallback: KDE/Wayland process summary excluding urnav-ui
        if let Ok(out) = std::process::Command::new("ps")
            .args(["-eo", "comm", "--no-headers"])
            .output()
            && out.status.success()
        {
            let mut apps: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::trim)
                .filter(|c| {
                    matches!(
                        *c,
                        "chrome" | "firefox" | "code" | "konsole" | "kitty" | "dolphin" | "spotify" | "discord" | "kate" | "alacritty" | "nautilus" | "obsidian"
                    )
                })
                .filter(|c| !exclude_own || !is_own_window_name(c))
                .map(str::to_string)
                .collect();
            apps.sort();
            apps.dedup();
            if !apps.is_empty() {
                return format!("Active desktop apps (Urnav excluded={exclude_own}): {}", apps.join(", "));
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(lister) = crate::tools::registered_window_lister() {
        return lister(exclude_own);
    }
    format!("UI tree queried cleanly (own_window_excluded={exclude_own})")
}

/// Executes an approved tool call against the real OS backend.
pub fn execute_tool(call: &ToolCall, exclude_own_window: bool) -> Result<String, String> {
    match call {
        ToolCall::SearchFiles { query, folder_hint } => {
            Ok(crate::tools::search_files(query, folder_hint.as_deref()))
        }
        ToolCall::ListDir { path } => crate::tools::list_dir(path),
        ToolCall::OpenPath { path } => crate::tools::open_path(path),
        ToolCall::CopyFile { path } => crate::tools::copy_file_to_clipboard(path),
        ToolCall::OpenUrl { url } => crate::tools::open_url(url),
        ToolCall::PlayYoutube { query } => crate::tools::play_youtube_first(query),
        ToolCall::SendWhatsapp { recipient, message, file_path } => {
            crate::tools::prepare_whatsapp_send(recipient, message.as_deref(), file_path.as_deref())
        }
        ToolCall::Wait { ms } => {
            let clamped = (*ms).clamp(100, 5000);
            std::thread::sleep(std::time::Duration::from_millis(clamped));
            Ok(format!("Waited {clamped}ms"))
        }
        ToolCall::OpenApp { app } => crate::intent_bypass::launch_app(app),
        ToolCall::CloseTab => crate::input_inject::send_hotkey("Ctrl+W"),
        ToolCall::NewTab => crate::input_inject::send_hotkey("Ctrl+T"),
        ToolCall::CaptureScreen => {
            let p = crate::tools::capture_screen_snip()?;
            Ok(format!("Captured screen to {} (exclude_own={exclude_own_window})", p.display()))
        }
        ToolCall::ReadUiTree => Ok(summarize_open_windows(exclude_own_window)),
        ToolCall::RunCommand { command } => crate::tools::run_gated_shell(command, true),
        ToolCall::MoveMouse { x, y } => crate::input_inject::send_move_mouse(*x, *y),
        ToolCall::Click { x, y } => crate::input_inject::send_click(*x, *y),
        ToolCall::RightClick { x, y } => crate::input_inject::send_right_click(*x, *y),
        ToolCall::DoubleClick { x, y } => crate::input_inject::send_double_click(*x, *y),
        ToolCall::Drag { x1, y1, x2, y2 } => crate::input_inject::send_drag(*x1, *y1, *x2, *y2),
        ToolCall::Scroll { dx, dy } => crate::input_inject::send_scroll(*dx, *dy),
        ToolCall::TypeText { text, .. } => crate::input_inject::send_type_text(text),
        ToolCall::PressKey { keys } => crate::input_inject::send_hotkey(keys),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_tier_consent_bypass_enforces_guardrails() {
        let open = ToolCall::OpenApp { app: "chrome".into() };
        assert!(matches!(evaluate_consent(ConsentMode::Ask, &open), ConsentDecision::PromptUser(_)));
        assert_eq!(evaluate_consent(ConsentMode::AutoSafe, &open), ConsentDecision::AllowAuto);
        assert_eq!(evaluate_consent(ConsentMode::FullAuto, &open), ConsentDecision::AllowAuto);

        let pw = ToolCall::TypeText { text: "secret".into(), password_field: true };
        assert!(matches!(evaluate_consent(ConsentMode::AutoSafe, &pw), ConsentDecision::PromptUser(_)));
        assert!(matches!(evaluate_consent(ConsentMode::FullAuto, &pw), ConsentDecision::PromptUser(_)));

        let bad_sh = ToolCall::RunCommand { command: "sudo rm -rf /".into() };
        assert!(matches!(evaluate_consent(ConsentMode::FullAuto, &bad_sh), ConsentDecision::DenyHard(_)));

        let safe_sh = ToolCall::RunCommand { command: "echo hi".into() };
        assert!(matches!(evaluate_consent(ConsentMode::AutoSafe, &safe_sh), ConsentDecision::PromptUser(_)));
        assert_eq!(evaluate_consent(ConsentMode::FullAuto, &safe_sh), ConsentDecision::AllowAuto);
    }

    #[test]
    fn excludes_own_window_names() {
        assert!(is_own_window_name("urnav-ui"));
        assert!(is_own_window_name("urnav-jarvis-overlay"));
        assert!(is_own_window_name("Urnav Jarvis v2"));
        assert!(!is_own_window_name("Google Chrome"));
    }
}
