//! The window frame: sidebar, title bar and toast.

use crate::app::widgets::ui_text;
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
    pub(super) fn sidebar_width(&self) -> f32 {
        SIDEBAR_COLLAPSED_W + self.sidebar_openness * (SIDEBAR_W - SIDEBAR_COLLAPSED_W)
    }

    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        self.badge_hovered = false;
        cx.notify();
    }

    fn nav_row(
        &self,
        id: &'static str,
        page: Page,
        mirror: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let openness = self.sidebar_openness;
        let ink = if mirror {
            Hsla {
                a: 1.,
                ..cx.theme().background
            }
        } else {
            cx.theme().foreground
        };
        let tile = div()
            .size(px(26.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .bg(Hsla {
                a: if mirror { 0.12 } else { 0.07 },
                ..ink
            })
            .child(Icon::new(page.icon()).size(px(15.)).text_color(ink));
        let row = div()
            .flex()
            .items_center()
            .h(px(sidebar_motion::NAV_ROW))
            .flex_none()
            .pl(px(9. - 2. * openness))
            .gap(px(10.))
            .rounded(px(8.))
            .overflow_hidden()
            .child(tile)
            .when(openness > 0., |row| {
                row.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .opacity(openness)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if mirror {
                            ink
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(if page == Page::Supported && crate::i18n::russian() { "Совместимость" } else { crate::i18n::text(page.label()) }),
                )
            });
        if mirror {
            return row.into_any_element();
        }
        row.id(id)
            .cursor_pointer()
            .when(self.sidebar_collapsed, |row| {
                row.tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(ui_text(page.label())).build(window, cx)
                })
            })
            .bg(Hsla {
                a: self.motion.hover_alpha(id),
                ..ink
            })
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.motion.hover(id, *inside, cx.reduce_motion());
                cx.notify();
            }))
            .active(move |row| row.bg(Hsla { a: 0.12, ..ink }))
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
            .into_any_element()
    }

    fn utility_row(
        &self,
        id: &'static str,
        label: &'static str,
        page: Option<Page>,
        mirror: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fg = cx.theme().foreground;
        let ink = if mirror {
            Hsla {
                a: 1.,
                ..cx.theme().background
            }
        } else {
            cx.theme().muted_foreground
        };
        let available = page == Some(Page::Updates) && self.update_available.is_some();
        let openness = self.sidebar_openness;
        let dot = if mirror { ink } else { cx.theme().primary };
        let glyph = match page {
            Some(p) => Icon::new(p.icon())
                .size(px(16.))
                .text_color(ink)
                .into_any_element(),
            None => img(themed_discord(ink))
                .w(px(17.))
                .h(px(14.))
                .into_any_element(),
        };
        let row = div()
            .relative()
            .flex()
            .items_center()
            .h(px(sidebar_motion::UTILITY_ROW))
            .flex_none()
            .pl(px(11. - 2. * openness))
            .gap(px(11.))
            .rounded(px(7.))
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .size(px(22.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(glyph)
                    .when(available && openness < 1., |r| {
                        r.child(
                            div()
                                .absolute()
                                .right_0()
                                .top_0()
                                .size(px(6.))
                                .rounded_full()
                                .bg(dot)
                                .opacity(1. - openness),
                        )
                    }),
            )
            .when(openness > 0., |r| {
                r.child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_sm()
                        .text_color(ink)
                        .opacity(openness)
                        .child(ui_text(label)),
                )
                .when(available, |r| {
                    r.child(
                        div()
                            .absolute()
                            .right(px(9.))
                            .size(px(7.))
                            .rounded_full()
                            .bg(dot)
                            .opacity(openness),
                    )
                })
            });
        if mirror {
            return row.into_any_element();
        }
        let hint = match page {
            Some(Page::Updates) => self.update_available.as_ref().map_or_else(
                || crate::ui_format!("v{APP_VERSION} · Release notes", "v{APP_VERSION} · Что нового"),
                |info| crate::ui_format!("Update available · v{}", "Доступно обновление · v{}", info.version),
            ),
            Some(Page::About) => "Credits & sponsors".into(),
            None => "Help & Feedback · Join the community server".into(),
            _ => label.into(),
        };
        row.id(id)
            .cursor_pointer()
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(ui_text(hint.clone())).build(window, cx)
            })
            .bg(Hsla {
                a: self.motion.hover_alpha(id),
                ..fg
            })
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                this.motion.hover(id, *inside, cx.reduce_motion());
                cx.notify();
            }))
            .active(move |row| row.bg(Hsla { a: 0.12, ..fg }))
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
            .into_any_element()
    }

    fn sidebar_body(&self, mirror: bool, cx: &mut Context<Self>) -> Div {
        let openness = self.sidebar_openness;
        let muted = if mirror {
            Hsla {
                a: 0.55,
                ..cx.theme().background
            }
        } else {
            cx.theme().muted_foreground
        };
        let line = if mirror {
            Hsla {
                a: 0.15,
                ..cx.theme().background
            }
        } else {
            cx.theme().border
        };
        let mut nav = div().flex().flex_col().flex_none();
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
                    .relative()
                    .flex_none()
                    .h(px(sidebar_motion::section_height(openness)))
                    .overflow_hidden()
                    .when(openness > 0., |header| {
                        header.child(
                            div()
                                .absolute()
                                .left(px(8.))
                                .bottom(px(4.))
                                .whitespace_nowrap()
                                .opacity(openness)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(muted)
                                .child(ui_text(label)),
                        )
                    })
                    .when(openness < 1. && label == "Library", |header| {
                        header.child(
                            div()
                                .absolute()
                                .left(px(8.))
                                .right(px(8.))
                                .top(relative(0.5))
                                .h(px(1.))
                                .bg(line)
                                .opacity(1. - openness),
                        )
                    }),
            );
            for &(id, page) in entries {
                nav = nav.child(self.nav_row(id, page, mirror, cx));
            }
        }
        let mut footer = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(sidebar_motion::UTILITY_GAP))
            .pt_2()
            .border_t_1()
            .border_color(line);
        for (id, label, page) in [
            ("footer-settings", "Settings", Some(Page::Settings)),
            ("footer-updates", "Updates", Some(Page::Updates)),
            ("footer-discord", "Help & Feedback", None),
            ("footer-about", "About", Some(Page::About)),
        ] {
            footer = footer.child(self.utility_row(id, label, page, mirror, cx));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(nav)
            .child(div().flex_1())
            .child(footer)
    }

    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let openness = self.sidebar_openness;
        let layout_height = self.motion.rail.height.clone();
        let height = layout_height.get();
        let live = self.sidebar_body(false, cx);
        let (top, pill_height) = self.motion.rail.geometry(self.page, openness);
        // Both copies have identical geometry. Only the live one handles events.
        // The clipping window moves over the mirror while its row labels stay put.
        let rail = div()
            .relative()
            .size_full()
            .child(live)
            .when(height > 0., |rail| {
                rail.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(top))
                        .h(px(pill_height))
                        .rounded(px(10.))
                        .overflow_hidden()
                        .bg(cx.theme().foreground)
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(-top))
                                .h(px(height))
                                .child(self.sidebar_body(true, cx)),
                        ),
                )
            });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.sidebar_width()))
            .h_full()
            .px(px(8. + 4. * openness))
            .pt_1()
            .pb_3()
            .on_children_prepainted(move |children, window, _| {
                if let Some(bounds) = children.first() {
                    let actual = bounds.size.height.as_f32();
                    if (actual - layout_height.replace(actual)).abs() > 0.1 {
                        window.request_animation_frame();
                    }
                }
            })
            .child(rail)
    }

    pub(super) fn render_titlebar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let collapsed = self.sidebar_collapsed;
        let openness = self.sidebar_openness;
        let badge_alpha = gpui_kit::base::transition(
            "title-version-opacity",
            if self.badge_hovered && !collapsed {
                1_f32
            } else {
                0.
            },
            gpui_kit::base::Transition::new(Duration::from_millis(150))
                .easing(gpui_kit::base::Easing::EaseOut),
            window,
            cx,
        );
        // The sidebar toggle lives here, just after the window buttons.
        let toggle = Button::new("toggle-sidebar")
            .ghost()
            .compact()
            .icon(IconName::Menu)
            .accessibility_label(ui_text(if collapsed {
                "Expand sidebar"
            } else {
                "Collapse sidebar"
            }))
            .tooltip(ui_text(if collapsed {
                "Expand sidebar"
            } else {
                "Collapse sidebar"
            }))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)));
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
            .flex_none()
            .whitespace_nowrap()
            .opacity(openness)
            .gap_2()
            .when(!collapsed && openness > 0., |brand| {
                brand.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.badge_hovered = *hovered;
                    cx.notify();
                }))
            })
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
                    .child("OpenMouse Studio"),
            );
        h_flex()
            .items_center()
            .gap_3()
            .child(
                h_flex()
                    .items_center()
                    .flex_none()
                    .w(px(self.sidebar_width() - 24.))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .when(openness > 0., |slot| slot.child(brand)),
                    )
                    .child(
                        h_flex()
                            .w(px(36. - 4. * openness))
                            .flex_none()
                            .justify_center()
                            .child(div().occlude().child(toggle)),
                    ),
            )
            .when(badge_alpha > 0., |row| {
                row.child(
                    div()
                        .opacity(badge_alpha)
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(ui_text(badge_label)),
                )
            })
    }

    /// The bottom-of-window message, if one is showing.
    pub(super) fn render_toast(&mut self, window: &Window, cx: &App) -> Option<AnyElement> {
        if self.toasts.current.is_none() && self.toasts.retiring.is_none() {
            return None;
        }
        let now = std::time::Instant::now();
        let draw = |toast: &mut transient::Toast| {
            let pose = toast.motion.frame(now, cx.reduce_motion(), window)?;
            let accent = if toast.error {
                cx.theme().danger
            } else {
                cx.theme().primary
            };
            let card = h_flex()
                .max_w(px(560.))
                .px_4()
                .py_3()
                .rounded_lg()
                .border_1()
                .border_color(accent)
                .bg(Hsla {
                    a: 1.,
                    ..cx.theme().sidebar
                })
                .shadow_lg()
                .text_sm()
                .text_color(cx.theme().foreground)
                .items_center()
                .gap_2()
                .children(
                    (!toast.error)
                        .then(|| Icon::new(IconName::Check).size(px(16.)).text_color(accent)),
                )
                .child(ui_text(toast.text.clone()));
            Some(
                div()
                    .absolute()
                    .bottom(px(24. - pose.y))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .opacity(pose.alpha)
                    .child(card),
            )
        };
        let old = self.toasts.retiring.as_mut().and_then(&draw);
        if old.is_none() {
            self.toasts.retiring = None;
        }
        let current = self.toasts.current.as_mut().and_then(draw);
        (old.is_some() || current.is_some()).then(|| {
            // No hitboxes or handlers are attached to either visual layer.
            div()
                .absolute()
                .inset_0()
                .children(old)
                .children(current)
                .into_any_element()
        })
    }
}
