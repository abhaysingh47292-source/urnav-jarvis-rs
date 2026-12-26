//! Shared `config.toml` schema (v2.2), atomic persistence, secret masking, and hot-reload watcher.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use urnav_protocol::Mode;

pub const CONFIG_FILE_NAME: &str = "config.toml";
pub const DEFAULT_WS_HOST: &str = "127.0.0.1";
pub const DEFAULT_WS_PORT: u16 = 8765;
pub const PORT_FALLBACK_COUNT: u16 = 15; // 8766..=8780

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum BrainStrategy {
    #[default]
    CloudFirst,
    LocalFirst,
    Hybrid,
    LocalOnly,
    CloudOnly,
}

impl BrainStrategy {
    pub const ALL: [Self; 5] = [
        Self::CloudFirst,
        Self::Hybrid,
        Self::LocalFirst,
        Self::CloudOnly,
        Self::LocalOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CloudFirst => "Cloud First",
            Self::LocalFirst => "Local First",
            Self::Hybrid => "Hybrid",
            Self::LocalOnly => "Local Only",
            Self::CloudOnly => "Cloud Only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CloudProvider {
    #[default]
    Groq,
    Gemini,
    OpenRouter,
    #[serde(alias = "openai")]
    OpenAi,
    Anthropic,
    Custom,
}

impl CloudProvider {
    pub const ALL: [Self; 6] = [
        Self::Groq,
        Self::Gemini,
        Self::OpenRouter,
        Self::OpenAi,
        Self::Anthropic,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Groq => "Groq",
            Self::Gemini => "Gemini",
            Self::OpenRouter => "OpenRouter",
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePreset {
    #[default]
    DynamicWallpaper,
    LiquidGlass,
    #[serde(alias = "obsidian-glass")]
    ObsidianDark,
    WarmCloudCream,
    SolidMinimal,
}

impl ThemePreset {
    pub const ALL: [Self; 5] = [
        Self::DynamicWallpaper,
        Self::LiquidGlass,
        Self::ObsidianDark,
        Self::WarmCloudCream,
        Self::SolidMinimal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DynamicWallpaper => "Dynamic Wallpaper",
            Self::LiquidGlass => "Emerald Glass",
            Self::ObsidianDark => "Obsidian Violet",
            Self::WarmCloudCream => "Warm Cloud-Cream",
            Self::SolidMinimal => "Midnight Cyan",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AccentPreset {
    #[default]
    SolarOrange,
    AtollBlue,
    Emerald,
    Iris,
}

impl AccentPreset {
    pub const ALL: [Self; 4] = [Self::SolarOrange, Self::AtollBlue, Self::Emerald, Self::Iris];

    pub fn hex(self, light_theme: bool) -> &'static str {
        match (self, light_theme) {
            (Self::SolarOrange, false) => "#FF6B00",
            (Self::SolarOrange, true) => "#D4550A",
            (Self::AtollBlue, false) => "#4794FF",
            (Self::AtollBlue, true) => "#1D68D8",
            (Self::Emerald, false) => "#33C759",
            (Self::Emerald, true) => "#1E873B",
            (Self::Iris, false) => "#A87AE6",
            (Self::Iris, true) => "#7243B8",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SolarOrange => "Solar Orange",
            Self::AtollBlue => "Atoll Blue",
            Self::Emerald => "Emerald",
            Self::Iris => "Iris",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum IslandStyle {
    #[default]
    Notch,
    Pill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PillPosition {
    #[default]
    TopCenter,
    TopLeft,
    TopRight,
}

impl PillPosition {
    pub const ALL: [Self; 3] = [Self::TopCenter, Self::TopLeft, Self::TopRight];
    pub fn label(self) -> &'static str {
        match self {
            Self::TopCenter => "Top Center",
            Self::TopLeft => "Top Left",
            Self::TopRight => "Top Right",
        }
    }
}

/// 3-tier Freefall execution consent bypass policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ConsentMode {
    #[serde(alias = "always-ask")]
    Ask,
    #[default]
    #[serde(alias = "ask-per-recipient")]
    AutoSafe,
    #[serde(alias = "dry-run-only")]
    FullAuto,
}

impl ConsentMode {
    pub const ALL: [Self; 3] = [Self::Ask, Self::AutoSafe, Self::FullAuto];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::AutoSafe => "AutoSafe",
            Self::FullAuto => "FullAuto",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Ask => "Prompt before every action",
            Self::AutoSafe => "Auto-run safe actions; confirm risky shell/deletes",
            Self::FullAuto => "Bypass prompts; keep password & catastrophic guards",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionMode {
    #[default]
    Live,
    DryRun,
}

impl ExecutionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "LIVE",
            Self::DryRun => "DRY-RUN",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StoredApiKeys {
    pub groq: String,
    pub openrouter: String,
    pub gemini: String,
    pub openai: String,
    pub anthropic: String,
    pub custom: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainConfig {
    pub strategy: BrainStrategy,
    pub cloud_provider: CloudProvider,
    pub api_keys: StoredApiKeys,
    pub ollama_url: String,
    pub ollama_model: String,
    pub groq_model: String,
    pub groq_key_env: String,
    pub openrouter_model: String,
    pub openrouter_key_env: String,
    pub gemini_model: String,
    pub gemini_key_env: String,
    pub openai_model: String,
    pub openai_key_env: String,
    pub anthropic_model: String,
    pub anthropic_key_env: String,
    pub custom_base_url: String,
    pub custom_model: String,
    pub custom_key_env: String,
    pub request_timeout_secs: u64,
}

impl BrainConfig {
    pub fn stored_key(&self, provider: CloudProvider) -> &str {
        match provider {
            CloudProvider::Groq => &self.api_keys.groq,
            CloudProvider::OpenRouter => &self.api_keys.openrouter,
            CloudProvider::Gemini => &self.api_keys.gemini,
            CloudProvider::OpenAi => &self.api_keys.openai,
            CloudProvider::Anthropic => &self.api_keys.anthropic,
            CloudProvider::Custom => &self.api_keys.custom,
        }
    }

    pub fn stored_key_mut(&mut self, provider: CloudProvider) -> &mut String {
        match provider {
            CloudProvider::Groq => &mut self.api_keys.groq,
            CloudProvider::OpenRouter => &mut self.api_keys.openrouter,
            CloudProvider::Gemini => &mut self.api_keys.gemini,
            CloudProvider::OpenAi => &mut self.api_keys.openai,
            CloudProvider::Anthropic => &mut self.api_keys.anthropic,
            CloudProvider::Custom => &mut self.api_keys.custom,
        }
    }

    pub fn active_model_mut(&mut self, provider: CloudProvider) -> &mut String {
        match provider {
            CloudProvider::Groq => &mut self.groq_model,
            CloudProvider::OpenRouter => &mut self.openrouter_model,
            CloudProvider::Gemini => &mut self.gemini_model,
            CloudProvider::OpenAi => &mut self.openai_model,
            CloudProvider::Anthropic => &mut self.anthropic_model,
            CloudProvider::Custom => &mut self.custom_model,
        }
    }

    pub fn active_model(&self, provider: CloudProvider) -> &str {
        match provider {
            CloudProvider::Groq => &self.groq_model,
            CloudProvider::OpenRouter => &self.openrouter_model,
            CloudProvider::Gemini => &self.gemini_model,
            CloudProvider::OpenAi => &self.openai_model,
            CloudProvider::Anthropic => &self.anthropic_model,
            CloudProvider::Custom => &self.custom_model,
        }
    }
}

impl Default for BrainConfig {
    fn default() -> Self {
        Self {
            strategy: BrainStrategy::CloudFirst,
            cloud_provider: CloudProvider::Groq,
            api_keys: StoredApiKeys::default(),
            ollama_url: "http://127.0.0.1:11434".to_string(),
            ollama_model: "qwen3:4b".to_string(),
            groq_model: "llama-3.3-70b-versatile".to_string(),
            groq_key_env: "GROQ_API_KEY".to_string(),
            openrouter_model: "meta-llama/llama-3.3-70b-instruct:free".to_string(),
            openrouter_key_env: "OPENROUTER_API_KEY".to_string(),
            gemini_model: "gemini-3.5-flash-lite".to_string(),
            gemini_key_env: "GEMINI_API_KEY".to_string(),
            openai_model: "gpt-4o-mini".to_string(),
            openai_key_env: "OPENAI_API_KEY".to_string(),
            anthropic_model: "claude-3-5-haiku-latest".to_string(),
            anthropic_key_env: "ANTHROPIC_API_KEY".to_string(),
            custom_base_url: "http://127.0.0.1:1234/v1".to_string(),
            custom_model: "local-model".to_string(),
            custom_key_env: "CUSTOM_API_KEY".to_string(),
            request_timeout_secs: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: ThemePreset,
    pub accent: AccentPreset,
    pub island_style: IslandStyle,
    pub pill_position: PillPosition,
    pub bar_width_pt: f32,
    pub bar_height_pt: f32,
    pub offset_x_pt: f32,
    pub offset_y_pt: f32,
    pub top_margin_pt: f32,
    pub monitor_index: usize,
    pub expand_on_hover: bool,
    pub hover_delay_ms: u64,
    pub hover_leave_delay_ms: u64,
    pub pinned_open: bool,
    pub auto_hide: bool,
    pub corner_radius_pt: f32,
    pub glass_opacity: f32,
    pub blur_intensity: f32,
    pub specular_rim: f32,
    pub edge_lighting: bool,
    pub edge_light_intensity: f32,
    pub animation_speed: f32,
    pub reduce_motion: bool,
    pub parallax_intensity: f32,
    pub show_privacy_dot: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreset::DynamicWallpaper,
            accent: AccentPreset::SolarOrange,
            island_style: IslandStyle::Notch,
            pill_position: PillPosition::TopCenter,
            bar_width_pt: 724.0,
            bar_height_pt: 274.0,
            offset_x_pt: 0.0,
            offset_y_pt: 0.0,
            top_margin_pt: 0.0,
            monitor_index: 0,
            expand_on_hover: true,
            hover_delay_ms: 80,
            hover_leave_delay_ms: 180,
            pinned_open: false,
            auto_hide: false,
            corner_radius_pt: 24.0,
            glass_opacity: 0.56,
            blur_intensity: 0.90,
            specular_rim: 0.90,
            edge_lighting: true,
            edge_light_intensity: 0.78,
            animation_speed: 1.0,
            reduce_motion: false,
            parallax_intensity: 6.0,
            show_privacy_dot: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutomationConfig {
    pub execution_mode: ExecutionMode,
    pub default_mode: Mode,
    pub consent_mode: ConsentMode,
    pub own_window_exclusion: bool,
    pub ws_host: String,
    pub ws_port: u16,
    pub auto_port_fallback: bool,
    pub port_fallback_range: u16,
    pub hide_password_managers: bool,
    pub start_embedded_brain: bool,
}

impl Default for AutomationConfig {
    fn default() -> Self {
        Self {
            execution_mode: ExecutionMode::Live,
            default_mode: Mode::Background,
            consent_mode: ConsentMode::AutoSafe,
            own_window_exclusion: true,
            ws_host: DEFAULT_WS_HOST.to_string(),
            ws_port: DEFAULT_WS_PORT,
            auto_port_fallback: true,
            port_fallback_range: PORT_FALLBACK_COUNT,
            hide_password_managers: true,
            start_embedded_brain: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    pub enabled: bool,
    pub hotkey: String,
    pub push_to_talk_secs: u64,
    pub sample_rate_hz: u32,
    pub tts_enabled: bool,
    pub elevenlabs_key_env: String,
    pub elevenlabs_voice_id: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: "Alt+Space".to_string(),
            push_to_talk_secs: 6,
            sample_rate_hz: 16_000,
            tts_enabled: false,
            elevenlabs_key_env: "ELEVENLABS_API_KEY".to_string(),
            elevenlabs_voice_id: "pNInz6obpgDQGcFmaJgB".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsConfig {
    pub summaries_dir: String,
    pub weather_city: String,
    pub gmail_enabled: bool,
    pub gmail_token_env: String,
    pub max_clipboard_items: usize,
    pub allow_mini_terminal: bool,
}

impl Default for ToolsConfig {
    fn default() -> Self {
        let summaries = dirs::document_dir()
            .or_else(dirs::home_dir)
            .map(|p| p.join("UrnavVault").join("Summaries").to_string_lossy().into_owned())
            .unwrap_or_else(|| "UrnavVault/Summaries".to_string());
        Self {
            summaries_dir: summaries,
            weather_city: String::new(),
            gmail_enabled: false,
            gmail_token_env: "URNAV_GMAIL_TOKEN".to_string(),
            max_clipboard_items: 40,
            allow_mini_terminal: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UrnavConfig {
    pub brain: BrainConfig,
    pub appearance: AppearanceConfig,
    pub automation: AutomationConfig,
    pub voice: VoiceConfig,
    pub tools: ToolsConfig,
}

impl UrnavConfig {
    pub fn default_path() -> PathBuf {
        if let Some(dir) = dirs::config_dir() {
            return dir.join("urnav-jarvis").join(CONFIG_FILE_NAME);
        }
        PathBuf::from(".config").join("urnav-jarvis").join(CONFIG_FILE_NAME)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read config {}: {e}", path.display()))?;
        let mut cfg: Self = toml::from_str(&text)
            .map_err(|e| format!("failed to parse config {}: {e}", path.display()))?;
        cfg.clamp_in_place();
        Ok(cfg)
    }

    pub fn load_default_or_init() -> (Self, PathBuf) {
        let path = Self::default_path();
        let cfg = Self::load(&path).unwrap_or_default();
        (cfg, path)
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let mut copy = self.clone();
        copy.clamp_in_place();
        if let Some(parent) = path.parent() {
            create_private_dir(parent)
                .map_err(|e| format!("failed to create config dir {}: {e}", parent.display()))?;
        }
        let serialized = toml::to_string_pretty(&copy)
            .map_err(|e| format!("failed to serialize config: {e}"))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, serialized.as_bytes())
            .map_err(|e| format!("failed to write temp config {}: {e}", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, path)
            .map_err(|e| format!("failed to atomically replace {}: {e}", path.display()))?;
        Ok(())
    }

    /// Returns `LIVE` whenever execution_mode is `Live` (including Tier 0 bypass or cloud key).
    pub fn effective_execution_mode(&self) -> ExecutionMode {
        self.automation.execution_mode
    }

    pub fn masked_key_status(env_name: &str) -> String {
        match std::env::var(env_name) {
            Ok(v) if !v.trim().is_empty() => {
                let len = v.trim().len();
                let tail: String = v.trim().chars().rev().take(4).collect::<String>().chars().rev().collect();
                if len <= 6 {
                    format!("Configured (••••, {} chars via {env_name})", len)
                } else {
                    format!("Configured (••••{tail} via {env_name})")
                }
            }
            _ => format!("Not set ({env_name})"),
        }
    }

    pub fn resolve_ws_url(&self, port: u16) -> String {
        format!("ws://{}:{}{}", self.automation.ws_host, port, urnav_protocol::SESSION_PATH)
    }

    pub fn clamp_in_place(&mut self) {
        self.appearance.glass_opacity = self.appearance.glass_opacity.clamp(0.42, 0.98);
        self.appearance.blur_intensity = self.appearance.blur_intensity.clamp(0.0, 1.0);
        self.appearance.specular_rim = self.appearance.specular_rim.clamp(0.0, 1.5);
        self.appearance.edge_light_intensity = self.appearance.edge_light_intensity.clamp(0.0, 1.5);
        self.appearance.animation_speed = self.appearance.animation_speed.clamp(0.5, 2.0);
        self.appearance.parallax_intensity = self.appearance.parallax_intensity.clamp(0.0, 12.0);
        self.appearance.top_margin_pt = self.appearance.top_margin_pt.clamp(0.0, 64.0);
        self.appearance.bar_width_pt = self.appearance.bar_width_pt.clamp(580.0, 840.0);
        self.appearance.bar_height_pt = self.appearance.bar_height_pt.clamp(220.0, 390.0);
        self.appearance.offset_x_pt = self.appearance.offset_x_pt.clamp(-400.0, 400.0);
        self.appearance.offset_y_pt = self.appearance.offset_y_pt.clamp(0.0, 80.0);
        self.appearance.hover_delay_ms = self.appearance.hover_delay_ms.clamp(40, 900);
        self.appearance.hover_leave_delay_ms = self.appearance.hover_leave_delay_ms.clamp(80, 1500);
        self.appearance.corner_radius_pt = self.appearance.corner_radius_pt.clamp(10.0, 32.0);
        self.brain.request_timeout_secs = self.brain.request_timeout_secs.clamp(5, 180);
        self.automation.port_fallback_range = self.automation.port_fallback_range.clamp(1, 50);
        self.tools.max_clipboard_items = self.tools.max_clipboard_items.clamp(5, 200);
        if self.automation.ws_host.trim().is_empty() {
            self.automation.ws_host = DEFAULT_WS_HOST.to_string();
        }
    }
}

pub struct ConfigWatcher {
    path: PathBuf,
    last_mtime: Option<SystemTime>,
    last_len: u64,
}

impl ConfigWatcher {
    pub fn new(path: PathBuf) -> Self {
        let (last_mtime, last_len) = stat_sig(&path);
        Self { path, last_mtime, last_len }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn poll(&mut self) -> Option<UrnavConfig> {
        let (mtime, len) = stat_sig(&self.path);
        if mtime == self.last_mtime && len == self.last_len {
            return None;
        }
        let cfg = UrnavConfig::load(&self.path).ok()?;
        self.last_mtime = mtime;
        self.last_len = len;
        Some(cfg)
    }

    pub fn mark_synced(&mut self) {
        let (mtime, len) = stat_sig(&self.path);
        self.last_mtime = mtime;
        self.last_len = len;
    }
}

fn stat_sig(path: &Path) -> (Option<SystemTime>, u64) {
    match std::fs::metadata(path) {
        Ok(m) => (m.modified().ok(), m.len()),
        Err(_) => (None, 0),
    }
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_atomic_config_toml() {
        let dir = std::env::temp_dir().join(format!("urnav-cfg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");

        let mut cfg = UrnavConfig::default();
        cfg.appearance.theme = ThemePreset::WarmCloudCream;
        cfg.appearance.animation_speed = 9.0;
        cfg.appearance.bar_width_pt = 999.0; // clamped to 840
        cfg.automation.ws_port = 8770;
        cfg.automation.consent_mode = ConsentMode::FullAuto;
        cfg.save_atomic(&path).unwrap();

        let loaded = UrnavConfig::load(&path).unwrap();
        assert_eq!(loaded.appearance.theme, ThemePreset::WarmCloudCream);
        assert_eq!(loaded.appearance.animation_speed, 2.0);
        assert_eq!(loaded.appearance.bar_width_pt, 840.0);
        assert_eq!(loaded.automation.ws_port, 8770);
        assert_eq!(loaded.automation.consent_mode, ConsentMode::FullAuto);
        assert_eq!(loaded.automation.execution_mode, ExecutionMode::Live);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secret_mask_never_exposes_prefix() {
        let key = "URNAV_TEST_MASK_ENV_KEY_CHECK";
        unsafe { std::env::set_var(key, "sk-super-secret-value-9876") };
        let status = UrnavConfig::masked_key_status(key);
        assert!(!status.contains("super-secret"));
        assert!(status.contains("9876"));
        unsafe { std::env::remove_var(key) };
    }
}
