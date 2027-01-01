use crate::i3::{focus, group_windows, DockWindow, WindowGroup, WindowSource};
use crate::icons::{agent_tint, fallback_color, AgentIcons, IconCache};
use crate::layout::{Layout, BAR_RADIUS};
use crate::openidea::{self, SessionIndex};
use crate::settings::{settings_title, Settings};
use crate::shape;
use crate::stack;
use agents::{Provider, Snapshot};
use anyhow::Result;
use egui::{Color32, Pos2, Rect, Sense, Vec2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::{Duration, Instant};
use tray::TrayRuntime;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{self as xshape, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const HIDDEN_HEIGHT: f32 = 6.0;
const SHOWN_HEIGHT: f32 = 104.0;
const BAR_BOTTOM: f32 = 8.0;
const WINDOW_REFRESH: Duration = Duration::from_millis(700);
const POINTER_POLL: Duration = Duration::from_millis(120);
const SETTINGS_SIZE: [f32; 2] = [460.0, 180.0];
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
            glass::apply(&cc.egui_ctx);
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

    fn screen_size(&self) -> Result<Vec2> {
        let screen = self.conn.get_geometry(self.root)?.reply()?;
        Ok(egui::vec2(screen.width.into(), screen.height.into()))
    }

    fn pointer_position(&self) -> Result<Pos2> {
        let reply = self.conn.query_pointer(self.root)?.reply()?;
        Ok(Pos2::new(reply.root_x.into(), reply.root_y.into()))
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

    fn set_shape(&self, window: Window, rects: &[Rectangle]) -> Result<()> {
        if self
            .conn
            .extension_information(xshape::X11_EXTENSION_NAME)?
            .is_some()
        {
            for kind in [SK::BOUNDING, SK::INPUT] {
                xshape::rectangles(
                    &self.conn,
                    SO::SET,
                    kind,
                    ClipOrdering::UNSORTED,
                    window,
                    0,
                    0,
                    rects,
                )?;
            }
            self.conn.flush()?;
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
enum StackKind {
    Agent(Provider),
    Windows(String),
}

#[derive(PartialEq)]
struct GlassShape {
    size: Vec2,
    pixels_per_point: f32,
    bar: Option<Rect>,
    stack: Option<stack::Geometry>,
}

impl GlassShape {
    fn rectangles(&self) -> Vec<Rectangle> {
        let scale = self.pixels_per_point;
        let clip = Rect::from_min_size(Pos2::ZERO, self.size * scale);
        let mut rects = Vec::new();
        if let Some(bar) = self.bar {
            shape::push_rounded_rect(
                &mut rects,
                (bar * scale).expand(1.0),
                BAR_RADIUS * scale + 1.0,
                clip,
            );
        } else {
            shape::push_rect(
                &mut rects,
                Rect::from_min_max(
                    Pos2::new(0.0, clip.bottom() - HIDDEN_HEIGHT * scale),
                    clip.max,
                ),
                clip,
            );
        }
        if let Some(stack) = self.stack {
            let stack_clip = (stack.clip * scale).expand(1.0).intersect(clip);
            let body = (stack.body * scale).expand(1.0);
            shape::push_rounded_rect(&mut rects, body, stack::RADIUS * scale + 1.0, stack_clip);
            shape::push_caret(
                &mut rects,
                stack.caret_x * scale,
                body.bottom() - scale,
                stack.tip_y * scale + 1.0,
                stack::CARET_HALF_WIDTH * scale + 1.0,
                stack_clip,
            );
        }
        rects
    }
}

struct DockApp {
    runtime: TrayRuntime,
    windows: Vec<DockWindow>,
    groups: Vec<WindowGroup>,
    window_source: WindowSource,
    icons: IconCache,
    agents: AgentIcons,
    settings: Settings,
    openidea: SessionIndex,
    settings_open: bool,
    settings_float_until: Option<Instant>,
    display: Display,
    expanded: bool,
    hide_at: Option<Instant>,
    last_refresh: Instant,
    last_frame: Instant,
    screen_pixels: Vec2,
    panel_float_until: Option<Instant>,
    last_float: Instant,
    shadow_disabled: bool,
    applied_shape: Option<(Window, GlassShape)>,
    bar_t: f32,
    stack_t: f32,
    stack_kind: Option<StackKind>,
    stack_close_at: Option<Instant>,
    placed: Option<(f32, f32, f32)>,
}

impl DockApp {
    fn new(runtime: TrayRuntime, ctx: &egui::Context) -> Result<Self> {
        let display = Display::connect()?;
        let screen_pixels = display.screen_size()?;
        let mut window_source = WindowSource::default();
        let windows = window_source.list().unwrap_or_default();
        let groups = group_windows(&windows);
        Ok(Self {
            runtime,
            windows,
            groups,
            window_source,
            icons: IconCache::new()?,
            agents: AgentIcons::load(ctx)?,
            settings: Settings::load(),
            openidea: SessionIndex::default(),
            settings_open: false,
            settings_float_until: None,
            display,
            expanded: false,
            hide_at: None,
            last_refresh: Instant::now(),
            last_frame: Instant::now(),
            screen_pixels,
            panel_float_until: None,
            last_float: Instant::now() - Duration::from_secs(1),
            shadow_disabled: false,
            applied_shape: None,
            bar_t: 0.0,
            stack_t: 0.0,
            stack_kind: None,
            stack_close_at: None,
            placed: None,
        })
    }

    fn refresh_windows(&mut self, now: Instant) {
        if now.duration_since(self.last_refresh) < WINDOW_REFRESH {
            return;
        }
        self.last_refresh = now;
        if let Ok(screen) = self.display.screen_size() {
            self.screen_pixels = screen;
        }
        if let Ok(windows) = self.window_source.list() {
            self.icons.refresh(&windows);
            if self.windows != windows {
                self.groups = group_windows(&windows);
                self.windows = windows;
            }
        }
        if let Some(StackKind::Windows(key)) = &self.stack_kind {
            if !self.groups.iter().any(|group| group.key == *key) {
                self.stack_kind = None;
                self.stack_close_at = None;
                self.stack_t = 0.0;
            }
        }
    }

    fn activate_conversation(&mut self, provider: Provider, session_id: &str) {
        if self.settings.focus_openidea {
            self.openidea.refresh();
            if let Some(project_root) = self.openidea.project_for(session_id) {
                if let Some(con_id) = openidea::window_for_project(&self.windows, project_root) {
                    let _ = focus(con_id);
                    return;
                }
                if openidea::raise_project(project_root) {
                    return;
                }
            }
        }
        self.runtime.open_panel(Some(provider));
    }

    fn fullscreen_active(&self) -> bool {
        self.windows
            .iter()
            .any(|window| window.focused && window.fullscreen)
    }

    fn layout(&self, width: f32) -> Layout {
        let slide = (1.0 - ease_out(self.bar_t)) * SHOWN_HEIGHT;
        Layout::new(
            width,
            overlay_height() - BAR_BOTTOM + slide,
            self.groups.len(),
        )
    }

    fn stack_geometry(
        &self,
        layout: &Layout,
        width: f32,
        snapshot: &Snapshot,
    ) -> Option<stack::Geometry> {
        if self.stack_t <= 0.001 {
            return None;
        }
        let (icon, count) = match self.stack_kind.as_ref()? {
            StackKind::Agent(provider) => {
                let icon = layout.agents().find(|(slot, _)| slot == provider)?.1;
                let count = snapshot
                    .sessions
                    .iter()
                    .filter(|session| session.provider == *provider)
                    .count();
                (icon, count)
            }
            StackKind::Windows(key) => {
                let (index, group) = self
                    .groups
                    .iter()
                    .enumerate()
                    .find(|(_, group)| group.key == *key)?;
                (layout.window(index), group.windows.len())
            }
        };
        Some(stack::Geometry::new(
            width,
            icon.center().x,
            layout.bar.top() - 6.0,
            count,
            ease_out(self.stack_t),
        ))
    }

    fn update_stack_hover(
        &mut self,
        now: Instant,
        pointer: Pos2,
        layout: &Layout,
        over_stack: bool,
    ) {
        if self.bar_t < 0.98 || !self.expanded {
            self.stack_close_at = None;
            return;
        }
        let over = self
            .groups
            .iter()
            .enumerate()
            .find(|(index, _)| layout.window(*index).contains(pointer))
            .map(|(_, group)| StackKind::Windows(group.key.clone()))
            .or_else(|| {
                layout
                    .agents()
                    .find(|(_, rect)| rect.contains(pointer))
                    .map(|(provider, _)| StackKind::Agent(provider))
            });
        if let Some(kind) = over {
            if self.stack_kind.as_ref() != Some(&kind) {
                self.stack_kind = Some(kind);
                self.stack_t = 0.0;
            }
            self.stack_close_at = None;
        } else if over_stack {
            self.stack_close_at = None;
        } else if self.stack_kind.is_some() {
            self.stack_close_at.get_or_insert(now + STACK_CLOSE);
        }
    }

    fn stack_target(&self, now: Instant) -> f32 {
        if self.stack_kind.is_some()
            && self.expanded
            && self.bar_t >= 0.98
            && !self.stack_close_at.is_some_and(|close_at| now >= close_at)
        {
            1.0
        } else {
            0.0
        }
    }

    fn place(&mut self, ctx: &egui::Context, screen: Vec2) {
        let height = overlay_height();
        let y = screen.y - height;
        let placed = (screen.x, height, y);
        if self.placed != Some(placed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                screen.x, height,
            )));
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(0.0, y)));
            self.placed = Some(placed);
        }
    }

    fn sync_shape(&mut self, frame: &eframe::Frame, shape: GlassShape) {
        let Ok(handle) = frame.window_handle() else {
            return;
        };
        let window = match handle.as_raw() {
            RawWindowHandle::Xlib(handle) => handle.window as Window,
            RawWindowHandle::Xcb(handle) => handle.window.get(),
            _ => return,
        };
        if self
            .applied_shape
            .as_ref()
            .is_some_and(|(id, applied)| *id == window && *applied == shape)
        {
            return;
        }
        if !self.shadow_disabled
            || self
                .applied_shape
                .as_ref()
                .is_some_and(|(id, _)| *id != window)
        {
            self.shadow_disabled = self.display.disable_shadow(window).is_ok();
        }
        if self.display.set_shape(window, &shape.rectangles()).is_ok() {
            self.applied_shape = Some((window, shape));
        }
    }
}

impl eframe::App for DockApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        self.refresh_windows(now);
        let scale = ctx.pixels_per_point();
        let screen = self.screen_pixels / scale;
        let layout = self.layout(screen.x);
        let snapshot = self.runtime.shared_snapshot();
        let pointer = self
            .display
            .pointer_position()
            .map_or(Pos2::new(-1.0, -1.0), |position| {
                Pos2::new(
                    position.x / scale,
                    position.y / scale - (screen.y - overlay_height()),
                )
            });
        let stack = self.stack_geometry(&layout, screen.x, &snapshot);
        let over_stack = stack.is_some_and(|stack| stack.clip.contains(pointer));
        if self.fullscreen_active() {
            self.expanded = false;
            self.hide_at = None;
        } else if pointer.y >= overlay_height() - HIDDEN_HEIGHT {
            self.expanded = true;
            self.hide_at = None;
        } else if self.expanded && !over_stack && !layout.bar.expand(8.0).contains(pointer) {
            let hide_at = self.hide_at.get_or_insert(now + Duration::from_millis(350));
            if now >= *hide_at {
                self.expanded = false;
                self.hide_at = None;
            }
        } else {
            self.hide_at = None;
        }
        self.update_stack_hover(now, pointer, &layout, over_stack);
        let bar_target = if self.expanded { 1.0 } else { 0.0 };
        self.bar_t = approach(self.bar_t, bar_target, dt, BAR_ANIM);
        let stack_target = self.stack_target(now);
        self.stack_t = approach(self.stack_t, stack_target, dt, STACK_ANIM);
        if self.stack_t == 0.0 && stack_target == 0.0 {
            self.stack_kind = None;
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
        if self.settings_open {
            let until = self
                .settings_float_until
                .get_or_insert_with(|| Instant::now() + Duration::from_secs(3));
            if Instant::now() <= *until && self.last_float.elapsed() > Duration::from_millis(300) {
                self.last_float = Instant::now();
                let _ = std::process::Command::new("i3-msg")
                    .arg(format!(
                        "[title=\"{}\"] floating enable, resize set {} {}, move position center",
                        settings_title(),
                        SETTINGS_SIZE[0] as i32,
                        SETTINGS_SIZE[1] as i32
                    ))
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        } else {
            self.settings_float_until = None;
        }
        self.place(ctx, screen);
        let layout = self.layout(screen.x);
        let stack = self.stack_geometry(&layout, screen.x, &snapshot);
        self.sync_shape(
            frame,
            GlassShape {
                size: egui::vec2(screen.x, overlay_height()),
                pixels_per_point: scale,
                bar: (self.bar_t > 0.001).then_some(layout.bar),
                stack,
            },
        );
        let animating = self.bar_t != bar_target || self.stack_t != self.stack_target(now);
        let mut next = if animating {
            Duration::from_millis(16)
        } else if self.expanded || self.runtime.is_open() || self.settings_open {
            POINTER_POLL
        } else {
            WINDOW_REFRESH
        };
        for deadline in [self.hide_at, self.stack_close_at]
            .into_iter()
            .flatten()
            .filter(|deadline| *deadline > now)
        {
            next = next.min(deadline.duration_since(now));
        }
        ctx.request_repaint_after(
            next.min((self.last_refresh + WINDOW_REFRESH).saturating_duration_since(now)),
        );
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
                    .with_transparent(true)
                    .with_resizable(true),
                move |ui, _class| {
                    if ui.input(|input| input.viewport().close_requested()) {
                        runtime.close_panel();
                    }
                    runtime.draw_panel(ui);
                },
            );
        }

        if self.settings_open {
            let mut settings = self.settings.clone();
            let mut close = false;
            ui.ctx().show_viewport_immediate(
                egui::ViewportId::from_hash_of("dock-settings"),
                egui::ViewportBuilder::default()
                    .with_title(settings_title())
                    .with_inner_size(SETTINGS_SIZE)
                    .with_min_inner_size([360.0, 150.0])
                    .with_transparent(true)
                    .with_resizable(true),
                |ui, _class| {
                    if ui.input(|input| input.viewport().close_requested()) {
                        close = true;
                    }
                    close |= draw_settings(ui, &mut settings);
                },
            );
            if settings != self.settings {
                self.settings = settings;
                let _ = self.settings.save();
            }
            if close {
                self.settings_open = false;
            }
        }

        let width = self.screen_pixels.x / ui.ctx().pixels_per_point();
        let layout = self.layout(width);
        if self.bar_t <= 0.001 {
            ui.painter().rect_filled(
                Rect::from_center_size(
                    Pos2::new(width / 2.0, overlay_height() - 2.0),
                    egui::vec2(44.0, 2.0),
                ),
                1.0,
                Color32::from_white_alpha(120),
            );
            return;
        }

        let snapshot = self.runtime.shared_snapshot();
        glass::paint_light_panel(ui.painter(), layout.bar, BAR_RADIUS);
        if let Some(x) = layout.divider() {
            ui.painter().vline(
                x,
                layout.bar.center().y - 19.0..=layout.bar.center().y + 19.0,
                egui::Stroke::new(1.0, glass::light_hover()),
            );
        }
        for (index, group) in self.groups.iter().enumerate() {
            let slot = layout.window(index);
            let representative = group.representative();
            let response = ui.interact(
                slot,
                ui.scope_id().with(("window", &group.key)),
                Sense::click(),
            );
            let focused = representative.focused;
            paint_slot(ui, slot, &response, focused);
            let icon_rect = icon_rect(slot, 40.0);
            if let Some(texture) = self.icons.texture(ui.ctx(), representative.window_id) {
                paint_icon(ui, icon_rect, &texture, Color32::WHITE);
            } else {
                ui.painter()
                    .rect_filled(icon_rect, 10.0, fallback_color(group.label()));
                if icon_rect.width() >= 12.0 {
                    ui.painter().text(
                        icon_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        group.label().chars().next().unwrap_or('?'),
                        egui::FontId::proportional((icon_rect.width() * 0.48).min(20.0)),
                        Color32::WHITE,
                    );
                }
            }
            if group.windows.len() > 1 && slot.width() >= 32.0 {
                let count = if group.windows.len() > 99 {
                    "99+".into()
                } else {
                    group.windows.len().to_string()
                };
                let galley = ui.painter().layout_no_wrap(
                    count,
                    egui::FontId::proportional(10.0),
                    Color32::WHITE,
                );
                let badge = Rect::from_min_size(
                    Pos2::new(icon_rect.right() - galley.size().x, icon_rect.top() - 2.0),
                    egui::vec2(galley.size().x + 8.0, 15.0),
                );
                ui.painter().rect_filled(badge, 7.0, glass::light_text());
                ui.painter()
                    .galley(badge.center() - galley.size() / 2.0, galley, Color32::WHITE);
            }
            let label = glass::light_label(
                ui.painter(),
                &representative.workspace,
                11.0,
                slot.width() - 6.0,
                glass::light_text(),
            );
            ui.painter().galley(
                Pos2::new(slot.center().x - label.size().x / 2.0, slot.bottom() - 15.0),
                label,
                glass::light_text(),
            );
            let stack_open =
                matches!(&self.stack_kind, Some(StackKind::Windows(key)) if key == &group.key);
            if response.hovered() && !stack_open {
                let label = if group.windows.len() == 1 {
                    i18n::trf(
                        "{title} · workspace {workspace}",
                        &[
                            ("title", display_title(&representative.title).as_str()),
                            ("workspace", &representative.workspace),
                        ],
                    )
                } else {
                    group.label().to_string()
                };
                response.clone().on_hover_text(label);
            }
            if response.clicked() {
                let _ = focus(representative.con_id);
            }
        }

        for (provider, slot) in layout.agents() {
            let response = ui.interact(
                slot,
                ui.scope_id().with(("agent", provider)),
                Sense::click(),
            );
            paint_slot(ui, slot, &response, false);
            paint_agent(
                ui,
                icon_rect(slot, 38.0),
                self.agents.texture(provider),
                provider,
                snapshot
                    .sessions
                    .iter()
                    .any(|session| session.provider == provider && session.state.is_active()),
            );
            if self.stack_kind.as_ref() != Some(&StackKind::Agent(provider)) {
                response.clone().on_hover_text(agent_label(provider));
            }
            if response.clicked() {
                self.runtime.open_panel(Some(provider));
            }
        }

        let settings_rect = layout.settings();
        let response = ui.interact(
            settings_rect,
            ui.scope_id().with("settings"),
            Sense::click(),
        );
        paint_slot(ui, settings_rect, &response, self.settings_open);
        paint_settings(ui, settings_rect, response.hovered());
        response.clone().on_hover_text(settings_title());
        if response.clicked() {
            self.settings_open = true;
            self.settings_float_until = None;
        }

        if let Some(geometry) = self.stack_geometry(&layout, width, &snapshot) {
            match self.stack_kind.as_ref() {
                Some(StackKind::Agent(provider)) => {
                    let provider = *provider;
                    let sessions: Vec<_> = snapshot
                        .sessions
                        .iter()
                        .filter(|session| session.provider == provider)
                        .collect();
                    if let Some(session_id) = stack::draw(
                        ui,
                        geometry,
                        provider,
                        &sessions,
                        self.agents.texture(provider),
                    ) {
                        self.activate_conversation(provider, &session_id);
                    }
                }
                Some(StackKind::Windows(key)) => {
                    if let Some(group) = self.groups.iter().find(|group| &group.key == key) {
                        let icon = self
                            .icons
                            .texture(ui.ctx(), group.representative().window_id);
                        if let Some(con_id) = stack::draw_windows(
                            ui,
                            geometry,
                            group.label(),
                            &group.windows,
                            icon.as_ref(),
                        ) {
                            let _ = focus(con_id);
                        }
                    }
                }
                None => {}
            }
        }
    }
}

fn overlay_height() -> f32 {
    SHOWN_HEIGHT + stack::max_height()
}

fn icon_rect(slot: Rect, max_size: f32) -> Rect {
    let size = (slot.width() - 6.0).clamp(1.0, max_size);
    Rect::from_center_size(
        Pos2::new(slot.center().x, slot.top() + 24.0),
        Vec2::splat(size),
    )
}

fn paint_icon(ui: &egui::Ui, rect: Rect, texture: &egui::TextureHandle, tint: Color32) {
    let size = texture.resolution_vec2();
    let fitted = Rect::from_center_size(
        rect.center(),
        size * (rect.width() / size.x).min(rect.height() / size.y),
    );
    ui.painter().image(
        texture.id(),
        fitted,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
}

fn paint_slot(ui: &egui::Ui, slot: Rect, response: &egui::Response, selected: bool) {
    let tile = slot.shrink2(egui::vec2((slot.width() * 0.04).min(2.0), 0.0));
    if selected || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(tile, 12.0, glass::light_hover());
    }
    if selected && tile.width() >= 8.0 {
        ui.painter().rect_filled(
            Rect::from_center_size(
                Pos2::new(tile.center().x, tile.bottom() - 1.0),
                egui::vec2(8.0, 2.0),
            ),
            1.0,
            glass::light_accent(),
        );
    }
}

fn draw_settings(ui: &mut egui::Ui, settings: &mut Settings) -> bool {
    let mut close = false;
    glass::apply(ui.ctx());
    glass::paint_window(ui);
    egui::CentralPanel::default()
        .frame(glass::content_frame())
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(settings_title());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(i18n::tr("Close")).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
            ui.checkbox(
                &mut settings.focus_openidea,
                i18n::tr("Show the OpenIdea project window for a conversation"),
            );
        });
    close
}

fn paint_settings(ui: &egui::Ui, rect: Rect, hovered: bool) {
    let color = if hovered {
        glass::light_text()
    } else {
        glass::light_muted()
    };
    let center = Pos2::new(rect.center().x, rect.top() + 24.0);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.circle_stroke(center, 7.0, egui::Stroke::new(1.8, color));
    painter.circle_filled(center, 2.4, color);
    for step in 0..6 {
        let angle = step as f32 * std::f32::consts::TAU / 6.0;
        let inner = Pos2::new(center.x + angle.cos() * 8.5, center.y + angle.sin() * 8.5);
        let outer = Pos2::new(center.x + angle.cos() * 12.0, center.y + angle.sin() * 12.0);
        painter.line_segment([inner, outer], egui::Stroke::new(2.2, color));
    }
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

fn paint_agent(
    ui: &egui::Ui,
    rect: Rect,
    texture: &egui::TextureHandle,
    provider: Provider,
    active: bool,
) {
    paint_icon(ui, rect, texture, agent_tint(provider));
    if active && rect.width() >= 14.0 {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 6.0, rect.bottom() - 6.0),
            4.0,
            Color32::from_rgb(16, 120, 71),
        );
    }
}
