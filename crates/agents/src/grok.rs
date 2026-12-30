use crate::model::{LimitWindow, Provider, Session, SessionState, Usage};
use crate::paths::grok_host_sessions;
use crate::process::{any_cmdline_contains, read_to_string, run_capture};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use serde_json::Value;
use std::fs;
use std::time::Duration;

pub fn list_sessions() -> Vec<Session> {
    let mut sessions = local_sessions();
    if sessions.is_empty() {
        sessions = cli_sessions();
    }
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    sessions.truncate(40);
    sessions
}

pub fn usage() -> Usage {
    let text = run_capture("grok", &["usage", "--json"], Duration::from_secs(12)).unwrap_or_default();
    let parsed = json_object(&text);
    let mut windows = Vec::new();
    if let Some(value) = parsed.as_ref() {
        if let Some(used) = value.get("usedPercent").and_then(Value::as_f64) {
            windows.push(LimitWindow {
                name: match value.get("period").and_then(Value::as_str) {
                    Some("weekly" | "week") => "week".to_string(),
                    Some(period) => period.to_string(),
                    None => "limit".to_string(),
                },
                used_percent: used,
                resets_at: value
                    .get("resetsAt")
                    .and_then(Value::as_str)
                    .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
                    .map(|stamp| stamp.with_timezone(&Utc)),
            });
        }
    }
    Usage {
        provider: Provider::Grok,
        windows,
        detail: parsed
            .as_ref()
            .and_then(|value| value.get("plan").and_then(Value::as_str))
            .map(|plan| format!("Plan {plan}")),
    }
}

fn local_sessions() -> Vec<Session> {
    let Ok(dir) = grok_host_sessions() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(text) = read_to_string(&path.join("meta.json")) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let running = path.join("grok-started-run").exists() || any_cmdline_contains(id);
        sessions.push(Session {
            provider: Provider::Grok,
            id: id.to_string(),
            title: value
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Grok conversation")
                .to_string(),
            cwd: value
                .pointer("/workspacePaths/0")
                .and_then(Value::as_str)
                .map(str::to_string),
            updated_at: value
                .get("updatedAtMs")
                .and_then(Value::as_i64)
                .and_then(|ms| Utc.timestamp_millis_opt(ms).single()),
            state: if running {
                SessionState::Running
            } else {
                SessionState::Idle
            },
        });
    }
    sessions
}

fn cli_sessions() -> Vec<Session> {
    let Some(text) = run_capture(
        "grok",
        &["sessions", "list", "--all", "--limit", "40"],
        Duration::from_secs(8),
    ) else {
        return Vec::new();
    };

    let mut sessions = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("SESSION") || line.starts_with('(') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(id) = parts.next() else { continue };
        if id.len() < 8 || !id.contains('-') {
            continue;
        }
        let created = parts.next().unwrap_or("");
        let updated = parts.next().unwrap_or(created);
        let _source = parts.next();
        let title = parts.collect::<Vec<_>>().join(" ");
        sessions.push(Session {
            provider: Provider::Grok,
            id: id.to_string(),
            title: if title.is_empty() {
                "Grok conversation".into()
            } else {
                title
            },
            cwd: None,
            updated_at: parse_day(updated),
            state: if any_cmdline_contains(id) {
                SessionState::Running
            } else {
                SessionState::Unknown
            },
        });
    }
    sessions
}

fn json_object(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok()
}

fn parse_day(day: &str) -> Option<DateTime<Utc>> {
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Utc.from_local_datetime(&date.and_hms_opt(0, 0, 0)?).single()
}
