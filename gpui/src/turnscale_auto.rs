//! Estimate a game's effective horizontal gain at its existing settings.
//! Measurements use separate movements. Retain only scalar estimates, in memory.
use crate::turnscale_capture::CaptureStatus;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) const REQUIRED: usize = 7;
const HISTORY: usize = 10;
const RELATIVE_TOLERANCE: f64 = 0.05;

#[derive(Clone, Copy)]
struct Observation {
    gain: f64,
    counts: i64,
    speed: f64,
    is_pan: bool,
}

#[derive(Default)]
struct Consensus {
    recent: VecDeque<Observation>,
}

impl Consensus {
    fn add(
        &mut self,
        angle: f64,
        counts: i64,
        duration: Duration,
        is_pan: bool,
    ) -> (usize, Option<f64>) {
        let speed = counts.unsigned_abs() as f64 / duration.as_secs_f64();
        if !angle.is_finite()
            || !(2.5..=32.).contains(&angle.abs())
            || counts.unsigned_abs() < 5
            || !speed.is_finite()
        {
            return (self.consistent().0, None);
        }
        if self.recent.len() == HISTORY {
            self.recent.pop_front();
        }
        self.recent.push_back(Observation {
            gain: angle / counts as f64,
            counts,
            speed,
            is_pan,
        });
        self.consistent()
    }

    fn consistent(&self) -> (usize, Option<f64>) {
        if self.recent.is_empty() {
            return (0, None);
        }
        let mut gains: Vec<_> = self.recent.iter().map(|m| m.gain).collect();
        gains.sort_by(f64::total_cmp);
        let middle = gains[gains.len() / 2];
        let matching: Vec<_> = self
            .recent
            .iter()
            .filter(|m| (m.gain / middle - 1.).abs() <= RELATIVE_TOLERANCE)
            .collect();
        let n = matching.len();
        // A single bad image match may occur. Several contradictory estimates
        // instead indicate a changing camera mode, acceleration or bad alignment.
        if n < REQUIRED
            || n + 1 < self.recent.len()
            || self
                .recent
                .back()
                .is_some_and(|last| (last.gain / middle - 1.).abs() > RELATIVE_TOLERANCE)
        {
            return (n, None);
        }
        let right = matching.iter().filter(|m| m.counts > 0).count();
        if right < 2 || n - right < 2 {
            return (n, None);
        }
        // Distinct WGC intervals can share a timing bias if the game renders
        // slower than the compositor. Confirm the gain with an independent
        // turn whose start and end are bracketed by quiet input.
        if !matching
            .iter()
            .any(|m| !m.is_pan && (m.gain / middle - 1.).abs() <= 0.03)
        {
            return (n, None);
        }
        let mut speeds: Vec<_> = matching.iter().map(|m| m.speed).collect();
        speeds.sort_by(f64::total_cmp);
        // Two samples at either end guard against a single unusual timestamp.
        if speeds[n - 2] < 1.35 * speeds[1] {
            return (n, None);
        }
        (n, Some(middle.abs()))
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    capture: CaptureStatus,
    saw_window: bool,
    rotations: u32,
    consistent: usize,
}

impl Progress {
    pub(crate) fn summary(self) -> String {
        let window = if self.capture.window {
            "in focus"
        } else if self.saw_window {
            "seen earlier"
        } else {
            "waiting"
        };
        let mouse = if self.capture.mouse {
            "seen"
        } else {
            "waiting"
        };
        crate::i18n::tr(&format!(
            "Game window {window} · selected mouse {mouse} · {} frames · {} turn pairs · {} estimated rotations · {}/{} consistent",
            self.capture.frames, self.capture.pairs, self.rotations, self.consistent.min(REQUIRED), REQUIRED
        ))
    }

    pub(crate) fn guidance(self) -> &'static str {
        crate::i18n::text(if !self.saw_window {
            "Bring the game to the foreground. If the window still shows as waiting, check the executable selected in Games."
        } else if !self.capture.mouse {
            "Move the selected mouse in the game. Check that this profile uses the mouse you are playing with."
        } else if self.capture.frames == 0 {
            "No game frames yet. Keep the game visible and try borderless or windowed mode."
        } else if self.capture.pairs == 0 {
            "Stand still at hip fire and make short horizontal turns with the mouse buttons released. If none register, pause briefly between turns."
        } else if self.rotations == 0 {
            "Face a detailed, stationary scene in the game. Make a small horizontal turn so the same scenery stays visible."
        } else if self.consistent >= REQUIRED {
            "To confirm the result, make a short horizontal turn with a brief stop before and after it. Try both directions at different speeds."
        } else {
            "Repeat short left and right turns at different speeds. Stay at hip fire and keep the sensitivity and DPI fixed."
        })
    }

    fn timeout(self) -> String {
        crate::i18n::tr(&format!("Measurement timed out. {}", self.guidance()))
    }
}

pub(crate) fn learn(
    executables: &[String],
    device: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Result<f64, String> {
    learn_scoped(executables, device, None, cancel, progress)
}

pub(crate) fn learn_scoped(
    executables: &[String],
    device: &str,
    foreground_pid: Option<u32>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<f64, String> {
    let mut consensus = Consensus::default();
    let mut result = None;
    let measured = Cell::new((0_u32, 0_usize));
    let mut latest = Progress::default();
    let mut shown = Progress::default();
    let mut last_update = Instant::now();
    let observed = crate::turnscale_capture::observe(
        executables,
        device,
        foreground_pid,
        cancel,
        |capture| {
            latest.capture = capture;
            latest.saw_window |= capture.window;
            (latest.rotations, latest.consistent) = measured.get();
            if latest != shown
                && (latest.capture.window != shown.capture.window
                    || latest.capture.mouse != shown.capture.mouse
                    || latest.rotations != shown.rotations
                    || last_update.elapsed() >= Duration::from_millis(500))
            {
                progress(latest);
                shown = latest;
                last_update = Instant::now();
            }
        },
        |before, after, dx, elapsed, is_pan| {
            if cancel.load(Ordering::Acquire) {
                return true;
            }
            if let Some(degrees) = crate::turnscale_vision::rotation(before, after) {
                let (count, gain) = consensus.add(degrees, dx, elapsed, is_pan);
                measured.set((measured.get().0.saturating_add(1), count));
                result = gain;
            }
            result.is_some()
        },
    );
    (latest.rotations, latest.consistent) = measured.get();
    if latest != shown {
        progress(latest);
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Auto-match cancelled.".into());
    }
    observed?;
    result.ok_or_else(|| latest.timeout())
}

#[cfg(test)]
mod tests {
    use super::{CaptureStatus, Consensus, Duration, Progress, REQUIRED};
    const COUNTS: [i64; REQUIRED] = [80, -123, 91, -98, 72, 108, -67];

    #[test]
    fn motion_does_not_accept_a_gain_aliased_by_render_cadence() {
        // A 20 FPS camera covers 100 or 150 ms of real motion in a
        // 120 ms capture interval. Only the longer turns clear the angular
        // threshold at both speeds. A single baseline gives a false +25%.
        let mut consensus = Consensus::default();
        for speed in [1000_i64, -1400].into_iter().cycle().take(16) {
            for rendered_ms in [100, 150] {
                let angle = 0.017 * speed as f64 * rendered_ms as f64 / 1000.;
                let (_, gain) =
                    consensus.add(angle, speed * 120 / 1000, Duration::from_millis(120), true);
                assert!(gain.is_none(), "accepted aliased gain {gain:?}");
            }
        }
    }

    #[test]
    fn two_aliased_intervals_cannot_confirm_each_other() {
        let mut consensus = Consensus::default();
        // At 20 FPS, camera intervals of 150 and 250 ms are both 13.6%
        // longer than the corresponding 132 and 220 ms compositor windows.
        for (i, speed) in [1000_i64, -1500, 1500, -1000]
            .into_iter()
            .cycle()
            .take(12)
            .enumerate()
        {
            let (read_ms, game_ms) = if i % 2 == 0 { (132, 150) } else { (220, 250) };
            let angle = speed as f64 * game_ms as f64 * 0.017 / 1000.;
            let dx = speed * read_ms / 1000;
            let (_, gain) = consensus.add(angle, dx, Duration::from_millis(read_ms as u64), true);
            assert!(gain.is_none(), "accepted biased gain {gain:?}");
        }
    }

    #[test]
    fn a_single_independent_settled_turn_can_confirm_the_pans() {
        for settled_gain in [0.050, 0.040] {
            let mut consensus = Consensus::default();
            for (i, speed) in [1000_i64, -1550, 1550, -1000]
                .into_iter()
                .cycle()
                .take(12)
                .enumerate()
            {
                let ms = if i % 2 == 0 { 120 } else { 220 };
                let dx = speed * ms / 1000;
                let (_, gain) = consensus.add(
                    dx as f64 * 0.050,
                    dx,
                    Duration::from_millis(ms as u64),
                    true,
                );
                assert!(gain.is_none());
            }
            let (_, gain) =
                consensus.add(100. * settled_gain, 100, Duration::from_millis(160), false);
            if settled_gain == 0.050 {
                assert!((gain.unwrap() - settled_gain).abs() < 1e-10);
            } else {
                assert!(gain.is_none());
            }
        }
    }

    #[test]
    fn timeout_identifies_the_first_missing_observation() {
        let mut progress = Progress::default();
        assert!(progress.timeout().contains("executable selected"));
        progress.saw_window = true;
        progress.capture = CaptureStatus {
            window: true,
            ..Default::default()
        };
        assert!(progress.timeout().contains("Move the selected mouse"));
        progress.capture.mouse = true;
        assert!(progress.timeout().contains("borderless"));
        progress.capture.frames = 45;
        assert!(progress.timeout().contains("horizontal turns"));
        progress.capture.pairs = 5;
        assert!(progress.timeout().contains("detailed, stationary scene"));
        progress.rotations = 2;
        progress.consistent = 1;
        assert!(progress.timeout().contains("different speeds"));
        progress.capture.window = false;
        assert_eq!(progress.summary(), "Game window seen earlier · selected mouse seen · 45 frames · 5 turn pairs · 2 estimated rotations · 1/7 consistent");
        assert!(progress.timeout().contains("different speeds"));
    }

    #[test]
    fn independent_turns_recover_gain_in_either_mouse_orientation() {
        for sign in [-1., 1.] {
            let mut s = Consensus::default();
            for (i, dx) in COUNTS.into_iter().enumerate() {
                let (_, gain) = s.add(
                    sign * dx as f64 * 0.06,
                    dx,
                    Duration::from_millis(60 + 24 * i as u64),
                    false,
                );
                if i + 1 == REQUIRED {
                    assert!((gain.unwrap() - 0.06).abs() < 1e-9);
                } else {
                    assert!(gain.is_none());
                }
            }
        }
    }

    #[test]
    fn refuses_speed_dependent_response_or_one_direction_only() {
        for case in 0..3 {
            let mut s = Consensus::default();
            for (i, v) in COUNTS.into_iter().cycle().take(30).enumerate() {
                let dx = if case == 0 { v.abs() } else { v };
                let gain = if case == 1 && i % 2 == 0 { 0.09 } else { 0.06 };
                let duration = if case == 2 {
                    dx.unsigned_abs()
                } else {
                    70 + (i % 2) as u64 * 80
                };
                assert!(s
                    .add(dx as f64 * gain, dx, Duration::from_millis(duration), false)
                    .1
                    .is_none());
            }
        }
    }

    // Independent pinhole scene. Project rays into a room with textured walls,
    // adding a stationary HUD; the estimator gets only the raster and counts.
    fn texture(u: f64, v: f64, scale: f64, face: u32) -> f64 {
        let (u, v) = (u * scale, v * scale);
        let hash = |x: i32, y: i32| {
            let mut n =
                (x as u32).wrapping_mul(0x7feb352d) ^ (y as u32).wrapping_mul(0x846ca68b) ^ face;
            n ^= n >> 16;
            n = n.wrapping_mul(0x85ebca6b);
            f64::from((n ^ (n >> 13)) & 255)
        };
        let (x, y) = (u.floor() as i32, v.floor() as i32);
        let (sx, sy) = (u - u.floor(), v - v.floor());
        let row = |y| hash(x, y) * (1. - sx) + hash(x + 1, y) * sx;
        row(y) * (1. - sy) + row(y + 1) * sy
    }

    fn room(heading: f64, fov: f64) -> Vec<u8> {
        use crate::turnscale_vision::{HEIGHT, WIDTH};
        let f = WIDTH as f64 / (2. * (fov.to_radians() / 2.).tan());
        let (sin, cos) = heading.to_radians().sin_cos();
        (0..WIDTH * HEIGHT)
            .map(|i| {
                let (px, py) = (i % WIDTH, i / WIDTH);
                if px < 65 && py < 13 {
                    return 210;
                }
                let x = (px as f64 + 0.5 - WIDTH as f64 / 2.) / f;
                let y = (py as f64 + 0.5 - HEIGHT as f64 / 2.) / f;
                let (x, z) = (x * cos + sin, cos - x * sin);
                let (u, v, face) = if y.abs() > x.abs().max(z.abs()) {
                    (x / y.abs(), z / y.abs(), if y > 0. { 104 } else { 105 })
                } else if x.abs() > z.abs() {
                    (z / x.abs(), y / x.abs(), if x > 0. { 51 } else { 67 })
                } else {
                    (x / z.abs(), y / z.abs(), if z > 0. { 13 } else { 37 })
                };
                (texture(u, v, 27., face) * 0.64 + texture(u, v, 9., face) * 0.36) as u8
            })
            .collect()
    }

    fn observe_room(fov: f64, origin: f64, rate: f64) -> f64 {
        let mut consensus = Consensus::default();
        let mut answer = None;
        for (i, counts) in [
            90_i64, -126, 110, -86, 99, 148, -113, 88, -141, 107, -123, 96, 105, -95,
        ]
        .into_iter()
        .enumerate()
        {
            let heading = origin + 17.0 * i as f64;
            let before = room(heading, fov);
            let after = room(heading + counts as f64 * rate, fov);
            if let Some(angle) = crate::turnscale_vision::rotation(&before, &after) {
                answer = consensus
                    .add(
                        angle,
                        counts,
                        Duration::from_millis(90 + 30 * (i % 4) as u64),
                        false,
                    )
                    .1;
            }
            if answer.is_some() {
                break;
            }
        }
        answer.unwrap_or_else(|| panic!("No consensus at {fov}° FOV with {rate}° per count"))
    }

    #[test]
    fn rendered_game_to_supported_dpi_without_a_game_formula() {
        use crate::turnscale::{distance, match_dpi};
        let desired = distance(1600., 1., 0.052).unwrap();
        for fov in [78., 102.] {
            let gain = observe_room(fov, 11., 0.052);
            assert!(
                (gain / 0.052 - 1.).abs() < 0.025,
                "recovered gain {gain} at {fov}° FOV"
            );
            let (dpi, _) = match_dpi(desired, 1., gain, 100., 32000., 100.).unwrap();
            assert_eq!(dpi, 1600.);
        }
    }

    #[test]
    fn post_transfer_detects_drift_from_a_second_set_of_rendered_turns() {
        use crate::profiles::GameProfile;
        use crate::turnscale::{distance, match_dpi};
        use crate::turnscale_check::Check;
        let reference = distance(1600., 1., 0.052).unwrap();
        let first = observe_room(78., 11., 0.052);
        let (dpi, _) = match_dpi(reference, 1., first, 100., 32000., 100.).unwrap();
        let profile = GameProfile {
            dpi: Some(dpi),
            turnscale_gain: Some(first),
            ..Default::default()
        };
        let mut check = Check::pending(reference, &profile, &GameProfile::default(), Some(800.)).unwrap();
        assert!(check.error_percent().is_none());
        // Only the view has changed. Fresh rotations should still agree with the reference.
        check.measured_cm = check.measured(observe_room(102., 83., 0.052));
        assert!(check.error_percent().unwrap().abs() < 3.);
        // The game changed its sensitivity by 25%. The same turn now takes 20% less travel.
        check.measured_cm = check.measured(observe_room(102., 47., 0.065));
        let delta = check.error_percent().unwrap();
        assert!((delta + 20.).abs() < 3., "measured {delta}%");
    }
}
