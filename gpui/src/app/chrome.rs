//! The window frame: sidebar, title bar and toast.

use super::*;

/// Release stage label shown in the titlebar badge: every 0.x build is a
/// Beta, 1.0 and later are Public.
pub(super) fn release_stage(version: &str) -> &'static str {
    let major = version
        .trim_start_matches('v')
        .split('.')
        .next()
        .unwrap_or("0")
        .parse::<u64>()
        .unwrap_or(0);
    if major == 0 {
        "Beta"
    } else {
        "Public"
    }
}

/// The community server, the same invite openmouse.app links to.
pub(super) const DISCORD_INVITE_URL: &str = "https://discord.gg/yxC9jzMdw6";

/// The Discord glyph (drawn in the theme colour by `themed_discord`), embedded so
/// there is no file to ship or find at runtime.
pub(super) static DISCORD_SVG: &str = include_str!("../../assets/discord.svg");

/// The Discord glyph drawn in `color`, so it follows the theme like the other
/// sidebar icons instead of being a fixed brand blue. One image per colour.
pub(super) fn themed_discord(color: Hsla) -> std::sync::Arc<Image> {
    static CACHE: std::sync::Mutex<Vec<(u32, std::sync::Arc<Image>)>> =
        std::sync::Mutex::new(Vec::new());
    let rgba: Rgba = color.into();
    let hex = ((rgba.r * 255.0).round() as u32) << 16
        | ((rgba.g * 255.0).round() as u32) << 8
        | (rgba.b * 255.0).round() as u32;
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, image)) = cache.iter().find(|(h, _)| *h == hex) {
        return image.clone();
    }
    let svg = DISCORD_SVG.replace("#5865F2", &format!("#{hex:06X}"));
    let image = std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()));
    cache.push((hex, image.clone()));
    image
}

impl AppView {
    fn nav_row(&self, id: &'static str, page: Page, cx: &mut Context<Self>) -> Stateful<Div> {
        let active = self.page == page;
        let collapsed = self.sidebar_collapsed;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let tile = div()
            .size(px(26.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .bg(if active { fg } else { Hsla { a: 0.07, ..fg } })
            .child(Icon::new(page.icon()).size(px(15.)).text_color(if active {
                Hsla { a: 1.0, ..cx.theme().background }
            } else {
                fg
            }));
        div()
            .id(id)
            .cursor_pointer()
            .flex()
            .items_center()
            .h(px(42.))
            .px(px(7.))
            .gap(px(10.))
            .rounded(px(8.))
            .when(collapsed, |row| {
                row.justify_center().tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(page.label()).build(window, cx)
                })
            })
            .when(!active, |row| {
                row.bg(Hsla {
                    a: self.motion.hover_alpha(id),
                    ..fg
                })
            })
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.motion.hover(id, *inside, cx.reduce_motion());
                cx.notify();
            }))
            .active(move |row| row.bg(Hsla { a: 0.12, ..fg }))
            .child(tile)
            .when(!collapsed, |row| {
                row.child(
                    div()
                        .text_sm()
                        .text_color(if active { fg } else { muted })
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .child(page.label()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                match page {
                    Page::Overview => this.devices.open = None,
                    Page::UsbMap => this.ensure_usb_topology(cx),
                    Page::Games => this.profile_editor = None,
                    Page::Plugins => this.plugin_open = None,
                    _ => {}
                }
                this.set_page(page, cx);
            }))
    }

    fn utility_row(
        &self,
        id: &'static str,
        label: &'static str,
        glyph: AnyElement,
        page: Option<Page>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let active = page == Some(self.page);
        let available = page == Some(Page::Updates) && self.update_available.is_some();
        let collapsed = self.sidebar_collapsed;
        let hint = match page {
            Some(Page::Updates) => self.update_available.as_ref().map_or_else(
                || format!("v{APP_VERSION} · Release notes"),
                |info| format!("Update available · v{}", info.version),
            ),
            Some(Page::About) => "Credits & sponsors".into(),
            None => "Help & Feedback · Join the community server".into(),
            _ => label.into(),
        };
        div()
            .id(id)
            .flex()
            .items_center()
            .h(px(36.))
            .px(px(9.))
            .gap(px(11.))
            .rounded(px(7.))
            .cursor_pointer()
            .when(collapsed, |row| row.justify_center())
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(window, cx)
            })
            .when(active, |row| row.bg(Hsla { a: 0.10, ..fg }))
            .when(!active, |row| {
                row.bg(Hsla {
                    a: self.motion.hover_alpha(id),
                    ..fg
                })
            })
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.motion.hover(id, *inside, cx.reduce_motion());
                cx.notify();
            }))
            .active(move |row| row.bg(Hsla { a: 0.12, ..fg }))
            .child(
                div()
                    .relative()
                    .size(px(22.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph)
                    .when(available && collapsed, |tile| {
                        tile.child(
                            div()
                                .absolute()
                                .right_0()
                                .top_0()
                                .size(px(6.))
                                .rounded_full()
                                .bg(cx.theme().primary),
                        )
                    }),
            )
            .when(!collapsed, |row| {
                row.child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(if active || available { fg } else { muted })
                        .child(label),
                )
                .when(available, |row| {
                    row.child(div().size(px(7.)).rounded_full().bg(cx.theme().primary))
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(page) = page {
                    this.set_page(page, cx);
                    if page == Page::About {
                        this.refresh_credits_once(cx);
                    }
                } else {
                    cx.open_url(DISCORD_INVITE_URL);
                }
            }))
    }

    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let collapsed = self.sidebar_collapsed;
        let muted = cx.theme().muted_foreground;
        let line = cx.theme().border;
        let group = |label: &'static str| {
            div()
                .px_2()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(muted)
                .child(label)
        };
        let mut nav = div().relative().flex().flex_col();
        for (label, entries) in [
            (
                "Workspace",
                &[("nav-overview", Page::Overview), ("nav-games", Page::Games)][..],
            ),
            (
                "Library",
                &[
                    ("nav-usb-map", Page::UsbMap),
                    ("nav-supported", Page::Supported),
                    ("nav-plugins", Page::Plugins),
                ][..],
            ),
        ] {
            nav = nav.child(
                div()
                    .flex_none()
                    .h(px(if collapsed { 14. } else { 32. }))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .when(!collapsed, |header| header.child(group(label)))
                    .when(collapsed && label == "Library", |header| {
                        header
                            .mx_2()
                            .my_0()
                            .justify_center()
                            .child(div().h(px(1.)).bg(line))
                    }),
            );
            for &(id, page) in entries {
                nav = nav.child(self.nav_row(id, page, cx));
            }
        }
        let mut footer = div()
            .flex()
            .flex_col()
            .gap(px(1.))
            .pt_2()
            .border_t_1()
            .border_color(line);
        for (id, label, page) in [
            ("footer-settings", "Settings", Some(Page::Settings)),
            ("footer-updates", "Updates", Some(Page::Updates)),
            ("footer-discord", "Help & Feedback", None),
            ("footer-about", "About", Some(Page::About)),
        ] {
            let icon = match page {
                Some(p) => Icon::new(p.icon())
                    .size(px(16.))
                    .text_color(muted)
                    .into_any_element(),
                None => img(themed_discord(muted))
                    .w(px(17.))
                    .h(px(14.))
                    .into_any_element(),
            };
            footer = footer.child(self.utility_row(id, label, icon, page, cx));
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(if collapsed {
                SIDEBAR_COLLAPSED_W
            } else {
                SIDEBAR_W
            }))
            .h_full()
            .px(px(if collapsed { 8. } else { 12. }))
            .pt_1()
            .pb_3()
            .child(div().relative().children(self.nav_selection(cx)).child(nav))
            .child(div().flex_1())
            .child(footer)
    }

    pub(super) fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hovered = self.badge_hovered;
        let collapsed = self.sidebar_collapsed;
        // The sidebar toggle lives here, just after the window buttons.
        let toggle = Button::new("toggle-sidebar")
            .ghost()
            .compact()
            .icon(IconName::Menu)
            .accessibility_label(if collapsed {
                "Expand sidebar"
            } else {
                "Collapse sidebar"
            })
            .tooltip(if collapsed {
                "Expand sidebar"
            } else {
                "Collapse sidebar"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.sidebar_collapsed = !this.sidebar_collapsed;
                cx.notify();
            }));
        let badge_label = match release_stage(APP_VERSION) {
            "Public" => format!("v{APP_VERSION}"),
            stage => format!("v{APP_VERSION} · {stage}"),
        };
        let fg = cx.theme().foreground;
        let border = cx.theme().border;
        static MARK: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
            std::sync::Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../../assets/logo-mark.svg").to_vec(),
            ))
        });
        let brand = h_flex()
            .id("title-brand")
            .items_center()
            .gap_2()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.badge_hovered = *hovered;
                cx.notify();
            }))
            .child(
                img(MARK.clone())
                    .w(px(15.))
                    .h(px(23.))
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(fg)
                    .text_size(px(15.))
                    .child("OpenMouse"),
            );
        h_flex()
            .items_center()
            .gap_3()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .w(px(if collapsed {
                        SIDEBAR_COLLAPSED_W - 24.
                    } else {
                        SIDEBAR_W - 24.
                    }))
                    .when(collapsed, |row| row.justify_center())
                    .when(!collapsed, |row| row.child(brand))
                    .child(div().occlude().child(toggle)),
            )
            .when(!collapsed && hovered, |row| {
                row.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(badge_label),
                )
            })
    }

    /// The bottom-of-window message, if one is showing.
    pub(super) fn render_toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let accent = if toast.error {
            cx.theme().danger
        } else {
            cx.theme().primary
        };
        Some(
            div()
                .absolute()
                .bottom(px(24.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(motion::appear(
                    div()
                        .max_w(px(560.))
                        .px_4()
                        .py_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(accent)
                        .bg(Hsla {
                            a: 1.0,
                            ..cx.theme().sidebar
                        })
                        .shadow_lg()
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .flex()
                        .items_center()
                        .gap_2()
                        .children(
                            (!toast.error).then(|| {
                                Icon::new(IconName::Check).size(px(16.)).text_color(accent)
                            }),
                        )
                        .child(toast.text.clone()),
                    ElementId::NamedInteger("toast-arrival".into(), toast.id),
                    260,
                    14.,
                    cx,
                ))
                .into_any_element(),
        )
    }
}
