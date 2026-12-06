//! Optional integrations: a tile for each, and its own page of settings.

use crate::app::widgets::ui_text;
use super::*;
use super::settings_page::{page_heading, settings_card, settings_divider, ROW_INDENT};

const SITE_URL: &str = "https://openmouse.app";
/// Stands in for a game in the preview while none is running.
const SAMPLE_GAME: &str = "Counter-Strike 2";

fn verified(cx: &App) -> Div {
    let accent = cx.theme().primary;
    h_flex()
        .flex_none()
        .gap_1()
        .items_center()
        .px_2()
        .py_0p5()
        .rounded_md()
        .bg(Hsla { a: 0.08, ..accent })
        .child(Icon::new(IconName::BadgeCheck).size(px(12.)).text_color(accent))
        .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(cx.theme().foreground).child(crate::i18n::text("Verified by OpenMouse")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Plugin {
    Obs,
    Discord,
}

impl Plugin {
    const ALL: [Plugin; 2] = [Plugin::Obs, Plugin::Discord];

    fn name(self) -> &'static str {
        match self {
            Plugin::Obs => "OBS overlay",
            Plugin::Discord => "Discord Rich Presence",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Plugin::Obs => "Show the mouse you're using on stream, with its DPI, polling rate and battery.",
            Plugin::Discord => "Show your mouse and current game in your Discord status.",
        }
    }

    fn mark(self, cx: &App) -> Div {
        let accent = cx.theme().primary;
        let glyph = match self {
            Plugin::Obs => Icon::new(IconName::MonitorPlay).size(px(22.)).text_color(accent).into_any_element(),
            Plugin::Discord => img(super::chrome::themed_discord(accent)).w(px(24.)).h(px(18.)).into_any_element(),
        };
        div()
            .size(px(38.))
            .flex_none()
            .rounded_lg()
            .bg(Hsla { a: 0.09, ..accent })
            .flex()
            .items_center()
            .justify_center()
            .child(glyph)
    }
}

impl AppView {
    pub(super) fn render_plugins(&self, route: &motion::Route, cx: &mut Context<Self>) -> AnyElement {
        let (body, max_width) = if let motion::Detail::Plugin(plugin) = route.detail {
            (self.render_plugin(plugin, cx), 920.)
        } else {
            let heading = page_heading("Plugins", "Configure OBS and Discord integrations.", cx);
            let home = div()
                .child(self.motion.anchor(heading))
                .child(self.render_plugin_tiles(cx));
            (home, 1180.)
        };
        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(body.w_full().max_w(px(max_width)).p(px(PAGE_PAD)).flex().flex_col().gap_5())
            .into_any_element()
    }

    fn plugin_state(&self, plugin: Plugin, cx: &App) -> Div {
        let (on, working) = match plugin {
            Plugin::Obs => (self.settings.obs_overlay, self.obs.is_running()),
            Plugin::Discord => (self.settings.discord_presence, self.presence.is_connected()),
        };
        let (text, colour) = match (on, working, plugin) {
            (false, ..) => ("Off", cx.theme().muted_foreground),
            (true, true, Plugin::Obs) => ("Running", cx.theme().primary),
            (true, true, Plugin::Discord) => ("Connected", cx.theme().primary),
            (true, false, Plugin::Obs) => ("Couldn't start", cx.theme().danger),
            (true, false, Plugin::Discord) => ("Waiting for Discord", cx.theme().muted_foreground),
        };
        h_flex()
            .gap_2()
            .items_center()
            .child(div().size(px(7.)).rounded_full().bg(colour))
            .child(div().text_xs().text_color(colour).child(ui_text(text)))
    }

    fn render_plugin_banner(&self, plugin: Plugin, cx: &App) -> Div {
        let bg = cx.theme().background;
        let card = cx.theme().group_box;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().primary;
        let border = cx.theme().border;

        let inner = match plugin {
            Plugin::Obs => h_flex()
                .gap_3()
                .items_center()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(card)
                .border_1()
                .border_color(Hsla { a: 0.45, ..accent })
                .child(plugin.mark(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child("Superlight 2"),
                        )
                        .child(
                            h_flex()
                                .gap_1p5()
                                .items_center()
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(Hsla { a: 0.16, ..accent })
                                        .text_xs()
                                        .text_color(accent)
                                        .child("800 DPI"),
                                )
                                .child(div().text_xs().text_color(muted).child(crate::i18n::text("1000 Hz · 84%"))),
                        ),
                ),
            Plugin::Discord => h_flex()
                .gap_3()
                .items_center()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(card)
                .border_1()
                .border_color(Hsla { a: 0.35, ..border })
                .child(plugin.mark(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(fg)
                                .child("OpenMouse+"),
                        )
                        .child(div().text_xs().text_color(muted).child(SAMPLE_GAME))
                        .child(div().text_xs().text_color(accent).child(crate::i18n::text("800 DPI · 1000 Hz"))),
                ),
        };

        div()
            .w_full()
            .h(px(120.))
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(Hsla { a: 0.35, ..border })
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .p_3()
            .child(inner)
    }

    fn render_plugin_tiles(&self, cx: &mut Context<Self>) -> Div {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().primary;
        let mut tiles = h_flex().flex_wrap().gap_3().items_stretch().max_w(px(900.));
        for plugin in Plugin::ALL {
            let active = match plugin {
                Plugin::Obs => self.settings.obs_overlay && self.obs.is_running(),
                Plugin::Discord => self.settings.discord_presence && self.presence.is_connected(),
            };
            tiles = tiles.child(self.motion.row(
                panel(cx)
                    .id(plugin.name())
                    .min_w(px(280.))
                    .flex_1()
                    .cursor_pointer()
                    .justify_between()
                    .gap_3()
                    .hover(move |tile| tile.border_color(accent))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                h_flex()
                                                    .gap_1p5()
                                                    .items_center()
                                                    .min_w_0()
                                                    .flex_1()
                                                    .child(
                                                        div()
                                                            .text_base()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(fg)
                                                            .truncate()
                                                            .child(ui_text(plugin.name())),
                                                    )
                                                    .child(
                                                        Icon::new(IconName::BadgeCheck)
                                                            .size(px(14.))
                                                            .text_color(accent),
                                                    ),
                                            )
                                            .child(div().text_xs().text_color(muted).child(crate::i18n::text("Built-in"))),
                                    )
                                    .child(div().text_sm().text_color(muted).child(ui_text(plugin.about()))),
                            )
                            .child(self.render_plugin_banner(plugin, cx)),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(self.plugin_state(plugin, cx))
                            .child(
                                Button::new(SharedString::from(format!("configure-plugin-{}", plugin.name())))
                                    .compact()
                                    .when(active, |b| b.primary())
                                    .label(crate::i18n::text("Configure"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.plugin_open = Some(plugin);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.plugin_open = Some(plugin);
                        cx.notify();
                    }))),
            );
        }
        tiles
    }

    fn render_plugin(&self, plugin: Plugin, cx: &mut Context<Self>) -> Div {
        let top = h_flex()
            .justify_between()
            .child(
                Button::new("plugin-back")
                    .ghost()
                    .compact()
                    .icon(IconName::ArrowLeft)
                    .label(crate::i18n::text("Plugins"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.plugin_open = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("plugin-site")
                    .ghost()
                    .compact()
                    .icon(IconName::Globe)
                    .label("openmouse.app")
                    .on_click(cx.listener(|_, _, _, cx| cx.open_url(SITE_URL))),
            );
        let title = h_flex()
            .gap_3()
            .items_center()
            .flex_wrap()
            .child(plugin.mark(cx))
            .child(page_heading(plugin.name(), plugin.about(), cx).flex_1())
            .child(verified(cx));
        let card = settings_card(cx);
        let card = match plugin {
            Plugin::Obs => self.render_obs_plugin(card, cx),
            Plugin::Discord => self.render_discord_plugin(card, cx),
        };
        div().child(self.motion.row(top)).child(self.motion.row(title)).child(self.motion.row(card))
    }

    fn render_discord_plugin(&self, mut card: Div, cx: &mut Context<Self>) -> Div {
        card = card.child(self.render_switch_row(
            "discord-switch",
            IconName::MessageCircle,
            "Enable",
            "Needs Discord running. Stays on, and connects the next time Discord starts.",
            self.settings.discord_presence,
            cx,
        ));
        if self.settings.discord_presence {
            card = card
                .child(settings_divider(cx))
                .child(self.render_switch_row(
                    "discord-device",
                    IconName::Mouse,
                    "Connected mouse",
                    "Your mouse's name, e.g. PRO X SUPERLIGHT 2c.",
                    self.settings.discord_show_device,
                    cx,
                ))
                .child(self.render_switch_row(
                    "discord-game",
                    IconName::Gamepad2,
                    "Current game",
                    "\"Playing …\" while a game from your library is running.",
                    self.settings.discord_show_game,
                    cx,
                ))
                .child(self.render_switch_row(
                    "discord-stats",
                    IconName::Gauge,
                    "Live stats",
                    "Your mouse's current DPI and polling rate.",
                    self.settings.discord_show_stats,
                    cx,
                ))
                .child(settings_divider(cx))
                .child(self.discord_preview(cx))
                .child(div().pl(px(ROW_INDENT)).child(self.plugin_state(Plugin::Discord, cx)));
        }
        card
    }

    /// The status as Discord lays it out.
    fn discord_preview(&self, cx: &App) -> Div {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let sample = self.settings.discord_show_game && !self.games.iter().any(|g| g.running);
        let (details, state) = self.presence_text_with(sample.then_some(SAMPLE_GAME));
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .p_3()
            .rounded_lg()
            .bg(Hsla { a: 0.06, ..fg })
            .child(div().text_xs().text_color(muted).child(crate::i18n::text("PLAYING A GAME")))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(fg).child("OpenMouse+"))
            .child(div().text_sm().text_color(fg).child(details))
            .children((!state.is_empty()).then(|| div().text_sm().text_color(fg).child(ui_text(state))))
            .children(sample.then(|| {
                div().pt_1().text_xs().text_color(muted).child(crate::i18n::text("An example game is shown. A running game replaces it."))
            }))
    }
}
