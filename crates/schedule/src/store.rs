use crate::job::Job;
use anyhow::{Context, Result};
use std::fs;
use std::path::PathBuf;

pub struct JobStore {
    path: PathBuf,
    pub jobs: Vec<Job>,
}

impl JobStore {
    pub fn load() -> Result<Self> {
        let path = store_path()?;
        let jobs = if path.exists() {
            let text = fs::read_to_string(&path)?;
            serde_json::from_str(&text).unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(Self { path, jobs })
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(&self.jobs)?;
        fs::write(&self.path, text).with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }

    pub fn add(&mut self, job: Job) -> Result<()> {
        self.jobs.push(job);
        self.save()
    }
}

pub fn store_path() -> Result<PathBuf> {
    Ok(agents::home_dir()?.join(".local/share/ui-workspace/jobs.json"))
}

pub fn lock_path() -> Result<PathBuf> {
    Ok(agents::home_dir()?.join(".local/share/ui-workspace/scheduler.lock"))
}
