//! Estimate a game's effective horizontal gain at its existing settings.
//! Measurements use separate movements. Retain only scalar estimates, in memory.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub(crate) const REQUIRED: usize = 7;
const HISTORY: usize = 10;
const RELATIVE_TOLERANCE: f64 = 0.05;

#[derive(Clone, Copy)]
struct Observation {
    gain: f64,
    counts: i64,
    speed: f64,
}

#[derive(Default)]
struct Consensus {
    recent: VecDeque<Observation>,
}

impl Consensus {
    fn add(&mut self, angle: f64, counts: i64, duration: Duration) -> (usize, Option<f64>) {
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
        let mut speeds: Vec<_> = matching.iter().map(|m| m.speed).collect();
        speeds.sort_by(f64::total_cmp);
        // Two samples at either end guard against a single unusual timestamp.
        if speeds[n - 2] < 1.35 * speeds[1] {
            return (n, None);
        }
        (n, Some(middle.abs()))
    }
}

pub(crate) fn learn(
    executables: &[String],
    device: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Result<f64, String> {
    let mut consensus = Consensus::default();
    let mut result = None;
    let mut shown = 0;
    crate::turnscale_capture::observe(
        executables,
        device,
        cancel,
        |before, after, dx, elapsed| {
            if cancel.load(Ordering::Acquire) {
                return true;
            }
            if let Some(degrees) = crate::turnscale_vision::rotation(before, after) {
                let (count, gain) = consensus.add(degrees, dx, elapsed);
                if count != shown {
                    shown = count;
                    progress(count.min(REQUIRED));
                }
                result = gain;
            }
            result.is_some()
        },
    )?;
    if cancel.load(Ordering::Acquire) {
        return Err("Auto-match cancelled.".into());
    }
    result
        .ok_or_else(|| "No consistent camera response was found. Your DPI profile was kept.".into())
}

#[cfg(test)]
mod tests {
    use super::{Consensus, Duration, REQUIRED};
    const COUNTS: [i64; REQUIRED] = [80, -123, 91, -98, 72, 108, -67];

    #[test]
    fn independent_turns_recover_gain_in_either_mouse_orientation() {
        for sign in [-1., 1.] {
            let mut s = Consensus::default();
            for (i, dx) in COUNTS.into_iter().enumerate() {
                let (_, gain) = s.add(
                    sign * dx as f64 * 0.06,
                    dx,
                    Duration::from_millis(60 + 24 * i as u64),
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
                    .add(dx as f64 * gain, dx, Duration::from_millis(duration))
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

    #[test]
    fn rendered_game_to_supported_dpi_without_a_game_formula() {
        use crate::turnscale::{distance, match_dpi};
        let desired = distance(1600., 1., 0.052).unwrap();
        for fov in [78., 102.] {
            let mut consensus = Consensus::default();
            let mut answer = None;
            for (i, counts) in [
                90_i64, -126, 110, -86, 99, 148, -113, 88, -141, 107, -123, 96, 105, -95,
            ]
            .into_iter()
            .enumerate()
            {
                let heading = 11.0 + 17.0 * i as f64;
                let before = room(heading, fov);
                let after = room(heading + counts as f64 * 0.052, fov);
                if let Some(angle) = crate::turnscale_vision::rotation(&before, &after) {
                    answer = consensus
                        .add(
                            angle,
                            counts,
                            Duration::from_millis(90 + 30 * (i % 4) as u64),
                        )
                        .1;
                }
                if answer.is_some() {
                    break;
                }
            }
            let gain = answer.unwrap_or_else(|| panic!("No consensus at {fov}° FOV"));
            assert!(
                (gain / 0.052 - 1.).abs() < 0.025,
                "recovered gain {gain} at {fov}° FOV"
            );
            let (dpi, _) = match_dpi(desired, 1., gain, 100., 32000., 100.).unwrap();
            assert_eq!(dpi, 1600.);
        }
    }
}
