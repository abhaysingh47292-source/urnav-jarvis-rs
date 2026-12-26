//! Central UI state model for Urnav Jarvis v2.3:
//! - In-app Settings drawer (`HubTab::Settings`) + standalone launcher fallback
//! - Live Action Feed for Tier-0 bypass, Freefall gate, and Cloud tool execution
//! - Async `file://` + `https://` MPRIS artwork loader + smooth spinning vinyl physics
//! - Animated Stats gauges + 60s rolling telemetry + Top 3 processes
//! - Living Nirvara Clock with live 1-second tick, day-progress arc, and quote cycling

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::Color32;
use urnav_core::brain::router::{DualBrainRouter, test_provider_live};
use urnav_core::config::{BrainStrategy, CloudProvider, ExecutionMode, UrnavConfig};
use urnav_core::env_loader;
use urnav_core::intent_bypass::{self, BypassAction};
use urnav_core::tool_schema::{ConsentDecision, ToolCall, evaluate_consent, execute_tool};
use urnav_core::tools::telemetry::TelemetryCollector;
use urnav_core::tools::{
    ClipboardHistory, MediaStatus, decode_data_url_bytes, fetch_artwork_bytes,
    percent_decode_path, title_seed_accent,
};
use urnav_core::voice::AudioSpectrumAnalyzer;

use crate::motion::{IslandMotion, MarqueeState, Spring, SpringParams};
use crate::shapes::metrics;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandShellState {
    Collapsed,
    CompactLive,
    Expanded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubTab {
    Home,
    Music,
    Clock,
    Weather,
    Stats,
    Timer,
    Clipboard,
    Tools,
    Settings,
}

impl HubTab {
    /// Visible top tab bar items (`Settings` is opened by the top-right gear icon).
    pub const ALL: [HubTab; 8] = [
        Self::Home,
        Self::Music,
        Self::Clock,
        Self::Weather,
        Self::Stats,
        Self::Timer,
        Self::Clipboard,
        Self::Tools,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Music => "Music",
            Self::Clock => "Clock",
            Self::Weather => "Weather",
            Self::Stats => "Stats",
            Self::Timer => "Timer",
            Self::Clipboard => "Clip",
            Self::Tools => "Tools",
            Self::Settings => "Settings",
        }
    }

    pub fn target_height(self, configured_h: f32) -> f32 {
        let base = match self {
            Self::Home => 286.0,
            Self::Music => 274.0,
            Self::Clock => 276.0,
            Self::Weather => 278.0,
            Self::Stats => 318.0,
            Self::Timer => metrics::OPEN_TIMER_H,
            Self::Clipboard => metrics::OPEN_CLIPBOARD_H,
            Self::Tools => metrics::OPEN_TOOLS_H,
            Self::Settings => 388.0,
        };
        if self == Self::Settings {
            base
        } else {
            base.max(configured_h)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Brain,
    Execution,
    BarWindow,
    Appearance,
}

impl SettingsSection {
    pub const ALL: [Self; 4] = [
        Self::Brain,
        Self::Execution,
        Self::BarWindow,
        Self::Appearance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Brain => "API & Brain",
            Self::Execution => "Execution",
            Self::BarWindow => "Bar & Window",
            Self::Appearance => "Appearance",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSubTab {
    Notes,
    Terminal,
    ColorPicker,
    Shelf,
}

impl ToolSubTab {
    pub const ALL: [ToolSubTab; 4] = [Self::Notes, Self::Terminal, Self::ColorPicker, Self::Shelf];
    pub fn label(self) -> &'static str {
        match self {
            Self::Notes => "Notes",
            Self::Terminal => "Terminal",
            Self::ColorPicker => "Colors",
            Self::Shelf => "Shelf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsdKind {
    CircularVolume,
    VerticalBrightness,
    SegmentedFocus,
}

#[derive(Debug, Clone)]
pub struct OsdBanner {
    pub kind: OsdKind,
    pub label: String,
    pub value: f32,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct ActionFeedItem {
    pub tag: String,
    pub detail: String,
    pub ok: bool,
}

#[derive(Debug, Clone)]
pub struct ConsentCapsule {
    pub confirm_id: String,
    pub title: String,
    pub detail: String,
    pub risk_badge: String,
    pub command_preview: String,
    pub pending_tool: Option<ToolCall>,
    pub created_at: Instant,
    pub timeout_secs: f32,
}

#[derive(Debug, Clone)]
pub struct NoteItem {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub color: Color32,
}

#[derive(Debug, Clone)]
pub struct TimerPreset {
    pub name: &'static str,
    pub minutes: u32,
    pub color: Color32,
}

#[derive(Debug, Clone)]
pub struct TimerState {
    pub active_name: String,
    pub selected_minutes: f32,
    pub total_secs: f32,
    pub remaining_secs: f32,
    pub running: bool,
    pub last_tick: Instant,
}

impl Default for TimerState {
    fn default() -> Self {
        Self {
            active_name: "Deep Work".into(),
            selected_minutes: 25.0,
            total_secs: 25.0 * 60.0,
            remaining_secs: 25.0 * 60.0,
            running: false,
            last_tick: Instant::now(),
        }
    }
}

impl TimerState {
    pub fn presets() -> [TimerPreset; 3] {
        [
            TimerPreset { name: "Focus", minutes: 25, color: Color32::from_rgb(255, 107, 0) },
            TimerPreset { name: "Break", minutes: 5, color: Color32::from_rgb(51, 199, 89) },
            TimerPreset { name: "Deep Work", minutes: 45, color: Color32::from_rgb(168, 122, 230) },
        ]
    }

    pub fn progress(&self) -> f32 {
        if self.total_secs <= 0.01 {
            return 0.0;
        }
        (1.0 - self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
    }

    pub fn formatted(&self) -> String {
        let secs = self.remaining_secs.max(0.0).ceil() as u64;
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    pub fn start_minutes(&mut self, name: impl Into<String>, minutes: f32) {
        let m = minutes.clamp(1.0, 90.0);
        self.active_name = name.into();
        self.selected_minutes = m;
        self.total_secs = m * 60.0;
        self.remaining_secs = self.total_secs;
        self.running = true;
        self.last_tick = Instant::now();
    }

    pub fn tick(&mut self) -> bool {
        if !self.running {
            self.last_tick = Instant::now();
            return false;
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(1.0);
        self.last_tick = now;
        self.remaining_secs = (self.remaining_secs - dt).max(0.0);
        if self.remaining_secs <= 0.0 {
            self.running = false;
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct ShelfItem {
    pub title: String,
    pub subtitle: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UiNotification {
    pub text: String,
    pub is_error: bool,
}

pub enum AsyncResult {
    BrainReply {
        text: String,
        provider: String,
        latency_ms: u64,
        tool_calls: Vec<ToolCall>,
    },
    BrainError(String),
    Health {
        local: String,
        cloud: String,
    },
    SettingsTest {
        ok: bool,
        detail: String,
    },
    MediaSnapshot(MediaStatus),
    ArtworkLoaded {
        url: String,
        rgba: Vec<u8>,
        width: usize,
        height: usize,
        rgb: [u8; 3],
    },
    ArtworkFailed {
        url: String,
    },
    ActionCompleted {
        tag: String,
        detail: String,
        ok: bool,
    },
    OllamaPullUpdate {
        line: String,
        done: bool,
        ok: bool,
    },
    WeatherLoaded(urnav_core::tools::weather::WeatherSnapshot),
    WeatherError(String),
    AgentEvent(urnav_core::agent_loop::AgentEvent),
    AgentDone(urnav_core::agent_loop::AgentOutcome),
}

#[derive(Debug, Clone)]
pub enum DelayedActionKind {
    BypassHotkey { label: String, combo: String },
    Tool { call: ToolCall, exclude_own: bool },
}

#[derive(Debug, Clone)]
pub struct PendingDelayedAction {
    pub fire_at: Instant,
    pub kind: DelayedActionKind,
}

pub struct IslandApp {
    pub config: UrnavConfig,
    pub config_path: PathBuf,
    pub shell: IslandShellState,
    pub tab: HubTab,
    pub settings_section: SettingsSection,
    pub settings_status: String,
    pub settings_test_result: Option<(bool, String)>,
    pub settings_testing: bool,
    pub ollama_pull_status: Option<(bool, String)>,
    pub ollama_pulling: bool,
    pub tool_tab: ToolSubTab,
    pub motion: IslandMotion,
    pub marquee: MarqueeState,
    pub is_hovered: bool,
    pub input_focused: bool,
    pub hover_enter_at: Option<Instant>,
    pub hover_leave_at: Option<Instant>,
    pub last_state_switch: Instant,
    pub pinned_open: bool,
    pub command_input: String,
    pub assistant_status: String,
    pub response_text: String,
    pub response_provider: String,
    pub action_feed: VecDeque<ActionFeedItem>,
    pub chat_memory: VecDeque<urnav_core::brain::router::ChatTurn>,
    pub agent_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub brain_busy: bool,
    pub brain_url_label: String,
    pub port_notice: Option<String>,
    pub privacy_mic: bool,
    pub privacy_cam: bool,
    pub privacy_capture: bool,
    pub live_activity_title: String,
    pub spectrum: AudioSpectrumAnalyzer,
    pub telemetry: TelemetryCollector,
    pub last_telemetry: Instant,
    pub cpu_gauge: Spring,
    pub ram_gauge: Spring,
    pub gpu_gauge: Spring,
    pub clipboard: ClipboardHistory,
    pub clipboard_query: String,
    pub clipboard_filter: usize,
    pub media: MediaStatus,
    pub artwork_key: Option<String>,
    pub artwork_fetching: bool,
    pub artwork_tex: Option<egui::TextureHandle>,
    pub artwork_cache: HashMap<String, (egui::TextureHandle, [u8; 3])>,
    pub artwork_pending_ci: Option<(egui::ColorImage, [u8; 3])>,
    pub artwork_rgb: [u8; 3],
    pub pending_actions: Vec<PendingDelayedAction>,
    pub vinyl_angle: f32,
    pub vinyl_vel: f32,
    pub last_media_poll: Instant,
    pub quote_index: usize,
    pub clock_last_h: u32,
    pub clock_last_m: u32,
    pub clock_last_s: u32,
    pub clock_prev_h: u32,
    pub clock_prev_m: u32,
    pub clock_prev_s: u32,
    pub clock_roll_h: Spring,
    pub clock_roll_m: Spring,
    pub clock_roll_s: Spring,
    pub weather: urnav_core::tools::weather::WeatherSnapshot,
    pub weather_particles: crate::weather_particles::WeatherParticleSystem,
    pub weather_error: Option<String>,
    pub last_weather_fetch: Option<Instant>,
    pub weather_fetching: bool,
    pub timer: TimerState,
    pub notes: Vec<NoteItem>,
    pub active_note_idx: usize,
    pub terminal_input: String,
    pub terminal_lines: Vec<(String, bool)>,
    pub color_swatches: Vec<[u8; 3]>,
    pub selected_swatch: usize,
    pub shelf_items: Vec<ShelfItem>,
    pub consent: Option<ConsentCapsule>,
    pub osd: Option<OsdBanner>,
    pub toast: Option<(UiNotification, Instant)>,
    pub local_health: String,
    pub cloud_health: String,
    pub always_allowed_tools: Vec<String>,
    pub request_focus_input: bool,
    pub request_open_config: bool,
    pub wallpaper_watcher: crate::wallpaper::WallpaperWatcher,
    pub start_time: Instant,
    pub elapsed: f32,
    async_tx: crossbeam_channel::Sender<AsyncResult>,
    async_rx: crossbeam_channel::Receiver<AsyncResult>,
    runtime: tokio::runtime::Runtime,
}

impl IslandApp {
    pub fn new(config: UrnavConfig) -> Self {
        let (closed_w, top_r, bot_r) = match config.appearance.island_style {
            urnav_core::config::IslandStyle::Notch => (
                metrics::CLOSED_NOTCH_W,
                metrics::EAR_CLOSED_TOP_R,
                metrics::EAR_CLOSED_BOT_R,
            ),
            urnav_core::config::IslandStyle::Pill => (
                metrics::CLOSED_PILL_W,
                metrics::PILL_CLOSED_R,
                metrics::PILL_CLOSED_R,
            ),
        };
        let mut clipboard = ClipboardHistory::new(config.tools.max_clipboard_items);
        clipboard.push("cargo test --workspace");
        clipboard.push("open kitty");
        clipboard.push("timer 5m");
        clipboard.push("Urnav Jarvis v2.3 — Live Brain · Vinyl Music · Nirvara Clock");

        let (async_tx, async_rx) = crossbeam_channel::unbounded();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");

        let mut motion = IslandMotion::new(closed_w, metrics::CLOSED_H, top_r, bot_r);
        motion.trigger_hello();
        let media = urnav_core::tools::query_media_status();
        let artwork_rgb = title_seed_accent(&media.title);
        let exec_label = config.effective_execution_mode().label();
        let pinned_open = config.appearance.pinned_open;
        let telemetry = TelemetryCollector::new();
        let cpu_g = Spring::new(telemetry.snapshot.cpu_percent / 100.0, SpringParams::HUD_CIRCULAR);
        let ram_g = Spring::new(telemetry.snapshot.ram_percent / 100.0, SpringParams::HUD_CIRCULAR);
        let gpu_g = Spring::new(telemetry.snapshot.gpu_percent / 100.0, SpringParams::HUD_CIRCULAR);

        let mut action_feed = VecDeque::with_capacity(6);
        action_feed.push_back(ActionFeedItem {
            tag: "Ready".into(),
            detail: format!("{exec_label} mode · Tier-0 instant bypass armed"),
            ok: true,
        });

        let config_path = UrnavConfig::default_path();

        Self {
            brain_url_label: config.resolve_ws_url(config.automation.ws_port),
            config,
            config_path,
            shell: if pinned_open { IslandShellState::Expanded } else { IslandShellState::Collapsed },
            tab: HubTab::Home,
            settings_section: SettingsSection::Brain,
            settings_status: "Synced with config.toml".into(),
            settings_test_result: None,
            settings_testing: false,
            ollama_pull_status: None,
            ollama_pulling: false,
            tool_tab: ToolSubTab::Notes,
            motion,
            marquee: MarqueeState::default(),
            is_hovered: false,
            input_focused: false,
            hover_enter_at: None,
            hover_leave_at: None,
            last_state_switch: Instant::now() - Duration::from_secs(1),
            pinned_open,
            command_input: String::new(),
            assistant_status: format!("Ready · {exec_label}"),
            response_text: "Ready. Try 'open kitty', 'open firefox', 'volume 50', 'timer 5m', or ask Gemini anything.".into(),
            response_provider: "tier0 + urnav-core".into(),
            action_feed,
            chat_memory: VecDeque::with_capacity(12),
            agent_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            brain_busy: false,
            port_notice: None,
            privacy_mic: false,
            privacy_cam: false,
            privacy_capture: false,
            live_activity_title: format!("Urnav {exec_label} · Tier-0 Ready"),
            spectrum: AudioSpectrumAnalyzer::new(),
            telemetry,
            last_telemetry: Instant::now(),
            cpu_gauge: cpu_g,
            ram_gauge: ram_g,
            gpu_gauge: gpu_g,
            clipboard,
            clipboard_query: String::new(),
            clipboard_filter: 0,
            media,
            artwork_key: None,
            artwork_fetching: false,
            artwork_tex: None,
            artwork_cache: HashMap::new(),
            artwork_pending_ci: None,
            artwork_rgb,
            pending_actions: Vec::new(),
            vinyl_angle: 0.0,
            vinyl_vel: 0.0,
            last_media_poll: Instant::now(),
            quote_index: 0,
            clock_last_h: 0,
            clock_last_m: 0,
            clock_last_s: 0,
            clock_prev_h: 0,
            clock_prev_m: 0,
            clock_prev_s: 0,
            clock_roll_h: Spring::new(1.0, SpringParams::TAB_INDICATOR),
            clock_roll_m: Spring::new(1.0, SpringParams::TAB_INDICATOR),
            clock_roll_s: Spring::new(1.0, SpringParams::TAB_INDICATOR),
            weather: urnav_core::tools::weather::WeatherSnapshot::default(),
            weather_particles: crate::weather_particles::WeatherParticleSystem::new(),
            weather_error: None,
            last_weather_fetch: None,
            weather_fetching: false,
            timer: TimerState::default(),
            notes: vec![
                NoteItem {
                    id: 1,
                    title: "Tier-0 Bypass Commands".into(),
                    body: "open <app>, volume <0-100>, play/pause/next/prev, timer 5m, music, clock, screenshot.".into(),
                    color: Color32::from_rgb(255, 107, 0),
                },
                NoteItem {
                    id: 2,
                    title: "Consent Bypass Policy".into(),
                    body: "AutoSafe runs non-destructive tools immediately; FullAuto still guards passwords & destructive shells.".into(),
                    color: Color32::from_rgb(71, 148, 255),
                },
                NoteItem {
                    id: 3,
                    title: "Cloud Keys".into(),
                    body: "Priority: config.toml > .env > OS env. Auto-detects AQ./AIza (Gemini), sk-or- (OpenRouter), sk-ant- (Anthropic), sk- (OpenAI).".into(),
                    color: Color32::from_rgb(168, 122, 230),
                },
            ],
            active_note_idx: 0,
            terminal_input: String::new(),
            terminal_lines: vec![
                ("urnav-gate ready · Freefall deny rules active".into(), false),
                ("$ Try `echo ok` or test `sudo rm -rf /`".into(), false),
            ],
            color_swatches: vec![
                [255, 107, 0], [255, 160, 64], [71, 148, 255], [51, 199, 89],
                [168, 122, 230], [242, 92, 76], [237, 191, 51], [92, 184, 158],
                [5, 6, 8], [20, 26, 36], [243, 236, 225], [245, 247, 250],
            ],
            selected_swatch: 0,
            shelf_items: vec![
                ShelfItem { title: "ARCHITECTURE.md".into(), subtitle: "Workspace blueprint".into(), path: Some("ARCHITECTURE.md".into()) },
                ShelfItem { title: "DESIGN_SYSTEM.md".into(), subtitle: "Atoll tokens".into(), path: Some("DESIGN_SYSTEM.md".into()) },
                ShelfItem { title: "config.toml".into(), subtitle: "Shared settings".into(), path: Some(UrnavConfig::default_path().to_string_lossy().into_owned()) },
            ],
            consent: None,
            osd: None,
            toast: None,
            local_health: "Ollama · probing".into(),
            cloud_health: "Cloud · checking".into(),
            always_allowed_tools: Vec::new(),
            request_focus_input: false,
            request_open_config: false,
            wallpaper_watcher: crate::wallpaper::WallpaperWatcher::new(),
            start_time: Instant::now(),
            elapsed: 0.0,
            async_tx,
            async_rx,
            runtime,
        }
    }

    pub fn push_action(&mut self, tag: impl Into<String>, detail: impl Into<String>, ok: bool) {
        if self.action_feed.len() >= 5 {
            self.action_feed.pop_front();
        }
        self.action_feed.push_back(ActionFeedItem {
            tag: tag.into(),
            detail: detail.into(),
            ok,
        });
        self.motion.feed_pop_y.snap(12.0);
        self.motion.feed_pop_y.set_target(0.0, SpringParams::CONSENT_POP);
    }

    pub fn is_live(&self) -> bool {
        self.config.effective_execution_mode() == ExecutionMode::Live
    }

    pub fn exec_mode_label(&self) -> &'static str {
        self.config.effective_execution_mode().label()
    }

    pub fn next_quote(&mut self) {
        self.quote_index = self.quote_index.wrapping_add(1);
    }

    pub fn toggle_in_app_settings(&mut self) {
        if self.shell == IslandShellState::Expanded && self.tab == HubTab::Settings {
            self.select_tab(HubTab::Home);
        } else {
            self.shell = IslandShellState::Expanded;
            self.select_tab(HubTab::Settings);
            self.set_shell_state(IslandShellState::Expanded);
        }
    }

    pub fn save_settings_atomic(&mut self) {
        match self.config.save_atomic(&self.config_path) {
            Ok(()) => {
                self.pinned_open = self.config.appearance.pinned_open;
                self.brain_url_label = self.config.resolve_ws_url(self.config.automation.ws_port);
                self.settings_status = "Saved & applied live".into();
                self.set_shell_state(self.shell);
                self.show_toast("Settings saved & hot-reloaded", false);
                self.push_action("Config", "Saved config.toml live", true);
                self.run_health_probe();
            }
            Err(e) => {
                self.settings_status = format!("Save failed: {e}");
                self.show_toast(self.settings_status.clone(), true);
            }
        }
    }

    pub fn paste_api_key_in_app(&mut self) {
        if let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(text) = cb.get_text()
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                if let Some(detected) = env_loader::detect_provider_from_key(trimmed) {
                    self.config.brain.cloud_provider = detected;
                    self.settings_status = format!("Auto-detected {} key (masked)", detected.label());
                } else {
                    self.settings_status = "Pasted key (masked)".into();
                }
                let p = self.config.brain.cloud_provider;
                *self.config.brain.stored_key_mut(p) = trimmed.to_string();
                self.show_toast(self.settings_status.clone(), false);
            }
        } else {
            self.settings_status = "Clipboard read unavailable".into();
        }
    }

    pub fn start_ollama_pull(&mut self, model: &str) {
        if self.ollama_pulling {
            return;
        }
        self.config.brain.ollama_model = model.to_string();
        self.ollama_pulling = true;
        self.ollama_pull_status = Some((true, format!("Checking Ollama for {model}...")));
        let tx = self.async_tx.clone();
        urnav_core::brain::router::spawn_ollama_pull(model.to_string(), move |line, done, ok| {
            let _ = tx.send(AsyncResult::OllamaPullUpdate { line, done, ok });
        });
    }

    pub fn run_settings_live_test(&mut self) {
        if self.settings_testing {
            return;
        }
        self.settings_testing = true;
        self.settings_test_result = Some((true, "Testing live endpoint...".into()));
        let cfg = self.config.clone();
        let p = cfg.brain.cloud_provider;
        let tx = self.async_tx.clone();
        self.runtime.spawn(async move {
            let res = test_provider_live(p, &cfg).await;
            let _ = tx.send(AsyncResult::SettingsTest { ok: res.ok, detail: res.detail });
        });
    }

    pub fn set_shell_state(&mut self, next: IslandShellState) {
        if self.shell != next {
            self.last_state_switch = Instant::now();
            self.hover_enter_at = None;
            self.hover_leave_at = None;
        }
        self.shell = next;
        let is_pill = matches!(self.config.appearance.island_style, urnav_core::config::IslandStyle::Pill);
        let extra_consent = if self.consent.is_some() && next == IslandShellState::Expanded {
            metrics::OPEN_CONSENT_EXTRA_H
        } else {
            0.0
        };
        let open_r = self.config.appearance.corner_radius_pt.clamp(10.0, 32.0);
        match next {
            IslandShellState::Collapsed => {
                let w = if self.config.appearance.auto_hide && !self.is_hovered {
                    96.0
                } else if is_pill {
                    metrics::CLOSED_PILL_W
                } else {
                    metrics::CLOSED_NOTCH_W
                };
                let h = if self.config.appearance.auto_hide && !self.is_hovered {
                    10.0
                } else {
                    metrics::CLOSED_H
                };
                let top_r = if is_pill { metrics::PILL_CLOSED_R } else { metrics::EAR_CLOSED_TOP_R };
                let bot_r = if is_pill { metrics::PILL_CLOSED_R } else { metrics::EAR_CLOSED_BOT_R };
                self.motion.width.set_target(w, SpringParams::NOTCH_CLOSE);
                self.motion.height.set_target(h, SpringParams::NOTCH_CLOSE);
                self.motion.top_radius.set_target(top_r, SpringParams::NOTCH_CLOSE);
                self.motion.bottom_radius.set_target(bot_r, SpringParams::NOTCH_CLOSE);
                self.motion.drop_progress.set_target(1.0, SpringParams::DROP_DISMISS);
                self.motion.content_opacity.set_target(0.0, SpringParams::LIVE_ACTIVITY_IN);
            }
            IslandShellState::CompactLive => {
                let top_r = if is_pill { metrics::PILL_CLOSED_R } else { metrics::EAR_CLOSED_TOP_R };
                let bot_r = if is_pill { metrics::PILL_CLOSED_R } else { metrics::EAR_CLOSED_BOT_R };
                self.motion.width.set_target(metrics::COMPACT_LIVE_W, SpringParams::LIVE_ACTIVITY_IN);
                self.motion.height.set_target(metrics::CLOSED_H + 6.0, SpringParams::LIVE_ACTIVITY_IN);
                self.motion.top_radius.set_target(top_r, SpringParams::LIVE_ACTIVITY_IN);
                self.motion.bottom_radius.set_target(bot_r, SpringParams::LIVE_ACTIVITY_IN);
                self.motion.drop_progress.set_target(1.0, SpringParams::DROP_REVEAL);
                self.motion.content_opacity.set_target(1.0, SpringParams::LIVE_ACTIVITY_IN);
            }
            IslandShellState::Expanded => {
                let top_r = if is_pill { open_r } else { metrics::EAR_OPEN_TOP_R };
                let min_w = if self.tab == HubTab::Settings { 704.0 } else { 580.0 };
                let w = self.config.appearance.bar_width_pt.clamp(min_w, 840.0);
                let h = self.tab.target_height(self.config.appearance.bar_height_pt.clamp(220.0, 390.0)) + extra_consent;
                self.motion.width.set_target(w, SpringParams::NOTCH_OPEN);
                self.motion.height.set_target(h, SpringParams::NOTCH_OPEN);
                self.motion.top_radius.set_target(top_r, SpringParams::NOTCH_OPEN);
                self.motion.bottom_radius.set_target(open_r, SpringParams::NOTCH_OPEN);
                self.motion.drop_progress.set_target(1.0, SpringParams::DROP_REVEAL);
                self.motion.content_opacity.set_target(1.0, SpringParams::LIVE_ACTIVITY_IN);
            }
        }
    }

    pub fn select_tab(&mut self, tab: HubTab) {
        let old_idx = HubTab::ALL.iter().position(|x| *x == self.tab).unwrap_or(0) as i32;
        let new_idx = HubTab::ALL.iter().position(|x| *x == tab).unwrap_or(0) as i32;
        if tab != self.tab {
            let dir = if new_idx >= old_idx { 1.0 } else { -1.0 };
            self.motion.tab_content_offset_x.snap(dir * 26.0);
            self.motion.tab_content_offset_x.set_target(0.0, SpringParams::TAB_INDICATOR);
            self.motion.tab_content_opacity.snap(0.22);
            self.motion.tab_content_opacity.set_target(1.0, SpringParams::LIVE_ACTIVITY_IN);
        }
        self.tab = tab;
        if self.shell == IslandShellState::Expanded {
            let extra = if self.consent.is_some() { metrics::OPEN_CONSENT_EXTRA_H } else { 0.0 };
            let min_w = if tab == HubTab::Settings { 704.0 } else { 580.0 };
            let w = self.config.appearance.bar_width_pt.clamp(min_w, 840.0);
            let h = tab.target_height(self.config.appearance.bar_height_pt.clamp(220.0, 390.0)) + extra;
            self.motion.width.set_target(w, SpringParams::NOTCH_OPEN);
            self.motion.height.set_target(h, SpringParams::NOTCH_OPEN);
        }
        if tab == HubTab::Music {
            self.refresh_media_soon();
        } else if tab == HubTab::Weather {
            let stale = self
                .last_weather_fetch
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(15 * 60));
            if stale {
                self.fetch_weather_now();
            }
        } else if tab == HubTab::Stats {
            self.telemetry.sample();
            self.cpu_gauge.to(self.telemetry.snapshot.cpu_percent / 100.0);
            self.ram_gauge.to(self.telemetry.snapshot.ram_percent / 100.0);
            self.gpu_gauge.to(self.telemetry.snapshot.gpu_percent / 100.0);
            self.last_telemetry = Instant::now();
        }
    }

    pub fn trigger_consent_capsule(
        &mut self,
        title: impl Into<String>,
        detail: impl Into<String>,
        risk_badge: impl Into<String>,
        command_preview: impl Into<String>,
    ) {
        self.trigger_consent_with_tool(title, detail, risk_badge, command_preview, None);
    }

    pub fn trigger_consent_with_tool(
        &mut self,
        title: impl Into<String>,
        detail: impl Into<String>,
        risk_badge: impl Into<String>,
        command_preview: impl Into<String>,
        pending_tool: Option<ToolCall>,
    ) {
        self.consent = Some(ConsentCapsule {
            confirm_id: format!("cfm_{}", self.elapsed as u64),
            title: title.into(),
            detail: detail.into(),
            risk_badge: risk_badge.into(),
            command_preview: command_preview.into(),
            pending_tool,
            created_at: Instant::now(),
            timeout_secs: 30.0,
        });
        self.motion.consent_pop.set_target(1.0, SpringParams::CONSENT_POP);
        self.set_shell_state(IslandShellState::Expanded);
    }

    pub fn resolve_consent(&mut self, decision: &str) {
        if let Some(c) = self.consent.take() {
            match decision {
                "always" | "once" => {
                    if decision == "always" {
                        self.always_allowed_tools.push(c.title.clone());
                    }
                    if let Some(call) = c.pending_tool {
                        if self.is_live() {
                            if call.requires_focus_release() {
                                self.schedule_delayed_tool(call, self.config.automation.own_window_exclusion);
                            } else {
                                match execute_tool(&call, self.config.automation.own_window_exclusion) {
                                    Ok(out) => {
                                        self.response_text = out.clone();
                                        self.push_action("Executed", out.clone(), true);
                                        self.show_toast(out, false);
                                        self.assistant_status = format!("Executed · {}", self.exec_mode_label());
                                    }
                                    Err(err) => {
                                        self.response_text = err.clone();
                                        self.push_action("Tool Err", err.clone(), false);
                                        self.show_toast(err, true);
                                        self.assistant_status = "Tool Error".into();
                                    }
                                }
                            }
                        } else {
                            self.push_action("Dry-Run", call.preview(), true);
                            self.show_toast(format!("Dry-run approved: {}", call.preview()), false);
                            self.assistant_status = "Approved (DRY-RUN)".into();
                        }
                    } else {
                        self.push_action("Gate", format!("Approved: {}", c.title), true);
                        self.show_toast(format!("Approved: {}", c.title), false);
                        self.assistant_status = format!("Approved ({decision})");
                    }
                }
                _ => {
                    self.push_action("Gate", format!("Denied: {}", c.title), false);
                    self.show_toast("Action denied — nothing posted", false);
                    self.assistant_status = "Denied by user".into();
                }
            }
            self.motion.consent_pop.set_target(0.0, SpringParams::DROP_DISMISS);
            if self.shell == IslandShellState::Expanded {
                let h = self.tab.target_height(self.config.appearance.bar_height_pt.clamp(220.0, 390.0));
                self.motion.height.set_target(h, SpringParams::NOTCH_CLOSE);
            }
        }
    }

    pub fn trigger_osd(&mut self, kind: OsdKind, label: impl Into<String>, value: f32) {
        self.osd = Some(OsdBanner {
            kind,
            label: label.into(),
            value: value.clamp(0.0, 1.0),
            expires_at: Instant::now() + Duration::from_secs(2),
        });
        self.motion.osd_progress.set_target(value.clamp(0.0, 1.0), SpringParams::HUD_CIRCULAR);
        self.motion.osd_opacity.set_target(1.0, SpringParams::LIVE_ACTIVITY_IN);
    }

    pub fn show_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.toast = Some((
            UiNotification { text: text.into(), is_error },
            Instant::now() + Duration::from_secs(3),
        ));
    }

    pub fn fetch_weather_now(&mut self) {
        if self.weather_fetching {
            return;
        }
        self.weather_fetching = true;
        self.weather_error = None;
        let city = self.config.tools.weather_city.clone();
        let tx = self.async_tx.clone();
        self.runtime.spawn(async move {
            match urnav_core::tools::weather::fetch_weather(&city).await {
                Ok(snap) => {
                    let _ = tx.send(AsyncResult::WeatherLoaded(snap));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::WeatherError(e));
                }
            }
        });
    }

    pub fn refresh_media_soon(&self) {
        let tx = self.async_tx.clone();
        std::thread::spawn(move || {
            let status = urnav_core::tools::query_media_status();
            let _ = tx.send(AsyncResult::MediaSnapshot(status));
        });
    }

    /// Loads `file://` (URL-decoded), `https://`/`http://` (3s timeout, cached), or
    /// `data:image/...;base64,...` MPRIS album artwork asynchronously with zero UI blocking.
    pub fn sync_artwork_texture(&mut self, _ctx: &egui::Context) {
        let want_key = self.media.art_url.clone().or_else(|| self.media.art_path.clone());
        if want_key == self.artwork_key && (self.artwork_tex.is_some() || self.artwork_fetching || want_key.is_none()) {
            return;
        }
        self.artwork_key = want_key.clone();
        self.artwork_tex = None;
        let Some(src) = want_key else {
            self.artwork_fetching = false;
            self.artwork_rgb = title_seed_accent(&self.media.title);
            return;
        };
        if let Some((cached_tex, cached_rgb)) = self.artwork_cache.get(&src) {
            self.artwork_tex = Some(cached_tex.clone());
            self.artwork_rgb = *cached_rgb;
            self.artwork_fetching = false;
            return;
        }
        if self.artwork_fetching {
            return;
        }
        self.artwork_fetching = true;
        let tx = self.async_tx.clone();
        let fallback_title = self.media.title.clone();

        if src.starts_with("data:") {
            std::thread::spawn(move || {
                match decode_data_url_bytes(&src).ok().and_then(|b| decode_artwork_payload(src.clone(), &b, &fallback_title)) {
                    Some(loaded) => { let _ = tx.send(loaded); }
                    None => { let _ = tx.send(AsyncResult::ArtworkFailed { url: src }); }
                }
            });
        } else if src.starts_with("http://") || src.starts_with("https://") {
            self.runtime.spawn(async move {
                match fetch_artwork_bytes(&src).await.ok().and_then(|b| decode_artwork_payload(src.clone(), &b, &fallback_title)) {
                    Some(loaded) => { let _ = tx.send(loaded); }
                    None => { let _ = tx.send(AsyncResult::ArtworkFailed { url: src }); }
                }
            });
        } else {
            let path = percent_decode_path(src.strip_prefix("file://").unwrap_or(&src));
            std::thread::spawn(move || {
                match std::fs::read(&path).ok().and_then(|b| decode_artwork_payload(src.clone(), &b, &fallback_title)) {
                    Some(loaded) => { let _ = tx.send(loaded); }
                    None => { let _ = tx.send(AsyncResult::ArtworkFailed { url: src }); }
                }
            });
        }
    }

    pub fn schedule_delayed_hotkey(&mut self, label: String, combo: String) {
        self.set_shell_state(IslandShellState::Collapsed);
        self.push_action("LIVE", format!("Unfocused overlay -> {combo}"), true);
        self.live_activity_title = format!("Sent {combo}");
        self.pending_actions.push(PendingDelayedAction {
            fire_at: Instant::now() + Duration::from_millis(90),
            kind: DelayedActionKind::BypassHotkey { label, combo },
        });
    }

    pub fn schedule_delayed_tool(&mut self, call: ToolCall, exclude_own: bool) {
        let label = call.preview();
        self.set_shell_state(IslandShellState::Collapsed);
        self.push_action("LIVE", format!("Unfocused overlay -> {label}"), true);
        self.pending_actions.push(PendingDelayedAction {
            fire_at: Instant::now() + Duration::from_millis(90),
            kind: DelayedActionKind::Tool { call, exclude_own },
        });
    }

    pub fn cancel_agent(&mut self) {
        self.agent_cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        self.brain_busy = false;
        self.assistant_status = "Stopping...".into();
        self.push_action("Stop", "Cancelling active agent loop", false);
    }

    pub fn submit_command(&mut self) {
        let prompt = self.command_input.trim().to_string();
        if prompt.is_empty() {
            return;
        }
        self.command_input.clear();

        // Tier 0: 0ms deterministic intent bypass BEFORE calling any cloud or local LLM.
        // For OpenApp, only intercept when an exact installed app is found; otherwise route to Smart Agent!
        if let Some(action) = intent_bypass::parse(&prompt) {
            let should_bypass = match &action {
                BypassAction::OpenApp { query } => intent_bypass::resolve_app_command(query).is_some(),
                _ => true,
            };
            if should_bypass {
                self.execute_tier0(action);
                return;
            }
        }

        // Check Freefall safety gate for shell-like text
        let verdict = urnav_core::tools::gate_shell_command(&prompt);
        match verdict.action {
            urnav_core::brain::gate::Action::Deny => {
                self.response_provider = "freefall-gate".into();
                self.response_text = format!("Blocked by Freefall safety gate: {}.", verdict.reason);
                self.assistant_status = "Blocked (Safety Gate)".into();
                self.push_action("Gate", format!("Blocked: {prompt}"), false);
                self.show_toast("Unsafe command blocked by safety gate", true);
                return;
            }
            urnav_core::brain::gate::Action::Confirm => {
                self.push_action("Gate", format!("Awaiting confirm: {prompt}"), true);
                self.trigger_consent_with_tool(
                    "Confirmation Required",
                    verdict.reason,
                    "CONFIRM",
                    prompt.clone(),
                    Some(ToolCall::RunCommand { command: prompt }),
                );
                return;
            }
            urnav_core::brain::gate::Action::Allow => {}
        }

        self.agent_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel = self.agent_cancel.clone();
        self.brain_busy = true;
        let visual = urnav_core::agent_loop::needs_visual_context(&prompt);
        self.assistant_status = if visual {
            "Seeing & Thinking...".into()
        } else {
            format!("Working · {}", self.exec_mode_label())
        };
        self.live_activity_title = format!("Working · {prompt}");
        let cfg = self.config.clone();
        let history: Vec<_> = self.chat_memory.iter().cloned().collect();
        let tx = self.async_tx.clone();
        self.runtime.spawn(async move {
            let tx_ev = tx.clone();
            let result = urnav_core::agent_loop::run_agent_session(
                &cfg,
                &prompt,
                &history,
                cancel,
                move |ev| {
                    let _ = tx_ev.send(AsyncResult::AgentEvent(ev));
                },
            )
            .await;
            match result {
                Ok(outcome) => {
                    let _ = tx.send(AsyncResult::AgentDone(outcome));
                }
                Err(err) => {
                    let _ = tx.send(AsyncResult::BrainError(err));
                }
            }
        });
    }

    fn execute_tier0(&mut self, action: BypassAction) {
        let t0 = Instant::now();
        self.response_provider = "tier0 · 0ms".into();
        match action {
            BypassAction::SwitchTab(tab_name) => {
                let target = match tab_name.as_str() {
                    "music" => HubTab::Music,
                    "clock" => HubTab::Clock,
                    "weather" => HubTab::Weather,
                    "stats" => HubTab::Stats,
                    "timer" => HubTab::Timer,
                    "clipboard" => HubTab::Clipboard,
                    "tools" | "notes" | "terminal" => HubTab::Tools,
                    _ => HubTab::Home,
                };
                self.select_tab(target);
                if tab_name == "notes" {
                    self.tool_tab = ToolSubTab::Notes;
                } else if tab_name == "terminal" {
                    self.tool_tab = ToolSubTab::Terminal;
                }
                let msg = format!("Switched to {}", target.label());
                self.response_text = msg.clone();
                self.live_activity_title = msg.clone();
                self.push_action("Tier-0", format!("{msg} ({}ms)", t0.elapsed().as_millis()), true);
                self.assistant_status = format!("Tier-0 · {}", self.exec_mode_label());
                self.show_toast(msg, false);
            }
            BypassAction::TimerStart { label, seconds } => {
                let mins = (seconds as f32 / 60.0).max(1.0);
                self.timer.start_minutes(label.clone(), mins);
                let msg = format!("Started {label} ({}m)", mins.round() as u32);
                self.response_text = msg.clone();
                self.live_activity_title = msg.clone();
                self.push_action("Tier-0", msg.clone(), true);
                self.set_shell_state(IslandShellState::CompactLive);
                self.show_toast(msg, false);
            }
            BypassAction::TimerStop => {
                self.timer.running = false;
                self.timer.remaining_secs = self.timer.total_secs;
                self.push_action("Tier-0", "Timer stopped", true);
                self.show_toast("Timer stopped", false);
            }
            BypassAction::TimerPause => {
                self.timer.running = false;
                self.push_action("Tier-0", "Timer paused", true);
                self.show_toast("Timer paused", false);
            }
            BypassAction::OpenSettings => {
                self.toggle_in_app_settings();
                self.push_action("Tier-0", "Opened in-app Settings", true);
            }
            BypassAction::Hotkey { label, combo } => {
                if !self.is_live() {
                    let msg = format!("DRY-RUN intercepted: {label} ({combo})");
                    self.response_text = msg.clone();
                    self.assistant_status = "Dry-Run Intercept".into();
                    self.push_action("Dry-Run", msg.clone(), true);
                    self.show_toast(msg, false);
                    return;
                }
                self.schedule_delayed_hotkey(label, combo);
            }
            BypassAction::PlayYoutube { query } => {
                if !self.is_live() {
                    let msg = format!("DRY-RUN intercepted: play YouTube '{query}'");
                    self.response_text = msg.clone();
                    self.assistant_status = "Dry-Run Intercept".into();
                    self.push_action("Dry-Run", msg.clone(), true);
                    self.show_toast(msg, false);
                    return;
                }
                let start_msg = format!("Finding first YouTube video for '{query}'…");
                self.response_text = start_msg.clone();
                self.live_activity_title = start_msg.clone();
                self.assistant_status = format!("Searching YT · {}", self.exec_mode_label());
                self.push_action("Tier-0", start_msg, true);
                let tx = self.async_tx.clone();
                let action = BypassAction::PlayYoutube { query };
                std::thread::spawn(move || {
                    let outcome = intent_bypass::execute_system_action(&action);
                    let ms = t0.elapsed().as_millis();
                    let _ = tx.send(AsyncResult::ActionCompleted {
                        tag: if outcome.ok { "Tier-0".into() } else { "Tier-0 Err".into() },
                        detail: format!("{} ({ms}ms)", outcome.message),
                        ok: outcome.ok,
                    });
                });
            }
            other => {
                if !self.is_live() {
                    let msg = format!("DRY-RUN intercepted: {other:?}");
                    self.response_text = msg.clone();
                    self.assistant_status = "Dry-Run Intercept".into();
                    self.push_action("Dry-Run", msg.clone(), true);
                    self.show_toast(msg, false);
                    return;
                }
                let outcome = intent_bypass::execute_system_action(&other);
                let ms = t0.elapsed().as_millis();
                self.response_text = outcome.message.clone();
                self.live_activity_title = outcome.message.clone();
                self.assistant_status = if outcome.ok {
                    format!("Executed · {}", self.exec_mode_label())
                } else {
                    "Tier-0 Error".into()
                };
                self.push_action("Tier-0", format!("{} ({ms}ms)", outcome.message), outcome.ok);
                self.show_toast(outcome.message, !outcome.ok);
                if matches!(other, BypassAction::MediaPlay | BypassAction::MediaPause | BypassAction::MediaPlayPause | BypassAction::MediaNext | BypassAction::MediaPrev) {
                    self.refresh_media_soon();
                } else if let BypassAction::VolumeSet(pct) = other {
                    self.media.volume = (pct as f32 / 100.0).clamp(0.0, 1.0);
                    self.trigger_osd(OsdKind::CircularVolume, "Volume", self.media.volume);
                }
            }
        }
    }

    pub fn run_health_probe(&self) {
        let cfg = self.config.clone();
        let tx = self.async_tx.clone();
        self.runtime.spawn(async move {
            let router = DualBrainRouter::from_urnav_config(&cfg);
            let (l, c) = router.health_check().await;
            let _ = tx.send(AsyncResult::Health {
                local: l.detail,
                cloud: c.detail,
            });
        });
    }

    pub fn cycle_model_strategy(&mut self) {
        self.config.brain.strategy = match self.config.brain.strategy {
            BrainStrategy::CloudFirst => BrainStrategy::Hybrid,
            BrainStrategy::Hybrid => BrainStrategy::LocalFirst,
            BrainStrategy::LocalFirst => BrainStrategy::CloudOnly,
            BrainStrategy::CloudOnly => BrainStrategy::LocalOnly,
            BrainStrategy::LocalOnly => BrainStrategy::CloudFirst,
        };
        let next_p = match self.config.brain.cloud_provider {
            CloudProvider::Groq => CloudProvider::Gemini,
            CloudProvider::Gemini => CloudProvider::OpenRouter,
            CloudProvider::OpenRouter => CloudProvider::OpenAi,
            CloudProvider::OpenAi => CloudProvider::Anthropic,
            CloudProvider::Anthropic => CloudProvider::Custom,
            CloudProvider::Custom => CloudProvider::Groq,
        };
        self.config.brain.cloud_provider = next_p;
        self.show_toast(
            format!("Brain: {} ({})", self.config.brain.strategy.label(), next_p.label()),
            false,
        );
    }

    pub fn apply_config_reload(&mut self, cfg: UrnavConfig) {
        let layout_changed = cfg.appearance.island_style != self.config.appearance.island_style
            || (cfg.appearance.bar_width_pt - self.config.appearance.bar_width_pt).abs() > 0.5
            || (cfg.appearance.bar_height_pt - self.config.appearance.bar_height_pt).abs() > 0.5
            || (cfg.appearance.corner_radius_pt - self.config.appearance.corner_radius_pt).abs() > 0.5
            || cfg.appearance.auto_hide != self.config.appearance.auto_hide;
        self.pinned_open = cfg.appearance.pinned_open;
        self.config = cfg;
        self.brain_url_label = self.config.resolve_ws_url(self.config.automation.ws_port);
        self.assistant_status = format!("Ready · {}", self.exec_mode_label());
        self.live_activity_title = format!("Urnav {} · Tier-0 Ready", self.exec_mode_label());
        if self.pinned_open && self.shell != IslandShellState::Expanded {
            self.set_shell_state(IslandShellState::Expanded);
        } else if layout_changed {
            self.set_shell_state(self.shell);
        }
        self.show_toast("Settings reloaded live", false);
        self.run_health_probe();
    }

    fn handle_brain_tools(&mut self, calls: Vec<ToolCall>) {
        if calls.is_empty() {
            return;
        }
        let policy = self.config.automation.consent_mode;
        let exclude = self.config.automation.own_window_exclusion;
        for call in calls {
            match evaluate_consent(policy, &call) {
                ConsentDecision::AllowAuto => {
                    if self.is_live() {
                        if call.requires_focus_release() {
                            self.schedule_delayed_tool(call, exclude);
                        } else {
                            match execute_tool(&call, exclude) {
                                Ok(res) => {
                                    self.response_text = format!("{}\n{}", self.response_text, res).trim().to_string();
                                    self.live_activity_title = res.clone();
                                    self.push_action("Tool", res.clone(), true);
                                    self.show_toast(res, false);
                                }
                                Err(err) => {
                                    self.push_action("Tool Err", err.clone(), false);
                                    self.show_toast(err, true);
                                }
                            }
                        }
                    } else {
                        self.push_action("Dry-Run", call.preview(), true);
                        self.response_text = format!("{}\nDRY-RUN tool: {}", self.response_text, call.preview()).trim().to_string();
                    }
                }
                ConsentDecision::PromptUser(reason) => {
                    self.push_action("Gate", format!("Confirm {}", call.name()), true);
                    self.trigger_consent_with_tool(
                        format!("Confirm {}", call.name()),
                        reason,
                        policy.label(),
                        call.preview(),
                        Some(call),
                    );
                    break;
                }
                ConsentDecision::DenyHard(reason) => {
                    self.response_text = reason.clone();
                    self.push_action("Gate", reason.clone(), false);
                    self.show_toast(reason, true);
                }
            }
        }
    }

    pub fn drain_async_with_ctx(&mut self, ctx: &egui::Context) -> bool {
        let mut got_any = false;
        while let Ok(msg) = self.async_rx.try_recv() {
            got_any = true;
            match msg {
                AsyncResult::BrainReply { text, provider, latency_ms, tool_calls } => {
                    self.brain_busy = false;
                    self.response_text = text;
                    self.response_provider = provider;
                    self.assistant_status = format!("Ready · {}", self.exec_mode_label());
                    self.live_activity_title = format!("Urnav {} · Tier-0 Ready", self.exec_mode_label());
                    let summary = if tool_calls.is_empty() {
                        format!("Done in {latency_ms}ms")
                    } else {
                        format!("{} tool call(s) ({latency_ms}ms)", tool_calls.len())
                    };
                    self.push_action("Cloud", summary, true);
                    self.handle_brain_tools(tool_calls);
                }
                AsyncResult::BrainError(err) => {
                    self.brain_busy = false;
                    self.response_provider = "error".into();
                    self.response_text = err.clone();
                    self.assistant_status = "Brain Error".into();
                    self.live_activity_title = format!("Urnav {} · Tier-0 Ready", self.exec_mode_label());
                    self.push_action("Error", err, false);
                }
                AsyncResult::Health { local, cloud } => {
                    self.local_health = local;
                    self.cloud_health = cloud;
                }
                AsyncResult::SettingsTest { ok, detail } => {
                    self.settings_testing = false;
                    self.settings_test_result = Some((ok, detail));
                }
                AsyncResult::MediaSnapshot(status) => {
                    if status.title != self.media.title && status.art_url.is_none() && status.art_path.is_none() {
                        self.artwork_rgb = title_seed_accent(&status.title);
                    }
                    self.media = status;
                }
                AsyncResult::ArtworkLoaded { url, rgba, width, height, rgb } => {
                    self.artwork_fetching = false;
                    let ci = egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                    let tex = ctx.load_texture(format!("urnav_album_art_{}", self.artwork_cache.len()), ci, egui::TextureOptions::LINEAR);
                    if self.artwork_cache.len() >= 16 {
                        self.artwork_cache.clear();
                    }
                    self.artwork_cache.insert(url.clone(), (tex.clone(), rgb));
                    if self.artwork_key.as_deref() == Some(url.as_str()) {
                        self.artwork_rgb = rgb;
                        self.artwork_tex = Some(tex);
                    }
                }
                AsyncResult::ArtworkFailed { url } => {
                    self.artwork_fetching = false;
                    if self.artwork_key.as_deref() == Some(url.as_str()) {
                        self.artwork_tex = None;
                        self.artwork_rgb = title_seed_accent(&self.media.title);
                    }
                }
                AsyncResult::ActionCompleted { tag, detail, ok } => {
                    self.response_text = detail.clone();
                    self.live_activity_title = detail.clone();
                    self.assistant_status = if ok { format!("Done · {}", self.exec_mode_label()) } else { "Input Error".into() };
                    self.push_action(tag, detail.clone(), ok);
                    self.show_toast(detail, !ok);
                }
                AsyncResult::OllamaPullUpdate { line, done, ok } => {
                    if done {
                        self.ollama_pulling = false;
                    }
                    self.ollama_pull_status = Some((ok, line.clone()));
                    if done {
                        self.show_toast(line, !ok);
                    }
                }
                AsyncResult::WeatherLoaded(snap) => {
                    self.weather_fetching = false;
                    self.weather_error = None;
                    self.last_weather_fetch = Some(Instant::now());
                    self.weather = snap;
                }
                AsyncResult::WeatherError(err) => {
                    self.weather_fetching = false;
                    self.weather_error = Some(err);
                }
                AsyncResult::AgentEvent(ev) => match ev {
                    urnav_core::agent_loop::AgentEvent::Step { tag, detail, ok } => {
                        self.assistant_status = format!("{tag}...");
                        self.push_action(tag, detail, ok);
                    }
                    urnav_core::agent_loop::AgentEvent::NeedFocusRelease => {
                        self.pinned_open = false;
                        self.set_shell_state(IslandShellState::Collapsed);
                    }
                    urnav_core::agent_loop::AgentEvent::NeedConsent { tool, reason } => {
                        self.trigger_consent_with_tool(
                            format!("Confirm {}", tool.name()),
                            reason,
                            self.config.automation.consent_mode.label(),
                            tool.preview(),
                            Some(tool),
                        );
                    }
                },
                AsyncResult::AgentDone(outcome) => {
                    self.brain_busy = false;
                    self.response_text = outcome.text;
                    self.response_provider = outcome.provider;
                    self.assistant_status = if outcome.saw_vision {
                        format!("Vision · {}", self.exec_mode_label())
                    } else {
                        format!("Ready · {}", self.exec_mode_label())
                    };
                    self.live_activity_title = format!("Urnav {} · Ready", self.exec_mode_label());
                    self.chat_memory.push_back(urnav_core::brain::router::ChatTurn::UserText(outcome.memory_pair.0));
                    self.chat_memory.push_back(urnav_core::brain::router::ChatTurn::Assistant {
                        text: outcome.memory_pair.1,
                        tool_calls: Vec::new(),
                        raw_gemini_parts: None,
                    });
                    while self.chat_memory.len() > 10 {
                        self.chat_memory.pop_front();
                    }
                }
            }
        }
        got_any
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        let mut needs_repaint = false;

        // Dispatch focus-released delayed window/tab/input actions cleanly after ~90ms
        if !self.pending_actions.is_empty() {
            needs_repaint = true;
            let now = Instant::now();
            let mut ready = Vec::new();
            let mut remaining = Vec::new();
            for act in self.pending_actions.drain(..) {
                if now >= act.fire_at {
                    ready.push(act);
                } else {
                    remaining.push(act);
                }
            }
            self.pending_actions = remaining;
            for act in ready {
                let tx = self.async_tx.clone();
                std::thread::spawn(move || {
                    match act.kind {
                        DelayedActionKind::BypassHotkey { label, combo } => {
                            let res = intent_bypass::execute_system_action(&BypassAction::Hotkey { label, combo });
                            let _ = tx.send(AsyncResult::ActionCompleted {
                                tag: if res.ok { "LIVE".into() } else { "Input Err".into() },
                                detail: if res.ok { format!("{} -> Done", res.message) } else { res.message },
                                ok: res.ok,
                            });
                        }
                        DelayedActionKind::Tool { call, exclude_own } => {
                            match execute_tool(&call, exclude_own) {
                                Ok(msg) => {
                                    let _ = tx.send(AsyncResult::ActionCompleted {
                                        tag: "LIVE".into(),
                                        detail: format!("{msg} -> Done"),
                                        ok: true,
                                    });
                                }
                                Err(err) => {
                                    let _ = tx.send(AsyncResult::ActionCompleted {
                                        tag: "Input Err".into(),
                                        detail: err,
                                        ok: false,
                                    });
                                }
                            }
                        }
                    }
                });
            }
        }

        // Smooth ambient glow color crossfade toward current artwork dominant RGB
        self.motion.ambient_r.to(self.artwork_rgb[0] as f32);
        self.motion.ambient_g.to(self.artwork_rgb[1] as f32);
        self.motion.ambient_b.to(self.artwork_rgb[2] as f32);

        // Smooth spinning vinyl physics: spins at ~1.05 rad/s while playing, damps smoothly when paused
        let target_vel = if self.media.playing { 1.05 } else { 0.0 };
        let accel = if self.media.playing { 3.5 } else { 2.4 };
        self.vinyl_vel += (target_vel - self.vinyl_vel) * (dt * accel).clamp(0.0, 1.0);
        if self.vinyl_vel.abs() > 0.004 {
            self.vinyl_angle = (self.vinyl_angle + self.vinyl_vel * dt).rem_euclid(std::f32::consts::TAU);
            if self.shell == IslandShellState::Expanded && self.tab == HubTab::Music {
                needs_repaint = true;
            }
        } else if !self.media.playing {
            self.vinyl_vel = 0.0;
        }

        // Snappy hover state machine with hysteresis + 220ms anti-bounce cooldown
        let cooldown_ok = self.last_state_switch.elapsed() >= Duration::from_millis(220);
        if self.is_hovered {
            self.hover_leave_at = None;
            if self.shell == IslandShellState::Collapsed && self.config.appearance.auto_hide {
                self.set_shell_state(IslandShellState::Collapsed);
                needs_repaint = true;
            }
            if cooldown_ok && self.config.appearance.expand_on_hover && self.shell != IslandShellState::Expanded {
                let start = *self.hover_enter_at.get_or_insert_with(Instant::now);
                if start.elapsed() >= Duration::from_millis(self.config.appearance.hover_delay_ms) {
                    self.set_shell_state(IslandShellState::Expanded);
                }
                needs_repaint = true;
            }
        } else {
            self.hover_enter_at = None;
            let hold_open = self.pinned_open
                || self.consent.is_some()
                || self.input_focused
                || self.brain_busy;
            if hold_open {
                self.hover_leave_at = None;
            } else if cooldown_ok && self.config.appearance.expand_on_hover && self.shell == IslandShellState::Expanded {
                let leave = *self.hover_leave_at.get_or_insert_with(Instant::now);
                if leave.elapsed() >= Duration::from_millis(self.config.appearance.hover_leave_delay_ms) {
                    self.set_shell_state(IslandShellState::Collapsed);
                }
                needs_repaint = true;
            }
        }

        // Poll wallpaper mtime every 5s so Dynamic Wallpaper palette hot-updates automatically
        if self.config.appearance.theme == urnav_core::config::ThemePreset::DynamicWallpaper
            && self.wallpaper_watcher.poll_if_due().is_some()
        {
            needs_repaint = true;
        }

        // Periodic live MPRIS media refresh (quiet when idle)
        let poll_interval = if self.shell == IslandShellState::Expanded && matches!(self.tab, HubTab::Music | HubTab::Home) {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(6)
        };
        if self.last_media_poll.elapsed() >= poll_interval {
            self.last_media_poll = Instant::now();
            self.refresh_media_soon();
        }

        if let Some((_, exp)) = &self.toast
            && Instant::now() >= *exp
        {
            self.toast = None;
            needs_repaint = true;
        }
        if let Some(osd) = &self.osd
            && Instant::now() >= osd.expires_at
        {
            self.osd = None;
            self.motion.osd_opacity.set_target(0.0, SpringParams::DROP_DISMISS);
            needs_repaint = true;
        }

        if self.timer.tick() {
            needs_repaint = true;
        }

        // Live 1s telemetry sampling on Stats tab + animated gauges
        if self.shell == IslandShellState::Expanded && self.tab == HubTab::Stats {
            if self.last_telemetry.elapsed() >= Duration::from_secs(1) {
                self.telemetry.sample();
                self.cpu_gauge.to(self.telemetry.snapshot.cpu_percent / 100.0);
                self.ram_gauge.to(self.telemetry.snapshot.ram_percent / 100.0);
                self.gpu_gauge.to(self.telemetry.snapshot.gpu_percent / 100.0);
                self.last_telemetry = Instant::now();
                needs_repaint = true;
            }
            let anim_s = self.config.appearance.animation_speed;
            let red = self.config.appearance.reduce_motion;
            needs_repaint |= self.cpu_gauge.step(dt, anim_s, red);
            needs_repaint |= self.ram_gauge.step(dt, anim_s, red);
            needs_repaint |= self.gpu_gauge.step(dt, anim_s, red);
        }

        let clock_live = self.shell == IslandShellState::Expanded && self.tab == HubTab::Clock;
        if clock_live {
            use chrono::Timelike;
            let now = chrono::Local::now();
            let (h, m, s) = (now.hour(), now.minute(), now.second());
            if s != self.clock_last_s {
                self.clock_prev_s = self.clock_last_s;
                self.clock_last_s = s;
                self.clock_roll_s.snap(0.0);
                self.clock_roll_s.set_target(1.0, SpringParams::TAB_INDICATOR);
            }
            if m != self.clock_last_m {
                self.clock_prev_m = self.clock_last_m;
                self.clock_last_m = m;
                self.clock_roll_m.snap(0.0);
                self.clock_roll_m.set_target(1.0, SpringParams::TAB_INDICATOR);
            }
            if h != self.clock_last_h {
                self.clock_prev_h = self.clock_last_h;
                self.clock_last_h = h;
                self.clock_roll_h.snap(0.0);
                self.clock_roll_h.set_target(1.0, SpringParams::TAB_INDICATOR);
            }
            let anim_s = self.config.appearance.animation_speed;
            let red = self.config.appearance.reduce_motion;
            needs_repaint |= self.clock_roll_h.step(dt, anim_s, red);
            needs_repaint |= self.clock_roll_m.step(dt, anim_s, red);
            needs_repaint |= self.clock_roll_s.step(dt, anim_s, red);
        }
        let weather_live = self.shell == IslandShellState::Expanded && self.tab == HubTab::Weather;
        if weather_live {
            self.weather_particles.step(dt, self.weather.condition);
            needs_repaint = true;
        }
        let music_live = self.shell == IslandShellState::Expanded && self.tab == HubTab::Music && (self.media.playing || self.vinyl_vel > 0.005);
        let edge_live = self.shell == IslandShellState::Expanded && self.config.appearance.edge_lighting && !self.config.appearance.reduce_motion;
        let continuous = self.brain_busy
            || self.privacy_mic
            || self.media.playing
            || self.timer.running
            || clock_live
            || weather_live
            || music_live
            || edge_live
            || self.settings_testing
            || self.ollama_pulling
            || self.shell == IslandShellState::CompactLive;

        if self.brain_busy || self.privacy_mic || self.media.playing {
            let energy = if self.privacy_mic {
                0.92
            } else if self.brain_busy {
                0.78
            } else {
                0.55
            };
            self.spectrum.tick_reactive(dt, energy);
            needs_repaint = true;
        } else {
            self.spectrum.decay_idle(dt);
        }

        if self.shell == IslandShellState::CompactLive {
            needs_repaint |= self.marquee.step(
                dt,
                self.live_activity_title.len() as f32 * 6.5,
                190.0,
                self.config.appearance.reduce_motion,
            );
        }

        needs_repaint |= self.motion.step(
            dt,
            self.config.appearance.animation_speed,
            self.config.appearance.reduce_motion,
            continuous,
        );
        needs_repaint
    }

    pub fn caustic_energy(&self) -> f32 {
        if self.config.appearance.theme == urnav_core::config::ThemePreset::SolidMinimal {
            return 0.0;
        }
        if self.consent.is_some() {
            0.52
        } else if self.brain_busy || self.privacy_mic {
            0.42
        } else if self.shell == IslandShellState::CompactLive {
            0.22
        } else if self.is_hovered && self.shell == IslandShellState::Collapsed {
            0.18
        } else {
            0.0
        }
    }

    pub fn snap_all_springs(&mut self) {
        self.motion.width.snap(self.motion.width.target);
        self.motion.height.snap(self.motion.height.target);
        self.motion.top_radius.snap(self.motion.top_radius.target);
        self.motion.bottom_radius.snap(self.motion.bottom_radius.target);
        self.motion.drop_progress.snap(self.motion.drop_progress.target);
        self.motion.content_opacity.snap(self.motion.content_opacity.target);
        self.motion.consent_pop.snap(self.motion.consent_pop.target);
        self.motion.osd_progress.snap(self.motion.osd_progress.target);
        self.motion.osd_opacity.snap(self.motion.osd_opacity.target);
        self.cpu_gauge.snap(self.telemetry.snapshot.cpu_percent / 100.0);
        self.ram_gauge.snap(self.telemetry.snapshot.ram_percent / 100.0);
        self.gpu_gauge.snap(self.telemetry.snapshot.gpu_percent / 100.0);
        self.motion.tab_indicator_x.snap(-1000.0);
        self.motion.tab_content_offset_x.snap(0.0);
        self.motion.tab_content_opacity.snap(1.0);
        self.motion.feed_pop_y.snap(0.0);
        self.motion.ambient_r.snap(self.artwork_rgb[0] as f32);
        self.motion.ambient_g.snap(self.artwork_rgb[1] as f32);
        self.motion.ambient_b.snap(self.artwork_rgb[2] as f32);
        self.motion.hello_active = false;
    }
}

fn decode_artwork_payload(url: String, bytes: &[u8], fallback_title: &str) -> Option<AsyncResult> {
    let img = image::load_from_memory(bytes).ok()?;
    let side = img.width().min(img.height());
    let cropped = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let thumb = cropped.thumbnail_exact(192, 192).to_rgba8();
    let (mut r_sum, mut g_sum, mut b_sum, mut count) = (0u64, 0u64, 0u64, 0u64);
    for p in thumb.pixels().step_by(4) {
        let luma = (p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32) / 10;
        if luma > 28 && luma < 232 {
            r_sum += p[0] as u64;
            g_sum += p[1] as u64;
            b_sum += p[2] as u64;
            count += 1;
        }
    }
    let rgb = match (r_sum.checked_div(count), g_sum.checked_div(count), b_sum.checked_div(count)) {
        (Some(r), Some(g), Some(b)) => [r as u8, g as u8, b as u8],
        _ => title_seed_accent(fallback_title),
    };
    Some(AsyncResult::ArtworkLoaded {
        url,
        rgba: thumb.as_raw().to_vec(),
        width: thumb.width() as usize,
        height: thumb.height() as usize,
        rgb,
    })
}
