use crate::winproc::hidden;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Desktop,
    Cli,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppProfile {
    pub id: String,
    pub name: String,
    pub kind: AppKind,
    pub executable: String,
    #[serde(default, alias = "electron_args")]
    pub electron_args: bool,
    #[serde(alias = "probe_url")]
    pub probe_url: String,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RunningAppPolicy {
    #[default]
    Ask,
    Restart,
    Ignore,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(alias = "proxy_host")]
    pub proxy_host: String,
    #[serde(alias = "proxy_port")]
    pub proxy_port: u16,
    #[serde(default, alias = "running_app_policy")]
    pub running_app_policy: RunningAppPolicy,
    #[serde(default = "default_close_to_tray", alias = "close_to_tray")]
    pub close_to_tray: bool,
    pub apps: Vec<AppProfile>,
}

fn default_close_to_tray() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            proxy_host: "127.0.0.1".into(),
            proxy_port: detect_clash_port().unwrap_or(7897),
            running_app_policy: RunningAppPolicy::Ask,
            close_to_tray: true,
            apps: builtin_apps(),
        }
    }
}

impl Settings {
    pub fn load() -> (Self, Option<String>) {
        let path = config_path();
        let mut settings = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(settings) => settings,
                Err(error) => {
                    return (
                        Self::default(),
                        Some(format!("配置解析失败，已使用默认值：{error}")),
                    );
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                return (
                    Self::default(),
                    Some(format!("配置读取失败，已使用默认值：{error}")),
                );
            }
        };

        for app in builtin_apps() {
            if !settings.apps.iter().any(|item| item.id == app.id) {
                settings.apps.push(app);
            }
        }
        (settings, None)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = config_path();
        let parent = path.parent().ok_or("无法确定配置目录")?;
        fs::create_dir_all(parent).map_err(|error| format!("创建配置目录失败：{error}"))?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| format!("配置序列化失败：{error}"))?;
        fs::write(&path, text).map_err(|error| format!("保存配置失败：{error}"))
    }
}

pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ProxyLane")
        .join("config.json")
}

fn builtin_apps() -> Vec<AppProfile> {
    vec![
        AppProfile {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            kind: AppKind::Desktop,
            executable: detect_antigravity().unwrap_or_default(),
            electron_args: true,
            probe_url: "https://www.googleapis.com/oauth2/v3/tokeninfo".into(),
            custom: false,
        },
        AppProfile {
            id: "gemini".into(),
            name: "Gemini".into(),
            kind: AppKind::Desktop,
            executable: detect_gemini().unwrap_or_default(),
            electron_args: false,
            probe_url: "https://gemini.google.com/app".into(),
            custom: false,
        },
        AppProfile {
            id: "claude-desktop".into(),
            name: "Claude".into(),
            kind: AppKind::Desktop,
            executable: detect_claude_desktop().unwrap_or_default(),
            electron_args: true,
            probe_url: "https://claude.ai/".into(),
            custom: false,
        },
        AppProfile {
            id: "chatgpt".into(),
            name: "ChatGPT".into(),
            kind: AppKind::Desktop,
            executable: detect_chatgpt_desktop().unwrap_or_default(),
            electron_args: true,
            probe_url: "https://chatgpt.com/".into(),
            custom: false,
        },
        AppProfile {
            id: "codex".into(),
            name: "Codex CLI".into(),
            kind: AppKind::Cli,
            executable: detect_npm_command("codex").unwrap_or_default(),
            electron_args: false,
            probe_url: "https://api.openai.com/v1/models".into(),
            custom: false,
        },
        AppProfile {
            id: "claude".into(),
            name: "Claude Code".into(),
            kind: AppKind::Cli,
            executable: detect_npm_command("claude").unwrap_or_default(),
            electron_args: false,
            probe_url: "https://api.anthropic.com/v1/models".into(),
            custom: false,
        },
    ]
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClashStatus {
    pub detected: bool,
    pub mixed_port: Option<u16>,
    pub mode: Option<String>,
    pub system_proxy: Option<bool>,
    pub tun_mode: Option<bool>,
    pub core: Option<String>,
}

pub fn read_clash_status() -> ClashStatus {
    let Some(dir) = dirs::config_dir()
        .map(|base| base.join("io.github.clash-verge-rev.clash-verge-rev"))
    else {
        return ClashStatus::default();
    };
    let verge_path = dir.join("verge.yaml");
    let config_path = dir.join("config.yaml");
    let verge_text = fs::read_to_string(&verge_path).ok();
    let config_text = fs::read_to_string(&config_path).ok();
    if verge_text.is_none() && config_text.is_none() {
        return ClashStatus::default();
    }

    let mixed_port = verge_text
        .as_deref()
        .and_then(parse_clash_port)
        .or_else(|| config_text.as_deref().and_then(|t| parse_yaml_u16(t, "mixed-port:")));
    let system_proxy = verge_text
        .as_deref()
        .and_then(|t| parse_yaml_bool(t, "enable_system_proxy:"));
    let tun_mode = verge_text
        .as_deref()
        .and_then(|t| parse_yaml_bool(t, "enable_tun_mode:"));
    let core = verge_text
        .as_deref()
        .and_then(|t| parse_yaml_str(t, "clash_core:"));
    let mode = config_text
        .as_deref()
        .and_then(|t| parse_yaml_str(t, "mode:"));

    ClashStatus {
        detected: true,
        mixed_port,
        mode,
        system_proxy,
        tun_mode,
        core,
    }
}

pub fn detect_clash_port() -> Option<u16> {
    read_clash_status().mixed_port
}

fn parse_yaml_str(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let trimmed = line.trim();
        let value = trimmed.strip_prefix(key)?.trim().trim_matches(['"', '\'']);
        (!value.is_empty()).then(|| value.to_string())
    })
}

fn parse_yaml_bool(text: &str, key: &str) -> Option<bool> {
    match parse_yaml_str(text, key)?.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn parse_yaml_u16(text: &str, key: &str) -> Option<u16> {
    parse_yaml_str(text, key)?.parse::<u16>().ok()
}

fn parse_clash_port(text: &str) -> Option<u16> {
    parse_yaml_u16(text, "verge_mixed_port:")
}

pub fn redetect_executable(profile: &AppProfile) -> Option<String> {
    match profile.id.as_str() {
        "antigravity" => detect_antigravity(),
        "gemini" => detect_gemini(),
        "claude-desktop" => detect_claude_desktop(),
        "chatgpt" => detect_chatgpt_desktop(),
        "codex" => detect_npm_command("codex"),
        "claude" => detect_npm_command("claude"),
        _ if !profile.executable.trim().is_empty() => find_on_path(profile.executable.trim()),
        _ => None,
    }
}

fn detect_antigravity() -> Option<String> {
    let local = dirs::data_local_dir()?;
    let candidates = [
        local.join("Programs/antigravity/Antigravity.exe"),
        local.join("Programs/Antigravity IDE/Antigravity IDE.exe"),
    ];
    candidates
        .iter()
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| find_on_path("Antigravity.exe"))
}

fn detect_gemini() -> Option<String> {
    let local = dirs::data_local_dir()?;
    let candidates = [
        local.join("Google/Gemini/Gemini.exe"),
        local.join("Programs/Gemini/Gemini.exe"),
    ];
    candidates
        .iter()
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| find_on_path("Gemini.exe"))
}

fn detect_claude_desktop() -> Option<String> {
    let local = dirs::data_local_dir()?;
    let candidates = [
        local.join("Microsoft/WindowsApps/claude-desktop.exe"),
        local.join("AnthropicClaude/claude.exe"),
        local.join("Programs/Claude/Claude.exe"),
    ];
    candidates
        .iter()
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| find_on_path("claude-desktop.exe"))
}

fn detect_chatgpt_desktop() -> Option<String> {
    let local = dirs::data_local_dir()?;
    let candidates = [
        local.join("Microsoft/WindowsApps/chatgpt-desktop.exe"),
        local.join("Programs/ChatGPT/ChatGPT.exe"),
    ];
    candidates
        .iter()
        .find(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| find_on_path("chatgpt-desktop.exe"))
}

fn detect_npm_command(name: &str) -> Option<String> {
    let roaming = dirs::config_dir()?;
    let command = roaming.join("npm").join(format!("{name}.cmd"));
    if command.is_file() {
        return Some(command.to_string_lossy().into_owned());
    }
    find_on_path(&format!("{name}.cmd")).or_else(|| find_on_path(name))
}

fn find_on_path(name: &str) -> Option<String> {
    let output = hidden("where.exe").arg(name).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clash_mixed_port() {
        assert_eq!(
            parse_clash_port("mixed-port: 1\nverge_mixed_port: 7897\n"),
            Some(7897)
        );
        assert_eq!(parse_clash_port("verge_mixed_port: invalid"), None);
    }

    #[test]
    fn old_config_defaults_to_asking() {
        let settings: Settings =
            serde_json::from_str(r#"{"proxy_host":"127.0.0.1","proxy_port":7897,"apps":[]}"#)
                .unwrap();
        assert_eq!(settings.running_app_policy, RunningAppPolicy::Ask);
        assert!(settings.close_to_tray);
    }

    #[test]
    fn builtin_gemini_disables_electron_args() {
        let apps = builtin_apps();
        let gemini = apps
            .iter()
            .find(|app| app.id == "gemini")
            .expect("gemini builtin profile missing");
        assert_eq!(gemini.kind, AppKind::Desktop);
        assert!(!gemini.electron_args);
        assert_eq!(gemini.probe_url, "https://gemini.google.com/app");
    }
}
