use anyhow::{anyhow, Context, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::time::Duration;

const MAGIC: &[u8] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_TREE: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockWindow {
    pub con_id: u64,
    pub window_id: u32,
    pub title: String,
    pub workspace: String,
    pub class: String,
    pub instance: String,
    pub focused: bool,
    pub fullscreen: bool,
}

#[derive(Debug, Clone)]
pub struct WindowGroup {
    pub key: String,
    pub windows: Vec<DockWindow>,
}

impl WindowGroup {
    pub fn label(&self) -> &str {
        &self.key
    }

    pub fn representative(&self) -> &DockWindow {
        self.windows
            .iter()
            .find(|window| window.focused)
            .unwrap_or(&self.windows[0])
    }
}

pub fn program_key(window: &DockWindow) -> &str {
    if !window.class.is_empty() {
        &window.class
    } else if !window.instance.is_empty() {
        &window.instance
    } else if !window.title.is_empty() {
        &window.title
    } else {
        "Window"
    }
}

pub fn group_windows(windows: &[DockWindow]) -> Vec<WindowGroup> {
    let mut groups: Vec<WindowGroup> = Vec::new();
    let mut indices = HashMap::new();
    for window in windows {
        let key = program_key(window);
        let index = *indices.entry(key).or_insert_with(|| {
            let index = groups.len();
            groups.push(WindowGroup {
                key: key.to_string(),
                windows: Vec::new(),
            });
            index
        });
        groups[index].windows.push(window.clone());
    }
    groups
}

#[derive(Default)]
pub struct WindowSource {
    path: Option<String>,
}

impl WindowSource {
    pub fn list(&mut self) -> Result<Vec<DockWindow>> {
        let path = match &self.path {
            Some(path) => path,
            None => self.path.insert(socket_path()?),
        };
        let tree = match request(path, GET_TREE, "") {
            Ok(tree) => tree,
            Err(err) => {
                self.path = None;
                return Err(err);
            }
        };
        let value: Value = serde_json::from_slice(&tree)?;
        let mut windows = Vec::new();
        walk(&value, None, &mut windows);
        Ok(windows)
    }
}

pub fn focus(con_id: u64) -> Result<()> {
    let reply = request(
        &socket_path()?,
        RUN_COMMAND,
        &format!("[con_id=\"{con_id}\"] focus"),
    )?;
    let value: Value = serde_json::from_slice(&reply).unwrap_or(Value::Null);
    if value
        .as_array()
        .and_then(|items| items.first())
        .and_then(|item| item.get("success"))
        .and_then(Value::as_bool)
        == Some(false)
    {
        return Err(anyhow!("i3 refused focus"));
    }
    Ok(())
}

fn walk(node: &Value, workspace: Option<&str>, windows: &mut Vec<DockWindow>) {
    let node_type = node.get("type").and_then(Value::as_str).unwrap_or("");
    let workspace = if node_type == "workspace" {
        node.get("name").and_then(Value::as_str)
    } else {
        workspace
    };

    if let (Some(window_id), Some(con_id), Some(workspace)) = (
        node.get("window").and_then(Value::as_u64),
        node.get("id").and_then(Value::as_u64),
        workspace,
    ) {
        let title = node
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Window")
            .to_string();
        let properties = node.get("window_properties");
        let class = properties
            .and_then(|value| value.get("class"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let instance = properties
            .and_then(|value| value.get("instance"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !title.starts_with("i3bar for output") {
            windows.push(DockWindow {
                con_id,
                window_id: window_id as u32,
                title,
                workspace: workspace.to_string(),
                class,
                instance,
                focused: node
                    .get("focused")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                fullscreen: node
                    .get("fullscreen_mode")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    > 0,
            });
        }
    }

    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(Value::as_array) {
            for child in children {
                walk(child, workspace, windows);
            }
        }
    }
}

fn request(path: &str, message_type: u32, payload: &str) -> Result<Vec<u8>> {
    let mut stream = UnixStream::connect(path).with_context(|| format!("connect {path}"))?;
    stream.set_read_timeout(Some(Duration::from_millis(250)))?;
    stream.set_write_timeout(Some(Duration::from_millis(250)))?;
    let bytes = payload.as_bytes();
    let mut header = Vec::from(MAGIC);
    header.extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
    header.extend_from_slice(&message_type.to_ne_bytes());
    stream.write_all(&header)?;
    stream.write_all(bytes)?;

    let mut reply_header = [0u8; 14];
    stream.read_exact(&mut reply_header)?;
    if &reply_header[..6] != MAGIC {
        return Err(anyhow!("bad i3 ipc reply"));
    }
    let len = u32::from_ne_bytes(reply_header[6..10].try_into()?) as usize;
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body)?;
    Ok(body)
}

fn socket_path() -> Result<String> {
    if let Ok(path) = std::env::var("I3SOCK") {
        return Ok(path);
    }
    let output = Command::new("i3").arg("--get-socketpath").output()?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        Err(anyhow!("i3 socket path is empty"))
    } else {
        Ok(path)
    }
}
