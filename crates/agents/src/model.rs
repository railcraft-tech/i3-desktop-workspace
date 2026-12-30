use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    Codex,
    Grok,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Claude, Provider::Codex, Provider::Grok];

    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
            Provider::Grok => "Grok",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Waiting,
    Idle,
    Unknown,
}

impl SessionState {
    pub fn is_active(self) -> bool {
        matches!(self, SessionState::Running | SessionState::Waiting)
    }

    pub fn is_finished(self) -> bool {
        matches!(self, SessionState::Idle)
    }

    pub fn label(self) -> &'static str {
        match self {
            SessionState::Running => "working",
            SessionState::Waiting => "waiting",
            SessionState::Idle => "idle",
            SessionState::Unknown => "saved",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub provider: Provider,
    pub id: String,
    pub title: String,
    pub cwd: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
    pub state: SessionState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitWindow {
    pub name: String,
    pub used_percent: f64,
    pub resets_at: Option<DateTime<Utc>>,
}

impl LimitWindow {
    pub fn exhausted(&self) -> bool {
        self.used_percent >= 99.5
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usage {
    pub provider: Provider,
    pub windows: Vec<LimitWindow>,
    pub detail: Option<String>,
}

impl Usage {
    pub fn exhausted_reset(&self) -> Option<DateTime<Utc>> {
        self.windows
            .iter()
            .filter(|window| window.exhausted())
            .filter_map(|window| window.resets_at)
            .max()
    }

    pub fn next_reset(&self) -> Option<DateTime<Utc>> {
        self.exhausted_reset().or_else(|| {
            self.windows
                .iter()
                .filter_map(|window| window.resets_at)
                .min()
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub sessions: Vec<Session>,
    pub usage: Vec<Usage>,
}

impl Snapshot {
    pub fn usage_for(&self, provider: Provider) -> Option<&Usage> {
        self.usage.iter().find(|usage| usage.provider == provider)
    }

    pub fn session(&self, provider: Provider, id: &str) -> Option<&Session> {
        self.sessions
            .iter()
            .find(|session| session.provider == provider && session.id == id)
    }
}
