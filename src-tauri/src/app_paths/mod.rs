pub mod agy;
pub mod kimi;
pub mod pi_omp;
pub mod workbuddy;

use crate::error::AppError;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

pub const ONE_M_CONTEXT_MARKER: &str = "[1m]";

fn test_home_override() -> Option<PathBuf> {
    let raw = std::env::var_os("PROXY_LANE_TEST_HOME")
        .or_else(|| std::env::var_os("CC_SWITCH_TEST_HOME"))?;
    let lossy = raw.to_string_lossy();
    let trimmed = lossy.trim();
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

pub(crate) fn is_cc_switch_test_home() -> bool {
    test_home_override().is_some()
}

pub fn get_home_dir() -> PathBuf {
    if let Some(home) = test_home_override() {
        return home;
    }
    dirs::home_dir().unwrap_or_else(|| {
        log::warn!("无法获取用户主目录，回退到当前目录");
        PathBuf::from(".")
    })
}

/// ProxyLane 数据目录（与 `config.json` 同目录：`%APPDATA%/ProxyLane`）
pub fn get_app_config_dir() -> PathBuf {
    if let Some(home) = test_home_override() {
        return home.join(".proxy-lane");
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ProxyLane")
}

#[cfg(windows)]
pub(crate) fn is_wsl_path(path: &Path) -> bool {
    use std::path::Prefix;
    if let Some(Component::Prefix(prefix)) = path.components().next() {
        match prefix.kind() {
            Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _) => {
                let s = server.to_string_lossy();
                s.eq_ignore_ascii_case("wsl$") || s.eq_ignore_ascii_case("wsl.localhost")
            }
            _ => false,
        }
    } else {
        false
    }
}

#[cfg(not(windows))]
pub(crate) fn is_wsl_path(_path: &Path) -> bool {
    false
}

pub(crate) fn resolve_symlink_target(path: &Path) -> PathBuf {
    const MAX_HOPS: usize = 40;
    let mut current = path.to_path_buf();
    for _ in 0..MAX_HOPS {
        let is_link = fs::symlink_metadata(&current)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false);
        if !is_link {
            return current;
        }
        let Ok(target) = fs::read_link(&current) else {
            return current;
        };
        current = if target.is_absolute() {
            target
        } else {
            match current.parent() {
                Some(parent) => join_link_target(parent, &target),
                None => target,
            }
        };
    }
    path.to_path_buf()
}

fn join_link_target(parent: &Path, target: &Path) -> PathBuf {
    if !target
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return parent.join(target);
    }
    let Ok(mut resolved) = fs::canonicalize(parent) else {
        return parent.join(target);
    };
    for component in target.components() {
        match component {
            Component::ParentDir => {
                if let Ok(real) = fs::canonicalize(&resolved) {
                    resolved = real;
                }
                resolved.pop();
            }
            Component::CurDir => {}
            other => resolved.push(other.as_os_str()),
        }
    }
    resolved
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<(), AppError> {
    let resolved = resolve_symlink_target(path);
    let target = resolved.as_path();
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
    }
    let parent = target
        .parent()
        .ok_or_else(|| AppError::Config("无效的路径".to_string()))?;
    let file_name = target
        .file_name()
        .ok_or_else(|| AppError::Config("无效的文件名".to_string()))?
        .to_string_lossy()
        .to_string();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = parent.join(format!("{file_name}.tmp.{}.{ts}", std::process::id()));
    let mut file = fs::File::create(&tmp).map_err(|e| AppError::io(&tmp, e))?;
    if let Err(e) = file.write_all(data).and_then(|_| file.flush()) {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(AppError::io(&tmp, e));
    }
    drop(file);
    commit_staged(&tmp, target).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn commit_staged(tmp: &Path, path: &Path) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Foundation::ERROR_NOT_SUPPORTED, Storage::FileSystem::ReplaceFileW,
        };

        let skip_replace = is_wsl_path(path);
        let replaced: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let replacement: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut completed = false;
        let mut last_error = None;

        for _ in 0..3 {
            let replaced_ok = if skip_replace {
                0
            } else {
                unsafe {
                    ReplaceFileW(
                        replaced.as_ptr(),
                        replacement.as_ptr(),
                        std::ptr::null(),
                        0,
                        std::ptr::null(),
                        std::ptr::null(),
                    )
                }
            };
            if replaced_ok != 0 {
                completed = true;
                break;
            }
            let replace_error = std::io::Error::last_os_error();
            let replace_not_supported =
                skip_replace || replace_error.raw_os_error() == Some(ERROR_NOT_SUPPORTED as i32);
            if replace_error.kind() != std::io::ErrorKind::NotFound && !replace_not_supported {
                last_error = Some(replace_error);
                break;
            }
            match fs::rename(tmp, path) {
                Ok(()) => {
                    completed = true;
                    break;
                }
                Err(source)
                    if matches!(
                        source.kind(),
                        std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::PermissionDenied
                    ) =>
                {
                    last_error = Some(source);
                }
                Err(source) => {
                    last_error = Some(source);
                    break;
                }
            }
        }
        if !completed {
            let source = last_error.unwrap_or_else(std::io::Error::last_os_error);
            return Err(AppError::IoContext {
                context: format!("原子替换失败: {} -> {}", tmp.display(), path.display()),
                source,
            });
        }
    }
    #[cfg(not(windows))]
    {
        if let Err(source) = fs::rename(tmp, path) {
            return Err(AppError::IoContext {
                context: format!("原子替换失败: {} -> {}", tmp.display(), path.display()),
                source,
            });
        }
    }
    Ok(())
}

pub(crate) fn write_and_commit<T>(
    path: &Path,
    write: impl FnOnce() -> Result<(), AppError>,
    commit: impl FnOnce() -> Result<T, AppError>,
) -> Result<T, AppError> {
    fn snapshot(path: &Path) -> Result<Option<Vec<u8>>, AppError> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(AppError::io(path, error)),
        }
    }
    let target = resolve_symlink_target(path);
    let previous = snapshot(path)?;
    let mut written = None;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<_, AppError> {
        write()?;
        written = match snapshot(path) {
            Ok(snapshot) => Some(snapshot),
            Err(error) => return Ok(Err(error)),
        };
        Ok(commit())
    }));
    let rollback = || {
        if let Some(expected) = &written {
            if snapshot(path)? != *expected {
                return Err(AppError::Conflict(format!(
                    "Config changed externally; refusing to roll back {}",
                    path.display()
                )));
            }
        }
        match previous.as_deref() {
            Some(bytes) => atomic_write(path, bytes),
            None => match fs::remove_file(&target) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    Err(AppError::io(&target, error))
                }
                _ => Ok(()),
            },
        }
    };
    let result = crate::sync_utils::resume_after_rollback(outcome, rollback)?;
    match result {
        Ok(result) => Ok(result),
        Err(error) => {
            if let Err(rollback_error) = rollback() {
                return Err(AppError::Message(format!(
                    "Config update failed ({error}); restoring {} also failed: {rollback_error}",
                    path.display()
                )));
            }
            Err(error)
        }
    }
}

pub fn get_claude_config_dir() -> PathBuf {
    get_home_dir().join(".claude")
}

pub fn get_codex_config_dir() -> PathBuf {
    get_home_dir().join(".codex")
}

pub fn get_gemini_dir() -> PathBuf {
    get_home_dir().join(".gemini")
}

pub fn get_grok_config_dir() -> PathBuf {
    get_home_dir().join(".grok")
}

pub fn grok_session_roots() -> Vec<PathBuf> {
    let config_dir = get_grok_config_dir();
    vec![
        config_dir.join("sessions"),
        config_dir.join("archived_sessions"),
    ]
}

pub fn get_opencode_db_path() -> PathBuf {
    if let Ok(custom_path) = std::env::var("OPENCODE_DB") {
        if !custom_path.is_empty() {
            let path = PathBuf::from(&custom_path);
            if path.is_absolute() {
                return path;
            }
            return get_opencode_data_dir().join(path);
        }
    }
    get_opencode_data_dir().join("opencode.db")
}

fn get_opencode_data_dir() -> PathBuf {
    if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME") {
        if !xdg_data.is_empty() {
            return PathBuf::from(xdg_data).join("opencode");
        }
    }
    get_home_dir()
        .join(".local")
        .join("share")
        .join("opencode")
}

pub fn copilot_session_state_dir() -> PathBuf {
    let dir = std::env::var_os("COPILOT_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| get_home_dir().join(".copilot"));
    dir.join("session-state")
}

pub fn copilot_selected_provider_name(model: &str) -> Option<&str> {
    model
        .split_once('/')
        .map(|(name, _)| name)
        .filter(|name| !name.is_empty())
}

pub fn dsh_data_dir() -> PathBuf {
    std::env::var_os("DSH_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| get_home_dir().join(".dsh"))
}

pub mod codebuddy {
    use super::get_home_dir;
    use std::fs;
    use std::path::{Path, PathBuf};

    pub(crate) fn data_dir() -> PathBuf {
        std::env::var("CODEBUDDY_CONFIG_DIR")
            .ok()
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| get_home_dir().join(".codebuddy"))
    }

    pub(crate) fn projects_dir() -> PathBuf {
        data_dir().join("projects")
    }

    pub(crate) fn session_files(projects: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let Ok(projects) = fs::read_dir(projects) else {
            return files;
        };
        for project in projects.flatten() {
            let Ok(entries) = fs::read_dir(project.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") && path.is_file()
                {
                    files.push(path);
                }
            }
        }
        files
    }
}

pub mod mcode {
    use super::get_home_dir;
    use rusqlite::{Connection, OpenFlags};
    use std::path::PathBuf;

    pub(crate) fn data_dir() -> PathBuf {
        [
            std::env::var("MINIMAX_DATA_DIR").ok().as_deref(),
            std::env::var("MAVIS_DATA_DIR").ok().as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| get_home_dir().join(".minimax"))
    }

    pub(crate) fn database_path() -> PathBuf {
        data_dir().join("v2/sqlite/runtime-state.sqlite")
    }

    pub(crate) fn open_database() -> rusqlite::Result<Connection> {
        Connection::open_with_flags(database_path(), OpenFlags::SQLITE_OPEN_READ_ONLY)
    }
}

pub mod codex_rollout_file {
    use std::collections::HashSet;
    use std::fs::File;
    use std::io::{self, BufRead, BufReader};
    use std::path::{Path, PathBuf};

    const COMPRESSED_SUFFIX: &str = ".zst";
    const PLAIN_SUFFIX: &str = ".jsonl";
    const READER_CAPACITY: usize = 1 << 20;

    fn file_name(path: &Path) -> Option<&str> {
        path.file_name().and_then(|name| name.to_str())
    }

    pub fn is_compressed(path: &Path) -> bool {
        file_name(path).is_some_and(|name| {
            name.strip_suffix(COMPRESSED_SUFFIX)
                .is_some_and(|plain| plain.ends_with(PLAIN_SUFFIX))
        })
    }

    pub fn is_rollout_file(path: &Path) -> bool {
        path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") || is_compressed(path)
    }

    pub fn logical_path(path: &Path) -> PathBuf {
        match file_name(path)
            .filter(|_| is_compressed(path))
            .and_then(|name| name.strip_suffix(COMPRESSED_SUFFIX))
        {
            Some(plain) => path.with_file_name(plain),
            None => path.to_path_buf(),
        }
    }

    pub fn reader_from_file(path: &Path, file: File) -> io::Result<Box<dyn BufRead + Send>> {
        if is_compressed(path) {
            let decoder = zstd::stream::read::Decoder::new(file)?;
            Ok(Box::new(BufReader::with_capacity(READER_CAPACITY, decoder)))
        } else {
            Ok(Box::new(BufReader::with_capacity(READER_CAPACITY, file)))
        }
    }

    pub fn logical_file_name(path: &str) -> &str {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        match name.strip_suffix(COMPRESSED_SUFFIX) {
            Some(plain) if plain.ends_with(PLAIN_SUFFIX) => plain,
            _ => name,
        }
    }

    pub fn dedupe_siblings(paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let plain: HashSet<PathBuf> = paths
            .iter()
            .filter(|path| !is_compressed(path))
            .cloned()
            .collect();
        paths
            .into_iter()
            .filter(|path| !is_compressed(path) || !plain.contains(&logical_path(path)))
            .collect()
    }
}

pub mod gemini_session {
    use serde_json::Value;
    use std::collections::HashMap;
    use std::path::Path;

    pub(crate) fn is_session_file(path: &Path) -> bool {
        match path.extension().and_then(|e| e.to_str()) {
            Some("jsonl") => true,
            Some("json") => !path.with_extension("jsonl").exists(),
            _ => false,
        }
    }

    #[derive(Default)]
    struct MessageLog {
        messages: Vec<Value>,
        index: HashMap<String, usize>,
    }

    impl MessageLog {
        fn upsert(&mut self, msg: Value) {
            let Some(id) = msg.get("id").and_then(Value::as_str).map(str::to_string) else {
                return;
            };
            match self.index.get(&id) {
                Some(&i) => self.messages[i] = msg,
                None => {
                    self.index.insert(id, self.messages.len());
                    self.messages.push(msg);
                }
            }
        }

        fn rewind_to(&mut self, id: &str) {
            let len = self.index.get(id).copied().unwrap_or(0);
            self.messages.truncate(len);
            self.index.retain(|_, i| *i < len);
        }

        fn reset(&mut self, list: Vec<Value>) {
            self.messages.clear();
            self.index.clear();
            for msg in list {
                self.upsert(msg);
            }
        }
    }

    pub(crate) fn parse_session_document(data: &str) -> Option<Value> {
        if let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(data) {
            map.entry("messages")
                .or_insert_with(|| Value::Array(Vec::new()));
            return Some(Value::Object(map));
        }

        let mut metadata = serde_json::Map::new();
        let mut log = MessageLog::default();
        let mut seen_record = false;

        for line in data.lines() {
            let Ok(Value::Object(mut record)) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            seen_record = true;
            if let Some(id) = record.get("$rewindTo").and_then(Value::as_str) {
                log.rewind_to(id);
            } else if record.get("id").is_some_and(Value::is_string) {
                log.upsert(Value::Object(record));
            } else if let Some(Value::Object(mut set)) = record.remove("$set") {
                if let Some(Value::Array(list)) = set.remove("messages") {
                    log.reset(list);
                }
                metadata.extend(set);
            } else if record.get("sessionId").is_some_and(Value::is_string) {
                if let Some(Value::Array(list)) = record.remove("messages") {
                    for msg in list {
                        log.upsert(msg);
                    }
                }
                metadata.extend(record);
            }
        }

        if !seen_record {
            return None;
        }
        metadata.insert("messages".to_string(), Value::Array(log.messages));
        Some(Value::Object(metadata))
    }
}

pub mod utils {
    use chrono::{DateTime, FixedOffset};
    use serde_json::Value;
    use std::fs::File;
    use std::io::{self, BufRead, BufReader};
    use std::path::Path;

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct JsonlSpan {
        pub offset: u64,
        pub len: u32,
    }

    pub struct LineSpan<'a> {
        pub span: JsonlSpan,
        pub bytes: &'a [u8],
    }

    pub struct LineSpans<R> {
        reader: R,
        buf: Vec<u8>,
        offset: u64,
    }

    impl<R: BufRead> LineSpans<R> {
        pub fn new(reader: R) -> Self {
            Self {
                reader,
                buf: Vec::with_capacity(64 * 1024),
                offset: 0,
            }
        }

        pub fn next_line(&mut self) -> io::Result<Option<LineSpan<'_>>> {
            self.buf.clear();
            let read = self.reader.read_until(b'\n', &mut self.buf)?;
            if read == 0 {
                return Ok(None);
            }
            let offset = self.offset;
            self.offset += read as u64;

            let mut end = self.buf.len();
            if end > 0 && self.buf[end - 1] == b'\n' {
                end -= 1;
                if end > 0 && self.buf[end - 1] == b'\r' {
                    end -= 1;
                }
            }
            Ok(Some(LineSpan {
                span: JsonlSpan {
                    offset,
                    len: u32::try_from(read).unwrap_or(u32::MAX),
                },
                bytes: &self.buf[..end],
            }))
        }
    }

    pub fn for_each_jsonl_value(
        path: &Path,
        mut f: impl FnMut(JsonlSpan, Value) -> Result<(), String>,
    ) -> Result<(), String> {
        let file = File::open(path).map_err(|e| format!("Failed to open session file: {e}"))?;
        let mut lines = LineSpans::new(BufReader::new(file));
        while let Some(line) = lines
            .next_line()
            .map_err(|e| format!("Failed to read session file: {e}"))?
        {
            let bytes = line.bytes.trim_ascii();
            if bytes.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
                continue;
            };
            f(line.span, value)?;
        }
        Ok(())
    }

    pub fn parse_timestamp_to_ms(value: &Value) -> Option<i64> {
        if let Some(n) = value.as_i64() {
            return Some(if n > 1_000_000_000_000 { n } else { n * 1000 });
        }
        if let Some(n) = value.as_f64() {
            let n = n as i64;
            return Some(if n > 1_000_000_000_000 { n } else { n * 1000 });
        }
        let raw = value.as_str()?;
        DateTime::parse_from_rfc3339(raw)
            .ok()
            .map(|dt: DateTime<FixedOffset>| dt.timestamp_millis())
    }
}
