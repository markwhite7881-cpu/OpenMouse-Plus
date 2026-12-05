//! A one-shot dissolve of the custom application's former profile artwork.

use crate::app::games_page::GameArtwork;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(780);
const COLS: usize = 7;
const ROWS: usize = 9;

struct Snapshot {
    id: String,
    bounds: Bounds<Pixels>,
    artwork: GameArtwork,
}

#[derive(Default)]
pub(in crate::app) struct RemovalDust {
    header: Rc<RefCell<Option<Snapshot>>>,
    active: Option<(Snapshot, Instant)>,
}

/// A wave crosses the source before its fragments lift and fade. At zero
/// the cells reassemble the exact tile, including its lettering and alpha.
fn fragment(row: usize, col: usize, t: f32) -> (f32, f32, f32, f32) {
    let i = row * COLS + col;
    let scatter = (i * 47 % 67) as f32 / 66.;
    let speed = (i * 31 % 71) as f32 / 70.;
    let delay = col as f32 / (COLS - 1) as f32 * 0.23 + speed * 0.09;
    let travel = ((t - delay) / (1. - delay)).clamp(0., 1.);
    let x = (scatter * 37. - 15.) * travel;
    let y = -(9. + 12. * speed) * travel - (16. + 14. * scatter) * travel * travel;
    let opacity = 1. - travel * travel;
    (x, y, opacity, 1. - 0.75 * travel)
}

impl RemovalDust {
    pub(in crate::app) fn observe(&self, frame: Div, id: String, artwork: GameArtwork) -> Div {
        let header = self.header.clone();
        frame.relative().child(
            canvas(
                move |bounds, window, cx| {
                    *header.borrow_mut() = Some(Snapshot {
                        id, bounds, artwork: artwork.displayed(window, cx),
                    });
                },
                |_, _, _, _| {},
            ).absolute().inset_0(),
        )
    }

    pub(in crate::app) fn start(&mut self, id: &str, reduced: bool) {
        self.active = self.header.borrow_mut().take()
            .filter(|source| !reduced && source.id == id)
            .map(|source| (source, Instant::now()));
    }

    pub(in crate::app) fn overlay(&mut self, in_library: bool, window: &Window, cx: &App) -> Option<AnyElement> {
        // A profile will set the header again during prepaint. Dropping the
        // old one also releases its image when navigating away without removal.
        self.header.borrow_mut().take();
        let (source, start) = self.active.as_ref()?;
        let elapsed = start.elapsed();
        if !in_library || !window.is_visible() || cx.reduce_motion() || elapsed >= DURATION {
            self.active = None;
            return None;
        }
        let t = elapsed.as_secs_f32() / DURATION.as_secs_f32();
        let bounds = source.bounds;
        let width = bounds.size.width.as_f32();
        let height = bounds.size.height.as_f32();
        let cell_w = width / COLS as f32;
        let cell_h = height / ROWS as f32;
        let mut overlay = div().absolute().left(bounds.origin.x).top(bounds.origin.y)
            .w(bounds.size.width).h(bounds.size.height);
        for row in 0..ROWS {
            for col in 0..COLS {
                let (dx, dy, alpha, scale) = fragment(row, col, t);
                let left = col as f32 * cell_w;
                let top = row as f32 * cell_h;
                let inset_x = cell_w * (1. - scale) * 0.5;
                let inset_y = cell_h * (1. - scale) * 0.5;
                overlay = overlay.child(
                    div().absolute().overflow_hidden().opacity(alpha)
                        .left(px(left + dx + inset_x)).top(px(top + dy + inset_y))
                        .w(px(cell_w * scale)).h(px(cell_h * scale))
                        .child(source.artwork.render(width, height, cx)
                            .absolute().left(px(-left - inset_x)).top(px(-top - inset_y))),
                );
            }
        }
        window.request_animation_frame();
        Some(overlay.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn fragments_start_in_their_source_cells_and_completely_disappear() {
        for r in 0..ROWS {
            for c in 0..COLS {
                assert_eq!(fragment(r, c, 0.), (0., 0., 1., 1.));
                let (_, y, alpha, scale) = fragment(r, c, 1.);
                assert!(y < 0.);
                assert_eq!(alpha, 0.);
                assert!(scale < 1.);
            }
        }
        assert!(fragment(0, 0, 0.12).1 < 0.);
        assert_eq!(fragment(0, COLS - 1, 0.12).1, 0.);
    }

    #[::core::prelude::v1::test]
    fn only_the_same_profile_can_arm_captured_artwork() {
        let mut dust = RemovalDust::default();
        for (id, reduced, expected) in [("other", false, false), ("test", true, false), ("test", false, true)] {
            *dust.header.borrow_mut() = Some(Snapshot {
                id: "test".into(), bounds: Bounds::default(), artwork: GameArtwork::Initial('T'),
            });
            dust.start(id, reduced);
            assert_eq!(dust.active.is_some(), expected);
            assert!(dust.header.borrow().is_none());
        }
    }
}
