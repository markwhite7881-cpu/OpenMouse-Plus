//! The selection is one moving, clipped surface. A new selection preserves
//! the velocity of the additive springs already moving the surface.
use super::*;
use std::{cell::Cell, rc::Rc, time::Instant};

// Two oppositely directed selections in the recorded Settings window reach
// their targets sooner than GPUI with a direct unit-time spring. The source
// recording's clock is about 2.03x real time. At that time base, the measured
// long travel is reproduced at 1.48x the unadjusted GPUI spring frequency.
const PRESENTATION_RATE: f32 = 1.48;
pub(super) const NAV_ROW: f32 = 42.;
pub(super) const UTILITY_ROW: f32 = 36.;
pub(super) const UTILITY_GAP: f32 = 1.;
pub(super) const PILL_INSET: f32 = 2.;
pub(super) fn section_height(openness: f32) -> f32 {
    14. + 18. * openness
}

fn row(page: Page, openness: f32, height: f32) -> (f32, f32) {
    let header = section_height(openness);
    let y = match page {
        Page::Overview => header,
        Page::Games => header + NAV_ROW,
        Page::UsbMap => 2. * header + 2. * NAV_ROW,
        Page::Supported => 2. * header + 3. * NAV_ROW,
        Page::Plugins => 2. * header + 4. * NAV_ROW,
        Page::Settings | Page::Updates | Page::About => {
            let index = match page {
                Page::Settings => 0.,
                Page::Updates => 1.,
                _ => 3.,
            };
            let start = height - (UTILITY_ROW * 4. + UTILITY_GAP * 3.);
            return (start + (UTILITY_ROW + UTILITY_GAP) * index, UTILITY_ROW);
        }
    };
    (y, NAV_ROW)
}

struct Slide {
    target: Page,
    height: f32,
    at: Instant,
    offset: f32,
    velocity: f32,
}

impl Slide {
    fn remaining(&self, now: Instant) -> (f32, f32) {
        // Unit mass, stiffness 330, damping 30. The homogeneous solution
        // also handles the nonzero initial velocity of an interrupted slide.
        let t = now.saturating_duration_since(self.at).as_secs_f32();
        if t >= 0.7 {
            return (0., 0.);
        }
        let decay = 15. * PRESENTATION_RATE;
        let frequency = 105_f32.sqrt() * PRESENTATION_RATE;
        let (s, c) = (frequency * t).sin_cos();
        let amplitude = (self.velocity + decay * self.offset) / frequency;
        let wave = self.offset * c + amplitude * s;
        let envelope = (-decay * t).exp();
        (
            envelope * wave,
            envelope * (frequency * (amplitude * c - self.offset * s) - decay * wave),
        )
    }
}

#[derive(Default)]
pub(super) struct RailMotion {
    pub(super) height: Rc<Cell<f32>>,
    slide: Option<Slide>,
}

impl RailMotion {
    pub(super) fn select(&mut self, from: Page, to: Page, openness: f32) {
        self.retarget(from, to, openness, Instant::now());
    }

    fn retarget(&mut self, from: Page, to: Page, openness: f32, now: Instant) {
        if from == to {
            return;
        }
        let height = self.height.get();
        let (offset, velocity) = self
            .slide
            .as_ref()
            .filter(|s| s.target == from && s.height == height)
            .map_or((0., 0.), |s| s.remaining(now));
        let delta = row(from, openness, height).0 - row(to, openness, height).0;
        self.slide = Some(Slide {
            target: to,
            height,
            at: now,
            offset: offset + delta,
            velocity,
        });
    }

    pub(super) fn advance(&mut self, window: &Window, reduced: bool) {
        if self
            .slide
            .as_ref()
            .is_some_and(|s| reduced || s.at.elapsed().as_secs_f32() >= 0.7)
        {
            self.slide = None;
        }
        if self.slide.is_some() {
            window.request_animation_frame();
        }
    }

    pub(super) fn geometry(&self, page: Page, openness: f32) -> (f32, f32) {
        let height = self.height.get();
        let (top, size) = row(page, openness, height);
        let offset = self
            .slide
            .as_ref()
            .filter(|s| s.target == page && s.height == height)
            .map_or(0., |s| s.remaining(Instant::now()).0);
        (top + offset + PILL_INSET, size - 2. * PILL_INSET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[::core::prelude::v1::test]
    fn interrupted_selection_preserves_additive_position_and_velocity_at_each_frame() {
        let mut rail = RailMotion::default();
        rail.height.set(700.);
        let at = Instant::now();
        rail.retarget(Page::Overview, Page::UsbMap, 1., at);
        let turn = at + Duration::from_millis(83);
        let (offset, velocity) = rail.slide.as_ref().unwrap().remaining(turn);
        rail.retarget(Page::UsbMap, Page::Games, 1., turn);
        let slide = rail.slide.unwrap();
        assert!((slide.velocity - velocity).abs() < 0.001 && velocity > 10.);
        assert!((slide.offset - (offset + 74.)).abs() < 0.001);
        let residual = |time: f32| {
            let time = time * PRESENTATION_RATE;
            let w = 105_f32.sqrt();
            (-15. * time).exp() * ((w * time).cos() + 15. / w * (w * time).sin())
        };
        for n in 0..30 {
            let t = n as f32 / 60.;
            let observed = slide.remaining(turn + Duration::from_secs_f32(t)).0;
            let expected = -116. * residual(0.083 + t) + 74. * residual(t);
            assert!((observed - expected).abs() < 0.001);
        }
    }

    #[::core::prelude::v1::test]
    fn selection_aligns_to_both_ends_after_resize() {
        assert_eq!(row(Page::UsbMap, 1., 700.), (148., 42.));
        assert_eq!(row(Page::Plugins, 0., 700.), (196., 42.));
        assert_eq!(row(Page::UsbMap, 0.5, 700.), (130., 42.));
        assert_eq!(row(Page::Settings, 1., 700.).0, 553.);
        assert_eq!(row(Page::About, 0., 800.).0, 764.);
    }
}
