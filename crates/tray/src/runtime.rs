use crate::panel::{Panel, PanelCommand, PANEL_DEFAULT_SIZE, PANEL_MIN_SIZE};
use crate::xembed::spawn_tray_icon;
use agents::{load_sessions, load_usage, Provider, Snapshot};
use anyhow::Result;
use schedule::{Engine, Job};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct TrayRuntime {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    snapshot: Arc<Snapshot>,
    engine: Engine,
    panel: Panel,
    open: bool,
    usage_at: Option<Instant>,
}

impl TrayRuntime {
    pub fn start() -> Result<Self> {
        let runtime = Self {
            inner: Arc::new(Mutex::new(Inner {
                snapshot: Arc::new(Snapshot::default()),
                engine: Engine::start()?,
                panel: Panel::default(),
                open: false,
                usage_at: None,
            })),
        };
        let worker = runtime.clone();
        thread::spawn(move || loop {
            worker.refresh();
            thread::sleep(Duration::from_secs(4));
        });
        Ok(runtime)
    }

    pub fn refresh(&self) {
        let sessions = load_sessions();
        if let Ok(mut inner) = self.inner.lock() {
            inner.snapshot = Arc::new(Snapshot {
                sessions,
                usage: inner.snapshot.usage.clone(),
            });
        }
        let refresh_usage = self
            .inner
            .lock()
            .ok()
            .map(|inner| {
                inner
                    .usage_at
                    .map(|stamp| stamp.elapsed() > Duration::from_secs(30))
                    .unwrap_or(true)
            })
            .unwrap_or(true);
        let usage = if refresh_usage {
            Some(load_usage())
        } else {
            None
        };
        if let Ok(mut inner) = self.inner.lock() {
            if let Some(usage) = usage {
                Arc::make_mut(&mut inner.snapshot).usage = usage;
                inner.usage_at = Some(Instant::now());
            }
            let snapshot = inner.snapshot.clone();
            let _ = inner.engine.tick(&snapshot);
        }
    }

    pub fn open_panel(&self, provider: Option<Provider>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.open = true;
            if let Some(provider) = provider {
                inner.panel.filter = Some(provider);
            }
        }
    }

    pub fn close_panel(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.open = false;
        }
    }

    pub fn is_open(&self) -> bool {
        self.inner.lock().map(|inner| inner.open).unwrap_or(false)
    }

    pub fn snapshot(&self) -> Snapshot {
        self.shared_snapshot().as_ref().clone()
    }

    pub fn shared_snapshot(&self) -> Arc<Snapshot> {
        self.inner
            .lock()
            .map(|inner| inner.snapshot.clone())
            .unwrap_or_default()
    }

    pub fn jobs(&self) -> Vec<Job> {
        self.inner
            .lock()
            .map(|inner| inner.engine.jobs().to_vec())
            .unwrap_or_default()
    }

    pub fn draw_panel(&self, ui: &mut egui::Ui) {
        let snapshot = self.shared_snapshot();
        let jobs = self.jobs();
        let mut pending = Vec::new();
        let mut close = false;
        enforce_min_size(ui);
        if let Ok(mut inner) = self.inner.lock() {
            glass::apply(ui.ctx());
            glass::paint_window(ui);
            egui::CentralPanel::default()
                .frame(glass::content_frame())
                .show(ui, |ui| {
                    close = inner
                        .panel
                        .ui(ui, &snapshot, &jobs, |command| pending.push(command));
                });
            for command in pending {
                match command {
                    PanelCommand::Add(job) => {
                        let _ = inner.engine.add(job);
                    }
                    PanelCommand::CancelSuspend => {
                        let _ = inner.engine.cancel_pending_suspend();
                    }
                }
            }
            if close {
                inner.open = false;
            }
        }
    }
}

pub fn run_standalone(show_on_start: bool) -> Result<()> {
    i18n::init();
    let runtime = TrayRuntime::start()?;
    if show_on_start {
        runtime.open_panel(None);
    }
    let clicks = spawn_tray_icon()?;
    let app_runtime = runtime.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(i18n::panel_title())
            .with_inner_size(PANEL_DEFAULT_SIZE)
            .with_min_inner_size(PANEL_MIN_SIZE)
            .with_transparent(true)
            .with_resizable(true)
            .with_visible(show_on_start),
        ..Default::default()
    };
    eframe::run_native(
        "ai-tray-agents",
        options,
        Box::new(move |cc| {
            glass::apply(&cc.egui_ctx);
            Ok(Box::new(StandaloneApp {
                runtime: app_runtime,
                clicks,
                floated_until: None,
            }))
        }),
    )
    .map_err(|err| anyhow::anyhow!(err.to_string()))
}

struct StandaloneApp {
    runtime: TrayRuntime,
    clicks: std::sync::mpsc::Receiver<()>,
    floated_until: Option<std::time::Instant>,
}

impl eframe::App for StandaloneApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        glass::CLEAR
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while self.clicks.try_recv().is_ok() {
            self.runtime.open_panel(None);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.floated_until = Some(std::time::Instant::now() + Duration::from_secs(3));
        }
        if self.runtime.is_open() {
            let until = self
                .floated_until
                .get_or_insert_with(|| std::time::Instant::now() + Duration::from_secs(3));
            if std::time::Instant::now() <= *until {
                float_panel();
            }
        } else {
            self.floated_until = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        ctx.request_repaint_after(Duration::from_millis(400));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|input| input.viewport().close_requested()) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.runtime.close_panel();
            return;
        }
        self.runtime.draw_panel(ui);
    }
}

fn enforce_min_size(ui: &egui::Ui) {
    let min = egui::vec2(PANEL_MIN_SIZE[0], PANEL_MIN_SIZE[1]);
    let Some(rect) = ui.input(|input| input.viewport().inner_rect) else {
        return;
    };
    if rect.width() + 0.5 < min.x || rect.height() + 0.5 < min.y {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                rect.width().max(min.x),
                rect.height().max(min.y),
            )));
    }
}

fn float_panel() -> bool {
    std::process::Command::new("i3-msg")
        .arg(format!(
            "[title=\"{}\"] floating enable, resize set 760 580, move position center",
            i18n::panel_title()
        ))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
