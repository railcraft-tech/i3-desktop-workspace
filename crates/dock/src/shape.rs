use egui::{Pos2, Rect};
use x11rb::protocol::xproto::Rectangle;

pub fn push_rect(rects: &mut Vec<Rectangle>, rect: Rect, clip: Rect) {
    let x = rect.left().floor().max(clip.left().floor());
    let y = rect.top().floor().max(clip.top().floor());
    let right = rect.right().ceil().min(clip.right().ceil());
    let bottom = rect.bottom().ceil().min(clip.bottom().ceil());
    if right <= x || bottom <= y {
        return;
    }
    let span = Rectangle {
        x: x as i16,
        y: y as i16,
        width: (right - x) as u16,
        height: (bottom - y) as u16,
    };
    if let Some(last) = rects.last_mut() {
        if last.x == span.x
            && last.width == span.width
            && i32::from(last.y) + i32::from(last.height) == i32::from(span.y)
        {
            last.height += span.height;
            return;
        }
    }
    rects.push(span);
}

pub fn push_rounded_rect(rects: &mut Vec<Rectangle>, rect: Rect, radius: f32, clip: Rect) {
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let visible = rect.intersect(clip);
    for y in visible.top().floor() as i32..visible.bottom().ceil() as i32 {
        let y = y as f32;
        let sample = y + 0.5;
        let distance = (sample - rect.top()).min(rect.bottom() - sample);
        let corner = (radius - distance).clamp(0.0, radius);
        let inset = radius - (radius * radius - corner * corner).max(0.0).sqrt();
        push_span(rects, rect.left() + inset, rect.right() - inset, y, clip);
    }
}

pub fn push_caret(
    rects: &mut Vec<Rectangle>,
    center: f32,
    top: f32,
    bottom: f32,
    half_width: f32,
    clip: Rect,
) {
    for y in top.max(clip.top()).floor() as i32..bottom.min(clip.bottom()).ceil() as i32 {
        let y = y as f32;
        let t = ((y + 0.5 - top) / (bottom - top)).clamp(0.0, 1.0);
        let half = half_width * (1.0 - t);
        push_span(rects, center - half, center + half, y, clip);
    }
}

fn push_span(rects: &mut Vec<Rectangle>, left: f32, right: f32, y: f32, clip: Rect) {
    push_rect(
        rects,
        Rect::from_min_max(Pos2::new(left, y), Pos2::new(right, y + 1.0)),
        clip,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_rect_stays_inside_the_pill() {
        let mut rects = Vec::new();
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), egui::vec2(80.0, 40.0));
        push_rounded_rect(&mut rects, rect, 12.0, rect);
        let top = rects.first().unwrap();
        let mid = rects
            .iter()
            .find(|span| span.y <= 40 && i32::from(span.y) + i32::from(span.height) > 40)
            .unwrap();
        assert!(top.width < mid.width);
        assert!(top.x > mid.x);
        assert_eq!(mid.x, 10);
        assert_eq!(mid.width, 80);
        assert!(mid.height > 1);
    }

    #[test]
    fn clipping_a_rounded_rect_keeps_the_straight_sides() {
        let mut rects = Vec::new();
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), egui::vec2(80.0, 80.0));
        let clip = rect.with_min_y(45.0).with_max_y(53.0);
        push_rounded_rect(&mut rects, rect, 12.0, clip);
        assert_eq!(rects.len(), 1);
        let span = rects[0];
        assert_eq!((span.x, span.y, span.width, span.height), (10, 45, 80, 8));
    }
}
