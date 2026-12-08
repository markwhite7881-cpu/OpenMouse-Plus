//! On-screen interpretation of the MAD60 presets. Frames are drawn locally;
//! the firmware only exposes the selected settings, not live LED frames.
use super::*;
use std::f32::consts::TAU;
use std::time::Instant;

#[derive(Clone, Copy)]
struct Lamp {
    // Centre of the physical key, normalized to the layout.
    x: f32,
    y: f32,
    colour: [u8; 3],
}

fn wave(cycles: f32) -> f32 {
    0.5 + 0.5 * (TAU * cycles).cos()
}

fn spectrum(hue: f32) -> [u8; 3] {
    [0., 4., 2.].map(|offset| {
        let v = ((hue * 6. + offset).rem_euclid(6.) - 3.).abs() - 1.;
        (255. * v.clamp(0., 1.)).round() as u8
    })
}

fn animated(effect: u32) -> bool {
    matches!(
        effect,
        6..=9 | 11 | 13 | 19 | 23 | 25 | 26 | 28 | 30 | 31 | 36 | 39
    )
}

pub(super) fn known(effect: u32) -> bool {
    matches!(effect, 1..=5) || animated(effect)
}

pub(super) fn reactive(effect: u32) -> bool {
    matches!(effect, 31 | 36 | 39)
}

fn playback_rate(l: &Lights) -> f32 {
    if matches!(l.effect, 25 | 30) {
        0.7
    } else {
        0.22 + 1.65 * l.speed.saturating_sub(l.speed_min) as f32
            / l.speed_max.saturating_sub(l.speed_min).max(1) as f32
    }
}

/// Sample a lamp for a continuous preset or one real press (position and age).
fn sample(l: &Lights, key: Lamp, seconds: f32, tap: Option<(f32, f32, f32)>) -> [u8; 3] {
    if !l.on || l.brightness == 0 {
        return [0; 3];
    }
    let rate = playback_rate(l);
    let t = seconds * rate;
    let (x, y) = (key.x, key.y);
    let dx = x - 0.5;
    let dy = (y - 0.5) * 0.38;
    let angle = dy.atan2(dx) / TAU;
    let radius = dx.hypot(dy);
    let rgb = l.rgb.unwrap_or(WHITE);
    let (colour, level) = match l.effect {
        1 => (key.colour, 1.),
        2 => (rgb, 1.),
        3 => (rgb, (1. - 1.8 * radius).max(0.08)),
        4 => (rgb, 0.12 + 0.88 * (1. - y)),
        5 => (rgb, 0.12 + 0.88 * x),
        6 => (rgb, 0.06 + 0.94 * wave(t)),
        7 => (rgb, 0.08 + 0.92 * wave(x - t).powi(3)),
        8 => (rgb, 0.08 + 0.92 * wave(y + x * 0.45 - t).powi(2)),
        9 => (rgb, 0.08 + 0.92 * wave(angle - t).powi(2)),
        11 => (rgb, 0.08 + 0.92 * wave(2. * angle + t).powi(3)),
        13 => (spectrum(t * 0.55), 1.),
        19 => (spectrum(angle + radius * 2. - t), 1.),
        23 => (
            spectrum(-2. * angle + radius * 3. - t),
            0.45 + 0.55 * wave(radius * 3. - t),
        ),
        25 => {
            let strand = wave(x * 3.5 + y * 0.7 - t * 0.45);
            (
                [((1. - strand) * 255.) as u8, (strand * 210.) as u8, 24],
                0.55 + 0.45 * strand,
            )
        }
        // Both spectrum presets on this firmware also accept a base colour.
        26 | 28 => {
            let phase = if l.effect == 26 { t } else { t - x - y * 0.15 };
            let mix = 0.65 * wave(phase * 0.5);
            let tint = spectrum(phase * 0.4);
            let colour = std::array::from_fn(|i| {
                (rgb[i] as f32 * (1. - mix) + tint[i] as f32 * mix).round() as u8
            });
            (
                colour,
                if l.effect == 26 {
                    0.08 + 0.92 * wave(phase)
                } else {
                    1.
                },
            )
        }
        30 => {
            let column = (x * 15.).floor();
            let drop =
                (t * (0.65 + 0.35 * wave(column * 0.37)) + column * 0.618 - y * 0.7).rem_euclid(1.);
            ([64, 255, 115], (1. - drop).powi(4))
        }
        31 | 36 | 39 => {
            let Some((origin_x, origin_y, elapsed)) = tap else {
                return [0; 3];
            };
            let age = elapsed * rate;
            if age >= 1. {
                return [0; 3];
            }
            let ax = (x - origin_x).abs();
            let ay = (y - origin_y).abs() * 0.38;
            let distance = ax.hypot(ay);
            let trail = if l.effect == 36 {
                (1. - ax.min(ay) * 21.).max(0.)
                    * (1. - (ax.max(ay) - age * 0.7).abs() * 3.5).max(0.)
            } else {
                (1. - (distance - age * 0.55).abs() * 4.5).max(0.)
            };
            (
                if l.effect == 39 {
                    spectrum(distance * 1.5 - age)
                } else {
                    rgb
                },
                trail * (1. - age),
            )
        }
        _ => return [0; 3],
    };
    let gain = level.clamp(0., 1.) * (l.brightness as f32 / l.brightness_max.max(1) as f32).min(1.);
    colour.map(|channel| (channel as f32 * gain).round() as u8)
}

/// Matrix row bits use physical columns; the paint board identifies its keys
/// by (row, row * 14 + col). Keeping one timestamp per switch bounds memory.
fn record_presses(
    previous: [u16; 5],
    rows: [u16; 5],
    presses: &mut BTreeMap<(u8, u8), Instant>,
    now: Instant,
) -> bool {
    presses.retain(|_, at| now.saturating_duration_since(*at) < Duration::from_secs(5));
    let mut changed = false;
    for (row, bits) in rows.iter().enumerate() {
        let down = bits & !previous[row];
        for col in 0..14 {
            if down & (1 << col) != 0 {
                presses.insert((row as u8, (row * 14 + col) as u8), now);
                changed = true;
            }
        }
    }
    changed
}

impl AppView {
    pub(in crate::app) fn prepare_matrix_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode = self
            .keyboard
            .writing_lights
            .as_ref()
            .or(self.keyboard.lights.as_ref())
            .filter(|l| l.on && l.brightness > 0 && reactive(l.effect))
            .filter(|_| {
                self.page == Page::Overview
                    && self.mad60_lighting()
                    && self.keyboard.colours.is_some()
                    && window.is_visible()
                    && window.is_window_active()
            })
            .map(|l| l.effect);
        if self
            .keyboard
            .matrix_sampler
            .as_ref()
            .map(|(effect, _)| *effect)
            == mode
        {
            return;
        }
        self.keyboard.matrix_sampler = None;
        self.keyboard.lighting_presses.clear();
        self.keyboard.matrix_unavailable = false;
        let Some(mode) = mode else { return };
        let Some(key) = self.devices.open.clone() else {
            return;
        };
        let service = self.hid_service();
        let task = cx.spawn(async move |view, cx| {
            let mut previous = None;
            loop {
                let started = Instant::now();
                let ready = view.update(cx, |v, _| !v.keyboard.busy);
                let Ok(ready) = ready else { return };
                let mut delay = 8;
                if ready {
                    let rows = service
                        .keyboard(&key, "switchMatrix", serde_json::Value::Null)
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .and_then(|v| serde_json::from_value::<[u16; 5]>(v).ok());
                    if rows.is_none() {
                        delay = 250;
                    }
                    if view
                        .update(cx, |v, cx| {
                            let failed = rows.is_none();
                            let mut changed = failed != v.keyboard.matrix_unavailable;
                            v.keyboard.matrix_unavailable = failed;
                            if let (Some(before), Some(now)) = (previous, rows) {
                                changed |= record_presses(
                                    before,
                                    now,
                                    &mut v.keyboard.lighting_presses,
                                    Instant::now(),
                                );
                            }
                            if changed {
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                    previous = rows;
                } else {
                    previous = None;
                    delay = 16;
                }
                // The USB round trip usually costs a frame already. Limit fast
                // devices to 125 Hz without adding a full tick after a slow reply.
                let remaining = Duration::from_millis(delay).saturating_sub(started.elapsed());
                if !remaining.is_zero() {
                    cx.background_executor().timer(remaining).await;
                }
            }
        });
        self.keyboard.matrix_sampler = Some((mode, task));
    }

    #[cfg(all(test, windows))]
    pub(in crate::app) fn review_matrix_chord(&mut self, cx: &mut Context<Self>) {
        record_presses(
            [0; 5],
            [0, 4, 2, 0, 0],
            &mut self.keyboard.lighting_presses,
            Instant::now(),
        );
        cx.notify();
    }

    #[cfg(all(test, windows))]
    pub(in crate::app) fn set_lighting_review_effect(&mut self, mode: u32) -> bool {
        let Some(lights) = self.keyboard.lights.as_mut() else {
            return false;
        };
        if self.keyboard.colours.is_none() {
            return false;
        }
        lights.on = true;
        lights.effect = mode;
        lights.brightness = lights.brightness_max;
        lights.speed = lights.speed_max / 2;
        true
    }

    pub(super) fn mad60_lighting(&self) -> bool {
        self.devices.tab == DeviceTab::Lighting
            && self
                .devices
                .open
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case("373b:105d"))
    }
}

/// A single paint pass behind the interactive key labels. It schedules frames
/// only while the board is on screen and the window can display motion.
pub(super) fn layer(
    board: &Board,
    lights: &Lights,
    presses: &BTreeMap<(u8, u8), Instant>,
) -> impl IntoElement {
    let width = board.width.max(1.);
    let height = board
        .keys
        .iter()
        .map(|k| k.y + k.h.unwrap_or(1.))
        .fold(1., f32::max);
    let mut origins = Vec::new();
    let now = Instant::now();
    let keys: Vec<_> = board
        .keys
        .iter()
        .map(|key| {
            let h = key.h.unwrap_or(1.);
            let lamp = Lamp {
                x: (key.x + key.w * 0.5) / width,
                y: (key.y + h * 0.5) / height,
                colour: key.colour.unwrap_or([0; 3]),
            };
            if let Some(&at) = presses
                .get(&(key.row, key.col))
                .filter(|at| now.saturating_duration_since(**at).as_secs_f32() < 5.)
            {
                origins.push((lamp.x, lamp.y, at));
            }
            (
                key.x / width,
                key.y / height,
                key.w / width,
                h / height,
                lamp,
            )
        })
        .collect();
    let lights = lights.clone();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            if !window.is_visible() || !window.content_mask().bounds.intersects(&bounds) {
                return;
            }
            let dynamic = lights.on
                && lights.brightness > 0
                && animated(lights.effect)
                && !cx.reduce_motion();
            let now = Instant::now();
            let is_reactive = reactive(lights.effect);
            let reduced = cx.reduce_motion();
            let rate = playback_rate(&lights);
            let taps: Vec<_> = origins
                .iter()
                .filter_map(|&(x, y, at)| {
                    let age = now.saturating_duration_since(at).as_secs_f32();
                    (age < if reduced { 0.16 } else { 1. / rate }).then_some((
                        x,
                        y,
                        if reduced { 0. } else { age },
                    ))
                })
                .collect();
            let moving = if is_reactive {
                !taps.is_empty()
            } else {
                dynamic
            };
            if moving && window.is_window_active() {
                window.request_animation_frame();
            }
            let seconds = if dynamic && !is_reactive {
                let start = window.use_keyed_state("mad60-light-preview-clock", cx, |_, _| now);
                now.saturating_duration_since(*start.read(cx)).as_secs_f32()
            } else {
                0.42
            };
            let inset = window.rem_size() * 0.125;
            for &(x, y, w, h, key) in &keys {
                let rgb = if is_reactive {
                    taps.iter().fold([0u8; 3], |combined, &tap| {
                        let pulse = sample(&lights, key, seconds, Some(tap));
                        std::array::from_fn(|i| combined[i].max(pulse[i]))
                    })
                } else {
                    sample(&lights, key, seconds, None)
                };
                if rgb == [0; 3] {
                    continue;
                }
                let peak = rgb.into_iter().max().unwrap_or(0) as f32;
                let strength = peak / 255.;
                let led = rgb_hsla(rgb.map(|v| (v as f32 / strength).round() as u8));
                let pos = bounds.origin
                    + point(
                        bounds.size.width * x + inset,
                        bounds.size.height * y + inset,
                    );
                let sz = size(
                    bounds.size.width * w - inset * 2.,
                    bounds.size.height * h - inset * 2.,
                );
                if sz.width < px(8.) || sz.height < px(8.) {
                    continue;
                }
                window.paint_quad(
                    fill(
                        Bounds::new(pos, sz),
                        Hsla {
                            a: 0.36 * strength,
                            ..led
                        },
                    )
                    .corner_radii(px(6.)),
                );
                let strip = Bounds::new(
                    pos + point(px(4.), sz.height - px(4.)),
                    size(sz.width - px(8.), px(2.)),
                );
                window.paint_quad(fill(strip, Hsla { a: strength, ..led }).corner_radii(px(1.)));
            }
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings(mode: u32) -> Lights {
        Lights {
            on: true,
            effect: mode,
            brightness: 210,
            brightness_max: 210,
            speed: 64,
            speed_max: 255,
            rgb: Some([220, 40, 100]),
            ..Default::default()
        }
    }
    const KEY: Lamp = Lamp {
        x: 0.3,
        y: 0.6,
        colour: [12, 45, 99],
    };
    #[::core::prelude::v1::test]
    fn static_custom_off_and_dim() {
        let mut l = settings(1);
        assert_eq!(sample(&l, KEY, 0., None), KEY.colour);
        l.effect = 2;
        assert_eq!(sample(&l, KEY, 6., None), l.rgb.unwrap());
        l.brightness /= 2;
        assert_eq!(sample(&l, KEY, 6., None), [110, 20, 50]);
        l.on = false;
        assert_eq!(sample(&l, KEY, 1., None), [0; 3]);
    }
    #[::core::prelude::v1::test]
    fn each_mad60_animation_changes_over_time() {
        for mode in [6, 7, 8, 9, 11, 13, 19, 23, 25, 26, 28, 30] {
            let l = settings(mode);
            let frames: std::collections::BTreeSet<_> = (0..100)
                .map(|n| sample(&l, KEY, n as f32 * 0.1, None))
                .collect();
            assert!(frames.len() > 2, "frozen mode {mode}");
        }
        let mut l = settings(7);
        let before = sample(&l, KEY, 0.5, None);
        l.speed = 250;
        assert_ne!(before, sample(&l, KEY, 0.5, None));
    }
    #[::core::prelude::v1::test]
    fn physical_chords_release_and_retrigger() {
        let now = Instant::now();
        let mut active = BTreeMap::new();
        let rows = [0, 4, 2, 0, 8192];
        assert!(record_presses([0; 5], rows, &mut active, now));
        assert_eq!(
            active.keys().copied().collect::<Vec<_>>(),
            [(1, 16), (2, 29), (4, 69)]
        );
        assert!(!record_presses(rows, rows, &mut active, now));
        assert!(!record_presses(rows, [0; 5], &mut active, now));
        assert!(record_presses(
            [0; 5],
            rows,
            &mut active,
            now + Duration::from_secs(1)
        ));
        for effect in [31, 36, 39] {
            let lights = settings(effect);
            assert_eq!(sample(&lights, KEY, 0.5, None), [0; 3]);
            assert_eq!(sample(&lights, KEY, 0.5, Some((KEY.x, KEY.y, 6.))), [0; 3]);
            assert_ne!(sample(&lights, KEY, 0.5, Some((KEY.x, KEY.y, 0.))), [0; 3]);
        }
    }
    #[::core::prelude::v1::test]
    fn reactive_press_starts_at_clicked_key() {
        let l = settings(31);
        let tap = Some((KEY.x, KEY.y, 0.01));
        let near = sample(&l, KEY, 5., tap);
        let far = sample(&l, Lamp { x: 0.95, ..KEY }, 5., tap);
        assert!(near[0] > far[0]);
    }
}
