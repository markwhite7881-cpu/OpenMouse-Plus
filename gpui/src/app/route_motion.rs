//! SettingsWindow.animatePage / animateTurn and SettingsCascade use separate
//! clocks for a departing image and the visible rows of the incoming table.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    Page,
    Tab,
    Stage,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) opacity: f32,
}

impl Turn {
    pub(crate) fn duration(self) -> f32 {
        // Last row's delay plus enough time for the spring envelope to decay
        // below 0.002 physical points, including its small overshoot.
        match self {
            Self::Page => 0.194 + 0.7,
            Self::Tab => 0.185 + 0.7,
            Self::Stage => 0.4 + 0.8,
        }
    }

    pub(crate) fn row(self, elapsed: f32, index: usize, direction: f32) -> Pose {
        let (delay, distance, stiffness, damping, fade) = match self {
            Self::Page => (0.050 + 0.012 * index.min(12) as f32, 14., 380., 32., 0.15),
            Self::Tab => (0.065 + 0.012 * index.min(10) as f32, 22., 400., 34., 0.20),
            Self::Stage => (0.100 + 0.030 * index.min(10) as f32, 20., 300., 28., 0.26),
        };
        let t = (elapsed - delay).max(0.);
        let progress = (t / fade).min(1.);
        let opacity = if self == Self::Page {
            progress
        } else {
            ease_out(progress)
        };
        self.pose(
            distance * direction * spring_residual(t, stiffness, damping),
            opacity,
        )
    }

    pub(crate) fn departing(self, elapsed: f32, direction: f32) -> Option<Pose> {
        let (duration, distance) = match self {
            Self::Page => (0.09, 12.),
            Self::Tab => (0.1, 22.),
            Self::Stage => (0.14, 12.),
        };
        (elapsed < duration).then(|| {
            let t = elapsed / duration;
            self.pose(-distance * direction * ease_in(t), ease_in(1. - t))
        })
    }

    fn pose(self, offset: f32, opacity: f32) -> Pose {
        let (x, y) = if self == Self::Tab {
            (offset, 0.)
        } else {
            (0., offset)
        };
        Pose { x, y, opacity }
    }
}

fn spring_residual(t: f32, stiffness: f32, damping: f32) -> f32 {
    let decay = damping / 2.;
    let frequency = (stiffness - decay * decay).sqrt();
    (-decay * t).exp() * ((frequency * t).cos() + decay / frequency * (frequency * t).sin())
}

// Core Animation easeIn = cubic-bezier(.42, 0, 1, 1). Time is the x
// coordinate of the curve. Its mirror gives easeOut without a second solver.
pub(crate) fn ease_out(x: f32) -> f32 {
    1. - ease_in(1. - x)
}

fn ease_in(x: f32) -> f32 {
    if x <= 0. || x >= 1. {
        return x.clamp(0., 1.);
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..18 {
        let t = (lo + hi) * 0.5;
        let s = 1. - t;
        let sample = 3. * s * s * t * 0.42 + 3. * s * t * t + t * t * t;
        if sample < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) * 0.5;
    t * t * (3. - 2. * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(actual: Pose, x: f32, y: f32, alpha: f32) {
        assert!(
            (actual.x - x).abs() < 0.002
                && (actual.y - y).abs() < 0.002
                && (actual.opacity - alpha).abs() < 0.0002,
            "{actual:?}, wanted ({x}, {y}, {alpha})"
        );
    }

    #[test]
    fn page_cascade_holds_then_fades_linearly_and_springs_from_fourteen_points() {
        at(Turn::Page.row(0.049, 0, 1.), 0., 14., 0.);
        at(Turn::Page.row(0.125, 0, 1.), 0., 7.32166, 0.5);
        at(Turn::Page.row(0.125, 7, 1.), 0., 14., 0.);
        at(Turn::Page.row(0.269, 29, -1.), 0., -7.32166, 0.5);
    }

    #[test]
    fn tab_and_stage_use_separate_axes_and_delay_caps() {
        at(Turn::Tab.row(0.064, 0, -1.), -22., 0., 0.);
        at(Turn::Tab.row(0.285, 18, -1.), -7.62402, 0., 0.684643);
        at(Turn::Stage.row(0.099, 0, 1.), 0., 20., 0.);
        at(Turn::Stage.row(0.53, 18, 1.), 0., 5.10189, 0.684643);
    }

    #[test]
    fn departing_fades_and_leaves_with_different_cubic_beziers() {
        at(
            Turn::Page.departing(0.045, 1.).unwrap(),
            0.,
            -3.78428,
            0.315357,
        );
        at(
            Turn::Tab.departing(0.05, -1.).unwrap(),
            6.93785,
            0.,
            0.315357,
        );
        at(
            Turn::Stage.departing(0.07, -1.).unwrap(),
            0.,
            3.78428,
            0.315357,
        );
        assert!(Turn::Page.departing(0.09, 1.).is_none());
        assert!(Turn::Tab.departing(0.1, 1.).is_none());
        assert!(Turn::Stage.departing(0.14, 1.).is_none());
    }
}
