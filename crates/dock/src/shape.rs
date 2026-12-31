use egui::Rect;
use x11rb::protocol::xproto::Rectangle;

pub fn push_rect(
    rects: &mut Vec<Rectangle>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    clip_w: f32,
    clip_h: f32,
) {
    push_span(rects, x, y, width, height, clip_w, clip_h);
}

pub fn push_rounded_rect(
    rects: &mut Vec<Rectangle>,
    rect: Rect,
    radius: f32,
    clip_w: f32,
    clip_h: f32,
) {
    let left = rect.left();
    let top = rect.top();
    let right = rect.right();
    let bottom = rect.bottom();
    if right - left < 1.0 || bottom - top < 1.0 {
        return;
    }
    let radius = radius
        .min((right - left) / 2.0)
        .min((bottom - top) / 2.0)
        .max(0.0);
    let y_start = top.floor() as i32;
    let y_end = bottom.ceil() as i32;
    for y in y_start..y_end {
        let sample = y as f32 + 0.5;
        let inset = corner_inset(radius, sample - top, bottom - sample);
        push_span(
            rects,
            left + inset,
            y as f32,
            (right - left) - inset * 2.0,
            1.0,
            clip_w,
            clip_h,
        );
    }
}

pub fn push_caret(
    rects: &mut Vec<Rectangle>,
    center_x: f32,
    top: f32,
    bottom: f32,
    half_width: f32,
    clip: Rect,
    clip_w: f32,
    clip_h: f32,
) {
    let height = (bottom - top).max(1.0);
    let y_start = top.floor() as i32;
    let y_end = bottom.ceil() as i32;
    for y in y_start..y_end {
        let sample = y as f32 + 0.5;
        if sample < clip.top() || sample > clip.bottom() {
            continue;
        }
        let t = ((sample - top) / height).clamp(0.0, 1.0);
        let half = half_width * (1.0 - t);
        push_span(
            rects,
            center_x - half,
            y as f32,
            half * 2.0,
            1.0,
            clip_w,
            clip_h,
        );
    }
}

fn corner_inset(radius: f32, from_top: f32, from_bottom: f32) -> f32 {
    let dist = if from_top < radius {
        from_top
    } else if from_bottom < radius {
        from_bottom
    } else {
        return 0.0;
    };
    let y = radius - dist;
    let x = (radius * radius - y * y).max(0.0).sqrt();
    (radius - x).max(0.0)
}

fn push_span(
    rects: &mut Vec<Rectangle>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    clip_w: f32,
    clip_h: f32,
) {
    let mut x0 = x.floor();
    let mut y0 = y.floor();
    let mut x1 = (x + width).ceil();
    let mut y1 = (y + height).ceil();
    x0 = x0.max(0.0);
    y0 = y0.max(0.0);
    x1 = x1.min(clip_w);
    y1 = y1.min(clip_h);
    if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return;
    }
    rects.push(Rectangle {
        x: x0 as i16,
        y: y0 as i16,
        width: (x1 - x0) as u16,
        height: (y1 - y0) as u16,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Vec2};

    #[test]
    fn rounded_rect_stays_inside_the_pill() {
        let mut rects = Vec::new();
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(80.0, 40.0));
        push_rounded_rect(&mut rects, rect, 12.0, 200.0, 200.0);
        assert!(!rects.is_empty());
        let top = rects.first().unwrap();
        let mid = rects.iter().find(|span| span.y == 40).unwrap();
        assert!(top.width < mid.width);
        assert!(top.x > mid.x);
        assert_eq!(mid.x, 10);
        assert_eq!(mid.width, 80);
    }
}
