use agents::Provider;
use egui::{Pos2, Rect, Vec2};

pub const BAR_HEIGHT: f32 = 84.0;
pub const BAR_RADIUS: f32 = 24.0;
const SIDE_MARGIN: f32 = 12.0;
const PADDING: f32 = 12.0;
const GROUP_GAP: f32 = 12.0;
const WINDOW_STEP: f32 = 58.0;
const AGENT_STEP: f32 = 52.0;
const SETTINGS_STEP: f32 = 42.0;

pub struct Layout {
    pub bar: Rect,
    scale: f32,
    window_step: f32,
    window_count: usize,
}

impl Layout {
    pub fn new(width: f32, bottom: f32, group_count: usize) -> Self {
        let agent_width = AGENT_STEP * Provider::ALL.len() as f32 + SETTINGS_STEP;
        let gap = if group_count == 0 { 0.0 } else { GROUP_GAP };
        let fixed_width = 2.0 * PADDING + gap + agent_width;
        let available = (width - 2.0 * SIDE_MARGIN).max(1.0);
        let scale = (available / (fixed_width + 32.0 * group_count as f32)).min(1.0);
        let window_step = if group_count == 0 {
            0.0
        } else {
            ((available - fixed_width * scale) / group_count as f32).min(WINDOW_STEP)
        };
        let bar_width = fixed_width * scale + window_step * group_count as f32;
        Self {
            bar: Rect::from_center_size(
                Pos2::new(width / 2.0, bottom - BAR_HEIGHT / 2.0),
                Vec2::new(bar_width, BAR_HEIGHT),
            ),
            scale,
            window_step,
            window_count: group_count,
        }
    }

    pub fn window(&self, index: usize) -> Rect {
        self.slot(
            self.bar.left() + PADDING * self.scale + self.window_step * index as f32,
            self.window_step,
        )
    }

    pub fn agents(&self) -> impl Iterator<Item = (Provider, Rect)> + '_ {
        Provider::ALL
            .into_iter()
            .enumerate()
            .map(|(index, provider)| {
                let left = self.bar.right()
                    - (PADDING + SETTINGS_STEP + AGENT_STEP * (Provider::ALL.len() - index) as f32)
                        * self.scale;
                (provider, self.slot(left, AGENT_STEP * self.scale))
            })
    }

    pub fn settings(&self) -> Rect {
        let left = self.bar.right() - (PADDING + SETTINGS_STEP) * self.scale;
        self.slot(left, SETTINGS_STEP * self.scale)
    }

    pub fn divider(&self) -> Option<f32> {
        (self.window_count > 0)
            .then(|| self.window(self.window_count - 1).right() + GROUP_GAP * self.scale / 2.0)
    }

    fn slot(&self, left: f32, width: f32) -> Rect {
        Rect::from_min_size(
            Pos2::new(left, self.bar.top() + 8.0),
            Vec2::new(width, BAR_HEIGHT - 16.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crowded_dock_keeps_window_and_agent_slots_disjoint() {
        let layout = Layout::new(480.0, 100.0, 32);
        let mut right = layout.bar.left();
        for rect in (0..32)
            .map(|index| layout.window(index))
            .chain(layout.agents().map(|(_, rect)| rect))
            .chain([layout.settings()])
        {
            assert!(rect.left() >= right - 0.001);
            assert!(rect.width() > 0.0);
            right = rect.right();
        }
        assert!(right <= layout.bar.right());
        assert!(layout.bar.width() < 480.0);
    }

    #[test]
    fn empty_dock_centers_the_controls() {
        let layout = Layout::new(1920.0, 100.0, 0);
        assert_eq!(layout.bar.center().x, 960.0);
        assert!(layout.bar.width() < 300.0);
        assert!(layout.divider().is_none());
    }
}
