//! About, Sponsors and Credits page.

use crate::app::widgets::ui_text;
use super::*;

static APP_LOGO: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
    let bytes = include_bytes!("../../assets/logo.png");
    std::sync::Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
});

static HYPERTUNE_LOGO: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
    let bytes = include_bytes!("../../assets/sponsors/hypertune-logo.svg");
    std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
});

static HONE_LOGO: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
    let bytes = include_bytes!("../../assets/sponsors/hone-logo.svg");
    std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
});

static EXM_LOGO: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
    let bytes = include_bytes!("../../assets/sponsors/exm-logo.svg");
    std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, bytes.to_vec()))
});

/// Bundled sponsor logo + display dimensions (matching openmouse-landing-page proportions).
fn sponsor_logo(key: &str) -> Option<(std::sync::Arc<Image>, f32, f32)> {
    match key {
        "hypertune" => Some((HYPERTUNE_LOGO.clone(), 196.0, 20.0)),
        "hone" => Some((HONE_LOGO.clone(), 110.0, 42.0)),
        "exm" => Some((EXM_LOGO.clone(), 120.0, 29.0)),
        _ => None,
    }
}

fn section_header(icon: IconName, title: &'static str, subtitle: &'static str, cx: &App) -> Div {
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_2p5()
        .items_center()
        .child(Icon::new(icon).size(px(18.)).text_color(muted))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(ui_text(title)))
                .child(div().text_xs().text_color(muted).child(ui_text(subtitle))),
        )
}

fn link_row(
    id: String,
    title: String,
    subtitle: Option<String>,
    url: Option<String>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let row = div()
        .id(SharedString::from(id))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .py_2p5()
        .border_b_1()
        .border_color(border)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .flex_1()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(fg).truncate().child(ui_text(title)))
                .children(
                    subtitle.map(|s| div().text_xs().text_color(muted).truncate().child(ui_text(s))),
                ),
        );
    match url.filter(|u| !u.is_empty()) {
        Some(target) => row
            .cursor_pointer()
            .hover(move |h| h.bg(Hsla { a: 0.045, ..fg }))
            .child(Icon::new(IconName::ExternalLink).size(px(14.)).text_color(muted))
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&target)))
            .into_any_element(),
        None => row.into_any_element(),
    }
}

impl AppView {
    /// Refreshes `public/credits.json` once per session when the About page is opened.
    pub(super) fn refresh_credits_once(&mut self, cx: &mut Context<Self>) {
        if self.credits_refreshed {
            return;
        }
        self.credits_refreshed = true;
        cx.spawn(async move |view, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async { crate::credits::fetch_remote() })
                .await;
            if let Some(updated) = fetched {
                let _ = view.update(cx, |v: &mut Self, cx| {
                    v.credits = updated;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn render_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().primary;
        let border = cx.theme().border;
        let credits = &self.credits;

        // 1. Hero card
        let mut quick_links = h_flex().flex_wrap().gap_2();
        if !credits.links.github.is_empty() {
            let url = "https://github.com/markwhite7881-cpu/OpenMouse-Studio".to_string();
            quick_links = quick_links.child(
                Button::new("about-github")
                    .ghost()
                    .small()
                    .icon(IconName::ExternalLink)
                    .label("GitHub")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
            );
        }
        if !credits.links.website.is_empty() {
            let url = credits.links.website.clone();
            quick_links = quick_links.child(
                Button::new("about-website")
                    .ghost()
                    .small()
                    .icon(IconName::Globe)
                    .label("openmouse.app")
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
            );
        }
        quick_links = quick_links.child(
            Button::new("about-discord")
                .ghost()
                .small()
                .icon(IconName::MessageCircle)
                .label("Discord")
                .on_click(cx.listener(|_, _, _, cx| cx.open_url(DISCORD_INVITE_URL))),
        );

        let hero = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                h_flex()
                    .gap_4()
                    .items_center()
                    .child(
                        div()
                            .size(px(56.))
                            .flex_none()
                            .rounded_lg()
                            .border_1()
                            .border_color(Hsla { a: 0.5, ..border })
                            .bg(cx.theme().group_box)
                            .p_2()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(img(APP_LOGO.clone()).size_full().object_fit(ObjectFit::Contain)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .flex_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_center()
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_size(px(28.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child("OpenMouse Studio"),
                                    )
                                    .child(
                                        div().font_family(cx.theme().mono_font_family.clone())
                                            .text_xs().text_color(muted).child(format!("v{APP_VERSION}")),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted)
                                    .child(crate::i18n::text("Open-source configuration for gaming mice and keyboards. No drivers, accounts or telemetry.")),
                            ),
                    ),
            )
            .child(div().pl(px(72.)).child(quick_links));

        // 2. Sponsors section - logo tiles matching openmouse.app, plus a subtle header link.
        let sponsor_url = credits.links.sponsor.clone();
        let sponsors_header = h_flex()
            .justify_between()
            .items_center()
            .gap_3()
            .child(section_header(
                IconName::Sparkles,
                "Our sponsors",
                "Their support keeps OpenMouse free and independent.",
                cx,
            ))
            .when(!sponsor_url.is_empty(), |row| {
                row.child(
                    Button::new("about-sponsor-pill")
                        .compact()
                        .icon(IconName::ExternalLink)
                        .label(crate::i18n::text("Become a sponsor"))
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&sponsor_url))),
                )
            });

        let mut sponsors_grid = div().flex().flex_row().flex_wrap().gap_3();
        for (i, sponsor) in credits.sponsors.iter().enumerate() {
            let logo = sponsor.logo.as_deref().and_then(sponsor_logo);
            // The bundled artwork uses white lettering, including in the light appearance.
            let brand_surface = if logo.is_some() {
                rgb(if crate::theme::monochrome_active() { 0x222222 } else { 0x202227 }).into()
            } else { cx.theme().background };
            let tile_content: AnyElement = match logo {
                Some((logo, w, h)) => img(logo)
                    .w(px(w))
                    .h(px(h))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                None => div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(fg)
                    .child(sponsor.name.clone())
                    .into_any_element(),
            };
            let tile = div()
                .id(SharedString::from(format!("sponsor-{i}")))
                .min_w(px(210.))
                .flex_1()
                .h(px(76.))
                .px_2()
                .rounded_lg()
                .border_1()
                .border_color(Hsla { a: 0.5, ..border })
                .bg(brand_surface)
                .flex()
                .items_center()
                .justify_center()
                .child(tile_content);
            let tile = match sponsor.url.clone().filter(|u| !u.is_empty()) {
                Some(url) => tile
                    .cursor_pointer()
                    .hover(move |h| {
                        h.border_color(accent)
                    })
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                    .into_any_element(),
                None => tile.into_any_element(),
            };
            sponsors_grid = sponsors_grid.child(tile);
        }

        let sponsors_card = panel(cx)
            .gap_4()
            .child(sponsors_header)
            .when(!credits.sponsors.is_empty(), |card| card.child(sponsors_grid));

        // 3. Contributors & Protocol Credits
        let mut contributors_card = panel(cx).gap_3().child(section_header(
            IconName::BadgeCheck,
            "Contributors & protocol credits",
            "The people and open-source projects behind OpenMouse and its device protocols.",
            cx,
        ));
        if !credits.contributors.is_empty() {
            let mut chips = h_flex().flex_wrap().gap_2();
            for (i, c) in credits.contributors.iter().enumerate() {
                let chip = div()
                    .id(SharedString::from(format!("contrib-{i}")))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(Hsla { a: 0.45, ..border })
                    .bg(Hsla { a: 0.04, ..fg })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(fg)
                    .child(c.name.clone());
                let chip = match c.url.clone().filter(|u| !u.is_empty()) {
                    Some(url) => chip
                        .cursor_pointer()
                        .hover(move |h| h.bg(Hsla { a: 0.10, ..fg }))
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                        .into_any_element(),
                    None => chip.into_any_element(),
                };
                chips = chips.child(chip);
            }
            contributors_card = contributors_card.child(chips);
        }
        let mut upstream_list = div().flex().flex_col();
        for (i, u) in credits.upstream.iter().enumerate() {
            upstream_list = upstream_list.child(link_row(
                format!("upstream-{i}"),
                u.name.clone(),
                u.note.clone(),
                u.url.clone(),
                cx,
            ));
        }
        contributors_card = contributors_card.child(upstream_list);

        // 4. Open-source stack & license
        let mut stack_card = panel(cx).gap_3().child(section_header(
            IconName::Blocks,
            "Built with",
            "Open-source libraries and protocols powering OpenMouse Desktop.",
            cx,
        ));
        let mut stack_grid = div().flex().flex_row().flex_wrap().gap_2();
        for (i, item) in credits.stack.iter().enumerate() {
            stack_grid = stack_grid.child(
                div().min_w(px(240.)).flex_1().child(link_row(
                    format!("stack-{i}"),
                    item.name.clone(),
                    item.note.clone(),
                    item.url.clone(),
                    cx,
                )),
            );
        }
        let license_url = credits.links.license.clone();
        stack_card = stack_card.child(stack_grid).child(
            h_flex()
                .justify_between()
                .items_center()
                .pt_2()
                .border_t_1()
                .border_color(Hsla { a: 0.4, ..border })
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::text("Licensed under GNU AGPL-3.0-or-later")),
                )
                .when(!license_url.is_empty(), |row| {
                    row.child(
                        Button::new("about-license")
                            .ghost()
                            .compact()
                            .icon(IconName::ExternalLink)
                            .label(crate::i18n::text("View license"))
                            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&license_url))),
                    )
                }),
        );

        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .max_w(px(1000.))
                    .p(px(PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(self.motion.row(hero))
                    .children(
                        [sponsors_card, contributors_card, stack_card].into_iter()
                            .map(|card| self.motion.row(card)),
                    ),
            )
            .into_any_element()
    }
}
