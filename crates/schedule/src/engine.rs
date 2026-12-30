use crate::job::{Job, JobKind, JobStatus};
use crate::store::{lock_path, JobStore};
use crate::suspend::suspend_now;
use agents::{deliver_prompt, SessionState, Snapshot};
use anyhow::Result;
use chrono::{Duration, Utc};
use std::fs::{File, OpenOptions};
use std::os::unix::io::AsRawFd;

pub struct Engine {
    store: JobStore,
    lock: Option<File>,
}

impl Engine {
    pub fn start() -> Result<Self> {
        let store = JobStore::load()?;
        let lock = try_lock()?;
        Ok(Self { store, lock })
    }

    pub fn owns_scheduler(&self) -> bool {
        self.lock.is_some()
    }

    pub fn jobs(&self) -> &[Job] {
        &self.store.jobs
    }

    pub fn add(&mut self, job: Job) -> Result<()> {
        self.store.add(job)
    }

    pub fn cancel_pending_suspend(&mut self) -> Result<bool> {
        self.reload()?;
        let mut changed = false;
        for job in &mut self.store.jobs {
            if job.status == JobStatus::Pending
                && matches!(
                    job.kind,
                    JobKind::SuspendAt { .. } | JobKind::SuspendWhenDone { .. }
                )
            {
                job.status = JobStatus::Skipped;
                job.note = Some("Sleep cancelled".into());
                changed = true;
            }
        }
        if changed {
            self.store.save()?;
        }
        Ok(changed)
    }

    pub fn reload(&mut self) -> Result<()> {
        self.store = JobStore::load()?;
        Ok(())
    }

    pub fn tick(&mut self, snapshot: &Snapshot) -> Result<()> {
        if self.lock.is_none() {
            self.lock = try_lock()?;
        }
        if self.lock.is_none() {
            self.reload()?;
            return Ok(());
        }
        self.reload()?;
        tick(&mut self.store, snapshot)?;
        self.store.save()
    }
}

pub fn tick(store: &mut JobStore, snapshot: &Snapshot) -> Result<()> {
    let now = Utc::now();
    for job in &mut store.jobs {
        if job.status != JobStatus::Pending {
            continue;
        }
        match &mut job.kind {
            JobKind::PromptAt {
                provider,
                session_id,
                prompt,
                at,
            } => {
                if now >= *at {
                    job.status = fire_prompt(snapshot, *provider, session_id, prompt, &mut job.note);
                }
            }
            JobKind::PromptAfterLimit {
                provider,
                session_ids,
                prompt,
                fire_at,
            } => {
                if fire_at.is_none() {
                    *fire_at = snapshot
                        .usage_for(*provider)
                        .and_then(|usage| usage.next_reset());
                }
                if let Some(when) = *fire_at {
                    if now >= when {
                        let mut failed = false;
                        for session_id in session_ids.iter() {
                            let status =
                                fire_prompt(snapshot, *provider, session_id, prompt, &mut job.note);
                            if status == JobStatus::Failed {
                                failed = true;
                            }
                        }
                        job.status = if failed {
                            JobStatus::Failed
                        } else {
                            JobStatus::Done
                        };
                    }
                }
            }
            JobKind::SuspendAt { at } => {
                if now >= *at {
                    if now - *at > Duration::minutes(10) {
                        job.status = JobStatus::Skipped;
                        job.note = Some("Sleep time has already passed".into());
                    } else {
                        job.status = match suspend_now() {
                            Ok(()) => JobStatus::Done,
                            Err(err) => {
                                job.note = Some(err.to_string());
                                JobStatus::Failed
                            }
                        };
                    }
                }
            }
            JobKind::SuspendWhenDone { targets } => {
                let mut all_finished = !targets.is_empty();
                for target in targets.iter_mut() {
                    let state = snapshot
                        .session(target.provider, &target.session_id)
                        .map(|session| session.state)
                        .unwrap_or(SessionState::Unknown);
                    if state.is_active() {
                        target.seen_active = true;
                        all_finished = false;
                    } else if state == SessionState::Waiting {
                        all_finished = false;
                    } else if !target.seen_active && state == SessionState::Unknown {
                        all_finished = false;
                    } else if target.seen_active && !state.is_finished() && state != SessionState::Unknown
                    {
                        all_finished = false;
                    } else if target.seen_active && state == SessionState::Unknown {
                        // Session disappeared from the live list after it was active.
                    } else if !target.seen_active {
                        all_finished = false;
                    }
                }
                if all_finished {
                    job.status = match suspend_now() {
                        Ok(()) => JobStatus::Done,
                        Err(err) => {
                            job.note = Some(err.to_string());
                            JobStatus::Failed
                        }
                    };
                }
            }
        }
    }
    Ok(())
}

fn fire_prompt(
    snapshot: &Snapshot,
    provider: agents::Provider,
    session_id: &str,
    prompt: &str,
    note: &mut Option<String>,
) -> JobStatus {
    let Some(session) = snapshot.session(provider, session_id) else {
        *note = Some(format!("Conversation {session_id} not found"));
        return JobStatus::Failed;
    };
    match deliver_prompt(session, prompt) {
        Ok(()) => JobStatus::Done,
        Err(err) => {
            *note = Some(err.to_string());
            JobStatus::Failed
        }
    }
}

fn try_lock() -> Result<Option<File>> {
    let path = lock_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .open(&path)?;
    let rc = libc_flock(file.as_raw_fd());
    if rc == 0 {
        Ok(Some(file))
    } else {
        Ok(None)
    }
}

fn libc_flock(fd: i32) -> i32 {
    unsafe { flock(fd, LOCK_EX | LOCK_NB) }
}

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}
