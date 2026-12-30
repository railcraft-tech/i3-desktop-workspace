use anyhow::{anyhow, Result};
use std::path::PathBuf;

pub fn home_dir() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("HOME is not set"))
}

pub fn claude_dir() -> Result<PathBuf> {
    Ok(home_dir()?.join(".claude"))
}

pub fn claude_json() -> Result<PathBuf> {
    Ok(home_dir()?.join(".claude.json"))
}

pub fn grok_host_sessions() -> Result<PathBuf> {
    Ok(home_dir()?.join(".grok/agent-host/sessions"))
}

pub fn codex_dir() -> Result<PathBuf> {
    Ok(std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or(home_dir()?.join(".codex")))
}
