fn main() -> anyhow::Result<()> {
    i18n::init();
    let show = std::env::args().any(|arg| arg == "--show");
    tray::run_standalone(show)
}
