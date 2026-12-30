mod app;
mod i3;
mod icons;
mod stack;

fn main() -> anyhow::Result<()> {
    i18n::init();
    app::run()
}
