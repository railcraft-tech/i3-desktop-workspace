use crate::i3::{focus, group_windows, list_windows, DockWindow, WindowGroup};
use crate::icons::{fallback_color, AgentIcons, IconCache};
use crate::openidea::{self, SessionIndex};
use crate::settings::{settings_title, Settings};
use crate::shape;
use crate::stack;
use agents::{Provider, Session};
use anyhow::Result;
use egui::{Color32, Pos2, Rect, Sense, Vec2};
use std::path::Path;
use std::time::{Duration, Instant};
use tray::TrayRuntime;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{self as xshape, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const HIDDEN_HEIGHT: f32 = 6.0;
const SHOWN_HEIGHT: f32 = 104.0;
const ICON: f32 = 48.0;
const SETTINGS: f32 = 36.0;
const SETTINGS_GAP: f32 = 18.0;
const BAR_INSET_X: f32 = 28.0;
const BAR_INSET_Y: f32 = 10.0;
const ICON_INSET_X: f32 = 26.0;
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

    fn set_shape(&self, window: Window, kind: SK, rects: &[Rectangle]) -> Result<()> {
        if self
            .conn
            .extension_information(xshape::X11_EXTENSION_NAME)?
            .is_none()
        {
            return Ok(());
        }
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

#[derive(Clone, PartialEq, Eq)]
enum StackKind {
    Agent(Provider),
    Windows(String),
}

struct DockApp {
    runtime: TrayRuntime,
    windows: Vec<DockWindow>,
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
    screen: (f32, f32),
    pointer_x: f32,
    pointer_y: f32,
    panel_float_until: Option<Instant>,
    last_float: Instant,
    shadow_disabled: bool,
    window_id: Option<Window>,
    bar_t: f32,
    stack_t: f32,
    stack_kind: Option<StackKind>,
    stack_close_at: Option<Instant>,
    window_height: f32,
    placed: Option<(f32, f32, f32)>,
}

impl DockApp {
    fn new(runtime: TrayRuntime, ctx: &egui::Context) -> Result<Self> {
        let display = Display::connect()?;
        let screen = display.screen_size();
        let mut openidea = SessionIndex::default();
        openidea.refresh();
        Ok(Self {
            runtime,
            windows: list_windows().unwrap_or_default(),
            icons: IconCache::new()?,
            agents: AgentIcons::load(ctx)?,
            settings: Settings::load(),
            openidea,
            settings_open: false,
            settings_float_until: None,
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
            stack_kind: None,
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
        self.openidea.refresh();
        self.screen = self.display.screen_size();
        if let Some(StackKind::Windows(key)) = &self.stack_kind {
            if !self.groups().iter().any(|group| group.key == *key) {
                self.stack_kind = None;
                self.stack_close_at = None;
                self.stack_t = 0.0;
            }
        }
    }

    fn groups(&self) -> Vec<WindowGroup> {
        group_windows(&self.windows)
    }

    fn activate_conversation(&mut self, provider: Provider, session_id: &str) {
        if self.settings.focus_openidea {
            if let Some(project_root) = self.openidea.project_for(session_id).map(Path::to_path_buf)
            {
                if let Some(con_id) = openidea::window_for_project(&self.windows, &project_root) {
                    let _ = focus(con_id);
                    return;
                }
                if openidea::raise_project(&project_root) {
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
        match &self.stack_kind {
            Some(StackKind::Agent(provider)) => {
                let snapshot = self.runtime.snapshot();
                stack::height(self.stack_sessions(&snapshot, *provider).len())
            }
            Some(StackKind::Windows(key)) => {
                let count = self
                    .groups()
                    .iter()
                    .find(|group| group.key == *key)
                    .map(|group| group.windows.len())
                    .unwrap_or(0);
                stack::height(count)
            }
            None => 0.0,
        }
    }

    fn update_stack_hover(&mut self) {
        if self.bar_t < 0.98 || !self.expanded {
            self.stack_close_at = None;
            if self.stack_t <= 0.0 {
                self.stack_kind = None;
            }
            return;
        }
        let window_top = self.screen.1 - self.window_height;
        let pointer = Pos2::new(self.pointer_x, self.pointer_y - window_top);
        let groups = self.groups();
        let window_slots = window_slots(&groups, self.screen.0, self.window_height, 0.0);
        let agent_slots = agent_slots(self.screen.0, self.window_height, 0.0);
        let over_window = window_slots
            .iter()
            .find(|(_, rect)| rect.contains(pointer))
            .map(|(key, _)| StackKind::Windows(key.clone()));
        let over_agent = agent_slots
            .iter()
            .find(|(_, rect)| rect.contains(pointer))
            .map(|(provider, _)| StackKind::Agent(*provider));
        let over = over_window.or(over_agent);
        let stack_rect = self.stack_hit_rect();
        let over_stack = stack_rect.is_some_and(|rect| rect.contains(pointer));
        if let Some(kind) = over {
            if self.stack_kind.as_ref() != Some(&kind) {
                self.stack_kind = Some(kind);
                self.stack_t = 0.0;
            }
            self.stack_close_at = None;
        } else if over_stack {
            self.stack_close_at = None;
        } else if self.stack_kind.is_some() {
            let close_at = self
                .stack_close_at
                .get_or_insert_with(|| Instant::now() + STACK_CLOSE);
            if Instant::now() >= *close_at && self.stack_t <= 0.0 {
                self.stack_kind = None;
                self.stack_close_at = None;
            }
        }
    }

    fn stack_target(&self) -> f32 {
        if self.stack_kind.is_none() || !self.expanded || self.bar_t < 0.98 {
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

    fn stack_icon_rect(&self) -> Option<Rect> {
        let kind = self.stack_kind.as_ref()?;
        match kind {
            StackKind::Agent(provider) => agent_slots(self.screen.0, self.window_height, 0.0)
                .iter()
                .find(|(slot, _)| slot == provider)
                .map(|(_, rect)| *rect),
            StackKind::Windows(key) => {
                let groups = self.groups();
                window_slots(&groups, self.screen.0, self.window_height, 0.0)
                    .into_iter()
                    .find(|(slot, _)| slot == key)
                    .map(|(_, rect)| rect)
            }
        }
    }

    fn stack_hit_rect(&self) -> Option<Rect> {
        self.stack_kind.as_ref()?;
        if self.stack_t <= 0.0 {
            return None;
        }
        let icon = self.stack_icon_rect()?;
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
        self.sync_shape();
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

    fn sync_shape(&mut self) {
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
        let rects = self.glass_shape();
        if rects.is_empty() {
            return;
        }
        let _ = self.display.set_shape(window, SK::BOUNDING, &rects);
        let _ = self.display.set_shape(window, SK::INPUT, &rects);
    }

    fn glass_shape(&self) -> Vec<Rectangle> {
        let clip_w = self.screen.0;
        let clip_h = self.window_height;
        let mut rects = Vec::new();
        if self.bar_t <= 0.001 {
            shape::push_rect(
                &mut rects,
                0.0,
                clip_h - HIDDEN_HEIGHT,
                clip_w,
                HIDDEN_HEIGHT,
                clip_w,
                clip_h,
            );
            return rects;
        }
        let slide = (1.0 - ease_out(self.bar_t)) * SHOWN_HEIGHT;
        let bar_area = Rect::from_min_max(
            Pos2::new(0.0, clip_h - SHOWN_HEIGHT + slide),
            Pos2::new(clip_w, clip_h + slide),
        );
        let bar = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
        shape::push_rounded_rect(&mut rects, bar, 28.0, clip_w, clip_h);
        if let Some((panel, clip, stack_slide, caret_x)) = self.stack_draw_geom() {
            let panel = panel.translate(Vec2::new(0.0, stack_slide));
            let body = stack::body_rect(panel).intersect(clip);
            shape::push_rounded_rect(&mut rects, body, 18.0, clip_w, clip_h);
            let caret_x = stack::caret_center(stack::body_rect(panel), caret_x);
            shape::push_caret(
                &mut rects,
                caret_x,
                stack::body_rect(panel).bottom() - 1.0,
                panel.bottom(),
                7.0,
                clip,
                clip_w,
                clip_h,
            );
        }
        rects
    }

    fn stack_draw_geom(&self) -> Option<(Rect, Rect, f32, f32)> {
        self.stack_kind.as_ref()?;
        if self.stack_t <= 0.001 {
            return None;
        }
        let icon = self.stack_icon_rect()?;
        let full = self.stack_full_height();
        let bar_top = self.window_height - SHOWN_HEIGHT;
        let panel = stack::panel_rect(self.screen.0, icon.center().x, bar_top, full);
        let visible = full * ease_out(self.stack_t);
        let clip = Rect::from_min_max(
            Pos2::new(panel.left(), bar_top - visible),
            Pos2::new(panel.right(), bar_top),
        );
        let slide = (1.0 - ease_out(self.stack_t)) * 16.0;
        Some((panel, clip, slide, icon.center().x))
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

        let window = ui.max_rect();
        if self.bar_t <= 0.001 {
            let strip = Rect::from_min_max(
                Pos2::new(window.left(), window.bottom() - HIDDEN_HEIGHT),
                window.right_bottom(),
            );
            ui.painter().rect_filled(
                strip,
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 46),
            );
            return;
        }

        let slide = (1.0 - ease_out(self.bar_t)) * SHOWN_HEIGHT;
        let bar_area = Rect::from_min_max(
            Pos2::new(window.left(), window.bottom() - SHOWN_HEIGHT + slide),
            Pos2::new(window.right(), window.bottom() + slide),
        );
        let rect = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
        glass::paint_light_panel(ui.painter(), rect, 28.0);

        let groups = self.groups();
        let slots = window_slots(&groups, self.screen.0, window.height(), slide);
        let step = window_step(groups.len(), rect.width());
        let y = rect.top() + 16.0 + ICON / 2.0;
        for (group, (_, slot)) in groups.iter().zip(slots.iter()) {
            let representative = group.representative();
            let hovered = ui
                .input(|input| input.pointer.hover_pos())
                .map(|pos| (pos.x - slot.center().x).abs() < 28.0)
                .unwrap_or(false);
            let size = if hovered { ICON + 8.0 } else { ICON.min(step) };
            let icon_rect =
                Rect::from_center_size(Pos2::new(slot.center().x, y), Vec2::splat(size));
            let response = ui.interact(icon_rect, ui.scope_id().with(&group.key), Sense::click());
            if let Some(texture) = self.icons.texture(ui.ctx(), representative.window_id) {
                ui.painter().image(
                    texture.id(),
                    icon_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                ui.painter()
                    .rect_filled(icon_rect, 12.0, fallback_color(group.label()));
                ui.painter().text(
                    icon_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    group.label().chars().next().unwrap_or('?').to_string(),
                    egui::FontId::proportional(20.0),
                    Color32::WHITE,
                );
            }
            if group.windows.len() > 1 {
                let badge = Rect::from_center_size(
                    Pos2::new(icon_rect.right() - 4.0, icon_rect.top() + 6.0),
                    Vec2::splat(16.0),
                );
                ui.painter()
                    .circle_filled(badge.center(), 8.0, glass::light_panel_fill());
                ui.painter().text(
                    badge.center(),
                    egui::Align2::CENTER_CENTER,
                    group.windows.len().to_string(),
                    egui::FontId::proportional(10.0),
                    glass::light_text(),
                );
            }
            ui.painter().text(
                Pos2::new(icon_rect.center().x, rect.bottom() - 14.0),
                egui::Align2::CENTER_CENTER,
                &representative.workspace,
                egui::FontId::proportional(11.0),
                if group.focused() {
                    glass::light_text()
                } else {
                    glass::light_muted()
                },
            );
            let stack_open =
                self.stack_kind.as_ref() == Some(&StackKind::Windows(group.key.clone()));
            if !stack_open {
                if group.windows.len() == 1 {
                    response.clone().on_hover_text(i18n::trf(
                        "{title} · workspace {workspace}",
                        &[
                            ("title", display_title(&representative.title).as_str()),
                            ("workspace", representative.workspace.as_str()),
                        ],
                    ));
                } else {
                    response.clone().on_hover_text(group.label());
                }
            }
            if response.clicked() {
                let _ = focus(representative.con_id);
            }
        }

        let snapshot = self.runtime.snapshot();
        let agent_slots = agent_slots(self.screen.0, window.height(), slide);
        for (provider, icon_rect) in agent_slots {
            let response = ui.interact(
                icon_rect,
                ui.scope_id().with(provider.label()),
                Sense::click(),
            );
            paint_agent(
                ui,
                icon_rect,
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

        let settings_rect = settings_slot(self.screen.0, window.height(), slide);
        let settings_response = ui.interact(
            settings_rect,
            ui.scope_id().with("settings"),
            Sense::click(),
        );
        paint_settings(ui, settings_rect, settings_response.hovered());
        settings_response.clone().on_hover_text(settings_title());
        if settings_response.clicked() {
            self.settings_open = true;
            self.settings_float_until = None;
        }

        if let Some(kind) = self.stack_kind.clone() {
            if self.stack_t > 0.001 {
                ui.set_clip_rect(window);
                let bar_top = window.bottom() - SHOWN_HEIGHT;
                let full = self.stack_full_height();
                let icon = match &kind {
                    StackKind::Agent(provider) => agent_slots
                        .iter()
                        .find(|(slot, _)| slot == provider)
                        .map(|(_, rect)| *rect)
                        .unwrap_or(Rect::NOTHING),
                    StackKind::Windows(key) => slots
                        .iter()
                        .find(|(slot, _)| slot == key)
                        .map(|(_, rect)| *rect)
                        .unwrap_or(Rect::NOTHING),
                };
                let panel = stack::panel_rect(self.screen.0, icon.center().x, bar_top, full);
                let visible = full * ease_out(self.stack_t);
                let clip = Rect::from_min_max(
                    Pos2::new(panel.left(), bar_top - visible),
                    Pos2::new(panel.right(), bar_top),
                );
                let slide = (1.0 - ease_out(self.stack_t)) * 16.0;
                match kind {
                    StackKind::Agent(provider) => {
                        let sessions = self.stack_sessions(&snapshot, provider);
                        if let Some(session_id) = stack::draw(
                            ui,
                            clip,
                            panel,
                            slide,
                            provider,
                            &sessions,
                            self.agents.texture(provider),
                            icon.center().x,
                        ) {
                            self.activate_conversation(provider, &session_id);
                        }
                    }
                    StackKind::Windows(key) => {
                        if let Some(group) = groups.iter().find(|group| group.key == key) {
                            let representative = group.representative();
                            let icon_texture =
                                self.icons.texture(ui.ctx(), representative.window_id);
                            if let Some(con_id) = stack::draw_windows(
                                ui,
                                clip,
                                panel,
                                slide,
                                group.label(),
                                &group.windows,
                                icon_texture.as_ref(),
                                icon.center().x,
                            ) {
                                let _ = focus(con_id);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn overlay_height() -> f32 {
    SHOWN_HEIGHT + stack::max_height()
}

fn window_step(group_count: usize, bar_width: f32) -> f32 {
    let agent_span = 3.0 * (ICON + 14.0) + SETTINGS + SETTINGS_GAP;
    let available = (bar_width - agent_span - ICON_INSET_X * 2.0 - 16.0).max(ICON);
    if group_count == 0 {
        ICON + 14.0
    } else {
        ((available / group_count as f32).min(ICON + 14.0)).max(36.0)
    }
}

fn window_slots(
    groups: &[WindowGroup],
    screen_width: f32,
    window_height: f32,
    slide: f32,
) -> Vec<(String, Rect)> {
    let bar_area = Rect::from_min_max(
        Pos2::new(0.0, window_height - SHOWN_HEIGHT + slide),
        Pos2::new(screen_width, window_height + slide),
    );
    let rect = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
    let step = window_step(groups.len(), rect.width());
    let y = rect.top() + 16.0 + ICON / 2.0;
    let mut x = rect.left() + ICON_INSET_X;
    let mut slots = Vec::with_capacity(groups.len());
    for group in groups {
        slots.push((
            group.key.clone(),
            Rect::from_center_size(Pos2::new(x + ICON / 2.0, y), Vec2::splat(ICON)),
        ));
        x += step;
    }
    slots
}

fn agent_slots(screen_width: f32, window_height: f32, slide: f32) -> [(Provider, Rect); 3] {
    let bar_area = Rect::from_min_max(
        Pos2::new(0.0, window_height - SHOWN_HEIGHT + slide),
        Pos2::new(screen_width, window_height + slide),
    );
    let rect = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
    let y = rect.top() + 16.0 + ICON / 2.0;
    let mut agent_x = rect.right() - ICON_INSET_X - SETTINGS - SETTINGS_GAP - ICON;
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

fn settings_slot(screen_width: f32, window_height: f32, slide: f32) -> Rect {
    let bar_area = Rect::from_min_max(
        Pos2::new(0.0, window_height - SHOWN_HEIGHT + slide),
        Pos2::new(screen_width, window_height + slide),
    );
    let rect = bar_area.shrink2(Vec2::new(BAR_INSET_X, BAR_INSET_Y));
    let y = rect.top() + 16.0 + ICON / 2.0;
    Rect::from_center_size(
        Pos2::new(rect.right() - ICON_INSET_X - SETTINGS / 2.0, y),
        Vec2::splat(SETTINGS),
    )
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
    let center = rect.center();
    ui.painter()
        .circle_stroke(center, 7.0, egui::Stroke::new(1.8, color));
    ui.painter().circle_filled(center, 2.4, color);
    for step in 0..6 {
        let angle = step as f32 * std::f32::consts::TAU / 6.0;
        let inner = Pos2::new(center.x + angle.cos() * 8.5, center.y + angle.sin() * 8.5);
        let outer = Pos2::new(center.x + angle.cos() * 12.0, center.y + angle.sin() * 12.0);
        ui.painter()
            .line_segment([inner, outer], egui::Stroke::new(2.2, color));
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
    let tint = match provider {
        Provider::Claude => Color32::WHITE,
        Provider::Codex | Provider::Grok => glass::light_text(),
    };
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
    if active {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 6.0, rect.bottom() - 6.0),
            4.0,
            Color32::from_rgb(90, 220, 120),
        );
    }
}
