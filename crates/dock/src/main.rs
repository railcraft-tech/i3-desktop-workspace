mod app;
mod i3;
mod icons;
mod openidea;
mod settings;
mod shape;
mod stack;

fn main() -> anyhow::Result<()> {
    i18n::init();
    app::run()
}
