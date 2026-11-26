use crate::app_paths::utils::{for_each_jsonl_value, parse_timestamp_to_ms};
use crate::app_paths::{get_home_dir, is_cc_switch_test_home};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// `~/.gemini/antigravity-cli`
pub fn agy_dir() -> PathBuf {
    get_home_dir().join(".gemini").join("antigravity-cli")
}

/// Key 模式各供应商私有 `--gemini_dir` 的上级目录（兼容扫描 `~/.cc-switch/agy`）。
pub fn key_profiles_root() -> PathBuf {
    get_home_dir().join(".cc-switch").join("agy")
}

fn non_empty_env_path(key: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(key)?;
    match raw.to_str() {
        Some(text) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
        }
        None => (!raw.is_empty()).then(|| PathBuf::from(raw)),
    }
}

fn t3_code_homes() -> Vec<PathBuf> {
    let env_home = if is_cc_switch_test_home() {
        None
    } else {
        non_empty_env_path("T3CODE_HOME")
    };
    collect_t3_code_homes(&get_home_dir(), env_home)
}

fn collect_t3_code_homes(home_dir: &Path, env_home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    let mut seen_canonical = HashSet::new();
    for candidate in env_home
        .into_iter()
        .chain(std::iter::once(home_dir.join(".t3")))
    {
        if homes.contains(&candidate) {
            continue;
        }
        if let Ok(canonical) = candidate.canonicalize() {
            if !seen_canonical.insert(canonical) {
                continue;
            }
        }
        homes.push(candidate);
    }
    homes
}

fn sorted_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    dirs
}

pub fn session_roots() -> Vec<PathBuf> {
    session_sources_for(agy_dir(), &key_profiles_root(), &t3_code_homes())
}

fn session_sources_for(
    cli: PathBuf,
    key_profiles_root: &Path,
    t3_homes: &[PathBuf],
) -> Vec<PathBuf> {
    let ide = cli.with_file_name("antigravity");
    let acp = cli.with_file_name("antigravity-acp");
    let mut roots = vec![cli.join("brain"), ide.join("brain"), acp.join("brain")];
    for dir in sorted_subdirs(key_profiles_root) {
        roots.push(dir.join("antigravity-cli").join("brain"));
    }
    for t3_home in t3_homes {
        for state_dir in ["userdata", "dev"] {
            let instances_root = t3_home
                .join(state_dir)
                .join("providers")
                .join("antigravity");
            for instance_dir in sorted_subdirs(&instances_root) {
                roots.push(instance_dir.join("antigravity-acp").join("brain"));
            }
        }
    }
    roots
}

pub(crate) fn records(path: &Path) -> Result<Vec<Value>, String> {
    let mut steps = BTreeMap::new();
    for_each_jsonl_value(path, |_span, value| {
        if let Some(index) = value["step_index"].as_u64() {
            steps.insert(index, value);
        }
        Ok(())
    })
    .map_err(|e| format!("Cannot read Antigravity transcript: {e}"))?;
    Ok(steps.into_values().collect())
}

pub(crate) fn transcript_files() -> Vec<(String, PathBuf)> {
    transcript_files_in_roots(&session_roots())
}

pub(crate) fn transcript_files_in_roots(roots: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for root in roots {
        let canonical_root = root.canonicalize().ok();
        for (id, path) in transcript_files_in_root(root, canonical_root.as_deref()) {
            if seen.insert(id.clone()) {
                files.push((id, path));
            }
        }
    }
    files
}

fn transcript_files_in_root(root: &Path, canonical_root: Option<&Path>) -> Vec<(String, PathBuf)> {
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| {
            let id = entry
                .file_name()
                .into_string()
                .ok()
                .filter(|id| valid_session_id(id))?;
            Some((id.clone(), valid_transcript(root, canonical_root, &id)?))
        })
        .collect()
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_transcript(root: &Path, canonical_root: Option<&Path>, id: &str) -> Option<PathBuf> {
    let path = root
        .join(id)
        .join(".system_generated/logs/transcript_full.jsonl");
    (path.is_file()
        && path
            .canonicalize()
            .ok()
            .zip(canonical_root)
            .is_some_and(|(path, root)| path.starts_with(root)))
    .then_some(path)
}

pub(crate) fn model_from_settings_change(content: &str) -> Option<String> {
    let start = content.find("Model Selection")?;
    let rest = &content[start..];
    let to = rest.find(" to ")? + 4;
    let tail = &rest[to..];
    let end = tail
        .find(". ")
        .or_else(|| tail.find('\n'))
        .or_else(|| tail.find('`'))
        .unwrap_or(tail.len());
    let model = tail[..end].trim().trim_matches('.').trim();
    if model.is_empty() || model.eq_ignore_ascii_case("none") {
        None
    } else {
        Some(model.to_string())
    }
}

pub(crate) fn timestamp(value: &Value) -> Option<i64> {
    parse_timestamp_to_ms(&value["created_at"])
}
