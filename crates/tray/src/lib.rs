mod panel;
mod runtime;
mod xembed;

pub use i18n::panel_title;
pub use panel::{Panel, PANEL_DEFAULT_SIZE, PANEL_MIN_SIZE};
pub use runtime::TrayRuntime;
pub use xembed::spawn_tray_icon;

use anyhow::Result;

pub fn run_standalone(show_on_start: bool) -> Result<()> {
    runtime::run_standalone(show_on_start)
}
