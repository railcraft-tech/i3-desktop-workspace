mod context;
mod script;
mod system;

pub use agents::Snapshot;
pub use context::StatusContext;
pub use script::{blocks_to_line, render, render_blocks, script_path, Block, ScriptEngine};
pub use system::collect_system;

pub const DEFAULT_SCRIPT: &str = include_str!("../default.rhai");
pub const INTERVAL_SECS: u64 = 5;
pub const AGENT_REFRESH_SECS: u64 = 30;

pub fn load_snapshot() -> Snapshot {
    agents::load_snapshot()
}
