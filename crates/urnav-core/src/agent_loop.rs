//! Urnav Jarvis v3.2 — Real Vision, Multi-Turn Closed-Loop Freefall Agent & Rolling Memory.
//!
//! Loop (`MAX_TURNS = 6`):
//!   Observe (open windows + real JPEG screenshot when visual)
//!   -> Plan (multimodal JSON tool calls via Gemini / OpenRouter / Groq / OpenAI / Ollama)
//!   -> Act (consent-gated execution; auto-releases overlay focus before clicks/keys)
//!   -> Feed ToolResult (or fresh VisionFrame on `capture_screen`) back into the model
//!   -> Verify -> Next step -> Done!

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::brain::router::{ChatTurn, DualBrainRouter};
use crate::config::{ExecutionMode, UrnavConfig};
use crate::tool_schema::{ConsentDecision, ToolCall, evaluate_consent, execute_tool, summarize_open_windows};
use crate::tools::{VisionFrame, capture_vision_frame};

pub const MAX_AGENT_TURNS: usize = 10;
pub const MAX_VISION_WIDTH: u32 = 1024;

#[derive(Debug, Clone)]
pub struct AgentContext {
    pub windows_summary: String,
    pub vision_frame: Option<VisionFrame>,
    pub own_window_excluded: bool,
}

impl AgentContext {
    pub fn compact_prompt_prefix(&self) -> String {
        let mut out = format!(
            "[Desktop context | own_window_excluded={}]\n{}\n",
            self.own_window_excluded, self.windows_summary
        );
        if let Some(ref vf) = self.vision_frame {
            let sx = vf.screen_w as f32 / vf.image_w.max(1) as f32;
            let sy = vf.screen_h as f32 / vf.image_h.max(1) as f32;
            out.push_str(&format!(
                "[Vision attached: image={}x{}, actual_screen={}x{}, click_scale_x={sx:.3}, click_scale_y={sy:.3}]\n\
                 Note: Multiply any (x, y) pixel read from the attached image by click_scale_x/y before calling click(x, y).\n",
                vf.image_w, vf.image_h, vf.screen_w, vf.screen_h
            ));
        }
        out
    }
}

#[derive(Debug, Clone)]
pub enum AgentEvent {
    Step { tag: String, detail: String, ok: bool },
    NeedFocusRelease,
    NeedConsent { tool: ToolCall, reason: String },
}

#[derive(Debug, Clone)]
pub struct AgentOutcome {
    pub text: String,
    pub provider: String,
    pub steps_executed: usize,
    pub total_ms: u64,
    pub saw_vision: bool,
    pub pending_consent: Option<(ToolCall, String)>,
    pub memory_pair: (String, String),
}

const AGENT_SYSTEM_PROMPT: &str = "\
You are Urnav Jarvis v4.1, a blazing-fast, high-accuracy desktop agent with LIVE EYES (screenshots show your real cursor) \
AND REAL SMOOTH HANDS (`move_mouse`, `click`, `right_click`, `double_click`, `drag`, `scroll`, `type_text`, `press_key`, `copy_file`, `send_whatsapp`, `open_url`, `wait`). \
Speed & Accuracy Rules: \
1. WEB & YOUTUBE: Prefer `play_youtube(query)` whenever asked to play a song/video on YouTube (opens & plays the first real video immediately!). Use `open_url` with the exact site/search URL for general browsing. \
2. CLICKING LINKS & VIDEOS ON SCREEN: When asked to click a visible link, result, or video thumbnail, call `capture_screen()` first if no screenshot is attached, carefully read the exact link/thumbnail center coordinates (multiplied by `click_scale_x/y`), call `click(x, y)` to move the cursor and click it, then verify with `capture_screen()` if needed. \
3. BATCH STEPS: Combine sequential safe actions in a single turn whenever possible. \
4. WHATSAPP / FILE ATTACH: `search_files` if path unknown -> `send_whatsapp(recipient, message, file_path)` (uses `wl-copy` file URI + opens WhatsApp Web) -> `wait(2500)` -> `capture_screen()` -> click chat -> `press_key('ctrl+v')` -> `wait(800)` -> `press_key('Return')`. \
5. FILES: Call `search_files` / `list_dir` first, then `open_path` or `copy_file` — never stop after only listing paths. \
6. Never use emojis. Be ultra-crisp and factual.";

/// Returns true whenever the prompt needs live cursor-visible screen pixels
/// (clicking links/buttons/first videos, inspecting errors, dragging, etc.).
pub fn needs_visual_context(prompt: &str) -> bool {
    let low = prompt.to_ascii_lowercase();
    [
        "screen", "see", "look at", "watch", "visible", "monitor", "desktop",
        "what's open", "whats open", "what is open", "what am i", "read my",
        "summarize what", "click", "press the", "button", "where is", "error on",
        "find on", "describe", "check this", "this page", "this window", "this video",
        "drag", "move cursor", "move my cursor", "right click", "double click",
        "first video", "first link", "first result", "open the first", "play the first",
        "click the", "open link", "select the",
    ]
    .iter()
    .any(|kw| low.contains(kw))
}

/// Stage 1 Observe step: gathers open apps summary + optional real downscaled JPEG screenshot.
pub fn observe_context(prompt: &str, exclude_own_window: bool) -> AgentContext {
    let windows_summary = summarize_open_windows(exclude_own_window);
    let vision_frame = if needs_visual_context(prompt) {
        capture_vision_frame(MAX_VISION_WIDTH).ok()
    } else {
        None
    };
    AgentContext {
        windows_summary,
        vision_frame,
        own_window_excluded: exclude_own_window,
    }
}

/// Runs the full **closed-loop multi-turn Vision Freefall Agent**:
/// `Observe -> Plan -> Act -> Feed Result Back -> Verify -> Done` (up to `MAX_AGENT_TURNS`).
pub async fn run_agent_session<F>(
    cfg: &UrnavConfig,
    user_prompt: &str,
    history: &[ChatTurn],
    cancel: Arc<AtomicBool>,
    mut on_event: F,
) -> Result<AgentOutcome, String>
where
    F: FnMut(AgentEvent) + Send,
{
    let router = DualBrainRouter::from_urnav_config(cfg);
    run_agent_with_router(
        cfg,
        &router,
        user_prompt,
        history,
        observe_context(user_prompt, cfg.automation.own_window_exclusion),
        cancel,
        &mut on_event,
    )
    .await
}

pub async fn run_agent_with_router<F>(
    cfg: &UrnavConfig,
    router: &DualBrainRouter,
    user_prompt: &str,
    history: &[ChatTurn],
    ctx: AgentContext,
    cancel: Arc<AtomicBool>,
    on_event: &mut F,
) -> Result<AgentOutcome, String>
where
    F: FnMut(AgentEvent) + Send,
{
    let t_start = Instant::now();
    let saw_vision = ctx.vision_frame.is_some();
    if let Some(ref vf) = ctx.vision_frame {
        on_event(AgentEvent::Step {
            tag: "Eye".into(),
            detail: format!("Live screen {}x{} -> {}x{} JPEG", vf.screen_w, vf.screen_h, vf.image_w, vf.image_h),
            ok: true,
        });
    } else {
        on_event(AgentEvent::Step {
            tag: "Observe".into(),
            detail: "Apps context ready (urnav-jarvis excluded)".into(),
            ok: true,
        });
    }

    let mut turns: Vec<ChatTurn> = history.iter().rev().take(8).rev().cloned().collect();
    let first_text = format!("{}\nUser request: {user_prompt}", ctx.compact_prompt_prefix());
    if let Some(ref vf) = ctx.vision_frame {
        turns.push(ChatTurn::UserVision {
            text: first_text,
            image_jpeg_b64: vf.jpeg_base64.clone(),
        });
    } else {
        turns.push(ChatTurn::UserText(first_text));
    }

    let policy = cfg.automation.consent_mode;
    let exclude = cfg.automation.own_window_exclusion;
    let is_live = cfg.effective_execution_mode() == ExecutionMode::Live;
    let mut steps_executed = 0usize;
    let mut provider_label = "urnav-core".to_string();
    let mut last_text = String::new();

    for turn_idx in 0..MAX_AGENT_TURNS {
        if cancel.load(Ordering::Relaxed) {
            on_event(AgentEvent::Step { tag: "Stop".into(), detail: "Cancelled by user".into(), ok: false });
            return Ok(AgentOutcome {
                text: "Stopped by user.".into(),
                provider: provider_label,
                steps_executed,
                total_ms: t_start.elapsed().as_millis() as u64,
                saw_vision,
                pending_consent: None,
                memory_pair: (user_prompt.to_string(), "Cancelled by user.".into()),
            });
        }

        let reply = router.ask_turns(AGENT_SYSTEM_PROMPT, &turns).await?;
        provider_label = format!(
            "{} · {} ({}ms)",
            reply.provider_label, reply.model, reply.latency_ms
        );
        if !reply.text.trim().is_empty() {
            last_text = reply.text.trim().to_string();
        }

        // Done: model produced final text without calling more tools
        if reply.tool_calls.is_empty() {
            let final_text = if last_text.is_empty() {
                "Task completed.".into()
            } else {
                last_text.clone()
            };
            on_event(AgentEvent::Step {
                tag: if steps_executed > 0 { "Done".into() } else { "Reply".into() },
                detail: if steps_executed > 0 {
                    format!("{steps_executed} step(s) in {}ms", t_start.elapsed().as_millis())
                } else {
                    format!("Answered in {}ms", t_start.elapsed().as_millis())
                },
                ok: true,
            });
            return Ok(AgentOutcome {
                text: final_text.clone(),
                provider: provider_label,
                steps_executed,
                total_ms: t_start.elapsed().as_millis() as u64,
                saw_vision,
                pending_consent: None,
                memory_pair: (user_prompt.to_string(), final_text),
            });
        }

        turns.push(ChatTurn::Assistant {
            text: reply.text.clone(),
            tool_calls: reply.tool_calls.clone(),
            raw_gemini_parts: reply.raw_gemini_parts.clone(),
        });

        let mut released_focus = false;
        let mut pending_fresh_vision: Option<VisionFrame> = None;

        for call in reply.tool_calls {
            if cancel.load(Ordering::Relaxed) {
                return Ok(AgentOutcome {
                    text: "Stopped by user.".into(),
                    provider: provider_label,
                    steps_executed,
                    total_ms: t_start.elapsed().as_millis() as u64,
                    saw_vision,
                    pending_consent: None,
                    memory_pair: (user_prompt.to_string(), "Cancelled by user.".into()),
                });
            }

            match evaluate_consent(policy, &call) {
                ConsentDecision::DenyHard(reason) => {
                    on_event(AgentEvent::Step { tag: "Gate".into(), detail: reason.clone(), ok: false });
                    return Ok(AgentOutcome {
                        text: reason.clone(),
                        provider: "freefall-gate".into(),
                        steps_executed,
                        total_ms: t_start.elapsed().as_millis() as u64,
                        saw_vision,
                        pending_consent: None,
                        memory_pair: (user_prompt.to_string(), reason),
                    });
                }
                ConsentDecision::PromptUser(reason) => {
                    on_event(AgentEvent::Step {
                        tag: "Gate".into(),
                        detail: format!("Confirm {}", call.preview()),
                        ok: true,
                    });
                    on_event(AgentEvent::NeedConsent {
                        tool: call.clone(),
                        reason: reason.clone(),
                    });
                    let msg = format!("Awaiting confirmation for {}", call.preview());
                    return Ok(AgentOutcome {
                        text: msg.clone(),
                        provider: provider_label,
                        steps_executed,
                        total_ms: t_start.elapsed().as_millis() as u64,
                        saw_vision,
                        pending_consent: Some((call, reason)),
                        memory_pair: (user_prompt.to_string(), msg),
                    });
                }
                ConsentDecision::AllowAuto => {
                    if !is_live {
                        let out = format!("DRY-RUN skipped {}", call.preview());
                        on_event(AgentEvent::Step { tag: "Dry-Run".into(), detail: call.preview(), ok: true });
                        turns.push(ChatTurn::ToolResult { tool_name: call.name().into(), result: out });
                        steps_executed += 1;
                        continue;
                    }

                    // Release overlay focus cleanly before OS mouse/keyboard actions
                    if call.requires_focus_release() && !released_focus {
                        on_event(AgentEvent::NeedFocusRelease);
                        tokio::time::sleep(std::time::Duration::from_millis(75)).await;
                        released_focus = true;
                    }

                    // Fresh vision frame when model explicitly asks to capture_screen
                    if matches!(call, ToolCall::CaptureScreen) {
                        match capture_vision_frame(MAX_VISION_WIDTH) {
                            Ok(vf) => {
                                steps_executed += 1;
                                on_event(AgentEvent::Step {
                                    tag: "Eye".into(),
                                    detail: format!("Refreshed {}x{} screen frame", vf.image_w, vf.image_h),
                                    ok: true,
                                });
                                turns.push(ChatTurn::ToolResult {
                                    tool_name: call.name().into(),
                                    result: format!("Captured fresh frame {}x{} (screen {}x{}).", vf.image_w, vf.image_h, vf.screen_w, vf.screen_h),
                                });
                                pending_fresh_vision = Some(vf);
                            }
                            Err(e) => {
                                on_event(AgentEvent::Step { tag: "Eye Err".into(), detail: e.clone(), ok: false });
                                turns.push(ChatTurn::ToolResult { tool_name: call.name().into(), result: format!("Error: {e}") });
                            }
                        }
                        continue;
                    }

                    match execute_tool(&call, exclude) {
                        Ok(res) => {
                            steps_executed += 1;
                            let snippet: String = res.replace('\n', " | ").chars().take(72).collect();
                            on_event(AgentEvent::Step {
                                tag: format!("Step {}", turn_idx + 1),
                                detail: format!("{} -> {snippet}", call.name()),
                                ok: true,
                            });
                            turns.push(ChatTurn::ToolResult {
                                tool_name: call.name().into(),
                                result: res.chars().take(1800).collect(),
                            });
                        }
                        Err(err) => {
                            on_event(AgentEvent::Step {
                                tag: "Tool Err".into(),
                                detail: format!("{}: {err}", call.name()),
                                ok: false,
                            });
                            turns.push(ChatTurn::ToolResult {
                                tool_name: call.name().into(),
                                result: format!("Error: {err}"),
                            });
                        }
                    }
                }
            }
        }

        if let Some(vf) = pending_fresh_vision {
            turns.push(ChatTurn::UserVision {
                text: "Here is the updated screenshot after your action. Verify and continue if needed.".into(),
                image_jpeg_b64: vf.jpeg_base64,
            });
        }
    }

    let summary = if last_text.is_empty() {
        format!("Completed {steps_executed} step(s) (max turns reached).")
    } else {
        last_text
    };
    Ok(AgentOutcome {
        text: summary.clone(),
        provider: provider_label,
        steps_executed,
        total_ms: t_start.elapsed().as_millis() as u64,
        saw_vision,
        pending_consent: None,
        memory_pair: (user_prompt.to_string(), summary),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::router::{BoxFuture, BrainProvider, HealthStatus};
    use crate::config::BrainStrategy;
    use std::sync::Mutex;

    type ReplyResult = Result<(String, Vec<ToolCall>), String>;

    struct ScriptedBrain {
        replies: Mutex<Vec<ReplyResult>>,
    }

    impl BrainProvider for ScriptedBrain {
        fn id(&self) -> &'static str { "mock-vision" }
        fn model(&self) -> &str { "gemini-test" }
        fn is_local(&self) -> bool { false }
        fn complete<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
            Box::pin(async { Err("unused".into()) })
        }
        fn complete_turns<'a>(&'a self, _: &'a str, _: &'a [ChatTurn]) -> BoxFuture<'a, Result<(String, Vec<ToolCall>), String>> {
            let next = self.replies.lock().unwrap().remove(0);
            Box::pin(async move { next })
        }
        fn health(&self) -> BoxFuture<'_, HealthStatus> {
            Box::pin(async { HealthStatus { ok: true, label: "mock".into(), detail: "ok".into(), latency_ms: Some(1) } })
        }
    }

    #[test]
    fn visual_context_trigger_catches_eyes_and_desktop_queries() {
        assert!(needs_visual_context("summarize what's on my screen"));
        assert!(needs_visual_context("click the play button"));
        assert!(needs_visual_context("look at this error on my desktop"));
        assert!(needs_visual_context("play the first video"));
        assert!(needs_visual_context("click the first link"));
        assert!(!needs_visual_context("explain rust borrow checker"));
        assert!(!needs_visual_context("write a haiku"));
    }

    #[tokio::test]
    async fn closed_loop_agent_chains_search_then_reply() {
        let brain = ScriptedBrain {
            replies: Mutex::new(vec![
                Ok((
                    "Searching wallpapers...".into(),
                    vec![ToolCall::SearchFiles {
                        query: "nonexistent_urnav_xyz_test".into(),
                        folder_hint: None,
                    }],
                )),
                Ok(("I checked your folders and found no matching file.".into(), Vec::new())),
            ]),
        };
        let router = DualBrainRouter::with_providers(
            BrainStrategy::CloudOnly,
            Box::new(ScriptedBrain { replies: Mutex::new(vec![]) }),
            Box::new(brain),
        );
        let cfg = UrnavConfig::default();
        let ctx = AgentContext {
            windows_summary: "Active apps: kitty".into(),
            vision_frame: Some(VisionFrame {
                jpeg_base64: "AAAA".into(),
                screen_w: 1920,
                screen_h: 1080,
                image_w: 1280,
                image_h: 720,
                saved_path: None,
            }),
            own_window_excluded: true,
        };
        let mut events = Vec::new();
        let out = run_agent_with_router(
            &cfg,
            &router,
            "look at my screen and find wallpaper",
            &[],
            ctx,
            Arc::new(AtomicBool::new(false)),
            &mut |e| events.push(e),
        )
        .await
        .unwrap();
        assert!(out.saw_vision);
        assert_eq!(out.steps_executed, 1);
        assert!(out.text.contains("no matching file"));
        assert!(events.len() >= 3);
    }
}
