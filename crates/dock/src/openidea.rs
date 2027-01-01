use crate::i3::DockWindow;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

const PREFIX_LIMIT: usize = 256 * 1024;

#[derive(Default)]
pub struct SessionIndex {
    files: HashMap<PathBuf, CachedTask>,
}

#[derive(Clone)]
struct CachedTask {
    stamp: (u64, u64),
    session_id: String,
    project_root: PathBuf,
}

impl SessionIndex {
    pub fn refresh(&mut self) {
        let Some(root) = agents_dir() else {
            self.files.clear();
            return;
        };
        let Ok(projects) = fs::read_dir(&root) else {
            return;
        };
        let mut seen = HashMap::new();
        for project in projects.flatten() {
            let dir = project.path();
            if !dir.is_dir() {
                continue;
            }
            let Ok(files) = fs::read_dir(&dir) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                    continue;
                }
                let Some(stamp) = file_stamp(&path) else {
                    continue;
                };
                if let Some(cached) = self.files.get(&path) {
                    if cached.stamp == stamp {
                        seen.insert(path, cached.clone());
                        continue;
                    }
                }
                if let Some((session_id, project_root)) = read_task_meta(&path) {
                    seen.insert(
                        path,
                        CachedTask {
                            stamp,
                            session_id,
                            project_root,
                        },
                    );
                }
            }
        }
        self.files = seen;
    }

    pub fn project_for(&self, session_id: &str) -> Option<&Path> {
        self.files.values().find_map(|task| {
            if task.session_id == session_id {
                Some(task.project_root.as_path())
            } else {
                None
            }
        })
    }
}
pub fn window_for_project(windows: &[DockWindow], project_root: &Path) -> Option<u64> {
    let openidea: Vec<&DockWindow> = windows
        .iter()
        .filter(|window| is_openidea(window))
        .collect();
    if openidea.is_empty() {
        return None;
    }
    let groups = load_window_groups();
    let project = project_root.to_string_lossy();
    let folder = project_root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");

    let grouped: Vec<&DockWindow> = openidea
        .iter()
        .copied()
        .filter(|window| {
            groups.iter().any(|group| {
                group.contains(project.as_ref())
                    && group.selected_name() == Some(window.title.as_str())
            })
        })
        .collect();
    if let Some(window) = pick_window(&grouped) {
        return Some(window.con_id);
    }

    let titled: Vec<&DockWindow> = openidea
        .iter()
        .copied()
        .filter(|window| !folder.is_empty() && window.title == folder)
        .collect();
    pick_window(&titled).map(|window| window.con_id)
}

pub fn raise_project(project_root: &Path) -> bool {
    if !project_root.is_dir() {
        return false;
    }
    Command::new("openidea")
        .arg(project_root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

fn pick_window<'a>(windows: &[&'a DockWindow]) -> Option<&'a DockWindow> {
    windows
        .iter()
        .copied()
        .find(|window| window.focused)
        .or_else(|| windows.first().copied())
}

fn is_openidea(window: &DockWindow) -> bool {
    window.class.eq_ignore_ascii_case("openidea")
        || window.instance.eq_ignore_ascii_case("openidea")
}

#[derive(Debug, Deserialize)]
struct WindowGroup {
    projects: Vec<String>,
    #[serde(default)]
    selected: usize,
}

impl WindowGroup {
    fn contains(&self, project_root: &str) -> bool {
        self.projects.iter().any(|project| project == project_root)
    }

    fn selected_name(&self) -> Option<&str> {
        let project = self.projects.get(self.selected)?;
        Path::new(project).file_name()?.to_str()
    }
}

fn load_window_groups() -> Vec<WindowGroup> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let path = PathBuf::from(home).join(".config/ai.l0ng.openidea/window-groups.json");
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn agents_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/share/ai.l0ng.openidea/agents"))
}

fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|stamp| stamp.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    Some((modified, meta.len()))
}

fn read_task_meta(path: &Path) -> Option<(String, PathBuf)> {
    let prefix = read_prefix(path)?;
    let session_id = json_string(&prefix, "sessionId")?;
    let project_root = json_string(&prefix, "projectRoot")
        .or_else(|| json_string(&prefix, "cwd"))
        .filter(|value| !value.is_empty())?;
    if session_id.is_empty() {
        return None;
    }
    Some((session_id, PathBuf::from(project_root)))
}

fn read_prefix(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    while buf.len() < PREFIX_LIMIT {
        let read = file.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..read]);
        if let Some(end) = find_bytes(&buf, b"\"entries\"") {
            buf.truncate(end);
            break;
        }
    }
    String::from_utf8(buf).ok()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn json_string(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut rest = text;
    while let Some(index) = rest.find(&needle) {
        let after_key = rest[index + needle.len()..].trim_start();
        if let Some(after_colon) = after_key.strip_prefix(':') {
            if let Some(value) = parse_json_string(after_colon.trim_start()) {
                return Some(value);
            }
        }
        rest = &rest[index + needle.len()..];
    }
    None
}

fn parse_json_string(text: &str) -> Option<String> {
    let mut chars = text.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    while let Some(ch) = chars.next() {
        if escaped {
            match ch {
                '"' | '\\' | '/' => out.push(ch),
                'b' => out.push('\u{0008}'),
                'f' => out.push('\u{000c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let mut hex = String::new();
                    for _ in 0..4 {
                        hex.push(chars.next()?);
                    }
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                _ => return None,
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_session_and_project_before_entries() {
        let text = r#"{"task":{"projectRoot":"/home/damian/Projects/ui-workspace","cwd":"/tmp","config":[{"id":"mode"}]},"sessionId":"f809aa64-cfff-4fe3-8489-f965f3fe1662","entries":[{"text":"sessionId should stay unread"}]}"#;
        let prefix = text.split("\"entries\"").next().unwrap();
        assert_eq!(
            json_string(prefix, "sessionId").as_deref(),
            Some("f809aa64-cfff-4fe3-8489-f965f3fe1662")
        );
        assert_eq!(
            json_string(prefix, "projectRoot").as_deref(),
            Some("/home/damian/Projects/ui-workspace")
        );
    }

    #[test]
    fn unescapes_project_path() {
        let text = r#"{"projectRoot":"/tmp/a\"b"}"#;
        assert_eq!(
            json_string(text, "projectRoot").as_deref(),
            Some("/tmp/a\"b")
        );
    }
}
