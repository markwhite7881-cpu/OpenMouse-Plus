//! Navigation motion is keyed to actual route changes so live device reads do not restart it.

use super::*;
use std::time::Instant;

const SETTLE: f32 = 0.48;
const FADE: f32 = 0.20;
const LEAVE: f32 = 0.09;

fn spring(seconds: f32, stiffness: f32, damping: f32) -> f32 {
    let decay = damping / 2.;
    let frequency = (stiffness - decay * decay).sqrt();
    1. - (-decay * seconds).exp()
        * ((frequency * seconds).cos() + decay / frequency * (frequency * seconds).sin())
}

fn ease_out(seconds: f32, duration: f32) -> f32 {
    1. - (1. - (seconds / duration).clamp(0., 1.)).powi(3)
}

fn nav_top(page: Page, collapsed: bool) -> Option<f32> {
    let header = if collapsed { 14. } else { 32. };
    let (index, groups) = match page {
        Page::Overview => (0., 1.),
        Page::Games => (1., 1.),
        Page::UsbMap => (2., 2.),
        Page::Supported => (3., 2.),
        Page::Plugins => (4., 2.),
        _ => return None,
    };
    Some(index * 42. + groups * header)
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Route {
    page: Page,
    detail: Option<String>,
    tab: Option<DeviceTab>,
    depth: u8,
}

impl Route {
    pub(super) fn of(view: &AppView) -> Self {
        let (detail, depth) = match view.page {
            Page::Overview => (
                view.devices.open.clone(),
                u8::from(view.devices.open.is_some()),
            ),
            Page::Games => (
                view.profile_editor.clone(),
                u8::from(view.profile_editor.is_some()),
            ),
            Page::Plugins => {
                let detail = if view.theme_studio.is_some() {
                    Some("studio")
                } else if view.plugin_open == Some(plugins_page::Plugin::Obs) {
                    Some("obs")
                } else if view.plugin_open.is_some() {
                    Some("discord")
                } else if view.marketplace_tab == plugins_page::MarketplaceTab::Themes {
                    Some("themes")
                } else {
                    None
                };
                (detail.map(str::to_owned), u8::from(view.theme_studio.is_some() || view.plugin_open.is_some()))
            }
            _ => (None, 0),
        };
        let tab = (depth > 0 && matches!(view.page, Page::Overview | Page::Games))
            .then_some(view.devices.tab);
        Self {
            page: view.page,
            detail,
            tab,
            depth,
        }
    }
}

struct Slide {
    from: f32,
    to: f32,
    at: Instant,
    collapsed: bool,
}

impl Slide {
    fn position(&self, now: Instant) -> f32 {
        let t = now.duration_since(self.at).as_secs_f32();
        if t >= SETTLE {
            self.to
        } else {
            self.from + (self.to - self.from) * spring(t, 330., 30.)
        }
    }
}

struct Tint {
    from: f32,
    to: f32,
    at: Instant,
}

impl Tint {
    fn opacity(&self, now: Instant) -> f32 {
        let t = now.duration_since(self.at).as_secs_f32();
        self.from + (self.to - self.from) * ease_out(t, 0.15)
    }
}

#[derive(Default)]
pub(super) struct ShellMotion {
    hover: std::collections::HashMap<&'static str, Tint>,
    route: Option<Route>,
    started: Option<Instant>,
    old_page: Option<Page>,
    direction: f32,
    slide: Option<Slide>,
    elapsed: Option<f32>,
    stationary: std::cell::Cell<bool>,
}

pub(super) struct Frame {
    pub(super) offset: f32,
    pub(super) opacity: f32,
    pub(super) outgoing: Option<(Page, f32, f32)>,
}

impl ShellMotion {
    pub(super) fn hover(&mut self, id: &'static str, inside: bool, reduced: bool) {
        let now = Instant::now();
        let target = if inside { 1.0 } else { 0.0 };
        let start = if reduced {
            target
        } else {
            self.hover.get(id).map_or(0., |t| t.opacity(now))
        };
        self.hover.insert(
            id,
            Tint {
                from: start,
                to: target,
                at: now,
            },
        );
    }

    pub(super) fn hover_alpha(&self, id: &'static str) -> f32 {
        self.hover.get(id).map_or(0., |t| t.opacity(Instant::now())) * 0.06
    }

    pub(super) fn select(&mut self, from: Page, to: Page, collapsed: bool) {
        if from == to {
            return;
        }
        let now = Instant::now();
        self.slide = nav_top(from, collapsed)
            .zip(nav_top(to, collapsed))
            .map(|(start, end)| {
                let start = self
                    .slide
                    .as_ref()
                    .filter(|s| s.collapsed == collapsed)
                    .map_or(start, |s| s.position(now));
                Slide {
                    from: start,
                    to: end,
                    at: now,
                    collapsed,
                }
            });
    }

    pub(super) fn frame(&mut self, route: Route, window: &Window, reduced: bool) -> Frame {
        let now = Instant::now();
        self.hover
            .retain(|_, tint| tint.to > 0. || now.duration_since(tint.at).as_secs_f32() < 0.15);
        if !reduced
            && self
                .hover
                .values()
                .any(|t| t.from != t.to && now.duration_since(t.at).as_secs_f32() < 0.15)
        {
            window.request_animation_frame();
        }
        if self.route.as_ref() != Some(&route) {
            if let Some(old) = &self.route {
                self.direction = if route.page == old.page {
                    if route.depth < old.depth {
                        -1.
                    } else {
                        1.
                    }
                } else if order(route.page) < order(old.page) {
                    -1.
                } else {
                    1.
                };
                self.old_page = (old.page != route.page && old.depth == 0).then_some(old.page);
                self.started = Some(now);
            }
            self.route = Some(route);
        }
        if reduced {
            self.started = None;
            self.slide = None;
        }
        self.elapsed = self
            .started
            .map(|at| now.duration_since(at).as_secs_f32())
            .filter(|t| *t < SETTLE + 0.12);
        if self.elapsed.is_none() {
            self.old_page = None;
            self.started = None;
        }
        let Some(t) = self.elapsed else {
            return Frame {
                offset: 0.,
                opacity: 1.,
                outgoing: None,
            };
        };
        window.request_animation_frame();
        let outgoing = self.old_page.filter(|_| t < LEAVE).map(|p| {
            (
                p,
                -12. * self.direction * (t / LEAVE).powi(3),
                1. - ease_out(t, LEAVE),
            )
        });
        Frame {
            offset: self.direction * 14. * (1. - spring(t, 300., 28.)),
            opacity: ease_out(t, FADE),
            outgoing,
        }
    }

    /// Paint the departing page at rest while the destination enters.
    pub(super) fn at_rest<T>(&self, paint: impl FnOnce() -> T) -> T {
        let previous = self.stationary.replace(true);
        let result = paint();
        self.stationary.set(previous);
        result
    }

    /// Stagger visible sections without restarting when a control changes.
    pub(super) fn reveal(&self, row: Div, order: usize) -> Div {
        let Some(t) = self.elapsed.filter(|_| !self.stationary.get()) else { return row };
        let t = (t - order.min(10) as f32 * 0.012).max(0.);
        row.relative()
            .top(px(self.direction * 6. * (1. - spring(t, 400., 34.))))
            .opacity(ease_out(t, FADE))
    }
}

fn order(page: Page) -> usize {
    match page {
        Page::Overview => 0,
        Page::Games => 1,
        Page::UsbMap => 2,
        Page::Supported => 3,
        Page::Plugins => 4,
        Page::Settings => 5,
        Page::Updates => 6,
        Page::About => 7,
    }
}

impl AppView {
    pub(super) fn nav_selection(&self, cx: &App) -> Option<Div> {
        let end = nav_top(self.page, self.sidebar_collapsed)?;
        let top = self
            .motion
            .slide
            .as_ref()
            .filter(|slide| slide.collapsed == self.sidebar_collapsed && slide.to == end)
            .map_or(end, |slide| slide.position(Instant::now()));
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(top))
                .h(px(42.))
                .rounded(px(8.))
                .bg(Hsla {
                    a: 0.10,
                    ..cx.theme().foreground
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn spring_starts_at_rest_and_sets_down_on_the_next_row() {
        for (k, d) in [(330., 30.), (300., 28.), (400., 34.)] {
            assert!(spring(0., k, d).abs() < 0.00001);
            assert!((spring(SETTLE, k, d) - 1.).abs() < 0.002);
        }
        assert_eq!(ease_out(0., FADE), 0.);
        assert_eq!(ease_out(1., FADE), 1.);
    }

    #[::core::prelude::v1::test]
    fn navigation_layout_accounts_for_each_section_and_collapsed_width() {
        assert_eq!(nav_top(Page::Overview, false), Some(32.));
        assert_eq!(nav_top(Page::UsbMap, false), Some(148.));
        assert_eq!(nav_top(Page::Plugins, true), Some(196.));
        assert_eq!(nav_top(Page::Settings, false), None);
    }
}

pub(super) fn appear(view: Div, id: ElementId, millis: u64, rise: f32, cx: &App) -> AnyElement {
    if cx.reduce_motion() {
        return view.into_any_element();
    }
    view.relative()
        .with_animation(
            id,
            Animation::new(Duration::from_millis(millis))
                .with_easing(gpui_kit::base::animation::ease_out_cubic),
            move |view, progress| view.opacity(progress).top(px((1. - progress) * rise)),
        )
        .into_any_element()
}
