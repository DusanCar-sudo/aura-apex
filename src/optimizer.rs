use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    Auto,
    OpenCodeGo,
    OpenCodeZen,
    OpenRouter,
    Gemini,
    Groq,
    OpenAI,
    DeepSeek,
    Anthropic,
    LocalCustom,
}

impl Default for ProviderKind {
    fn default() -> Self {
        ProviderKind::Auto
    }
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 10] = [
        ProviderKind::Auto,
        ProviderKind::OpenCodeGo,
        ProviderKind::OpenCodeZen,
        ProviderKind::OpenRouter,
        ProviderKind::Gemini,
        ProviderKind::Groq,
        ProviderKind::OpenAI,
        ProviderKind::DeepSeek,
        ProviderKind::Anthropic,
        ProviderKind::LocalCustom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ProviderKind::Auto => "auto",
            ProviderKind::OpenCodeGo => "opencode-go",
            ProviderKind::OpenCodeZen => "opencode-zen",
            ProviderKind::OpenRouter => "openrouter",
            ProviderKind::Gemini => "gemini",
            ProviderKind::Groq => "groq",
            ProviderKind::OpenAI => "openai",
            ProviderKind::DeepSeek => "deepseek",
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::LocalCustom => "local-custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Auto => "Auto",
            ProviderKind::OpenCodeGo => "OpenCode Go",
            ProviderKind::OpenCodeZen => "OpenCode Zen",
            ProviderKind::OpenRouter => "OpenRouter",
            ProviderKind::Gemini => "Gemini",
            ProviderKind::Groq => "Groq",
            ProviderKind::OpenAI => "OpenAI",
            ProviderKind::DeepSeek => "DeepSeek",
            ProviderKind::Anthropic => "Anthropic",
            ProviderKind::LocalCustom => "Local / Custom",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            ProviderKind::Auto => "auto",
            ProviderKind::OpenCodeGo => "deepseek-v4.1-flash",
            ProviderKind::OpenCodeZen => "deepseek-v4.1-flash-free",
            ProviderKind::OpenRouter => "openrouter/free",
            ProviderKind::Gemini => "gemini-3.1-flash-lite",
            ProviderKind::Groq => "llama-3.3-70b-versatile",
            ProviderKind::OpenAI => "gpt-4o-mini",
            ProviderKind::DeepSeek => "deepseek-chat",
            ProviderKind::Anthropic => "claude-sonnet-4-20250514",
            ProviderKind::LocalCustom => "local-model",
        }
    }

    pub fn preset_models(self) -> &'static [&'static str] {
        match self {
            ProviderKind::OpenCodeGo => &[
                "deepseek-v4.1-flash",
                "deepseek-v4-pro",
                "qwen3.8-flash",
                "qwen3.8-max",
                "glm-5.3-flash",
                "glm-5.3",
                "minimax-m3.1-flash",
                "minimax-m3",
                "mimo-v2.6-flash",
                "kimi-k3",
            ],
            ProviderKind::OpenCodeZen => &[
                "deepseek-v4.1-flash-free",
                "mimo-v2.6-flash-free",
                "big-pickle",
                "gemini-3.5-flash-lite",
                "glm-5.3-flash",
                "gpt-5.4-mini",
            ],
            ProviderKind::OpenRouter => &[
                "openrouter/free",
                "google/gemini-2.5-flash",
                "deepseek/deepseek-chat",
                "anthropic/claude-sonnet-4",
                "openai/gpt-4o-mini",
                "qwen/qwen3-coder",
            ],
            ProviderKind::Gemini => &[
                "gemini-3.1-flash-lite",
                "gemini-3-flash-preview",
                "gemini-flash-latest",
                "gemini-pro-latest",
                "gemini-2.5-flash",
            ],
            ProviderKind::Groq => &[
                "llama-3.3-70b-versatile",
                "llama-3.1-8b-instant",
                "qwen/qwen3-32b",
            ],
            ProviderKind::OpenAI => &["gpt-4o-mini", "gpt-4.1-mini", "gpt-4.1", "o4-mini"],
            ProviderKind::DeepSeek => &["deepseek-chat", "deepseek-reasoner"],
            ProviderKind::Anthropic => &["claude-sonnet-4-20250514", "claude-haiku-4-5-20251001"],
            _ => &[],
        }
    }

    pub fn env_names(self) -> &'static [&'static str] {
        match self {
            ProviderKind::OpenCodeGo => &["OPENCODE_GO_API_KEY", "OPENCODE_API_KEY"],
            ProviderKind::OpenCodeZen => &["OPENCODE_API_KEY", "OPENCODE_GO_API_KEY"],
            ProviderKind::OpenRouter => &["OPENROUTER_API_KEY"],
            ProviderKind::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            ProviderKind::Groq => &["GROQ_API_KEY"],
            ProviderKind::OpenAI => &["OPENAI_API_KEY"],
            ProviderKind::DeepSeek => &["DEEPSEEK_API_KEY"],
            ProviderKind::Anthropic => &["ANTHROPIC_API_KEY"],
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OptimizerConfig {
    pub theme_id: String,
    pub provider: ProviderKind,
    /// Per-provider selected model ID so switching providers never leaks another provider's model.
    pub provider_models: HashMap<String, String>,
    /// Legacy single-model field kept only for backwards deserialization (ignored once migrated).
    #[serde(default, skip_serializing)]
    pub model_override: String,
    pub custom_base_url: String,
    pub custom_api_key: String,
    pub opencode_go_key: String,
    pub opencode_zen_key: String,
    pub openai_key: String,
    pub groq_key: String,
    pub deepseek_key: String,
    pub openrouter_key: String,
    pub gemini_key: String,
    pub anthropic_key: String,
    pub elevenlabs_key: String,
}

impl OptimizerConfig {
    pub fn config_path() -> PathBuf {
        let home = PathBuf::from(
            std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .unwrap_or_else(|_| ".".into()),
        );
        home.join(".aura").join("aura-cleaner-config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let mut cfg: Self = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        // Smooth migration if user previously tried putting opencode.ai in LocalCustom
        if cfg.custom_base_url.to_lowercase().contains("opencode.ai") {
            if cfg.opencode_go_key.trim().is_empty() && !cfg.custom_api_key.trim().is_empty() {
                cfg.opencode_go_key = cfg.custom_api_key.trim().to_string();
            }
            if cfg.provider == ProviderKind::LocalCustom {
                cfg.provider = ProviderKind::OpenCodeGo;
            }
            cfg.custom_base_url = "http://127.0.0.1:1234/v1".into();
            cfg.custom_api_key.clear();
            let _ = cfg.save();
        }
        if cfg.custom_base_url.trim().is_empty() {
            cfg.custom_base_url = "http://127.0.0.1:1234/v1".into();
        }
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, body).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn model_for(&self, p: ProviderKind) -> String {
        self.provider_models
            .get(p.id())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| p.default_model().to_string())
    }

    pub fn model_field_mut(&mut self, p: ProviderKind) -> &mut String {
        let key = p.id().to_string();
        self.provider_models.entry(key).or_default()
    }

    pub fn key_field_mut(&mut self, p: ProviderKind) -> Option<&mut String> {
        match p {
            ProviderKind::OpenCodeGo => Some(&mut self.opencode_go_key),
            ProviderKind::OpenCodeZen => Some(&mut self.opencode_zen_key),
            ProviderKind::OpenRouter => Some(&mut self.openrouter_key),
            ProviderKind::Gemini => Some(&mut self.gemini_key),
            ProviderKind::Groq => Some(&mut self.groq_key),
            ProviderKind::OpenAI => Some(&mut self.openai_key),
            ProviderKind::DeepSeek => Some(&mut self.deepseek_key),
            ProviderKind::Anthropic => Some(&mut self.anthropic_key),
            ProviderKind::LocalCustom => Some(&mut self.custom_api_key),
            ProviderKind::Auto => None,
        }
    }

    /// Resolve API key from: 1) in-app saved config, 2) env vars, 3) ~/.aura/keys.json or ~/.aura/.env.
    pub fn resolve_key(&self, p: ProviderKind) -> Option<(String, &'static str)> {
        let direct = match p {
            ProviderKind::OpenCodeGo => self.opencode_go_key.trim(),
            ProviderKind::OpenCodeZen => self.opencode_zen_key.trim(),
            ProviderKind::OpenRouter => self.openrouter_key.trim(),
            ProviderKind::Gemini => self.gemini_key.trim(),
            ProviderKind::Groq => self.groq_key.trim(),
            ProviderKind::OpenAI => self.openai_key.trim(),
            ProviderKind::DeepSeek => self.deepseek_key.trim(),
            ProviderKind::Anthropic => self.anthropic_key.trim(),
            ProviderKind::LocalCustom => self.custom_api_key.trim(),
            ProviderKind::Auto => "",
        };
        if !direct.is_empty() {
            return Some((direct.to_string(), "saved in app"));
        }
        for env_name in p.env_names() {
            if let Some(k) = load_aura_key(env_name) {
                return Some((k, "from ~/.aura / env"));
            }
        }
        None
    }

    pub fn resolve_elevenlabs_key(&self) -> Option<String> {
        if !self.elevenlabs_key.trim().is_empty() {
            return Some(self.elevenlabs_key.trim().to_string());
        }
        load_aura_key("ELEVENLABS_API_KEY")
    }

    pub fn has_any_cloud_key(&self) -> bool {
        [
            ProviderKind::OpenCodeGo,
            ProviderKind::OpenCodeZen,
            ProviderKind::OpenRouter,
            ProviderKind::Gemini,
            ProviderKind::Groq,
            ProviderKind::OpenAI,
            ProviderKind::DeepSeek,
            ProviderKind::Anthropic,
        ]
        .iter()
        .any(|&p| self.resolve_key(p).is_some())
    }

    pub fn active_status_label(&self, local_online: bool) -> (String, bool) {
        match self.provider {
            ProviderKind::Auto => {
                if local_online {
                    return ("Auto · Local LLM online".into(), true);
                }
                for p in [
                    ProviderKind::OpenCodeGo,
                    ProviderKind::OpenRouter,
                    ProviderKind::Gemini,
                    ProviderKind::Groq,
                    ProviderKind::DeepSeek,
                    ProviderKind::OpenAI,
                    ProviderKind::Anthropic,
                ] {
                    if let Some((_, src)) = self.resolve_key(p) {
                        return (format!("Auto · {} ({})", p.label(), src), true);
                    }
                }
                ("No API key set — click API Keys".into(), false)
            }
            ProviderKind::LocalCustom => (format!("Local · {}", self.custom_base_url), true),
            p => {
                let m = self.model_for(p);
                if let Some((_, src)) = self.resolve_key(p) {
                    (format!("{} · {} ({})", p.label(), m, src), true)
                } else {
                    (format!("{} · API key needed", p.label()), false)
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChatTurn {
    pub role: String, // "user" | "assistant"
    pub text: String,
    pub script: Option<String>,
    pub backend: Option<String>,
}

pub struct OptimizerState {
    pub config: OptimizerConfig,
    pub show_key_panel: bool,
    pub reveal_keys: bool,
    pub testing_key: bool,
    pub key_test_status: Option<(bool, String)>,
    pub fetching_models: bool,
    pub fetched_models: HashMap<String, Vec<String>>,
    pub prompt: String,
    pub turns: Vec<ChatTurn>,
    pub busy: bool,
    pub speak_replies: bool,
    pub last_error: Option<String>,
}

impl Default for OptimizerState {
    fn default() -> Self {
        let config = OptimizerConfig::load();
        let show_key_panel = !config.has_any_cloud_key();
        Self {
            config,
            show_key_panel,
            reveal_keys: false,
            testing_key: false,
            key_test_status: None,
            fetching_models: false,
            fetched_models: HashMap::new(),
            prompt: String::new(),
            turns: vec![ChatTurn {
                role: "assistant".into(),
                text: "Run a Full System Audit in Diagnostics so I can measure CPU throttling, memory bandwidth, disk IOPS, power draw, and failed services — then ask me to fix your weak points or pick a profile below.".into(),
                script: None,
                backend: Some("Aura Optimizer".into()),
            }],
            busy: false,
            speak_replies: false,
            last_error: None,
        }
    }
}

pub fn load_aura_key(name: &str) -> Option<String> {
    if let Ok(v) = std::env::var(name) {
        if !v.trim().is_empty() {
            return Some(v.trim().to_string());
        }
    }
    let home = PathBuf::from(
        std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into()),
    );
    if let Ok(raw) = fs::read_to_string(home.join(".aura").join("keys.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(s) = val.get(name).and_then(|v| v.as_str()) {
                if !s.trim().is_empty() {
                    return Some(s.trim().to_string());
                }
            }
        }
    }
    if let Ok(raw) = fs::read_to_string(home.join(".aura").join(".env")) {
        for line in raw.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix(&format!("{name}=")) {
                let v = rest.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn fresh_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}_{nanos:x}_{}", std::process::id())
}

fn strip_gateway_prefix<'a>(p: ProviderKind, raw: &'a str) -> &'a str {
    let s = raw.trim();
    match p {
        ProviderKind::OpenCodeGo => s
            .strip_prefix("opencode-go/")
            .or_else(|| s.strip_prefix("go-anthropic/"))
            .or_else(|| s.strip_prefix("opencode/"))
            .unwrap_or(s),
        ProviderKind::OpenCodeZen => s
            .strip_prefix("opencode/")
            .or_else(|| s.strip_prefix("zen/"))
            .unwrap_or(s),
        ProviderKind::Gemini => s.strip_prefix("models/").or_else(|| s.strip_prefix("gemini/")).unwrap_or(s),
        _ => s,
    }
}

fn base_url_for(p: ProviderKind, cfg: &OptimizerConfig) -> String {
    match p {
        ProviderKind::OpenCodeGo => {
            load_aura_key("OPENCODE_GO_BASE_URL").unwrap_or_else(|| "https://opencode.ai/zen/go/v1".into())
        }
        ProviderKind::OpenCodeZen => {
            load_aura_key("OPENCODE_BASE_URL").unwrap_or_else(|| "https://opencode.ai/zen/v1".into())
        }
        ProviderKind::OpenRouter => {
            load_aura_key("OPENROUTER_BASE_URL").unwrap_or_else(|| "https://openrouter.ai/api/v1".into())
        }
        ProviderKind::Groq => "https://api.groq.com/openai/v1".into(),
        ProviderKind::OpenAI => "https://api.openai.com/v1".into(),
        ProviderKind::DeepSeek => "https://api.deepseek.com".into(),
        ProviderKind::LocalCustom => cfg.custom_base_url.trim().trim_end_matches('/').to_string(),
        _ => String::new(),
    }
}

fn strip_think_tags(raw: &str) -> String {
    let mut s = raw.to_string();
    while let Some(start) = s.find("<think>") {
        if let Some(end_rel) = s[start..].find("</think>") {
            let end = start + end_rel + "</think>".len();
            s.replace_range(start..end, "");
        } else {
            s.truncate(start);
            break;
        }
    }
    s.trim().to_string()
}

/// Remove the first fenced code block from prose so the reply bubble shows clean
/// diagnosis bullets while the dedicated Script box below holds the clean executable commands
/// (no accidental ```bash fences when copying!).
pub fn strip_code_block_from_prose(md: &str) -> String {
    let Some(start) = md.find("```") else {
        return md.trim().to_string();
    };
    let after = &md[start + 3..];
    let Some(nl) = after.find('\n') else {
        return md.trim().to_string();
    };
    let body = &after[nl + 1..];
    let Some(end_rel) = body.find("```") else {
        return md.trim().to_string();
    };
    let before_txt = md[..start].trim();
    let after_txt = body[end_rel + 3..].trim();
    match (before_txt.is_empty(), after_txt.is_empty()) {
        (true, true) => "Here is your ready-to-run optimization script:".into(),
        (false, true) => before_txt.to_string(),
        (true, false) => after_txt.to_string(),
        (false, false) => format!("{before_txt}\n\n{after_txt}"),
    }
}

fn call_openai_compat(
    http: &Client,
    provider: ProviderKind,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    sys: &str,
    user_msg: &str,
    max_tokens: u32,
) -> Result<String, String> {
    let wire_model = strip_gateway_prefix(provider, model);
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let mut req = http
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&serde_json::json!({
            "model": wire_model,
            "messages": [
                {"role": "system", "content": sys},
                {"role": "user", "content": user_msg}
            ],
            "temperature": 0.2,
            "max_tokens": max_tokens
        }))
        .timeout(std::time::Duration::from_secs(65));

    if let Some(k) = api_key {
        if !k.trim().is_empty() {
            req = req.bearer_auth(k.trim());
        }
    }

    if provider == ProviderKind::OpenCodeGo || provider == ProviderKind::OpenCodeZen || url.contains("opencode.ai") {
        req = req
            .header("User-Agent", "opencode/1.2.0")
            .header("x-opencode-session", fresh_id("ses"))
            .header("x-opencode-request", fresh_id("req"))
            .header("x-opencode-client", "cli");
    } else if provider == ProviderKind::OpenRouter || url.contains("openrouter.ai") {
        req = req
            .header("HTTP-Referer", "https://leanproiq.com")
            .header("X-Title", "AURA-APEX");
    }

    let resp = req.send().map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let body_txt = resp.text().unwrap_or_default();
    if !status.is_success() {
        let preview: String = body_txt.chars().take(220).collect();
        return Err(format!("HTTP {} — {}", status.as_u16(), preview));
    }
    let json: serde_json::Value = serde_json::from_str(&body_txt).map_err(|e| format!("Bad JSON: {e}"))?;
    // NEVER leak internal `reasoning_content` chain-of-thought to the user!
    let raw_content = json
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(strip_think_tags)
        .filter(|s| !s.is_empty());
    raw_content.ok_or_else(|| {
        "Model exhausted its token budget during reasoning without producing a final answer. Try again or pick a faster non-reasoning model.".into()
    })
}

/// Native Google Gemini REST API — works on BOTH legacy AIza... keys and new AQ.... keys.
fn call_gemini_native(
    http: &Client,
    api_key: &str,
    model: &str,
    sys: &str,
    user_msg: &str,
    max_tokens: u32,
) -> Result<String, String> {
    let wire_model = strip_gateway_prefix(ProviderKind::Gemini, model);
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{wire_model}:generateContent");
    let resp = http
        .post(&url)
        .header("Content-Type", "application/json")
        .header("x-goog-api-key", api_key.trim())
        .json(&serde_json::json!({
            "systemInstruction": {
                "parts": [{"text": sys}]
            },
            "contents": [{
                "role": "user",
                "parts": [{"text": user_msg}]
            }],
            "generationConfig": {
                "temperature": 0.2,
                "maxOutputTokens": max_tokens
            }
        }))
        .timeout(std::time::Duration::from_secs(40))
        .send()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let body_txt = resp.text().unwrap_or_default();
    if !status.is_success() {
        let preview: String = body_txt.chars().take(220).collect();
        return Err(format!("HTTP {} — {}", status.as_u16(), preview));
    }
    let json: serde_json::Value = serde_json::from_str(&body_txt).map_err(|e| format!("Bad JSON: {e}"))?;
    let parts = json
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Gemini returned no candidates".to_string())?;
    let mut joined = String::new();
    for part in parts {
        if part.get("thought").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
            joined.push_str(t);
        }
    }
    let trimmed = joined.trim();
    if trimmed.is_empty() {
        Err("Gemini returned empty response text".into())
    } else {
        Ok(trimmed.to_string())
    }
}

fn call_anthropic(
    http: &Client,
    base_url: &str,
    api_key: &str,
    model: &str,
    sys: &str,
    user_msg: &str,
    max_tokens: u32,
) -> Result<String, String> {
    let url = format!("{}/messages", base_url.trim_end_matches('/'));
    let resp = http
        .post(&url)
        .header("x-api-key", api_key.trim())
        .header("anthropic-version", "2023-06-01")
        .json(&serde_json::json!({
            "model": model.trim(),
            "system": sys,
            "max_tokens": max_tokens,
            "messages": [{"role": "user", "content": user_msg}]
        }))
        .timeout(std::time::Duration::from_secs(40))
        .send()
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let body_txt = resp.text().unwrap_or_default();
    if !status.is_success() {
        let preview: String = body_txt.chars().take(220).collect();
        return Err(format!("HTTP {} — {}", status.as_u16(), preview));
    }
    let json: serde_json::Value = serde_json::from_str(&body_txt).map_err(|e| format!("Bad JSON: {e}"))?;
    json.pointer("/content/0/text")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| "Anthropic returned empty content".into())
}

/// Fetch live available models for the selected provider so users never guess model IDs.
pub fn fetch_live_models(http: &Client, cfg: &OptimizerConfig, provider: ProviderKind) -> Result<Vec<String>, String> {
    match provider {
        ProviderKind::Auto => Ok(Vec::new()),
        ProviderKind::Anthropic => Ok(provider.preset_models().iter().map(|s| s.to_string()).collect()),
        ProviderKind::Gemini => {
            let (key, _) = cfg
                .resolve_key(ProviderKind::Gemini)
                .ok_or_else(|| "Enter a Gemini API key first.".to_string())?;
            let resp = http
                .get("https://generativelanguage.googleapis.com/v1beta/models")
                .header("x-goog-api-key", key.trim())
                .timeout(std::time::Duration::from_secs(12))
                .send()
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let json: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
            let mut models: Vec<String> = json
                .get("models")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                .map(|s| s.trim_start_matches("models/").to_string())
                .filter(|m| (m.contains("flash") || m.contains("pro")) && !m.contains("tts") && !m.contains("image"))
                .take(24)
                .collect();
            if models.is_empty() {
                models = provider.preset_models().iter().map(|s| s.to_string()).collect();
            }
            Ok(models)
        }
        other => {
            let base = base_url_for(other, cfg);
            let url = format!("{}/models", base.trim_end_matches('/'));
            let mut req = http
                .get(&url)
                .header("User-Agent", "opencode/1.2.0")
                .timeout(std::time::Duration::from_secs(12));
            if let Some((key, _)) = cfg.resolve_key(other) {
                req = req.bearer_auth(key);
            }
            let resp = req.send().map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let json: serde_json::Value = resp.json().map_err(|e| e.to_string())?;
            let mut models: Vec<String> = json
                .get("data")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("id").and_then(|n| n.as_str()))
                .map(|s| s.to_string())
                .take(36)
                .collect();
            if other == ProviderKind::OpenRouter {
                if !models.iter().any(|m| m == "openrouter/free") {
                    models.insert(0, "openrouter/free".into());
                }
            }
            if models.is_empty() {
                models = other.preset_models().iter().map(|s| s.to_string()).collect();
            }
            Ok(models)
        }
    }
}

fn dispatch_single_provider(
    http: &Client,
    cfg: &OptimizerConfig,
    p: ProviderKind,
    sys: &str,
    user_msg: &str,
    max_tokens: u32,
    local_base_url: Option<&str>,
    local_model: Option<&str>,
) -> Result<(String, String), String> {
    let model = if p == ProviderKind::LocalCustom {
        let saved = cfg.provider_models.get(p.id()).map(|s| s.trim()).unwrap_or("");
        if !saved.is_empty() {
            saved.to_string()
        } else {
            local_model.unwrap_or("local-model").to_string()
        }
    } else {
        cfg.model_for(p)
    };

    match p {
        ProviderKind::LocalCustom => {
            let base = if cfg.provider == ProviderKind::LocalCustom {
                cfg.custom_base_url.trim().trim_end_matches('/').to_string()
            } else {
                local_base_url
                    .unwrap_or("http://127.0.0.1:1234/v1")
                    .trim_end_matches('/')
                    .to_string()
            };
            let key = cfg.resolve_key(ProviderKind::LocalCustom).map(|(k, _)| k);
            let out = call_openai_compat(http, p, &base, key.as_deref(), &model, sys, user_msg, max_tokens)?;
            Ok((format!("Local ({model})"), out))
        }
        ProviderKind::Gemini => {
            let (key, _) = cfg
                .resolve_key(ProviderKind::Gemini)
                .ok_or_else(|| "Set your Gemini API key in API Keys above.".to_string())?;
            let out = call_gemini_native(http, &key, &model, sys, user_msg, max_tokens)?;
            Ok((format!("Gemini ({model})"), out))
        }
        ProviderKind::Anthropic => {
            let (key, _) = cfg
                .resolve_key(ProviderKind::Anthropic)
                .ok_or_else(|| "Set your Anthropic API key in API Keys above.".to_string())?;
            let out = call_anthropic(http, "https://api.anthropic.com/v1", &key, &model, sys, user_msg, max_tokens)?;
            Ok((format!("Anthropic ({model})"), out))
        }
        other => {
            let (key, _) = cfg
                .resolve_key(other)
                .ok_or_else(|| format!("Set your {} API key in API Keys above.", other.label()))?;
            let base = base_url_for(other, cfg);
            // OpenCode Go Claude models can route via Anthropic /messages if requested with claude-*
            let wire = strip_gateway_prefix(other, &model);
            let out = if other == ProviderKind::OpenCodeGo && wire.starts_with("claude-") {
                call_anthropic(http, &base, &key, wire, sys, user_msg, max_tokens)
                    .or_else(|_| call_openai_compat(http, other, &base, Some(&key), wire, sys, user_msg, max_tokens))?
            } else {
                call_openai_compat(http, other, &base, Some(&key), wire, sys, user_msg, max_tokens)?
            };
            Ok((format!("{} ({wire})", other.label()), out))
        }
    }
}

pub fn test_provider_connection(
    http: &Client,
    cfg: &OptimizerConfig,
    local_base_url: Option<&str>,
    local_model: Option<&str>,
) -> Result<String, String> {
    let sys = "Reply with OK.";
    let usr = "Reply with OK.";
    // Use 1024 tokens for connection test so reasoning models have plenty of headroom to emit "OK"
    if cfg.provider == ProviderKind::Auto {
        if local_base_url.is_some() && local_model.is_some() {
            let (lbl, _) = dispatch_single_provider(
                http,
                cfg,
                ProviderKind::LocalCustom,
                sys,
                usr,
                1024,
                local_base_url,
                local_model,
            )?;
            return Ok(format!("Connected: {lbl}"));
        }
        let mut last_err = "No API key configured. Pick a provider and paste your API key first.".to_string();
        for p in [
            ProviderKind::OpenCodeGo,
            ProviderKind::OpenRouter,
            ProviderKind::Gemini,
            ProviderKind::Groq,
            ProviderKind::DeepSeek,
            ProviderKind::OpenAI,
            ProviderKind::Anthropic,
        ] {
            if cfg.resolve_key(p).is_some() {
                match dispatch_single_provider(http, cfg, p, sys, usr, 1024, local_base_url, local_model) {
                    Ok((lbl, _)) => return Ok(format!("Connected: {lbl}")),
                    Err(e) => last_err = format!("{}: {e}", p.label()),
                }
            }
        }
        Err(last_err)
    } else {
        let (lbl, _) = dispatch_single_provider(
            http,
            cfg,
            cfg.provider,
            sys,
            usr,
            1024,
            local_base_url,
            local_model,
        )?;
        Ok(format!("Connected: {lbl}"))
    }
}

pub fn ask_optimizer(
    http: &Client,
    cfg: &OptimizerConfig,
    user_goal: &str,
    telemetry_summary: &str,
    audit_brief: Option<&str>,
    local_base_url: Option<&str>,
    local_model: Option<&str>,
) -> Result<(String, String, Option<String>), String> {
    let shell_kind = if cfg!(target_os = "windows") { "powershell" } else { "bash" };
    let audit_section = match audit_brief {
        Some(b) => format!("\n\nLATEST MEASURED WEAK-POINT AUDIT REPORT:\n{b}"),
        None => "\n\n(No stress audit run yet — use live sensor snapshot below.)".into(),
    };

    let sys = format!(
        "You are Aura System Optimizer speaking directly to the workstation owner.\n\
        Target OS: {} ({})\n\
        Live hardware telemetry:\n{telemetry_summary}{audit_section}\n\n\
        STRICT OUTPUT RULES:\n\
        - Speak directly to the user. NEVER write internal thinking, meta-commentary, or instructions to another agent.\n\
        - First: 2-4 crisp bullet points citing the exact measured numbers and weak points from this machine.\n\
        - Second: ONE clean, safe, reversible ```{shell_kind} code block with ready-to-run commands (no placeholders, inline comments explaining each step).",
        std::env::consts::OS,
        std::env::consts::ARCH,
    );

    let finalize = |lbl: String, content: String| -> (String, String, Option<String>) {
        let script = extract_code_block(&content);
        let prose = if script.is_some() {
            strip_code_block_from_prose(&content)
        } else {
            content
        };
        (lbl, prose, script)
    };

    if cfg.provider != ProviderKind::Auto {
        let (lbl, content) = dispatch_single_provider(
            http,
            cfg,
            cfg.provider,
            &sys,
            user_goal,
            4096,
            local_base_url,
            local_model,
        )?;
        return Ok(finalize(lbl, content));
    }

    // Auto mode: 1) Local LLM if online
    if local_base_url.is_some() && local_model.is_some() {
        if let Ok((lbl, content)) = dispatch_single_provider(
            http,
            cfg,
            ProviderKind::LocalCustom,
            &sys,
            user_goal,
            4096,
            local_base_url,
            local_model,
        ) {
            return Ok(finalize(lbl, content));
        }
    }

    // Auto mode: 2) Try configured cloud providers in priority order
    let mut errs = Vec::new();
    for p in [
        ProviderKind::OpenCodeGo,
        ProviderKind::OpenCodeZen,
        ProviderKind::OpenRouter,
        ProviderKind::Gemini,
        ProviderKind::Groq,
        ProviderKind::DeepSeek,
        ProviderKind::OpenAI,
        ProviderKind::Anthropic,
    ] {
        if cfg.resolve_key(p).is_some() {
            match dispatch_single_provider(http, cfg, p, &sys, user_goal, 4096, local_base_url, local_model) {
                Ok((lbl, content)) => return Ok(finalize(lbl, content)),
                Err(e) => errs.push(format!("{}: {e}", p.label())),
            }
        }
    }

    // Auto mode: 3) Deterministic fallback with clear reason why cloud didn't respond
    let g = user_goal.to_lowercase();
    let offline_script = if cfg!(target_os = "windows") {
        if g.contains("trip") || g.contains("battery") {
            "# Trip Battery Saver Profile (Windows PowerShell)\npowercfg /setactive a1841308-3541-4fab-bc81-f71556f20b4a\npowercfg /setdcvalueindex SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX 75\npowercfg /setactive SCHEME_CURRENT\nWrite-Host 'Battery endurance plan active.'"
        } else {
            "# Balanced Performance & Cache Trim (Windows PowerShell)\npowercfg /setactive 381b4222-f694-41f0-9685-ff5bb260df2e\nCleanmgr /sagerun:1\nGet-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 8 Name, @{N='MB';E={[math]::Round($_.WorkingSet64/1MB,0)}}"
        }
    } else if g.contains("trip") || g.contains("battery") {
        "#!/usr/bin/env bash\n# Trip Battery Endurance Profile\nsudo -n cpupower frequency-set -g powersave\nbrightnessctl set 40%\nbluetoothctl power off\nsystemctl --user stop jellyfin.service lmstudio-server.service 2>/dev/null || true\necho 'Battery endurance profile applied.'"
    } else if g.contains("temp") || g.contains("cool") || g.contains("fan") || g.contains("thermal") {
        "#!/usr/bin/env bash\n# Thermal Relief & Quiet Fan Profile\nsudo -n cpupower frequency-set -g schedutil\necho 'low' | sudo -n tee /sys/class/drm/card1/device/power_dpm_force_performance_level 2>/dev/null || true\nsensors"
    } else {
        "#!/usr/bin/env bash\n# Measured Weak-Point Remediation\nsudo -n cpupower frequency-set -g schedutil\nsudo -n sysctl -w vm.swappiness=15\nsystemctl --failed --no-pager; systemctl --user --failed --no-pager\nfree -h && df -h /"
    };

    let note = if errs.is_empty() {
        "No API key or local LLM responded, so I generated a deterministic fallback script. Open 'API Keys & Provider' above to connect OpenCode Go, OpenRouter, Gemini, Groq, or a local model:".to_string()
    } else {
        format!(
            "Cloud providers failed ({}), so I generated a deterministic fallback script:",
            errs.into_iter().take(2).collect::<Vec<_>>().join(" | ")
        )
    };
    Ok((
        "Offline Rule Engine".into(),
        note,
        Some(offline_script.to_string()),
    ))
}

pub fn extract_code_block(md: &str) -> Option<String> {
    let start = md.find("```")?;
    let after = &md[start + 3..];
    let nl = after.find('\n')?;
    let body = &after[nl + 1..];
    let end = body.find("```")?;
    let code = body[..end].trim();
    if code.is_empty() {
        None
    } else {
        Some(code.to_string())
    }
}

pub fn speak_text_async(http: Client, elevenlabs_key: Option<String>, text: String) {
    std::thread::spawn(move || {
        let Some(key) = elevenlabs_key else { return };
        let spoken: String = text.chars().filter(|c| *c != '`' && *c != '*').take(360).collect();
        if spoken.trim().is_empty() {
            return;
        }
        let url = "https://api.elevenlabs.io/v1/text-to-speech/EXAVITQu4vr4xnSDxMaL?output_format=mp3_44100_128&optimize_streaming_latency=4";
        if let Ok(resp) = http
            .post(url)
            .header("xi-api-key", key)
            .json(&serde_json::json!({
                "text": spoken,
                "model_id": "eleven_flash_v2_5"
            }))
            .timeout(std::time::Duration::from_secs(12))
            .send()
        {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes() {
                    let tmp = std::env::temp_dir().join("aura_cleaner_voice.mp3");
                    if fs::write(&tmp, &bytes).is_ok() {
                        let _ = Command::new("ffplay")
                            .args(["-nodisp", "-autoexit", "-loglevel", "quiet"])
                            .arg(&tmp)
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status();
                    }
                }
            }
        }
    });
}
