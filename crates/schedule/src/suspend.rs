use anyhow::{anyhow, Result};
use std::process::Command;

pub fn suspend_now() -> Result<()> {
    let status = Command::new("systemctl").arg("suspend").status()?;
    if status.success() {
        Ok(())
    } else {
        Err(anyhow!("systemctl suspend failed"))
    }
}
