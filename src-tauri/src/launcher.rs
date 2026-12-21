use crate::config::{AppKind, AppProfile};
use crate::winproc::hidden;
use serde::Serialize;
use std::path::Path;
use std::process::{Child, Command, Stdio};

#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxyStatus {
    pub enabled: bool,
    pub server: Option<String>,
    pub auto_config_url: Option<String>,
    pub gemini_proxy_resolver_enabled: bool,
}

pub struct LaunchOutcome {
    pub child: Child,
    pub message: String,
    pub tone: &'static str,
}

fn is_gemini_app(profile: &AppProfile) -> bool {
    profile.id.eq_ignore_ascii_case("gemini")
}

fn is_claude_desktop_app(profile: &AppProfile) -> bool {
    profile.id.eq_ignore_ascii_case("claude-desktop")
        || Path::new(profile.executable.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("claude-desktop.exe"))
}

fn is_chatgpt_desktop_app(profile: &AppProfile) -> bool {
    profile.id.eq_ignore_ascii_case("chatgpt")
        || Path::new(profile.executable.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("chatgpt-desktop.exe"))
}

fn running_process_name(profile: &AppProfile) -> Option<String> {
    if is_claude_desktop_app(profile) {
        return Some("Claude.exe".to_string());
    }
    if is_chatgpt_desktop_app(profile) {
        return Some("ChatGPT.exe".to_string());
    }
    Path::new(profile.executable.trim())
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
}

pub fn launch(
    profile: &AppProfile,
    proxy_url: &str,
    stop_existing: bool,
) -> Result<LaunchOutcome, String> {
    let executable = profile.executable.trim();
    if executable.is_empty() {
        return Err("请先填写程序路径，或点击“自动定位”".into());
    }
    if !Path::new(executable).is_file() {
        return Err("找不到程序文件，请检查路径".into());
    }

    let gemini = is_gemini_app(profile);
    if stop_existing && matches!(profile.kind, AppKind::Desktop) {
        stop_running_profile(profile)?;
        if gemini {
            stop_process_if_running("GeminiConnector.exe");
            stop_process_if_running("GeminiAppLauncher.exe");
        }
    }

    if gemini {
        ensure_gemini_proxy_resolver()?;
    }

    let mut command = match profile.kind {
        AppKind::Desktop => {
            let mut command = Command::new(executable);
            // Gemini 官方打包版会拦截 --proxy-server 并拒绝启动，强制跳过 Electron 命令行代理参数。
            if profile.electron_args && !gemini {
                command
                    .arg(format!("--proxy-server={proxy_url}"))
                    .arg("--proxy-bypass-list=localhost;127.0.0.1;[::1]");
                if is_chatgpt_desktop_app(profile) {
                    command.arg("--disable-quic");
                }
            }
            command
        }
        AppKind::Cli => {
            let mut command = Command::new("cmd.exe");
            command
                .args(["/c", "start", "", "cmd.exe", "/k"])
                .arg(executable);
            command
        }
    };

    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("HTTP_PROXY", proxy_url)
        .env("HTTPS_PROXY", proxy_url)
        .env("ALL_PROXY", proxy_url)
        .env("NO_PROXY", "localhost,127.0.0.1,::1")
        .env("http_proxy", proxy_url)
        .env("https_proxy", proxy_url)
        .env("all_proxy", proxy_url)
        .env("no_proxy", "localhost,127.0.0.1,::1");

    if matches!(profile.kind, AppKind::Desktop) {
        if let Some(parent) = Path::new(executable).parent() {
            command.current_dir(parent);
        }
    }

    let child = command
        .spawn()
        .map_err(|error| format!("启动失败：{error}"))?;

    let (message, tone) = if gemini {
        let status = read_system_proxy_status();
        build_gemini_launch_feedback(&status, proxy_url)
    } else {
        (
            format!("{} 已启动，代理仅作用于该进程。", profile.name),
            "success",
        )
    };

    Ok(LaunchOutcome {
        child,
        message,
        tone,
    })
}

fn build_gemini_launch_feedback(
    status: &SystemProxyStatus,
    proxy_url: &str,
) -> (String, &'static str) {
    let expected = proxy_url
        .trim()
        .strip_prefix("http://")
        .or_else(|| proxy_url.trim().strip_prefix("https://"))
        .unwrap_or(proxy_url.trim());

    if status.enabled {
        if let Some(server) = status.server.as_deref() {
            if proxy_server_matches(server, expected) {
                return (
                    format!(
                        "Gemini 已启动（已启用 EnableProxyResolver=1，走 Windows 系统代理 {server}；子进程已注入环境变量）。"
                    ),
                    "success",
                );
            }
            return (
                format!(
                    "Gemini 已启动（已启用 EnableProxyResolver=1），当前走 Windows 系统代理 {server}，与 ProxyLane 端口 {expected} 不同。"
                ),
                "warning",
            );
        }
        return (
            "Gemini 已启动（已启用 EnableProxyResolver=1），已开启系统代理但未配置代理服务器地址。".into(),
            "warning",
        );
    }

    if let Some(pac) = status.auto_config_url.as_deref() {
        return (
            format!(
                "Gemini 已启动（已启用 EnableProxyResolver=1，走系统 PAC 自动代理：{pac}）。"
            ),
            "success",
        );
    }

    (
        "Gemini 已启动（已启用 EnableProxyResolver=1），但当前 Windows 系统代理未开启；由于 Gemini 拒绝 --proxy-server 参数，请先开启系统代理或 TUN 模式。".into(),
        "warning",
    )
}

fn proxy_server_matches(system_server: &str, expected_host_port: &str) -> bool {
    let normalized_expected = expected_host_port.trim().to_ascii_lowercase();
    if normalized_expected.is_empty() {
        return false;
    }
    let trimmed = system_server.trim().to_ascii_lowercase();
    if trimmed == normalized_expected {
        return true;
    }
    trimmed.split(';').any(|entry| {
        let addr = entry
            .split_once('=')
            .map(|(_, value)| value)
            .unwrap_or(entry)
            .trim()
            .trim_start_matches("http://")
            .trim_start_matches("https://");
        addr == normalized_expected
    })
}

pub fn profile_is_running(profile: &AppProfile) -> Result<bool, String> {
    let Some(name) = running_process_name(profile) else {
        return Ok(false);
    };
    process_name_is_running(&name)
}

fn process_name_is_running(name: &str) -> Result<bool, String> {
    let output = hidden("tasklist.exe")
        .args(["/FI", &format!("IMAGENAME eq {name}"), "/FO", "CSV", "/NH"])
        .output()
        .map_err(|error| format!("无法检查程序运行状态：{error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.lines().any(|line| {
        line.to_ascii_lowercase()
            .starts_with(&format!("\"{}\"", name.to_ascii_lowercase()))
    }))
}

fn stop_running_profile(profile: &AppProfile) -> Result<(), String> {
    if !profile_is_running(profile)? {
        return Ok(());
    }
    let name = running_process_name(profile).ok_or("无法识别程序名称")?;
    let status = hidden("taskkill.exe")
        .args(["/IM", &name, "/T", "/F"])
        .status()
        .map_err(|error| format!("结束旧进程失败：{error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("结束旧进程失败：taskkill 退出码 {status}"))
    }
}

fn stop_process_if_running(name: &str) {
    if matches!(process_name_is_running(name), Ok(true)) {
        let _ = hidden("taskkill.exe").args(["/IM", name, "/T", "/F"]).status();
    }
}

#[cfg(windows)]
pub fn ensure_gemini_proxy_resolver() -> Result<(), String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_DWORD, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };

    let subkey = to_wide("Software\\Google\\GeminiApp");
    let value_name = to_wide("EnableProxyResolver");
    let mut hkey: HKEY = null_mut();

    let open_status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, subkey.as_ptr(), &mut hkey) };
    if open_status != ERROR_SUCCESS {
        return Err(format!(
            "写入 Gemini 代理开关注册表失败（错误码 {open_status}）"
        ));
    }

    let enabled: u32 = 1;
    let set_status = unsafe {
        RegSetValueExW(
            hkey,
            value_name.as_ptr(),
            0,
            REG_DWORD,
            (&enabled as *const u32).cast::<u8>(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }

    if set_status != ERROR_SUCCESS {
        return Err(format!(
            "设置 EnableProxyResolver=1 失败（错误码 {set_status}）"
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn ensure_gemini_proxy_resolver() -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub fn read_system_proxy_status() -> SystemProxyStatus {
    use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

    const INTERNET_SETTINGS: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    const GEMINI_APP_KEY: &str = "Software\\Google\\GeminiApp";

    let enabled = read_reg_dword(HKEY_CURRENT_USER, INTERNET_SETTINGS, "ProxyEnable")
        .is_some_and(|value| value != 0);
    let server = read_reg_string(HKEY_CURRENT_USER, INTERNET_SETTINGS, "ProxyServer");
    let auto_config_url = read_reg_string(HKEY_CURRENT_USER, INTERNET_SETTINGS, "AutoConfigURL");
    let gemini_proxy_resolver_enabled =
        read_reg_dword(HKEY_CURRENT_USER, GEMINI_APP_KEY, "EnableProxyResolver")
            .is_some_and(|value| value != 0);

    SystemProxyStatus {
        enabled,
        server,
        auto_config_url,
        gemini_proxy_resolver_enabled,
    }
}

#[cfg(not(windows))]
pub fn read_system_proxy_status() -> SystemProxyStatus {
    SystemProxyStatus::default()
}

#[cfg(windows)]
fn to_wide(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn read_reg_dword(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<u32> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, REG_DWORD, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);
    let mut hkey: HKEY = null_mut();
    let opened =
        unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if opened != ERROR_SUCCESS {
        return None;
    }

    let mut value: u32 = 0;
    let mut reg_type: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let queried = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            null_mut(),
            &mut reg_type,
            (&mut value as *mut u32).cast::<u8>(),
            &mut size,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }

    (queried == ERROR_SUCCESS && reg_type == REG_DWORD).then_some(value)
}

#[cfg(windows)]
fn read_reg_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);
    let mut hkey: HKEY = null_mut();
    let opened =
        unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if opened != ERROR_SUCCESS {
        return None;
    }

    let mut reg_type: u32 = 0;
    let mut size: u32 = 0;
    let probe = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            null_mut(),
            &mut reg_type,
            null_mut(),
            &mut size,
        )
    };
    if probe != ERROR_SUCCESS || size == 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
        unsafe {
            RegCloseKey(hkey);
        }
        return None;
    }

    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let mut actual_size = (buf.len() * 2) as u32;
    let queried = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            null_mut(),
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            &mut actual_size,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    if queried != ERROR_SUCCESS {
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_plain_and_protocol_prefixed_proxy_servers() {
        assert!(proxy_server_matches("127.0.0.1:7897", "127.0.0.1:7897"));
        assert!(proxy_server_matches(
            "http=127.0.0.1:7897;https=127.0.0.1:7897",
            "127.0.0.1:7897"
        ));
        assert!(!proxy_server_matches("127.0.0.1:7890", "127.0.0.1:7897"));
    }

    #[test]
    fn builds_honest_gemini_feedback_for_each_proxy_state() {
        let matched = SystemProxyStatus {
            enabled: true,
            server: Some("127.0.0.1:7897".into()),
            auto_config_url: None,
            gemini_proxy_resolver_enabled: true,
        };
        let (msg, tone) = build_gemini_launch_feedback(&matched, "http://127.0.0.1:7897");
        assert_eq!(tone, "success");
        assert!(msg.contains("127.0.0.1:7897"));

        let mismatched = SystemProxyStatus {
            enabled: true,
            server: Some("127.0.0.1:10809".into()),
            auto_config_url: None,
            gemini_proxy_resolver_enabled: true,
        };
        let (msg, tone) = build_gemini_launch_feedback(&mismatched, "http://127.0.0.1:7897");
        assert_eq!(tone, "warning");
        assert!(msg.contains("127.0.0.1:10809"));

        let disabled = SystemProxyStatus {
            enabled: false,
            server: None,
            auto_config_url: None,
            gemini_proxy_resolver_enabled: true,
        };
        let (msg, tone) = build_gemini_launch_feedback(&disabled, "http://127.0.0.1:7897");
        assert_eq!(tone, "warning");
        assert!(msg.contains("系统代理未开启"));
    }
}
