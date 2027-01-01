use egui::{Color32, CornerRadius, Frame, Rect, Shadow, Stroke, StrokeKind, Ui, Visuals};

pub const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

pub fn fill() -> Color32 {
    Color32::from_rgba_unmultiplied(16, 16, 18, 200)
}

pub fn panel_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(16, 16, 18, 214)
}

pub fn rim() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 36)
}

pub fn hover() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 26)
}

pub fn text() -> Color32 {
    Color32::from_rgb(245, 245, 247)
}

pub fn muted() -> Color32 {
    Color32::from_rgb(168, 168, 174)
}

pub fn shadow() -> Shadow {
    Shadow {
        offset: [0, 5],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(64),
    }
}

pub fn light_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(238, 244, 255, 201)
}

pub fn light_panel_fill() -> Color32 {
    Color32::from_rgba_unmultiplied(244, 248, 255, 237)
}

pub fn light_rim() -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, 188)
}

pub fn light_hover() -> Color32 {
    Color32::from_rgba_unmultiplied(37, 56, 90, 29)
}

pub fn light_text() -> Color32 {
    Color32::from_rgb(28, 30, 36)
}

pub fn light_muted() -> Color32 {
    Color32::from_rgb(63, 74, 91)
}

pub fn light_accent() -> Color32 {
    Color32::from_rgb(35, 91, 171)
}

pub fn light_label(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    width: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
    painter.layout_job(job)
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.override_text_color = Some(text());
    visuals.weak_text_color = Some(muted());
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = panel_fill();
    visuals.window_stroke = Stroke::new(1.0, rim());
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.window_shadow = shadow();
    visuals.popup_shadow = shadow();
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.faint_bg_color = hover();
    visuals.extreme_bg_color = Color32::from_rgba_unmultiplied(8, 8, 10, 150);
    visuals.selection.bg_fill = hover();
    visuals.selection.stroke = Stroke::new(1.0, text());
    visuals.widgets.noninteractive.bg_stroke =
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 16);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 22);
    visuals.widgets.hovered.weak_bg_fill = hover();
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 34);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 42);
    visuals.widgets.open.weak_bg_fill = hover();
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(8);
        widget.fg_stroke.color = text();
    }
    ctx.set_visuals(visuals);
}

pub fn paint_panel(painter: &egui::Painter, rect: Rect, radius: f32) {
    paint_panel_fill(painter, rect, radius, fill());
}

pub fn paint_light_panel(painter: &egui::Painter, rect: Rect, radius: f32) {
    paint_light_panel_fill(painter, rect, radius, light_fill());
}

pub fn paint_light_panel_fill(painter: &egui::Painter, rect: Rect, radius: f32, fill: Color32) {
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, light_rim()),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect.shrink(1.0),
        (radius - 1.0).max(0.0),
        Stroke::new(1.0, Color32::from_black_alpha(18)),
        StrokeKind::Inside,
    );
}

pub fn paint_panel_fill(painter: &egui::Painter, rect: Rect, radius: f32, fill: Color32) {
    painter.add(shadow().as_shape(rect, radius));
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0, rim()),
        StrokeKind::Inside,
    );
    let inset = radius.min(rect.width() / 2.0);
    painter.line_segment(
        [
            rect.left_top() + egui::vec2(inset, 1.0),
            rect.right_top() + egui::vec2(-inset, 1.0),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
    );
}

pub fn paint_window(ui: &Ui) {
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0.0, panel_fill());
    ui.painter()
        .rect_stroke(rect, 0.0, Stroke::new(1.0, rim()), StrokeKind::Inside);
}

pub fn content_frame() -> Frame {
    Frame::NONE.inner_margin(16).fill(Color32::TRANSPARENT)
}

pub fn bar_frame() -> Frame {
    Frame::NONE
        .inner_margin(egui::Margin::symmetric(16, 8))
        .fill(Color32::TRANSPARENT)
}
