//! Navigation motion is keyed to actual route changes so live device reads do not restart it.

use super::*;
use std::time::Instant;

use super::motion_rows::Rows;
use super::plugins_page::{MarketplaceTab, Plugin};
use super::route_motion::{ease_out, Pose, Turn};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Detail {
    Root,
    Device(String),
    Profile(String),
    Plugin(Plugin),
    Studio,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Route {
    pub(super) page: Page,
    pub(super) detail: Detail,
    tab: Option<DeviceTab>,
    keyboard: bool,
    pub(super) market: MarketplaceTab,
}

impl Route {
    pub(super) fn of(view: &AppView) -> Self {
        let detail = match view.page {
            Page::Overview => view.devices.open.clone().map(Detail::Device),
            Page::Games => view.profile_editor.clone().map(Detail::Profile),
            Page::Plugins if view.theme_studio.is_some() => Some(Detail::Studio),
            Page::Plugins => view.plugin_open.map(Detail::Plugin),
            _ => None,
        }
        .unwrap_or(Detail::Root);
        let has_tabs = matches!(detail, Detail::Device(_) | Detail::Profile(_));
        let keyboard = has_tabs
            && view
                .devices
                .tiles
                .get(view.devices.selected)
                .is_some_and(|t| t.keyboard);
        let market = if view.page == Page::Plugins {
            view.marketplace_tab
        } else {
            MarketplaceTab::Plugins
        };
        Self {
            page: view.page,
            detail,
            tab: has_tabs.then_some(view.devices.tab),
            keyboard,
            market,
        }
    }

    pub(super) fn tab(&self) -> DeviceTab {
        self.tab.unwrap_or_default()
    }

    fn transition(&self, old: &Self) -> (Turn, f32) {
        let (turn, forward) = if self.page != old.page {
            (Turn::Page, order(self.page) >= order(old.page))
        } else if self.detail != old.detail {
            (Turn::Stage, !matches!(self.detail, Detail::Root))
        } else if self.tab != old.tab {
            (
                Turn::Tab,
                tab_index(self.tab(), self.keyboard) >= tab_index(old.tab(), old.keyboard),
            )
        } else {
            (Turn::Tab, self.market == MarketplaceTab::Themes)
        };
        (turn, if forward { 1. } else { -1. })
    }
}

fn tab_index(tab: DeviceTab, keyboard: bool) -> u8 {
    match tab {
        DeviceTab::Overview => 0,
        DeviceTab::Performance => 1,
        DeviceTab::Actuation => 2,
        DeviceTab::Keys => 3,
        DeviceTab::Lighting if keyboard => 4,
        DeviceTab::Buttons => 5,
        DeviceTab::Lighting => 6,
        DeviceTab::Receiver => 7,
        DeviceTab::Advanced => 8,
        DeviceTab::Profiles => 9,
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
        self.from + (self.to - self.from) * ease_out(t / 0.15)
    }
}

#[derive(Default)]
pub(super) struct ShellMotion {
    hover: std::collections::HashMap<&'static str, Tint>,
    route: Option<Route>,
    transition: Option<(Turn, f32, Instant, Option<Route>)>,
    last_page_switch: Option<Instant>,
    pub(super) rail: super::sidebar_motion::RailMotion,
    rows: Option<Rows>,
    stationary: std::cell::Cell<bool>,
    pub(super) departing_studio: Option<super::theme_studio::ThemeStudio>,
}

pub(super) struct Frame {
    pub(super) outgoing: Option<(Route, Pose)>,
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

    pub(super) fn select(&mut self, from: Page, to: Page, openness: f32) {
        self.rail.select(from, to, openness);
    }

    pub(super) fn frame(&mut self, route: Route, window: &Window, reduced: bool) -> Frame {
        self.rail.advance(window, reduced);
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
        let frame = self.navigate(
            route,
            now,
            reduced || !window.is_visible(),
            window.last_input_was_keyboard(),
        );
        if !frame
            .outgoing
            .as_ref()
            .is_some_and(|(old, _)| matches!(old.detail, Detail::Studio))
        {
            self.departing_studio = None;
        }
        if self.rows.is_some() {
            window.request_animation_frame();
        }
        frame
    }

    fn navigate(&mut self, route: Route, now: Instant, immediate: bool, keyboard: bool) -> Frame {
        if self.route.as_ref() != Some(&route) {
            if let Some(old) = self.route.replace(route.clone()) {
                let (turn, direction) = route.transition(&old);
                let rapid = turn == Turn::Page
                    && self
                        .last_page_switch
                        .is_some_and(|at| now.duration_since(at) < Duration::from_millis(250));
                if turn == Turn::Page {
                    self.last_page_switch = Some(now);
                }
                self.transition =
                    (!rapid && !immediate).then_some((turn, direction, now, Some(old)));
            }
        }
        self.rows = None;
        let Some((turn, direction, started, old)) = &mut self.transition else {
            return Frame { outgoing: None };
        };
        let elapsed = now.duration_since(*started).as_secs_f32();
        if immediate || elapsed >= turn.duration() {
            self.transition = None;
            return Frame { outgoing: None };
        }
        // GPUI redraws on mouse→keyboard modality before resolving the key.
        // Drop the old interactive tree from that redraw, including its tab
        // stops and text inputs. Keep all incoming row and rail animations.
        if keyboard {
            old.take();
        }
        self.rows = Some(Rows::new(*turn, *direction, elapsed));
        Frame {
            outgoing: old.as_ref().and_then(|route| {
                turn.departing(elapsed, *direction)
                    .map(|p| (route.clone(), p))
            }),
        }
    }

    pub(super) fn at_rest<T>(&self, paint: impl FnOnce() -> T) -> T {
        self.stationary.set(true);
        let result = paint();
        self.stationary.set(false);
        result
    }

    pub(super) fn row(&self, child: impl IntoElement) -> AnyElement {
        match self.visible_rows() {
            Some(rows) => rows.wrap(child),
            None => child.into_any_element(),
        }
    }

    pub(super) fn decoration(&self, child: impl IntoElement) -> AnyElement {
        match self.visible_rows() {
            Some(rows) => rows.decoration(child),
            None => child.into_any_element(),
        }
    }

    // Headers and tab strips keep their layout and stay on screen when a
    // segment changes. Only the content below them participates in the turn.
    pub(super) fn anchor(&self, child: impl IntoElement) -> AnyElement {
        if self.rows.as_ref().is_some_and(|r| r.turn == Turn::Tab) {
            if self.stationary.get() {
                return super::motion_rows::hidden(child);
            }
            return child.into_any_element();
        }
        self.row(child)
    }

    pub(super) fn visible_rows(&self) -> Option<Rows> {
        if self.stationary.get() {
            None
        } else {
            self.rows.clone()
        }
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

#[cfg(test)]
mod route_tests {
    use super::*;

    fn root(page: Page) -> Route {
        Route {
            page,
            detail: Detail::Root,
            tab: None,
            keyboard: false,
            market: MarketplaceTab::Plugins,
        }
    }

    #[::core::prelude::v1::test]
    fn rapid_section_switches_land_immediately_and_reset_the_previous_cascade() {
        let mut motion = ShellMotion::default();
        let time = Instant::now();
        let ms = |n| time + Duration::from_millis(n);
        assert!(motion
            .navigate(root(Page::Overview), ms(0), false, false)
            .outgoing
            .is_none());
        assert!(motion
            .navigate(root(Page::Games), ms(50), false, false)
            .outgoing
            .is_some());
        assert!(motion
            .navigate(root(Page::UsbMap), ms(299), false, false)
            .outgoing
            .is_none());
        assert!(motion.visible_rows().is_none());
        assert!(motion
            .navigate(root(Page::Settings), ms(549), false, false)
            .outgoing
            .is_some());
        assert!(motion
            .navigate(root(Page::Settings), ms(600), true, false)
            .outgoing
            .is_none());
        assert!(motion.visible_rows().is_none());
        assert!(motion
            .navigate(root(Page::Settings), ms(605), false, false)
            .outgoing
            .is_none());
        assert!(motion.visible_rows().is_none());
    }

    #[::core::prelude::v1::test]
    fn keyboard_input_retires_departing_controls_before_tab_traversal() {
        let mut motion = ShellMotion::default();
        let time = Instant::now();
        let ms = |n| time + Duration::from_millis(n);
        motion.navigate(root(Page::Games), ms(0), false, false);
        assert!(motion
            .navigate(root(Page::Settings), ms(1), false, false)
            .outgoing
            .is_some());
        assert!(motion
            .navigate(root(Page::Settings), ms(15), false, true)
            .outgoing
            .is_none());
        assert!(motion.visible_rows().is_some());
        assert!(motion
            .navigate(root(Page::Settings), ms(20), false, false)
            .outgoing
            .is_none());
    }

    #[::core::prelude::v1::test]
    fn detail_and_tab_changes_keep_the_previous_route_and_reverse_the_correct_axis() {
        let mut motion = ShellMotion::default();
        let time = Instant::now();
        let ms = |n| time + Duration::from_millis(n);
        let library = root(Page::Games);
        let details = Route {
            detail: Detail::Profile("demo".into()),
            tab: Some(DeviceTab::Performance),
            ..library.clone()
        };
        let buttons = Route {
            tab: Some(DeviceTab::Buttons),
            ..details.clone()
        };
        motion.navigate(library.clone(), ms(0), false, false);
        motion.navigate(details.clone(), ms(20), false, false);
        let (old, pose) = motion
            .navigate(details.clone(), ms(90), false, false)
            .outgoing
            .unwrap();
        assert!(old == library && pose.y < 0. && pose.x == 0.);
        motion.navigate(buttons.clone(), ms(400), false, false);
        motion.navigate(details.clone(), ms(800), false, false);
        let (old, pose) = motion
            .navigate(details.clone(), ms(850), false, false)
            .outgoing
            .unwrap();
        assert!(old == buttons && pose.x > 0. && pose.y == 0.);
        motion.navigate(library.clone(), ms(1200), false, false);
        let (old, pose) = motion
            .navigate(library, ms(1270), false, false)
            .outgoing
            .unwrap();
        assert!(old == details && pose.y > 0. && pose.x == 0.);
    }
}
