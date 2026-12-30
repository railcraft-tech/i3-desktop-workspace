use crate::i3::DockWindow;
use agents::{Provider, Session};
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};

pub const WIDTH: f32 = 340.0;
pub const ROW: f32 = 30.0;
pub const HEADER: f32 = 34.0;
pub const PAD: f32 = 8.0;
pub const CARET: f32 = 8.0;
pub const MAX_ROWS: usize = 8;
pub const MARGIN: f32 = 12.0;

pub fn height(row_count: usize) -> f32 {
    let rows = row_count.clamp(1, MAX_ROWS) as f32;
    PAD + HEADER + rows * ROW + PAD + CARET
}

pub fn max_height() -> f32 {
    height(MAX_ROWS)
}

pub fn panel_rect(screen_width: f32, icon_center_x: f32, bottom: f32, full_height: f32) -> Rect {
    let width = WIDTH.min(screen_width - MARGIN * 2.0);
    let mut left = icon_center_x - width / 2.0;
    left = left.clamp(MARGIN, screen_width - MARGIN - width);
    Rect::from_min_size(
        Pos2::new(left, bottom - full_height),
        Vec2::new(width, full_height),
    )
}

pub fn draw(
    ui: &mut Ui,
    clip: Rect,
    panel: Rect,
    slide: f32,
    provider: Provider,
    sessions: &[&Session],
    icon: &egui::TextureHandle,
    caret_x: f32,
) -> Option<String> {
    let mut opened = None;
    draw_list(
        ui,
        clip,
        panel,
        slide,
        caret_x,
        Some(icon),
        provider.label(),
        Color32::from_rgb(80, 90, 110),
        sessions.is_empty(),
        i18n::tr("No conversations"),
        |ui| {
            for session in sessions {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        8.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                    );
                }
                ui.painter().circle_filled(
                    Pos2::new(rect.left() + 12.0, rect.center().y),
                    3.5,
                    state_color(session.state),
                );
                let state = i18n::tr(session.state.label());
                let state_width = 64.0;
                ui.painter().text(
                    Pos2::new(rect.right() - 8.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    &state,
                    egui::FontId::proportional(12.0),
                    Color32::from_gray(176),
                );
                let title = display_session_title(&session.title);
                ui.painter().text(
                    Pos2::new(rect.left() + 24.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    elide(&title, rect.width() - state_width - 40.0),
                    egui::FontId::proportional(13.0),
                    Color32::from_rgb(232, 234, 238),
                );
                if response.clicked() {
                    opened = Some(session.id.clone());
                }
            }
        },
    );
    opened
}

pub fn draw_windows(
    ui: &mut Ui,
    clip: Rect,
    panel: Rect,
    slide: f32,
    label: &str,
    windows: &[DockWindow],
    icon: Option<&egui::TextureHandle>,
    caret_x: f32,
) -> Option<u64> {
    let mut focused = None;
    let fallback = crate::icons::fallback_color(label);
    draw_list(
        ui,
        clip,
        panel,
        slide,
        caret_x,
        icon,
        label,
        fallback,
        windows.is_empty(),
        i18n::tr("No windows"),
        |ui| {
            for window in windows {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        8.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                    );
                }
                ui.painter().circle_filled(
                    Pos2::new(rect.left() + 12.0, rect.center().y),
                    3.5,
                    if window.focused {
                        Color32::from_rgb(90, 220, 120)
                    } else {
                        Color32::from_gray(140)
                    },
                );
                let workspace_width = 36.0;
                ui.painter().text(
                    Pos2::new(rect.right() - 8.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    &window.workspace,
                    egui::FontId::proportional(12.0),
                    if window.focused {
                        Color32::from_rgb(140, 220, 200)
                    } else {
                        Color32::from_gray(176)
                    },
                );
                let title = display_window_title(&window.title);
                ui.painter().text(
                    Pos2::new(rect.left() + 24.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    elide(&title, rect.width() - workspace_width - 40.0),
                    egui::FontId::proportional(13.0),
                    Color32::from_rgb(232, 234, 238),
                );
                if response.clicked() {
                    focused = Some(window.con_id);
                }
            }
        },
    );
    focused
}

fn draw_list(
    ui: &mut Ui,
    clip: Rect,
    panel: Rect,
    slide: f32,
    caret_x: f32,
    icon: Option<&egui::TextureHandle>,
    title: &str,
    fallback: Color32,
    empty: bool,
    empty_text: String,
    rows: impl FnOnce(&mut Ui),
) {
    let panel = panel.translate(Vec2::new(0.0, slide));
    let mut stack = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(clip)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    stack.set_clip_rect(clip);

    let body = Rect::from_min_max(panel.min, Pos2::new(panel.right(), panel.bottom() - CARET));
    stack.painter().rect(
        body,
        14.0,
        Color32::from_rgba_unmultiplied(28, 32, 38, 236),
        egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 46)),
        egui::StrokeKind::Inside,
    );
    let caret_x = caret_x.clamp(body.left() + 16.0, body.right() - 16.0);
    let caret = [
        Pos2::new(caret_x - 7.0, body.bottom() - 1.0),
        Pos2::new(caret_x + 7.0, body.bottom() - 1.0),
        Pos2::new(caret_x, panel.bottom()),
    ];
    stack.painter().add(egui::Shape::convex_polygon(
        caret.to_vec(),
        Color32::from_rgba_unmultiplied(28, 32, 38, 236),
        egui::Stroke::NONE,
    ));

    let header = Rect::from_min_size(
        Pos2::new(body.left() + PAD, body.top() + 4.0),
        Vec2::new(body.width() - PAD * 2.0, HEADER - 4.0),
    );
    let icon_rect = Rect::from_center_size(
        Pos2::new(header.left() + 12.0, header.center().y),
        Vec2::splat(18.0),
    );
    if let Some(icon) = icon {
        stack.painter().image(
            icon.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        stack.painter().rect_filled(icon_rect, 5.0, fallback);
        stack.painter().text(
            icon_rect.center(),
            egui::Align2::CENTER_CENTER,
            title.chars().next().unwrap_or('?').to_string(),
            egui::FontId::proportional(12.0),
            Color32::WHITE,
        );
    }
    stack.painter().text(
        Pos2::new(icon_rect.right() + 8.0, header.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(15.0),
        Color32::from_rgb(236, 238, 242),
    );

    let list = Rect::from_min_max(
        Pos2::new(body.left() + 4.0, body.top() + HEADER),
        Pos2::new(body.right() - 4.0, body.bottom() - PAD),
    );
    let mut list_ui = stack.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    list_ui.set_clip_rect(list.intersect(clip));

    if empty {
        list_ui.painter().text(
            list.left_center() + Vec2::new(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            empty_text,
            egui::FontId::proportional(13.0),
            Color32::from_gray(180),
        );
        return;
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(list.height())
        .show(&mut list_ui, |ui| {
            ui.set_min_width(list.width());
            rows(ui);
        });
}

fn state_color(state: agents::SessionState) -> Color32 {
    match state {
        agents::SessionState::Running => Color32::from_rgb(90, 220, 120),
        agents::SessionState::Waiting => Color32::from_rgb(240, 176, 72),
        agents::SessionState::Idle => Color32::from_gray(140),
        agents::SessionState::Unknown => Color32::from_gray(110),
    }
}

fn display_session_title(title: &str) -> String {
    match title {
        "Claude conversation" | "Codex conversation" | "Grok conversation" => i18n::tr(title),
        _ => title.to_string(),
    }
}

fn display_window_title(title: &str) -> String {
    if title == "Window" {
        i18n::tr(title)
    } else {
        title.to_string()
    }
}

fn elide(text: &str, width: f32) -> String {
    let max_chars = (width / 7.2).floor().max(4.0) as usize;
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut short: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        short.push('…');
        short
    }
}
