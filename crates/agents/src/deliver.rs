use crate::model::{Provider, Session};
use crate::process::resolve_program;
use anyhow::{anyhow, Result};
use std::fs::{self, OpenOptions};
use std::process::{Command, Stdio};

pub fn deliver_prompt(session: &Session, prompt: &str) -> Result<()> {
    if prompt.trim().is_empty() {
        return Err(anyhow!("prompt is empty"));
    }
    let log = log_file()?;
    let mut command = match session.provider {
        Provider::Claude => claude_command(session, prompt),
        Provider::Grok => grok_command(session, prompt),
        Provider::Codex => codex_command(session, prompt),
    };
    if let Some(cwd) = session.cwd.as_deref() {
        command.current_dir(cwd);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .spawn()?;
    Ok(())
}

fn claude_command(session: &Session, prompt: &str) -> Command {
    let mut command = Command::new(resolve_program("claude"));
    command.args(["-p", "--resume", &session.id, prompt]);
    command
}

fn grok_command(session: &Session, prompt: &str) -> Command {
    let mut command = Command::new(resolve_program("grok"));
    command.args(["-p", prompt, "--resume", &session.id]);
    if let Some(cwd) = session.cwd.as_deref() {
        command.args(["--cwd", cwd]);
    }
    command
}

fn codex_command(session: &Session, prompt: &str) -> Command {
    let mut command = Command::new(resolve_program("codex"));
    if session.state.is_active() {
        command.args([
            "queue",
            "--thread",
            &session.id,
            "--message",
            prompt,
            "--resume",
        ]);
    } else {
        command.args(["exec", "resume", &session.id, prompt]);
    }
    command
}

fn log_file() -> Result<std::fs::File> {
    let dir = crate::paths::home_dir()?.join(".local/share/ui-workspace");
    fs::create_dir_all(&dir)?;
    Ok(OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("prompt.log"))?)
}
