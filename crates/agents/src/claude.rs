use crate::model::{LimitWindow, Provider, Session, SessionState, Usage};
use crate::paths::{claude_dir, claude_json};
use crate::process::{pid_alive, read_to_string, run_capture};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

pub fn list_sessions() -> Vec<Session> {
    let mut by_id: HashMap<String, Session> = HashMap::new();

    for session in transcript_sessions() {
        by_id.insert(session.id.clone(), session);
    }
    for session in live_sessions() {
        by_id
            .entry(session.id.clone())
            .and_modify(|existing| {
                existing.state = session.state;
                if existing.title.is_empty() {
                    existing.title = session.title.clone();
                }
                if existing.cwd.is_none() {
                    existing.cwd = session.cwd.clone();
                }
            })
            .or_insert(session);
    }
    for session in agent_sessions() {
        by_id
            .entry(session.id.clone())
            .and_modify(|existing| existing.state = session.state)
            .or_insert(session);
    }

    let mut sessions: Vec<_> = by_id.into_values().collect();
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    sessions.truncate(40);
    sessions
}

pub fn usage() -> Usage {
    let Some(text) = claude_json().ok().and_then(|path| read_to_string(&path)) else {
        return Usage {
            provider: Provider::Claude,
            windows: Vec::new(),
            detail: Some("No local Claude limit reading".into()),
        };
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Usage {
            provider: Provider::Claude,
            windows: Vec::new(),
            detail: Some("Cannot read Claude limit".into()),
        };
    };
    let utilization = value.pointer("/cachedUsageUtilization/utilization");
    let mut windows = Vec::new();
    push_cached_window(&mut windows, "5 hours", utilization.and_then(|item| item.get("five_hour")));
    push_cached_window(&mut windows, "week", utilization.and_then(|item| item.get("seven_day")));
    Usage {
        provider: Provider::Claude,
        windows,
        detail: if utilization.is_some() {
            Some("Read from Claude local cache".into())
        } else {
            Some("No saved Claude limit".into())
        },
    }
}

fn push_cached_window(windows: &mut Vec<LimitWindow>, name: &str, value: Option<&Value>) {
    let Some(value) = value else {
        return;
    };
    let used = value
        .get("utilization_precise")
        .and_then(Value::as_f64)
        .or_else(|| value.get("utilization").and_then(Value::as_f64));
    let Some(used) = used else {
        return;
    };
    windows.push(LimitWindow {
        name: name.to_string(),
        used_percent: used,
        resets_at: value
            .get("resets_at")
            .and_then(Value::as_str)
            .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
            .map(|stamp| stamp.with_timezone(&Utc)),
    });
}

fn agent_sessions() -> Vec<Session> {
    let Some(text) = run_capture("claude", &["agents", "--json", "--all"], Duration::from_secs(8))
    else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let id = item
                .get("sessionId")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str)?
                .to_string();
            let status = item.get("status").and_then(Value::as_str).unwrap_or("");
            let state_name = item.get("state").and_then(Value::as_str).unwrap_or("");
            let state = match (status, state_name) {
                ("busy", _) | (_, "working") => SessionState::Running,
                ("waiting", _) | (_, "blocked") => SessionState::Waiting,
                ("idle", _) | (_, "done") | (_, "stopped") | (_, "failed") => SessionState::Idle,
                _ => SessionState::Unknown,
            };
            Some(Session {
                provider: Provider::Claude,
                id,
                title: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Claude")
                    .to_string(),
                cwd: item.get("cwd").and_then(Value::as_str).map(str::to_string),
                updated_at: item
                    .get("startedAt")
                    .and_then(Value::as_i64)
                    .and_then(|ms| Utc.timestamp_millis_opt(ms).single()),
                state,
            })
        })
        .collect()
}

fn live_sessions() -> Vec<Session> {
    let Ok(dir) = claude_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir.join("sessions")) else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(text) = read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(pid) = value.get("pid").and_then(Value::as_u64) else {
            continue;
        };
        if !pid_alive(pid as u32) {
            continue;
        }
        let Some(id) = value.get("sessionId").and_then(Value::as_str) else {
            continue;
        };
        let status = value.get("status").and_then(Value::as_str).unwrap_or("");
        let state = match status {
            "busy" | "working" => SessionState::Running,
            "waiting" => SessionState::Waiting,
            _ => SessionState::Idle,
        };
        sessions.push(Session {
            provider: Provider::Claude,
            id: id.to_string(),
            title: value
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Claude")
                .to_string(),
            cwd: value.get("cwd").and_then(Value::as_str).map(str::to_string),
            updated_at: value
                .get("updatedAt")
                .and_then(Value::as_i64)
                .and_then(|ms| Utc.timestamp_millis_opt(ms).single()),
            state,
        });
    }
    sessions
}

fn transcript_sessions() -> Vec<Session> {
    let Ok(dir) = claude_dir() else {
        return Vec::new();
    };
    let Ok(projects) = fs::read_dir(dir.join("projects")) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for project in projects.flatten() {
        let Ok(entries) = fs::read_dir(project.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
                files.push(path);
            }
        }
    }
    files.sort_by_key(|path| std::cmp::Reverse(modified(path)));
    files.into_iter().take(40).filter_map(|path| read_transcript(&path)).collect()
}

fn read_transcript(path: &Path) -> Option<Session> {
    let id = path.file_stem()?.to_str()?.to_string();
    let text = read_to_string(path)?;
    let mut title = None;
    let mut cwd = None;
    for line in text.lines().take(80) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if cwd.is_none() {
            cwd = value.get("cwd").and_then(Value::as_str).map(str::to_string);
        }
        if title.is_none() && value.get("type").and_then(Value::as_str) == Some("user") {
            title = user_text(&value);
        }
        if title.is_some() && cwd.is_some() {
            break;
        }
    }
    Some(Session {
        provider: Provider::Claude,
        id,
        title: title.unwrap_or_else(|| "Claude conversation".into()),
        cwd,
        updated_at: modified(path),
        state: SessionState::Unknown,
    })
}

fn user_text(value: &Value) -> Option<String> {
    let content = value.get("message")?.get("content")?;
    let text = if let Some(text) = content.as_str() {
        text.to_string()
    } else {
        content.as_array()?.iter().find_map(|part| {
            part.get("text")
                .and_then(Value::as_str)
                .map(str::to_string)
        })?
    };
    let trimmed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(80).collect())
    }
}

fn modified(path: &Path) -> Option<DateTime<Utc>> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(DateTime::<Utc>::from(modified))
}

