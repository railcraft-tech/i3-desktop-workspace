use crate::i3::{focus, list_windows, DockWindow};
use crate::icons::{fallback_color, AgentIcons, IconCache};
use crate::stack;
use agents::{Provider, Session};
use anyhow::Result;
use egui::{Color32, Pos2, Rect, Sense, Vec2};
use std::time::{Duration, Instant};
use tray::TrayRuntime;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{self, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const HIDDEN_HEIGHT: f32 = 6.0;
const SHOWN_HEIGHT: f32 = 104.0;
const ICON: f32 = 48.0;
const BAR_INSET_X: f32 = 28.0;
const BAR_INSET_Y: f32 = 10.0;
const ICON_INSET_X: f32 = 26.0;
const BAR_ANIM: f32 = 0.22;
const STACK_ANIM: f32 = 0.18;
const STACK_CLOSE: Duration = Duration::from_millis(180);

pub fn run() -> Result<()> {
    i18n::init();
    let runtime = TrayRuntime::start()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("i3-dock")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_override_redirect(true)
            .with_window_type(egui::X11WindowType::Notification)
            .with_inner_size([1920.0, overlay_height()])
            .with_position([0.0, 1080.0 - overlay_height()]),
        ..Default::default()
    };
    eframe::run_native(
        "i3-dock",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(DockApp::new(runtime, &cc.egui_ctx)?))
        }),
    )
    .map_err(|err| anyhow::anyhow!(err.to_string()))
}

struct Display {
    conn: RustConnection,
    root: Window,
}

impl Display {
    fn connect() -> Result<Self> {
        let (conn, screen_num) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen_num].root;
        Ok(Self { conn, root })
    }

    fn screen_size(&self) -> (f32, f32) {
        let screen = &self.conn.setup().roots[0];
        (
            screen.width_in_pixels as f32,
            screen.height_in_pixels as f32,
        )
    }

    fn pointer_position(&self) -> Result<(f32, f32)> {
        let reply = self.conn.query_pointer(self.root)?.reply()?;
        Ok((reply.root_x as f32, reply.root_y as f32))
    }

    fn disable_shadow(&self, window: Window) -> Result<()> {
        let shadow = self
            .conn
            .intern_atom(false, b"_COMPTON_SHADOW")?
            .reply()?
            .atom;
        self.conn
            .change_property32(PropMode::REPLACE, window, shadow, AtomEnum::CARDINAL, &[0])?;
        let extents = self
            .conn
            .intern_atom(false, b"_GTK_FRAME_EXTENTS")?
            .reply()?
            .atom;
        self.conn.change_property32(
            PropMode::REPLACE,
            window,
            extents,
            AtomEnum::CARDINAL,
            &[0, 0, 0, 0],
        )?;
        self.conn.flush()?;
        Ok(())
    }

    fn set_input_shape(&self, window: Window, rects: &[Rectangle]) -> Result<()> {
        if self
            .conn
            .extension_information(shape::X11_EXTENSION_NAME)?
            .is_none()
        {
            return Ok(());
        }
        shape::rectangles(
            &self.conn,
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            rects,
        )?;
        self.conn.flush()?;
        Ok(())
    }

    fn find_named(&self, window: Window, name: &[u8]) -> Result<Option<Window>> {
        if self.window_name(window)?.as_deref() == Some(name) {
            return Ok(Some(window));
        }
        let tree = self.conn.query_tree(window)?.reply()?;
        for child in tree.children {
            if let Some(found) = self.find_named(child, name)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    fn window_name(&self, window: Window) -> Result<Option<Vec<u8>>> {
        let utf8 = self.conn.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
        let utf8_string = self.conn.intern_atom(false, b"UTF8_STRING")?.reply()?.atom;
        let reply = self
            .conn
            .get_property(false, window, utf8, utf8_string, 0, 1024)?
            .reply()?;
        if !reply.value.is_empty() {
            return Ok(Some(reply.value));
        }
        let reply = self
            .conn
            .get_property(false, window, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)?
            .reply()?;
        if reply.value.is_empty() {
            Ok(None)
        } else {
            Ok(Some(reply.value))
        }
    }
}

struct DockApp {
    runtime: TrayRuntime,
    windows: Vec<DockWindow>,
    icons: IconCache,
    agents: AgentIcons,
    display: Display,
    expanded: bool,
    hide_at: Option<Instant>,
    last_refresh: Instant,
    last_frame: Instant,
    screen: (f32, f32),
    pointer_x: f32,
    pointer_y: f32,
    panel_float_until: Option<Instant>,
    last_float: Instant,
    shadow_disabled: bool,
    window_id: Option<Window>,
    bar_t: f32,
    stack_t: f32,
    stack_provider: Option<Provider>,
    stack_close_at: Option<Instant>,
    window_height: f32,
    placed: Option<(f32, f32, f32)>,
}

impl DockApp {
    fn new(runtime: TrayRuntime, ctx: &egui::Context) -> Result<Self> {
        let display = Display::connect()?;
        let screen = display.screen_size();
        Ok(Self {
            runtime,
            windows: list_windows().unwrap_or_default(),
            icons: IconCache::new()?,
            agents: AgentIcons::load(ctx)?,
            display,
            expanded: false,
            hide_at: None,
            last_refresh: Instant::now(),
            last_frame: Instant::now(),
            screen,
            pointer_x: 0.0,
            pointer_y: 0.0,
            panel_float_until: None,
            last_float: Instant::now() - Duration::from_secs(1),
            shadow_disabled: false,
            window_id: None,
            bar_t: 0.0,
            stack_t: 0.0,
            stack_provider: None,
            stack_close_at: None,
            window_height: overlay_height(),
            placed: None,
        })
    }

    fn refresh_windows(&mut self) {
        if let Ok(pointer) = self.display.pointer_position() {
            self.pointer_x = pointer.0;
            self.pointer_y = pointer.1;
        }
        if self.last_refresh.elapsed() < Duration::from_millis(700) {
            return;
        }
        self.last_refresh = Instant::now();
        if let Ok(windows) = list_windows() {
            self.windows = windows;
        }
        self.screen = self.display.screen_size();
    }

    fn fullscreen_active(&self) -> bool {
        self.windows
            .iter()
            .any(|window| window.focused && window.fullscreen)
    }

    fn bar_height(&self) -> f32 {
        HIDDEN_HEIGHT + (SHOWN_HEIGHT - HIDDEN_HEIGHT) * ease_out(self.bar_t)
    }

    fn stack_sessions<'a>(
        &self,
        snapshot: &'a agents::Snapshot,
        provider: Provider,
    ) -> Vec<&'a Session> {
        snapshot
            .sessions
            .iter()
            .filter(|session| session.provider == provider)
            .collect()
    }

    fn stack_full_height(&self) -> f32 {
        let Some(provider) = self.stack_provider else {
            return 0.0;
        };
        let snapshot = self.runtime.snapshot();
        stack::height(self.stack_sessions(&snapshot, provider).len())
    }

    fn update_stack_hover(&mut self) {
        if self.bar_t < 0.98 || !self.expanded {
            self.stack_close_at = None;
            if self.stack_t <= 0.0 {
                self.stack_provider = None;
            }
            return;
        }
        let window_top = self.screen.1 - self.window_height;
        let slots = agent_slots(self.screen.0, self.window_height, 0.0);
        let over = slots.iter().find(|(_, rect)| {
            rect.contains(Pos2::new(self.pointer_x, self.pointer_y - window_top))
        });
        let stack_rect = self.stack_hit_rect();
        let over_stack = stack_rect.is_some_and(|rect| {
            rect.contains(Pos2::new(self.pointer_x, self.pointer_y - window_top))
        });
        if let Some((provider, _)) = over {
            if self.stack_provider != Some(*provider) {
                self.stack_provider = Some(*provider);
                self.stack_t = 0.0;
            }
            self.stack_close_at = None;
        } else if over_stack {
            self.stack_close_at = None;
        } else if self.stack_provider.is_some() {
            let close_at = self
                .stack_close_at
                .get_or_insert_with(|| Instant::now() + STACK_CLOSE);
            if Instant::now() >= *close_at && self.stack_t <= 0.0 {
                self.stack_provider = None;
                self.stack_close_at = None;
            }
        }
    }

    fn stack_target(&self) -> f32 {
        if self.stack_provider.is_none() || !self.expanded || self.bar_t < 0.98 {
            return 0.0;
        }
        if self
            .stack_close_at
            .is_some_and(|close_at| Instant::now() >= close_at)
        {
            0.0
        } else {
            1.0
        }
    }

    fn stack_hit_rect(&self) -> Option<Rect> {
        let provider = self.stack_provider?;
        if self.stack_t <= 0.0 {
            return None;
        }
        let slots = agent_slots(self.screen.0, self.window_height, 0.0);
        let icon = slots.iter().find(|(slot, _)| *slot == provider)?.1;
        let full = self.stack_full_height();
        let visible = full * ease_out(self.stack_t);
        let bar_top = self.window_height - self.bar_height();
        let panel = stack::panel_rect(self.screen.0, icon.center().x, bar_top, full);
        Some(Rect::from_min_max(
            Pos2::new(panel.left(), bar_top - visible),
            Pos2::new(panel.right(), bar_top),
        ))
    }

    fn place(&mut self, ctx: &egui::Context) {
        let height = overlay_height();
        self.window_height = height;
        let y = self.screen.1 - height;
        let placed = (self.screen.0, height, y);
        if self.placed != Some(placed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                self.screen.0,
                height,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(0.0, y)));
            self.placed = Some(placed);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop,
        ));
        self.sync_input_shape();
    }

    fn pointer_over_dock(&self) -> bool {
        let bar_top = self.screen.1 - self.bar_height();
        if self.pointer_y >= bar_top - 2.0 {
            return true;
        }
        let Some(stack) = self.stack_hit_rect() else {
            return false;
        };
        let window_top = self.screen.1 - self.window_height;
        stack
            .translate(Vec2::new(0.0, window_top))
            .contains(Pos2::new(self.pointer_x, self.pointer_y))
    }

    fn sync_input_shape(&mut self) {
        if self.window_id.is_none() {
            self.window_id = self
                .display
                .find_named(self.display.root, b"i3-dock")
                .ok()
                .flatten();
        }
        let Some(window) = self.window_id else {
            return;
        };
        if !self.shadow_disabled {
            self.shadow_disabled = self.display.disable_shadow(window).is_ok();
        }
        let bar_h = self.bar_height().round().max(1.0) as u16;
        let window_h = self.window_height.round().max(1.0);
        let mut rects = vec![Rectangle {
            x: 0,
            y: (window_h - f32::from(bar_h)).max(0.0) as i16,
            width: self.screen.0.round().max(1.0) as u16,
            height: bar_h,
        }];
        if let Some(stack) = self.stack_hit_rect() {
            rects.push(Rectangle {
                x: stack.left().round().max(0.0) as i16,
                y: stack.top().round().max(0.0) as i16,
                width: stack.width().round().max(1.0) as u16,
                height: stack.height().round().max(1.0) as u16,
            });
        }
        let _ = self.display.set_input_shape(window, &rects);
    }
}

impl eframe::App for DockApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        self.refresh_windows();
        let near_bottom = self.pointer_y >= self.screen.1 - 8.0;
        if near_bottom && !self.fullscreen_active() {
            self.expanded = true;
            self.hide_at = None;
        } else if self.expanded && !self.pointer_over_dock() {
            let hide_at = self
                .hide_at
                .get_or_insert_with(|| Instant::now() + Duration::from_millis(350));
            if Instant::now() >= *hide_at {
                self.expanded = false;
                self.hide_at = None;
            }
        } else if self.expanded && self.pointer_over_dock() {
            self.hide_at = None;
        }
        if self.fullscreen_active() && !near_bottom {
            self.expanded = false;
        }
        self.update_stack_hover();
        let bar_target = if self.expanded { 1.0 } else { 0.0 };
        self.bar_t = approach(self.bar_t, bar_target, dt, BAR_ANIM);
        self.stack_t = approach(self.stack_t, self.stack_target(), dt, STACK_ANIM);
        if self.stack_t <= 0.0 && self.stack_target() <= 0.0 {
            self.stack_provider = None;
            self.stack_close_at = None;
        }
        if self.runtime.is_open() {
            let until = self
                .panel_float_until
                .get_or_insert_with(|| Instant::now() + Duration::from_secs(3));
            if Instant::now() <= *until && self.last_float.elapsed() > Duration::from_millis(300) {
                self.last_float = Instant::now();
                let _ = std::process::Command::new("i3-msg")
                    .arg(format!(
                        "[title=\"{}\"] floating enable, resize set 760 580, move position center",
                        tray::panel_title()
                    ))
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        } else {
            self.panel_float_until = None;
        }
        self.place(ctx);
        let animating = (self.bar_t - bar_target).abs() > 0.001
            || (self.stack_t - self.stack_target()).abs() > 0.001;
        ctx.request_repaint_after(Duration::from_millis(if animating { 16 } else { 50 }));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.runtime.is_open() {
            let runtime = self.runtime.clone();
            ui.ctx().show_viewport_immediate(
                egui::ViewportId::from_hash_of("agent-panel"),
                egui::ViewportBuilder::default()
                    .with_title(tray::panel_title())
                    .with_inner_size(tray::PANEL_DEFAULT_SIZE)
                    .with_min_inner_size(tray::PANEL_MIN_SIZE)
                    .with_resizable(true),
                move |ui, _class| {
                    if ui.input(|input| input.viewport().close_requested()) {
                        runtime.close_panel();
                    }
                    runtime.draw_panel(ui);
                },
            );
        }

        let window = ui.max_rect();
        if self.bar_t <= 0.001 {
            let strip = Rect::from_min_max(
                Pos2::new(window.left(), window.bottom() - HIDDEN_HEIGHT),
                window.right_bottom(),
            );
            ui.painter().rect_filled(
                strip,
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            );
            return;
        }

        let slide = (1.0 - ease_out(self.bar_t)) * SHOWN_HEIGHT;
        let bar_area = Rect::from_min_max(
            Pos2::new(window.left(), window.bottom() - SHOWN_HEIGHT + slide),
            Pos2::new(window.right(), window.bottom() + slide),
        );
        let rect = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
        ui.painter().rect(
            rect,
            18.0,
            Color32::from_rgba_unmultiplied(28, 32, 38, 190),
            egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
            egui::StrokeKind::Inside,
        );

        let windows = self.windows.clone();
        let agent_span = 3.0 * (ICON + 14.0);
        let available = (rect.width() - agent_span - ICON_INSET_X * 2.0 - 16.0).max(ICON);
        let step = if windows.is_empty() {
            ICON + 14.0
        } else {
            ((available / windows.len() as f32).min(ICON + 14.0)).max(36.0)
        };
        let mut x = rect.left() + ICON_INSET_X;
        let y = rect.top() + 16.0 + ICON / 2.0;
        for window_info in windows {
            let hovered = ui
                .input(|input| input.pointer.hover_pos())
                .map(|pos| (pos.x - (x + ICON / 2.0)).abs() < 28.0)
                .unwrap_or(false);
            let size = if hovered { ICON + 8.0 } else { ICON.min(step) };
            let icon_rect = Rect::from_center_size(Pos2::new(x + size / 2.0, y), Vec2::splat(size));
            let response = ui.interact(
                icon_rect,
                ui.scope_id().with(window_info.con_id),
                Sense::click(),
            );
            if let Some(texture) = self.icons.texture(ui.ctx(), window_info.window_id) {
                ui.painter().image(
                    texture.id(),
                    icon_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                ui.painter()
                    .rect_filled(icon_rect, 12.0, fallback_color(&window_info.title));
                ui.painter().text(
                    icon_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    window_info.title.chars().next().unwrap_or('?').to_string(),
                    egui::FontId::proportional(20.0),
                    Color32::WHITE,
                );
            }
            ui.painter().text(
                Pos2::new(icon_rect.center().x, rect.bottom() - 14.0),
                egui::Align2::CENTER_CENTER,
                &window_info.workspace,
                egui::FontId::proportional(11.0),
                if window_info.focused {
                    Color32::from_rgb(140, 220, 200)
                } else {
                    Color32::from_gray(200)
                },
            );
            response.clone().on_hover_text(i18n::trf(
                "{title} · workspace {workspace}",
                &[
                    ("title", display_title(&window_info.title).as_str()),
                    ("workspace", window_info.workspace.as_str()),
                ],
            ));
            if response.clicked() {
                let _ = focus(window_info.con_id);
            }
            x += step;
        }

        let snapshot = self.runtime.snapshot();
        let slots = agent_slots(self.screen.0, window.height(), slide);
        for (provider, icon_rect) in slots {
            let response = ui.interact(
                icon_rect,
                ui.scope_id().with(provider.label()),
                Sense::click(),
            );
            paint_agent(
                ui,
                icon_rect,
                self.agents.texture(provider),
                snapshot
                    .sessions
                    .iter()
                    .any(|session| session.provider == provider && session.state.is_active()),
            );
            if self.stack_provider != Some(provider) {
                response.clone().on_hover_text(agent_label(provider));
            }
            if response.clicked() {
                self.runtime.open_panel(Some(provider));
            }
        }

        if let Some(provider) = self.stack_provider {
            if self.stack_t > 0.001 {
                let sessions = self.stack_sessions(&snapshot, provider);
                let full = stack::height(sessions.len());
                let icon = slots
                    .iter()
                    .find(|(slot, _)| *slot == provider)
                    .map(|(_, rect)| *rect)
                    .unwrap_or(Rect::NOTHING);
                ui.set_clip_rect(window);
                let bar_top = window.bottom() - SHOWN_HEIGHT;
                let panel = stack::panel_rect(self.screen.0, icon.center().x, bar_top, full);
                let visible = full * ease_out(self.stack_t);
                let clip = Rect::from_min_max(
                    Pos2::new(panel.left(), bar_top - visible),
                    Pos2::new(panel.right(), bar_top),
                );
                let slide = (1.0 - ease_out(self.stack_t)) * 16.0;
                if stack::draw(
                    ui,
                    clip,
                    panel,
                    slide,
                    provider,
                    &sessions,
                    self.agents.texture(provider),
                    icon.center().x,
                ) {
                    self.runtime.open_panel(Some(provider));
                }
            }
        }
    }
}

fn overlay_height() -> f32 {
    SHOWN_HEIGHT + stack::max_height()
}

fn agent_slots(screen_width: f32, window_height: f32, slide: f32) -> [(Provider, Rect); 3] {
    let bar_area = Rect::from_min_max(
        Pos2::new(0.0, window_height - SHOWN_HEIGHT + slide),
        Pos2::new(screen_width, window_height + slide),
    );
    let rect = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
    let y = rect.top() + 16.0 + ICON / 2.0;
    let mut agent_x = rect.right() - ICON_INSET_X - ICON;
    let mut slots = [(Provider::Grok, Rect::NOTHING); 3];
    for (index, provider) in [Provider::Grok, Provider::Codex, Provider::Claude]
        .into_iter()
        .enumerate()
    {
        slots[index] = (
            provider,
            Rect::from_center_size(Pos2::new(agent_x + ICON / 2.0, y), Vec2::splat(ICON)),
        );
        agent_x -= ICON + 14.0;
    }
    slots
}

fn approach(current: f32, target: f32, dt: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return target;
    }
    let step = (dt / duration).clamp(0.0, 1.0);
    if current < target {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn display_title(title: &str) -> String {
    if title == "Window" {
        i18n::tr(title)
    } else {
        title.to_string()
    }
}

fn agent_label(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude",
        Provider::Codex => "ChatGPT (Codex)",
        Provider::Grok => "Grok",
    }
}

fn paint_agent(ui: &egui::Ui, rect: Rect, texture: &egui::TextureHandle, active: bool) {
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    if active {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 6.0, rect.bottom() - 6.0),
            4.0,
            Color32::from_rgb(90, 220, 120),
        );
    }
}
