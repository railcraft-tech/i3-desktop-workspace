use agents::Provider;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub kind: JobKind,
    pub status: JobStatus,
    pub created_at: DateTime<Utc>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobKind {
    PromptAt {
        provider: Provider,
        session_id: String,
        prompt: String,
        at: DateTime<Utc>,
    },
    PromptAfterLimit {
        provider: Provider,
        session_ids: Vec<String>,
        prompt: String,
        fire_at: Option<DateTime<Utc>>,
    },
    SuspendAt {
        at: DateTime<Utc>,
    },
    SuspendWhenDone {
        targets: Vec<WatchTarget>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchTarget {
    pub provider: Provider,
    pub session_id: String,
    pub seen_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Pending,
    Done,
    Skipped,
    Failed,
}
