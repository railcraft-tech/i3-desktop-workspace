mod claude;
mod codex;
mod deliver;
mod grok;
mod model;
mod paths;
mod process;

pub use deliver::deliver_prompt;
pub use model::{LimitWindow, Provider, Session, SessionState, Snapshot, Usage};

use anyhow::Result;

pub fn load_sessions() -> Vec<Session> {
    let mut sessions = Vec::new();
    sessions.extend(claude::list_sessions());
    sessions.extend(grok::list_sessions());
    sessions.extend(codex::list_sessions());
    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    sessions
}

pub fn load_usage() -> Vec<Usage> {
    vec![claude::usage(), grok::usage(), codex::usage()]
}

pub fn load_snapshot() -> Snapshot {
    Snapshot {
        sessions: load_sessions(),
        usage: load_usage(),
    }
}

pub fn home_dir() -> Result<std::path::PathBuf> {
    paths::home_dir()
}
