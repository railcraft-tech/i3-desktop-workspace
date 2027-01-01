use crate::i3::DockWindow;
use crate::icons::{agent_tint, fallback_color};
use agents::{Provider, Session, SessionState};
use egui::{Color32, Pos2, Rect, Sense, TextureHandle, Ui, Vec2};
use std::borrow::Cow;

const WIDTH: f32 = 360.0;
const ROW: f32 = 32.0;
const HEADER: f32 = 42.0;
const PAD: f32 = 8.0;
const CARET: f32 = 8.0;
const MAX_ROWS: usize = 8;
const MARGIN: f32 = 12.0;
pub const RADIUS: f32 = 18.0;
pub const CARET_HALF_WIDTH: f32 = 7.0;

pub fn max_height() -> f32 {
    height(MAX_ROWS)
}

fn height(row_count: usize) -> f32 {
    HEADER + row_count.clamp(1, MAX_ROWS) as f32 * ROW + PAD + CARET
}

#[derive(Clone, Copy, PartialEq)]
pub struct Geometry {
    pub body: Rect,
    pub clip: Rect,
    pub caret_x: f32,
    pub tip_y: f32,
}

impl Geometry {
    pub fn new(screen_width: f32, anchor_x: f32, bottom: f32, count: usize, progress: f32) -> Self {
        let margin = MARGIN.min(screen_width / 4.0);
        let width = WIDTH.min(screen_width - margin * 2.0);
        let left =
            (anchor_x - width / 2.0).clamp(margin, (screen_width - margin - width).max(margin));
        let full = height(count);
        let tip_y = bottom + (1.0 - progress) * 16.0;
        let body = Rect::from_min_size(
            Pos2::new(left, tip_y - full),
            Vec2::new(width, full - CARET),
        );
        let inset = 16.0_f32.min(width / 2.0);
        let caret_x = anchor_x.clamp(
            body.left() + inset,
            (body.right() - inset).max(body.left() + inset),
        );
        let clip = Rect::from_min_max(
            Pos2::new(left, bottom - full * progress),
            Pos2::new(left + width, bottom),
        );
        Self {
            body,
            clip,
            caret_x,
            tip_y,
        }
    }
}

pub fn draw(
    ui: &mut Ui,
    geom: Geometry,
    provider: Provider,
    sessions: &[&Session],
    icon: &TextureHandle,
) -> Option<String> {
    draw_list(
        ui,
        geom,
        ("sessions", provider),
        provider.label(),
        Some((icon, agent_tint(provider))),
        sessions.len(),
        "No conversations",
        |ui, row| {
            let session = sessions[row];
            let title = match session.title.as_str() {
                "Claude conversation" | "Codex conversation" | "Grok conversation" => {
                    Cow::Owned(i18n::tr(&session.title))
                }
                title => Cow::Borrowed(title),
            };
            draw_row(
                ui,
                &title,
                &i18n::tr(session.state.label()),
                state_color(session.state),
                false,
            )
            .then(|| session.id.clone())
        },
    )
}

pub fn draw_windows(
    ui: &mut Ui,
    geom: Geometry,
    label: &str,
    windows: &[DockWindow],
    icon: Option<&TextureHandle>,
) -> Option<u64> {
    draw_list(
        ui,
        geom,
        ("windows", label),
        label,
        icon.map(|texture| (texture, Color32::WHITE)),
        windows.len(),
        "No windows",
        |ui, row| {
            let window = &windows[row];
            let title = if window.title == "Window" {
                Cow::Owned(i18n::tr("Window"))
            } else {
                Cow::Borrowed(window.title.as_str())
            };
            let color = if window.focused {
                glass::light_accent()
            } else {
                Color32::from_gray(115)
            };
            draw_row(ui, &title, &window.workspace, color, window.focused).then_some(window.con_id)
        },
    )
}

fn draw_row(ui: &mut Ui, title: &str, detail: &str, dot: Color32, selected: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    let painter = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        painter.rect_filled(
            rect.shrink2(egui::vec2(0.0, 1.0)),
            8.0,
            glass::light_hover(),
        );
    }
    painter.circle_filled(Pos2::new(rect.left() + 10.0, rect.center().y), 3.0, dot);
    let meta = glass::light_label(
        painter,
        detail,
        11.0,
        rect.width() * 0.36,
        glass::light_muted(),
    );
    let meta_pos = Pos2::new(
        rect.right() - 8.0 - meta.size().x,
        rect.center().y - meta.size().y / 2.0,
    );
    painter.galley(meta_pos, meta, glass::light_muted());
    let start = rect.left() + 22.0;
    let galley = glass::light_label(
        painter,
        title,
        13.0,
        meta_pos.x - start - 12.0,
        glass::light_text(),
    );
    painter.galley(
        Pos2::new(start, rect.center().y - galley.size().y / 2.0),
        galley,
        glass::light_text(),
    );
    response.clicked()
}

#[allow(clippy::too_many_arguments)]
fn draw_list<T>(
    ui: &mut Ui,
    geom: Geometry,
    id: impl egui::AsIdSalt,
    title: &str,
    icon: Option<(&TextureHandle, Color32)>,
    count: usize,
    empty_text: &str,
    mut row: impl FnMut(&mut Ui, usize) -> Option<T>,
) -> Option<T> {
    let mut stack = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(geom.body)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let clip = geom.clip.intersect(ui.clip_rect());
    stack.set_clip_rect(clip);
    let painter = stack.painter();
    let body = geom.body;
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(geom.caret_x - CARET_HALF_WIDTH, body.bottom() - 1.0),
            Pos2::new(geom.caret_x + CARET_HALF_WIDTH, body.bottom() - 1.0),
            Pos2::new(geom.caret_x, geom.tip_y),
        ],
        glass::light_panel_fill(),
        egui::Stroke::NONE,
    ));
    glass::paint_light_panel_fill(painter, body, RADIUS, glass::light_panel_fill());

    let header_y = body.top() + HEADER / 2.0;
    let icon_rect =
        Rect::from_center_size(Pos2::new(body.left() + 23.0, header_y), Vec2::splat(22.0));
    if let Some((texture, tint)) = icon {
        let size = texture.resolution_vec2();
        let fitted = Rect::from_center_size(icon_rect.center(), size * (22.0 / size.x.max(size.y)));
        painter.image(
            texture.id(),
            fitted,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        painter.rect_filled(icon_rect, 6.0, fallback_color(title));
        painter.text(
            icon_rect.center(),
            egui::Align2::CENTER_CENTER,
            title.chars().next().unwrap_or('?'),
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
    }
    let header_x = icon_rect.right() + 8.0;
    let galley = glass::light_label(
        painter,
        title,
        15.0,
        body.right() - header_x - PAD,
        glass::light_text(),
    );
    painter.galley(
        Pos2::new(header_x, header_y - galley.size().y / 2.0),
        galley,
        glass::light_text(),
    );
    painter.hline(
        body.left() + PAD..=body.right() - PAD,
        body.top() + HEADER - 2.0,
        egui::Stroke::new(1.0, glass::light_hover()),
    );

    let list = Rect::from_min_max(
        Pos2::new(body.left() + PAD, body.top() + HEADER),
        Pos2::new(body.right() - PAD, body.bottom() - PAD),
    );
    let mut list_ui = stack.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    list_ui.set_clip_rect(list.intersect(clip));
    if count == 0 {
        let galley = glass::light_label(
            list_ui.painter(),
            &i18n::tr(empty_text),
            13.0,
            list.width() - 12.0,
            glass::light_muted(),
        );
        list_ui.painter().galley(
            list.left_center() + egui::vec2(6.0, -galley.size().y / 2.0),
            galley,
            glass::light_muted(),
        );
        return None;
    }

    list_ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(list.height())
        .show_rows(&mut list_ui, ROW, count, |ui, visible| {
            let mut selected = None;
            for index in visible {
                selected = row(ui, index).or(selected);
            }
            selected
        })
        .inner
}

fn state_color(state: SessionState) -> Color32 {
    match state {
        SessionState::Running => Color32::from_rgb(16, 120, 71),
        SessionState::Waiting => Color32::from_rgb(159, 89, 15),
        SessionState::Idle => Color32::from_gray(115),
        SessionState::Unknown => Color32::from_gray(88),
    }
}
