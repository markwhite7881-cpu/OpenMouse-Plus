//! The panel for adding a custom profile: what is open right now, with icons,
//! kept up to date while it shows. Browsing for a file is the fallback.

use super::*;
use crate::games::running_apps::{self, RunningApp};

/// How often the list is read again while the panel is open.
const REFRESH: Duration = Duration::from_secs(2);

pub(super) struct AppPicker {
    /// `None` until the first read lands.
    apps: Option<Vec<RunningApp>>,
    /// Tells a reopened panel's refresh loop from an earlier one.
    round: u64,
    refresh: Option<Task<()>>,
    scroll: ScrollHandle,
    motion: transient::SurfaceMotion,
}

impl AppPicker {
    fn active(&self) -> bool {
        !matches!(self.motion, transient::SurfaceMotion::Leaving { .. })
    }
}

impl AppView {
    fn begin_app_picker(&mut self, apps: Option<Vec<RunningApp>>, cx: &mut Context<Self>) -> u64 {
        self.picker_round += 1;
        let round = self.picker_round;
        self.app_picker = Some(AppPicker {
            apps, round, refresh: None, scroll: ScrollHandle::new(),
            motion: transient::SurfaceMotion::enter(std::time::Instant::now(), cx.reduce_motion()),
        });
        cx.notify();
        round
    }

    #[cfg(test)]
    pub(super) fn open_fixture_picker(&mut self, cx: &mut Context<Self>) {
        self.begin_app_picker(Some(Vec::new()), cx);
    }

    pub(super) fn open_app_picker(&mut self, cx: &mut Context<Self>) {
        if self.app_picker.as_ref().is_some_and(AppPicker::active) { return; }
        let round = self.begin_app_picker(None, cx);
        let refresh = cx.spawn(async move |view, cx| loop {
            let apps = cx.background_executor().spawn(async { running_apps::list() }).await;
            let open = view.update(cx, |view: &mut Self, cx| {
                let Some(picker) = view.app_picker.as_mut().filter(|p| p.round == round && p.active()) else {
                    return false;
                };
                if picker.apps.as_ref() != Some(&apps) {
                    picker.apps = Some(apps);
                    cx.notify();
                }
                true
            });
            if !matches!(open, Ok(true)) {
                return;
            }
            cx.background_executor().timer(REFRESH).await;
        });
        if let Some(picker) = &mut self.app_picker {
            picker.refresh = Some(refresh);
        }
    }

    pub(super) fn close_app_picker(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(picker) = &mut self.app_picker else { return false };
        if !picker.active() { return false; }
        drop(picker.refresh.take());
        if cx.reduce_motion() {
            self.app_picker = None;
        } else {
            picker.motion.leave(std::time::Instant::now());
        }
        cx.notify();
        true
    }

    /// A stale keyboard or pointer activation must never choose for a newly opened panel.
    fn close_picker_round(&mut self, round: u64, cx: &mut Context<Self>) -> bool {
        self.app_picker.as_ref().is_some_and(|p| p.round == round) && self.close_app_picker(cx)
    }

    /// The listed game or app a program already belongs to.
    fn listed_as(&self, app: &RunningApp) -> bool {
        matches!(
            crate::games::custom::entry_for(&app.path, &self.games, cfg!(windows)),
            Err(crate::games::custom::AddError::AlreadyListed(_))
        )
    }

    fn render_app_row(&self, index: usize, app: &RunningApp, round: Option<u64>, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let icon = div().size(px(36.)).flex_none().flex().items_center().justify_center()
            .rounded(px(8.)).bg(Hsla { a: 0.06, ..fg }).child(match &app.icon {
                Some(path) => img(path.clone()).size(px(25.)).object_fit(ObjectFit::Contain).into_any_element(),
                None => Icon::new(IconName::AppWindow).size(px(18.)).text_color(muted).into_any_element(),
            });
        let row = h_flex()
            .gap_3()
            .items_center()
            .px_3()
            .py_2p5()
            .flex_none()
            .when(index > 0, |row| row.border_t_1().border_color(cx.theme().border))
            .child(icon)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(app.name.clone()))
                    .children(
                        (!app.title.is_empty())
                            .then(|| div().text_xs().text_color(muted).truncate().child(app.title.clone())),
                    ),
            )
            .children(self.listed_as(app).then(|| div().text_xs().text_color(muted).child(crate::i18n::text("In library"))))
            .child(Icon::new(IconName::ChevronRight).size(px(15.)).text_color(muted));
        let Some(round) = round else { return row.into_any_element() };
        let picked = app.clone();
        row.id(("running-app", index))
            .cursor_pointer()
            .hover(move |row| row.bg(Hsla { a: 0.08, ..fg }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.close_picker_round(round, cx) {
                    this.add_custom_game(&picked.path, Some(&picked.name), cx);
                }
            }))
            .into_any_element()
    }

    pub(super) fn render_app_picker(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.app_picker.as_mut()?;
        let Some(pose) = picker.motion.frame(std::time::Instant::now(), cx.reduce_motion(), window) else {
            self.app_picker = None;
            return None;
        };
        let picker = self.app_picker.as_ref()?;
        let active_round = picker.active().then_some(picker.round);
        let muted = cx.theme().muted_foreground;
        let note = |text: &'static str| div().p_4().text_sm().text_color(muted).child(crate::i18n::text(text));
        let list_height = (window.viewport_size().height.as_f32() - 260.).clamp(64., 420.);
        let list = div().flex().flex_col().flex_none();
        let list = match &picker.apps {
            None => list.child(note("Looking for open applications…")),
            Some(apps) if apps.is_empty() => list.child(note(
                "No open apps found. Start the one you want and it will appear here, or browse for it.",
            )),
            Some(apps) => {
                list.children(apps.iter().enumerate().map(|(i, app)| self.render_app_row(i, app, active_round, cx)))
            }
        };
        let list = if active_round.is_some() {
            div().id("running-apps").max_h(px(list_height)).overflow_y_scroll().track_scroll(&picker.scroll)
                .child(list).into_any_element()
        } else {
            // Keep the last visible rows in place without a scrolling hitbox.
            div().max_h(px(list_height)).overflow_hidden().child(list.relative().top(picker.scroll.offset().y))
                .into_any_element()
        };
        let footer = h_flex()
            .gap_2()
            .justify_between()
            .px_5()
            .py_3()
            .border_t_1().border_color(cx.theme().border);
        let footer = footer
            .child(Button::new("picker-browse")
                .ghost().icon(IconName::FolderOpen).label(crate::i18n::text("Browse files…")).tab_stop(active_round.is_some())
                .when_some(active_round, |button, round| button.on_click(cx.listener(move |this, _, _, cx| {
                    if this.close_picker_round(round, cx) { this.choose_custom_game(cx); }
                }))))
            .child(Button::new("picker-cancel")
                .label(crate::i18n::text("Cancel")).tab_stop(active_round.is_some())
                .when_some(active_round, |button, round| button.on_click(cx.listener(move |this, _, _, cx| {
                    this.close_picker_round(round, cx);
                }))));
        Some(
            div()
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(Hsla { h: 0.0, s: 0.0, l: 0.0, a: 0.55 * pose.alpha })
                .child(
                    div()
                        .relative().top(px(pose.y)).opacity(pose.alpha)
                        .w(px(500.))
                        .max_w_full()
                        .mx_4()
                        .flex()
                        .flex_col()
                        .rounded(px(15.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(Hsla { a: 1.0, ..cx.theme().sidebar })
                        .shadow_lg()
                        .text_color(cx.theme().foreground)
                        .child(
                            h_flex().p_5().gap_3()
                                .child(
                                    div().size(px(42.)).flex_none().flex().items_center().justify_center()
                                        .rounded(px(11.)).bg(Hsla { a: 0.06, ..cx.theme().foreground })
                                        .child(Icon::new(IconName::AppWindow).size(px(22.)).text_color(muted)),
                                )
                                .child(
                                    div().flex().flex_col().gap_0p5()
                                        .child(div().text_size(px(21.)).font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("Add a game or app")))
                                        .child(div().text_sm().text_color(muted).child(crate::i18n::text("Select an open application to edit its profile."))),
                                ),
                        )
                        .child(
                            div().mx_5().mb_4().rounded(px(9.)).overflow_hidden()
                                .border_1().border_color(cx.theme().border).child(list),
                        )
                        .child(footer),
                )
                .when(active_round.is_none(), |overlay| overlay.child(div().absolute().inset_0().occlude()))
                .into_any_element(),
        )
    }
}
