use crate::app_paths::get_home_dir;
use crate::error::AppError;
use serde_json::{Map, Value};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_PI_FILE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_TREE_ENTRIES: usize = 500_000;
const MAX_TREE_ID_BYTES: usize = 256;
pub(crate) const MAX_SESSION_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionLayout {
    Flat,
    ProjectDirectories,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionRootResolution {
    Available {
        root: PathBuf,
        layout: SessionLayout,
    },
    RequiresProjectContext {
        configured_path: String,
    },
    Unavailable {
        reason: String,
    },
}

pub(crate) struct Dialect {
    pub label: &'static str,
    pub resolve_root: fn() -> SessionRootResolution,
}

pub(crate) const PI_DIALECT: Dialect = Dialect {
    label: "Pi",
    resolve_root: resolve_pi_session_root,
};

pub(crate) const OMP_DIALECT: Dialect = Dialect {
    label: "Oh My Pi",
    resolve_root: resolve_omp_session_root,
};

fn resolve_home_prefix_path(raw: &str) -> PathBuf {
    let home = get_home_dir();
    let trimmed = raw.trim();
    if trimmed == "~" {
        home
    } else if let Some(suffix) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        home.join(suffix)
    } else {
        PathBuf::from(trimmed)
    }
}

pub(crate) fn get_pi_agent_dir() -> Result<PathBuf, AppError> {
    let default_path = get_home_dir().join(".pi").join("agent");
    let (path, source) = match std::env::var_os("PI_CODING_AGENT_DIR") {
        Some(value) if !value.is_empty() => (
            resolve_home_prefix_path(value.to_string_lossy().as_ref()),
            "PI_CODING_AGENT_DIR",
        ),
        _ => (default_path, "Pi default"),
    };
    if !path.is_absolute() {
        return Err(AppError::InvalidInput(format!(
            "{source} must resolve to an absolute directory: {}",
            path.display()
        )));
    }
    Ok(path)
}

fn read_pi_session_dir_setting() -> Result<Option<String>, AppError> {
    let path = get_pi_agent_dir()?.join("settings.json");
    if !path.exists() {
        return Ok(None);
    }
    let file = File::open(&path).map_err(|error| AppError::io(&path, error))?;
    let mut bytes = Vec::new();
    file.take(MAX_PI_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| AppError::io(&path, error))?;
    if bytes.len() as u64 > MAX_PI_FILE_BYTES {
        return Err(AppError::Config(format!(
            "Pi settings file exceeds 1 MiB limit: {}",
            path.display()
        )));
    }
    let source = String::from_utf8(bytes).map_err(|error| {
        AppError::Config(format!(
            "Pi settings file must be UTF-8 ({}): {error}",
            path.display()
        ))
    })?;
    let value: Value = json5::from_str(&source).map_err(|error| {
        AppError::Config(format!(
            "Pi settings file is not valid JSON/JSONC ({}): {error}",
            path.display()
        ))
    })?;
    let object = value.as_object().ok_or_else(|| {
        AppError::Config(format!(
            "Pi settings root must be an object: {}",
            path.display()
        ))
    })?;
    optional_string(object, "sessionDir", &path)
}

fn optional_string(
    object: &Map<String, Value>,
    key: &str,
    path: &Path,
) -> Result<Option<String>, AppError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok((!value.trim().is_empty()).then(|| value.trim().into())),
        Some(_) => Err(AppError::Config(format!(
            "Pi settings field '{key}' must be a string: {}",
            path.display()
        ))),
    }
}

fn resolve_global_session_dir(value: &str, home: &Path) -> Option<PathBuf> {
    let path = if value == "~" {
        home.to_path_buf()
    } else if let Some(suffix) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
    {
        home.join(suffix)
    } else {
        PathBuf::from(value)
    };
    path.is_absolute().then_some(path)
}

fn classify_configured_session_dir(
    value: &str,
    home: &Path,
    source: &'static str,
) -> SessionRootResolution {
    match resolve_global_session_dir(value, home) {
        Some(root) => match fs::metadata(&root) {
            Ok(metadata) if !metadata.is_dir() => SessionRootResolution::Unavailable {
                reason: format!(
                    "Configured Pi session directory from {source} is not a directory: {}",
                    root.display()
                ),
            },
            Ok(_) => match fs::read_dir(&root) {
                Ok(_) => SessionRootResolution::Available {
                    root,
                    layout: SessionLayout::Flat,
                },
                Err(error) => SessionRootResolution::Unavailable {
                    reason: format!(
                        "Configured Pi session directory from {source} is not readable ({}): {error}",
                        root.display()
                    ),
                },
            },
            Err(error) => SessionRootResolution::Unavailable {
                reason: format!(
                    "Configured Pi session directory from {source} is unavailable ({}): {error}",
                    root.display()
                ),
            },
        },
        None => SessionRootResolution::RequiresProjectContext {
            configured_path: value.to_string(),
        },
    }
}

fn resolve_pi_session_root() -> SessionRootResolution {
    let home = get_home_dir();
    if let Some(raw) = std::env::var_os("PI_CODING_AGENT_SESSION_DIR") {
        if !raw.is_empty() {
            return classify_configured_session_dir(
                raw.to_string_lossy().as_ref(),
                &home,
                "environment",
            );
        }
    }

    match read_pi_session_dir_setting() {
        Ok(Some(value)) => return classify_configured_session_dir(&value, &home, "settings"),
        Ok(None) => {}
        Err(error) => {
            return SessionRootResolution::Unavailable {
                reason: error.to_string(),
            };
        }
    }

    match get_pi_agent_dir() {
        Ok(agent_dir) => SessionRootResolution::Available {
            root: agent_dir.join("sessions"),
            layout: SessionLayout::ProjectDirectories,
        },
        Err(error) => SessionRootResolution::Unavailable {
            reason: error.to_string(),
        },
    }
}

fn normalize_omp_profile(raw: Option<&str>) -> Result<Option<String>, AppError> {
    let name = raw.unwrap_or_default().trim();
    if name.is_empty() || name == "default" {
        return Ok(None);
    }
    let reserved = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved_device = matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (reserved.len() == 4
            && (reserved.starts_with("COM") || reserved.starts_with("LPT"))
            && reserved.as_bytes()[3].is_ascii_digit());
    if name.len() > 64
        || (!name.as_bytes()[0].is_ascii_lowercase() && !name.as_bytes()[0].is_ascii_digit())
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
        || name.ends_with('.')
        || reserved_device
    {
        return Err(AppError::Config(format!(
            "Invalid Oh My Pi profile: {name}"
        )));
    }
    Ok(Some(name.to_string()))
}

fn get_omp_data_dir() -> Result<PathBuf, AppError> {
    let profile = {
        let selected = std::env::var_os("OMP_PROFILE").or_else(|| std::env::var_os("PI_PROFILE"));
        normalize_omp_profile(
            selected
                .as_deref()
                .map(|name| name.to_string_lossy())
                .as_deref(),
        )?
    };
    let config_dir = std::env::var("PI_CONFIG_DIR").ok();
    let agent_dir = std::env::var_os("PI_CODING_AGENT_DIR").map(PathBuf::from);
    let inherited_profile = normalize_omp_profile(std::env::var("PI_PROFILE").ok().as_deref())
        .ok()
        .flatten();
    let home = get_home_dir();
    let dir_name = config_dir
        .as_deref()
        .filter(|name| !name.is_empty())
        .unwrap_or(".omp");
    let root = home.join(dir_name.trim_start_matches(std::path::MAIN_SEPARATOR));
    let agent = if let Some(ref p) = profile {
        root.join("profiles").join(p).join("agent")
    } else {
        let filtered_agent = agent_dir.filter(|a| {
            inherited_profile
                .as_deref()
                .is_none_or(|p| *a != root.join("profiles").join(p).join("agent"))
        });
        match filtered_agent.filter(|path| !path.as_os_str().is_empty()) {
            Some(a) if a.is_absolute() => a,
            Some(a) => std::env::current_dir()
                .map(|cwd| cwd.join(a))
                .map_err(|error| {
                    AppError::Config(format!("Cannot resolve Oh My Pi agent directory: {error}"))
                })?,
            None => root.join("agent"),
        }
    };

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let default_agent = if let Some(ref p) = profile {
            root.join("profiles").join(p).join("agent")
        } else {
            root.join("agent")
        };
        if agent == default_agent {
            if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
            {
                let mut omp_root = xdg.join("omp");
                if let Some(ref p) = profile {
                    omp_root = omp_root.join("profiles").join(p);
                }
                if omp_root.exists() {
                    return Ok(omp_root);
                }
            }
        }
    }
    Ok(agent)
}

fn resolve_omp_session_root() -> SessionRootResolution {
    if let Some(raw) = std::env::var_os("PI_CODING_AGENT_SESSION_DIR").filter(|raw| !raw.is_empty())
    {
        let root = PathBuf::from(&raw);
        return if root.is_absolute() {
            SessionRootResolution::Available {
                root,
                layout: SessionLayout::Flat,
            }
        } else {
            SessionRootResolution::RequiresProjectContext {
                configured_path: raw.to_string_lossy().into_owned(),
            }
        };
    }
    match get_omp_data_dir() {
        Ok(dir) => SessionRootResolution::Available {
            root: dir.join("sessions"),
            layout: SessionLayout::ProjectDirectories,
        },
        Err(error) => SessionRootResolution::Unavailable {
            reason: error.to_string(),
        },
    }
}

pub(crate) fn pi_session_roots() -> Vec<PathBuf> {
    session_roots_for(&PI_DIALECT)
}

pub(crate) fn omp_session_roots() -> Vec<PathBuf> {
    session_roots_for(&OMP_DIALECT)
}

fn session_roots_for(d: &Dialect) -> Vec<PathBuf> {
    match (d.resolve_root)() {
        SessionRootResolution::Available { root, .. } => vec![root],
        SessionRootResolution::RequiresProjectContext { .. }
        | SessionRootResolution::Unavailable { .. } => Vec::new(),
    }
}

pub(crate) fn pi_session_files() -> Result<Vec<PathBuf>, String> {
    session_files_for(&PI_DIALECT)
}

#[allow(dead_code)]
pub(crate) fn omp_session_files() -> Result<Vec<PathBuf>, String> {
    session_files_for(&OMP_DIALECT)
}

pub(crate) fn session_files_for(d: &Dialect) -> Result<Vec<PathBuf>, String> {
    match (d.resolve_root)() {
        SessionRootResolution::Available { root, layout } => {
            let mut files = Vec::new();
            collect_jsonl_files(&root, layout, &mut files);
            let mut children = Vec::new();
            for session in &files {
                collect_child_session_files(&session.with_extension(""), &mut children);
            }
            files.extend(children);
            files.sort();
            Ok(files)
        }
        SessionRootResolution::RequiresProjectContext { configured_path } => Err(format!(
            "{} sessionDir '{configured_path}' requires a project cwd and cannot be globally enumerated",
            d.label
        )),
        SessionRootResolution::Unavailable { reason } => Err(reason),
    }
}

fn collect_jsonl_files(root: &Path, layout: SessionLayout, output: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        match layout {
            SessionLayout::Flat if file_type.is_file() => push_jsonl_file(&entry, output, true),
            SessionLayout::ProjectDirectories if file_type.is_dir() => {
                if let Ok(project_entries) = fs::read_dir(entry.path()) {
                    for project_entry in project_entries.flatten() {
                        if project_entry
                            .file_type()
                            .is_ok_and(|ft| ft.is_file())
                        {
                            push_jsonl_file(&project_entry, output, true);
                        }
                    }
                }
            }
            SessionLayout::Flat | SessionLayout::ProjectDirectories => {}
        }
    }
}

fn push_jsonl_file(entry: &fs::DirEntry, output: &mut Vec<PathBuf>, enforce_size_limit: bool) {
    let path = entry.path();
    if path.extension().and_then(|value| value.to_str()) == Some("jsonl")
        && (!enforce_size_limit
            || entry
                .metadata()
                .is_ok_and(|metadata| metadata.len() <= MAX_SESSION_BYTES))
    {
        output.push(path);
    }
}

fn collect_child_session_files(dir: &Path, output: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            if entry.file_name() != "subagent-artifacts" {
                collect_child_session_files(&entry.path(), output);
            }
        } else if file_type.is_file() {
            push_jsonl_file(&entry, output, false);
        }
    }
}

pub(crate) fn is_valid_tree_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= MAX_TREE_ID_BYTES
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}
