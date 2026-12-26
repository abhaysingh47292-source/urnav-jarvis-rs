//! Universal Cloud API key auto-loader.
//! Priority order (highest wins):
//! 1. `~/.config/urnav-jarvis/config.toml` (`%APPDATA%\urnav-jarvis\config.toml`)
//! 2. Local `.env` file (cwd, parent workspace root, or executable directory)
//! 3. System environment variables (`OPENROUTER_API_KEY`, `GEMINI_API_KEY`,
//!    `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`)

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::config::{CloudProvider, UrnavConfig};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySource {
    ConfigToml,
    DotEnv(PathBuf),
    SystemEnv(String),
}

impl KeySource {
    pub fn label(&self) -> String {
        match self {
            Self::ConfigToml => "config.toml".into(),
            Self::DotEnv(p) => {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                if name == ".env" || name.is_empty() {
                    ".env".into()
                } else {
                    name.into_owned()
                }
            }
            Self::SystemEnv(v) => format!("env:{v}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedKey {
    pub key: String,
    pub source: KeySource,
}

impl ResolvedKey {
    pub fn masked(&self) -> String {
        let trimmed = self.key.trim();
        let len = trimmed.len();
        if len <= 6 {
            format!("•••• ({len} chars, {})", self.source.label())
        } else {
            let tail: String = trimmed.chars().rev().take(4).collect::<String>().chars().rev().collect();
            format!("••••{tail} ({})", self.source.label())
        }
    }
}

/// Parses a `.env` file into key/value pairs (handles comments, `export `, and quotes).
pub fn parse_dotenv_str(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let stripped = line.strip_prefix("export ").unwrap_or(line).trim();
        let Some((k, v)) = stripped.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        let mut val = v.trim();
        if ((val.starts_with('"') && val.ends_with('"'))
            || (val.starts_with('\'') && val.ends_with('\'')))
            && val.len() >= 2
        {
            val = &val[1..val.len() - 1];
        }
        if !val.is_empty() {
            map.insert(key.to_string(), val.to_string());
        }
    }
    map
}

fn candidate_dotenv_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        paths.push(cwd.join(".env"));
        if let Some(parent) = cwd.parent() {
            paths.push(parent.join(".env"));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        paths.push(dir.join(".env"));
        if let Some(p1) = dir.parent() {
            paths.push(p1.join(".env"));
            if let Some(p2) = p1.parent() {
                paths.push(p2.join(".env"));
            }
        }
    }
    paths.push(UrnavConfig::default_path().parent().map(|p| p.join(".env")).unwrap_or_default());
    paths
}

pub fn load_dotenv_from_paths(paths: &[PathBuf]) -> Option<(PathBuf, HashMap<String, String>)> {
    for p in paths {
        if !p.as_os_str().is_empty()
            && p.is_file()
            && let Ok(text) = std::fs::read_to_string(p)
        {
            let map = parse_dotenv_str(&text);
            if !map.is_empty() {
                return Some((p.clone(), map));
            }
        }
    }
    None
}

pub fn env_var_name(provider: CloudProvider, cfg: &UrnavConfig) -> &str {
    match provider {
        CloudProvider::Groq => cfg.brain.groq_key_env.as_str(),
        CloudProvider::OpenRouter => cfg.brain.openrouter_key_env.as_str(),
        CloudProvider::Gemini => cfg.brain.gemini_key_env.as_str(),
        CloudProvider::OpenAi => cfg.brain.openai_key_env.as_str(),
        CloudProvider::Anthropic => cfg.brain.anthropic_key_env.as_str(),
        CloudProvider::Custom => cfg.brain.custom_key_env.as_str(),
    }
}

pub fn resolve_api_key_with_dotenv(
    provider: CloudProvider,
    cfg: &UrnavConfig,
    dotenv: Option<&(PathBuf, HashMap<String, String>)>,
) -> Option<ResolvedKey> {
    // Priority 1: config.toml stored key
    let stored = cfg.brain.stored_key(provider);
    if !stored.trim().is_empty() {
        return Some(ResolvedKey {
            key: stored.trim().to_string(),
            source: KeySource::ConfigToml,
        });
    }

    let env_name = env_var_name(provider, cfg);

    // Priority 2: local .env file
    if let Some((path, map)) = dotenv
        && let Some(val) = map.get(env_name).filter(|s| !s.trim().is_empty())
    {
        return Some(ResolvedKey {
            key: val.trim().to_string(),
            source: KeySource::DotEnv(path.clone()),
        });
    }

    // Priority 3: OS environment variable
    if let Ok(val) = std::env::var(env_name)
        && !val.trim().is_empty()
    {
        return Some(ResolvedKey {
            key: val.trim().to_string(),
            source: KeySource::SystemEnv(env_name.to_string()),
        });
    }
    None
}

pub fn resolve_api_key(provider: CloudProvider, cfg: &UrnavConfig) -> Option<ResolvedKey> {
    let paths = candidate_dotenv_paths();
    let dotenv = load_dotenv_from_paths(&paths);
    resolve_api_key_with_dotenv(provider, cfg, dotenv.as_ref())
}

/// Auto-attaches whichever cloud provider has an available key, honoring the user's
/// preferred provider first.
pub fn auto_detect_provider(cfg: &UrnavConfig) -> Option<(CloudProvider, ResolvedKey)> {
    let paths = candidate_dotenv_paths();
    let dotenv = load_dotenv_from_paths(&paths);
    let order = [
        cfg.brain.cloud_provider,
        CloudProvider::Groq,
        CloudProvider::Gemini,
        CloudProvider::OpenRouter,
        CloudProvider::OpenAi,
        CloudProvider::Anthropic,
        CloudProvider::Custom,
    ];
    for p in order {
        if let Some(res) = resolve_api_key_with_dotenv(p, cfg, dotenv.as_ref()) {
            return Some((p, res));
        }
    }
    None
}

pub fn has_any_cloud_key(cfg: &UrnavConfig) -> bool {
    auto_detect_provider(cfg).is_some()
}

pub fn save_key_status_line(provider: CloudProvider, cfg: &UrnavConfig) -> String {
    match resolve_api_key(provider, cfg) {
        Some(r) => format!("Ready · {}", r.masked()),
        None => format!("Not set ({})", env_var_name(provider, cfg)),
    }
}

/// Auto-detects the cloud provider from a pasted API key prefix.
pub fn detect_provider_from_key(raw: &str) -> Option<CloudProvider> {
    let k = raw.trim();
    if k.is_empty() {
        return None;
    }
    if k.starts_with("gsk_") {
        Some(CloudProvider::Groq)
    } else if k.starts_with("AIza") || k.starts_with("AQ.") {
        Some(CloudProvider::Gemini)
    } else if k.starts_with("sk-or-") {
        Some(CloudProvider::OpenRouter)
    } else if k.starts_with("sk-ant-") {
        Some(CloudProvider::Anthropic)
    } else if k.starts_with("sk-") {
        Some(CloudProvider::OpenAi)
    } else {
        None
    }
}

/// Loads a `.env` file directly from `path` (helper used by tests & CLI).
pub fn load_dotenv_file(path: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(path)
        .map(|s| parse_dotenv_str(&s))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotenv_parser_handles_quotes_comments_and_exports() {
        let parsed = parse_dotenv_str(
            "# comment\n\
             export OPENROUTER_API_KEY=\"sk-or-test-123456\"\n\
             GEMINI_API_KEY='gm-secret-9999'\n\
             EMPTY=\n\
             OPENAI_API_KEY=sk-openai-abcd\n",
        );
        assert_eq!(parsed.get("OPENROUTER_API_KEY").map(String::as_str), Some("sk-or-test-123456"));
        assert_eq!(parsed.get("GEMINI_API_KEY").map(String::as_str), Some("gm-secret-9999"));
        assert_eq!(parsed.get("OPENAI_API_KEY").map(String::as_str), Some("sk-openai-abcd"));
        assert!(!parsed.contains_key("EMPTY"));
    }

    #[test]
    fn key_priority_prefers_config_over_dotenv_over_env() {
        let mut cfg = UrnavConfig::default();
        let dotenv_map = parse_dotenv_str("OPENROUTER_API_KEY=from-dotenv-2222");
        let dotenv = (PathBuf::from(".env"), dotenv_map);
        let env_k = "URNAV_TEST_PRIORITY_KEY";
        cfg.brain.openrouter_key_env = env_k.into();
        unsafe { std::env::set_var(env_k, "from-env-3333") };

        // env wins when config & dotenv don't have it
        let r3 = resolve_api_key_with_dotenv(CloudProvider::OpenRouter, &cfg, Some(&dotenv)).unwrap();
        assert_eq!(r3.key, "from-env-3333");

        // dotenv wins when key matches
        let dotenv_match = (PathBuf::from(".env"), parse_dotenv_str(&format!("{env_k}=from-dotenv-2222")));
        let r2 = resolve_api_key_with_dotenv(CloudProvider::OpenRouter, &cfg, Some(&dotenv_match)).unwrap();
        assert_eq!(r2.key, "from-dotenv-2222");

        // config.toml wins over everything
        cfg.brain.api_keys.openrouter = "from-config-1111".into();
        let r1 = resolve_api_key_with_dotenv(CloudProvider::OpenRouter, &cfg, Some(&dotenv_match)).unwrap();
        assert_eq!(r1.key, "from-config-1111");
        assert!(!r1.masked().contains("from-config"));
        assert!(r1.masked().contains("1111"));

        unsafe { std::env::remove_var(env_k) };
    }

    #[test]
    fn detects_provider_from_key_prefixes() {
        assert_eq!(detect_provider_from_key("gsk_abc123"), Some(CloudProvider::Groq));
        assert_eq!(detect_provider_from_key("AQ.Ab8RN6test"), Some(CloudProvider::Gemini));
        assert_eq!(detect_provider_from_key("AIzaSyTest123"), Some(CloudProvider::Gemini));
        assert_eq!(detect_provider_from_key("sk-or-v1-abc"), Some(CloudProvider::OpenRouter));
        assert_eq!(detect_provider_from_key("sk-ant-api03-abc"), Some(CloudProvider::Anthropic));
        assert_eq!(detect_provider_from_key("sk-proj-abc"), Some(CloudProvider::OpenAi));
        assert_eq!(detect_provider_from_key(""), None);
    }
}
