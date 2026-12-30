use crate::model::{LimitWindow, Provider, Session, SessionState, Usage};
use crate::paths::codex_dir;
use crate::process::{any_cmdline_contains, read_to_string};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub fn list_sessions() -> Vec<Session> {
    let mut sessions = index_sessions();
    if sessions.is_empty() {
        sessions = rollout_sessions();
    }
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    sessions.truncate(40);
    sessions
}

pub fn usage() -> Usage {
    let mut files = rollout_files();
    files.sort_by_key(|path| std::cmp::Reverse(modified(path)));
    for path in files {
        let Some(text) = read_to_string(&path) else {
            continue;
        };
        let mut latest = None;
        for line in text.lines() {
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(limits) = value.pointer("/payload/rate_limits") {
                latest = Some(limits.clone());
            }
        }
        let mut windows = Vec::new();
        if let Some(limits) = latest {
            push_window(&mut windows, "5 hours", limits.get("primary"));
            push_window(&mut windows, "week", limits.get("secondary"));
        }
        if !windows.is_empty() {
            return Usage {
                provider: Provider::Codex,
                windows,
                detail: Some("Read from the last local Codex session".into()),
            };
        }
    }
    Usage {
        provider: Provider::Codex,
        windows: Vec::new(),
        detail: Some("No local Codex limit reading".into()),
    }
}

fn push_window(windows: &mut Vec<LimitWindow>, name: &str, value: Option<&Value>) {
    let Some(value) = value else { return };
    let Some(used) = value.get("used_percent").and_then(Value::as_f64) else {
        return;
    };
    windows.push(LimitWindow {
        name: name.to_string(),
        used_percent: used,
        resets_at: value
            .get("resets_at")
            .and_then(Value::as_i64)
            .and_then(|secs| Utc.timestamp_opt(secs, 0).single()),
    });
}

fn index_sessions() -> Vec<Session> {
    let Ok(dir) = codex_dir() else {
        return Vec::new();
    };
    let Some(text) = read_to_string(&dir.join("session_index.jsonl")) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let value = serde_json::from_str::<Value>(line).ok()?;
            let id = value.get("id")?.as_str()?.to_string();
            Some(Session {
                provider: Provider::Codex,
                title: value
                    .get("thread_name")
                    .and_then(Value::as_str)
                    .unwrap_or("Codex conversation")
                    .to_string(),
                cwd: None,
                updated_at: value
                    .get("updated_at")
                    .and_then(Value::as_str)
                    .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
                    .map(|stamp| stamp.with_timezone(&Utc)),
                state: session_state(&id),
                id,
            })
        })
        .collect()
}

fn rollout_sessions() -> Vec<Session> {
    rollout_files()
        .into_iter()
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?;
            let id = rollout_id(name)?;
            Some(Session {
                provider: Provider::Codex,
                title: "Codex conversation".into(),
                cwd: None,
                updated_at: modified(&path),
                state: session_state(&id),
                id,
            })
        })
        .collect()
}

fn rollout_files() -> Vec<PathBuf> {
    let Ok(dir) = codex_dir() else {
        return Vec::new();
    };
    let mut files = Vec::new();
    collect_rollouts(&dir.join("sessions"), &mut files);
    files
}

fn collect_rollouts(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rollouts(&path, files);
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"))
        {
            files.push(path);
        }
    }
}

fn session_state(id: &str) -> SessionState {
    if any_cmdline_contains(id) {
        SessionState::Running
    } else {
        SessionState::Idle
    }
}

fn rollout_id(name: &str) -> Option<String> {
    if name.len() < 36 {
        return None;
    }
    let id = &name[name.len() - 36..];
    if id.chars().filter(|ch| *ch == '-').count() == 4 {
        Some(id.to_string())
    } else {
        None
    }
}

fn modified(path: &Path) -> Option<DateTime<Utc>> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(DateTime::<Utc>::from(modified))
}
