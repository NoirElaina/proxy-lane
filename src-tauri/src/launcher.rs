use crate::config::{AppKind, AppProfile};
use crate::winproc::hidden;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub fn launch(profile: &AppProfile, proxy_url: &str, stop_existing: bool) -> Result<Child, String> {
    let executable = profile.executable.trim();
    if executable.is_empty() {
        return Err("请先填写程序路径，或点击“自动定位”".into());
    }
    if !Path::new(executable).is_file() {
        return Err("找不到程序文件，请检查路径".into());
    }
    if stop_existing && matches!(profile.kind, AppKind::Desktop) {
        stop_running_processes(executable)?;
    }

    let mut command = match profile.kind {
        AppKind::Desktop => {
            let mut command = Command::new(executable);
            if profile.electron_args {
                command
                    .arg(format!("--proxy-server={proxy_url}"))
                    .arg("--proxy-bypass-list=localhost;127.0.0.1;[::1]");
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

    command
        .spawn()
        .map_err(|error| format!("启动失败：{error}"))
}

pub fn process_is_running(executable: &str) -> Result<bool, String> {
    let Some(name) = Path::new(executable)
        .file_name()
        .and_then(|name| name.to_str())
    else {
        return Ok(false);
    };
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

fn stop_running_processes(executable: &str) -> Result<(), String> {
    if !process_is_running(executable)? {
        return Ok(());
    }
    let name = Path::new(executable)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("无法识别程序名称")?;
    let status = hidden("taskkill.exe")
        .args(["/IM", name, "/T", "/F"])
        .status()
        .map_err(|error| format!("结束旧进程失败：{error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("结束旧进程失败：taskkill 退出码 {status}"))
    }
}
