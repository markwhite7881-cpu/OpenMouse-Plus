//! Finite transitions for temporary surfaces. Deadlines use the monotonic clock,
//! so restoring a hidden window never replays an expired animation.

use super::*;
use std::time::Instant;

const FADE: Duration = Duration::from_millis(200);
const TRAVEL: Duration = Duration::from_millis(260);
const RISE: f32 = 14.;

#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    pub(super) alpha: f32,
    pub(super) y: f32,
}

impl Pose {
    const SHOWN: Self = Self { alpha: 1., y: 0. };
}

fn ease(elapsed: Duration, duration: Duration) -> f32 {
    let t = (elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0., 1.);
    super::route_motion::ease_out(t)
}

pub(super) enum SurfaceMotion {
    Entering(Instant),
    Shown,
    Leaving { at: Instant, from: Pose },
}

impl SurfaceMotion {
    pub(super) fn enter(now: Instant, reduced: bool) -> Self {
        if reduced {
            Self::Shown
        } else {
            Self::Entering(now)
        }
    }

    fn sample(&self, now: Instant) -> (Pose, bool) {
        match *self {
            Self::Shown => (Pose::SHOWN, false),
            Self::Entering(at) => {
                let age = now.saturating_duration_since(at);
                (
                    Pose {
                        alpha: ease(age, FADE),
                        y: RISE * (1. - ease(age, TRAVEL)),
                    },
                    age < TRAVEL,
                )
            }
            Self::Leaving { at, from } => {
                let age = now.saturating_duration_since(at);
                (
                    Pose {
                        alpha: from.alpha * (1. - ease(age, FADE)),
                        y: from.y,
                    },
                    age < FADE,
                )
            }
        }
    }

    pub(super) fn leave(&mut self, now: Instant) {
        *self = Self::Leaving {
            at: now,
            from: self.sample(now).0,
        };
    }

    pub(super) fn frame(&mut self, now: Instant, reduced: bool, window: &Window) -> Option<Pose> {
        let (pose, moving) = self.sample(now);
        if reduced || !moving {
            if matches!(self, Self::Leaving { .. }) {
                return None;
            }
            *self = Self::Shown;
            return Some(Pose::SHOWN);
        }
        if window.is_visible() {
            window.request_animation_frame();
        }
        Some(pose)
    }
}

pub(super) struct Toast {
    id: u64,
    pub(super) text: String,
    pub(super) error: bool,
    pub(super) motion: SurfaceMotion,
}

#[derive(Default)]
pub(super) struct Toasts {
    sequence: u64,
    pub(super) current: Option<Toast>,
    pub(super) retiring: Option<Toast>,
    expiry: Option<Task<()>>,
}

impl Toasts {
    fn retire(&mut self, now: Instant, reduced: bool) {
        let current = self.current.take();
        if reduced {
            self.retiring = None;
            return;
        }
        if let Some(mut message) = current {
            // A burst can replace an arrival before it becomes legible. Keep
            // the most visible departing message instead of flashing it away.
            let old_alpha = self
                .retiring
                .as_ref()
                .map_or(0., |old| old.motion.sample(now).0.alpha);
            if message.motion.sample(now).0.alpha > old_alpha {
                message.motion.leave(now);
                self.retiring = Some(message);
            }
        }
    }

    fn replace(&mut self, text: String, error: bool, now: Instant, reduced: bool) -> u64 {
        self.sequence += 1;
        if let Some(current) = &mut self.current {
            if current.text == text && current.error == error {
                // Repeated feedback renews the reading time without flickering.
                current.id = self.sequence;
                return self.sequence;
            }
        }
        self.retire(now, reduced);
        self.current = Some(Toast {
            id: self.sequence,
            text,
            error,
            motion: SurfaceMotion::enter(now, reduced),
        });
        self.sequence
    }

    fn expire(&mut self, id: u64, now: Instant, reduced: bool) -> bool {
        if self.current.as_ref().is_some_and(|t| t.id == id) {
            self.retire(now, reduced);
            true
        } else {
            false
        }
    }
}

impl AppView {
    pub(super) fn show_toast(
        &mut self,
        text: impl Into<String>,
        error: bool,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        let dwell = Duration::from_millis(4_000 + 50 * text.chars().take(160).count() as u64);
        let id = self
            .toasts
            .replace(text, error, Instant::now(), cx.reduce_motion());
        self.toasts.expiry = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(dwell).await;
            let _ = view.update(cx, |view, cx| {
                if view.toasts.expire(id, Instant::now(), cx.reduce_motion()) {
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn interruption_leaves_from_displayed_pose_and_stops_at_deadline() {
        let start = Instant::now();
        let mut motion = SurfaceMotion::enter(start, false);
        let halfway = motion.sample(start + FADE / 2).0;
        assert!((halfway.alpha - 0.684643).abs() < 0.0002);
        let cut = start + Duration::from_millis(65);
        let in_flight = motion.sample(cut).0;
        assert!(in_flight.alpha > 0. && in_flight.alpha < 1. && in_flight.y > 0.);
        motion.leave(cut);
        assert_eq!(motion.sample(cut).0.alpha, in_flight.alpha);
        assert_eq!(motion.sample(cut).0.y, in_flight.y);
        assert_eq!(motion.sample(cut + FADE).0.alpha, 0.);
        assert!(!motion.sample(cut + FADE).1);
    }

    #[::core::prelude::v1::test]
    fn replacement_renews_identical_feedback_and_ignores_stale_deadlines() {
        let now = Instant::now();
        let mut toasts = Toasts::default();
        let first = toasts.replace("Saved".into(), false, now, false);
        let later = now + TRAVEL;
        let renewal = toasts.replace("Saved".into(), false, later, false);
        assert!(toasts.retiring.is_none());
        assert_eq!(
            toasts
                .current
                .as_ref()
                .unwrap()
                .motion
                .sample(later)
                .0
                .alpha,
            1.
        );
        let second = toasts.replace("Read failed".into(), true, later, false);
        assert_eq!(toasts.retiring.as_ref().unwrap().id, renewal);
        let third = toasts.replace(
            "Retrying".into(),
            false,
            later + Duration::from_millis(8),
            false,
        );
        assert_eq!(toasts.retiring.as_ref().unwrap().id, renewal);
        assert!(!toasts.expire(first, later, false));
        assert!(!toasts.expire(renewal, later, false));
        assert!(!toasts.expire(second, later, false));
        assert!(toasts.expire(third, later, true));
        assert!(toasts.current.is_none() && toasts.retiring.is_none());
    }
}
