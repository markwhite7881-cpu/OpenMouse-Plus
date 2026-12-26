//! The page for a single device.

use crate::app::widgets::ui_text;
use super::*;

impl AppView {
    /// Per-device settings: sensitivity, polling rate, lift-off distance and
    /// gaming-surface mode, written through the shared protocol drivers.
    /// With instant apply off, edits are staged and the bottom bar applies them.
    pub(super) fn render_device_page(&self, tile: &Tile, view_width: f32, view_height: f32, selected_tab: DeviceTab, cx: &mut Context<Self>) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let busy = self.devices.writing.is_some();
        let staged = &self.devices.staged;

        // One quiet line under the name: brand, link and battery.
        let kind = crate::i18n::text(if tile.keyboard { "Keyboard" } else { "Mouse" });
        let manufacturer = if tile.display_brand.trim().is_empty() {
            kind.to_string()
        } else {
            format!("{} · {kind}", tile.display_brand)
        };
        let mut facts = h_flex().flex_wrap().gap_3().items_center().text_xs().text_color(muted).child(manufacturer);
        if let TileStatus::Connected(r) = &tile.status {
            if let Some(c) = &r.connection {
                facts = facts.child(super::status_icons::connection(c, cx));
            }
            if let Some(b) = r.battery {
                facts = facts.child(super::status_icons::battery(b, r.charging, cx));
            }
        }
        let header = h_flex()
            .flex_none()
            .gap_3()
            .items_center()
            .child(
                Button::new("device-back")
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .tooltip(crate::i18n::text("Back to devices"))
                    .accessibility_label(crate::i18n::text("Back to devices"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.devices.open = None;
                        this.devices.write_error = None;
                        this.devices.staged = Staged::default();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap_1()
                    .child(self.render_device_name(tile, cx))
                    .child(facts),
            );


        let body = self.render_device_body(tile, view_width, view_height, false, selected_tab, cx);

        let show_bar = !staged.is_empty();
        let apply_bar = div()
            .absolute()
            .left(px(PAGE_PAD))
            .right(px(PAGE_PAD))
            .bottom(px(PAGE_PAD))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .px_4()
            .py_3()
            .rounded_xl()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .shadow_lg()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(fg).child(crate::i18n::text("Unsaved changes")))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("revert")
                            .ghost()
                            .compact()
                            .label(crate::i18n::text("Revert"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.devices.staged = Staged::default();
                                this.devices.write_error = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("apply-changes")
                            .primary()
                            .compact()
                            .label(ui_text(if busy { self.progress_label("Applying…") } else { "Apply Changes" }))
                            .on_click(cx.listener(|this, _, _, cx| this.apply_staged(cx))),
                    ),
            );

        div()
            .relative()
            .size_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .size_full()
                    .max_w(px(1128.))
                    .px_6()
                    .py_5()
                    .gap_4()
                    .overflow_hidden()
                    .child(self.motion.anchor(header))
                    .child(body),
            )
            .when(show_bar, |this| this.child(apply_bar))
            .children(self.render_button_modal(cx))
            .children(self.render_macro_modal(cx))
            .into_any_element()
    }

    /// The device controls and artwork shared with the Games profile editor.
    /// Tabs stay visible while the settings scroll.
    pub(super) fn render_device_body(
        &self,
        tile: &Tile,
        view_width: f32,
        view_height: f32,
        profile_mode: bool,
        selected_tab: DeviceTab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let busy = !profile_mode && self.devices.writing.is_some();
        let empty_staged = Staged::default();
        let staged = if profile_mode { &empty_staged } else { &self.devices.staged };
        let instant = !profile_mode && self.settings.instant_apply;

        let heading = move |title: &str| {
            div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(ui_text(title.to_string()))
        };
        let section = |title: &str, cx: &App| panel(cx).child(heading(title));

        let content: AnyElement = match &tile.status {
            TileStatus::Connected(r) if selected_tab == DeviceTab::Overview => self.render_device_overview(&tile.key, r, cx),
            TileStatus::Connected(r)
                if tile.keyboard
                    && (matches!(selected_tab, DeviceTab::Actuation | DeviceTab::Keys)
                        || (selected_tab == DeviceTab::Lighting && r.keyboard.lighting)) =>
            {
                let keyboard = self.render_keyboard(selected_tab, cx);
                if selected_tab == DeviceTab::Lighting && !r.tabs.keyboard_lighting.is_empty() {
                    div().flex().flex_col().gap_3().min_w_0().flex_1().max_w(px(900.))
                        .child(keyboard)
                        .child(self.render_extra_tab(r, selected_tab, cx))
                        .into_any_element()
                } else {
                    keyboard
                }
            }
            TileStatus::Connected(r) if selected_tab != DeviceTab::Performance => self.render_extra_tab(r, selected_tab, cx),
            TileStatus::Connected(r) => {
                let mut col = div().flex().flex_col().gap_3().flex_1().min_w_0().max_w(px(720.));

                if let Some(banner) = self.render_status_banner(&tile.key, r, cx) {
                    col = col.child(self.motion.row(banner));
                }

                if profile_mode && !tile.keyboard {
                    col = col.child(self.motion.row(self.render_turnscale(cx)));
                }

                // Locked while a game profile is in control of this device.
                if let Some(game) = self.locked_game() {
                    col = col.child(self.motion.row(div().text_sm().text_color(muted).child(crate::ui_format!(
                        "Locked while {game} is running - these are your game profile's settings, and they're editable again once the game closes.", "Пока работает {game}, действуют настройки её профиля. Их можно будет изменить после выхода."
                    ))));
                }

                // Sensitivity. Hidden when the driver reports no real DPI (a
                // control whose Apply would fail), as the Tauri tab does.
                let staged_dpi = r
                    .tabs
                    .performance
                    .iter()
                    .flat_map(|s| &s.controls)
                    .any(|c| c.id.starts_with("perf.stage.x."));
                let profile_stages = r.onboard_profiles_writable && r.mode.as_deref() == Some("Onboard") && self.editing_profile().is_none();
                if profile_stages {
                    let running = self.onboard().and_then(|list| list.profiles.iter().find(|p| p.is_current && p.crc_valid));
                    let unread = self.onboard().is_none() && !self.devices.onboard_loading;
                    let note = if self.devices.onboard_loading {
                        "Reading the profile's DPI stages…"
                    } else if unread {
                        "DPI stages haven't been read yet."
                    } else {
                        "The running profile has no DPI stages this app can edit. Pick or set up a profile on the Profiles tab."
                    };
                    match running.and_then(|p| self.render_logitech_stages(p, cx)) {
                        Some(stages) => col = col.child(self.motion.row(stages)),
                        None => col = col.child(self.motion.row(div().text_sm().text_color(muted).child(ui_text(note)))),
                    }
                    if unread {
                        col = col.child(self.motion.row(
                            Button::new("stages-read-again")
                                .label(crate::i18n::text("Read DPI stages"))
                                .on_click(cx.listener(|this, _, _, cx| this.load_onboard_profiles(cx)))),
                        );
                    }
                }
                if let (Some(current), Some(c), false) = (r.dpi.filter(|d| *d > 0.0), &r.controls, staged_dpi || profile_stages) {
                    let unlinked = r.separate_axes && self.devices.unlinked_axes;
                    let cur_y = r.dpi_y.unwrap_or(current);
                    let x_now = self.devices.dpi_pending.or(staged.dpi).unwrap_or(current);
                    let y_now = self.devices.dpi_pending_y.or(staged.dpi_y).unwrap_or(cur_y);
                    let (min, max, step) = (c.dpi.min, c.dpi.max, c.dpi.step.max(1.0));
                    let mut presets = segmented(cx);
                    for preset in c.dpi_presets.iter().copied().filter(|p| *p >= min && *p <= max && (c.dpi.options.is_empty() || c.dpi.options.contains(p))) {
                        presets = presets.child(self.chip(
                            format!("dpi-preset-{preset}"),
                            format!("{preset:.0}"),
                            (x_now - preset).abs() < 0.5,
                            cx,
                            move |this, cx| {
                                let y = this.devices.unlinked_axes.then(|| this.devices.staged.dpi_y.unwrap_or(cur_y));
                                this.edit_dpi(preset, y, cx)
                            },
                        ));
                    }
                    // One stepper per axis: `axis_row(label, value, is_y)`.
                    let axis_row = |label: Option<&str>, value: f64, is_y: bool, cx: &mut Context<Self>| {
                        let (down_id, up_id) = (format!("dpi-down-{is_y}"), format!("dpi-up-{is_y}"));
                        let apply = move |this: &mut Self, by: f64, cx: &mut Context<Self>| {
                            let x_cur = this.devices.dpi_pending.or(this.devices.staged.dpi.filter(|_| !profile_mode)).unwrap_or(current);
                            let y_cur = this.devices.dpi_pending_y.or(this.devices.staged.dpi_y.filter(|_| !profile_mode)).unwrap_or(cur_y);
                            let to = |from: f64| this.dpi_bounds().map_or(from + by, |b| b.nudge(from, by)).clamp(min, max);
                            if is_y {
                                let y = to(y_cur);
                                this.edit_dpi(x_cur, Some(y), cx);
                            } else {
                                let (x, y) = (to(x_cur), this.devices.unlinked_axes.then_some(y_cur));
                                this.edit_dpi(x, y, cx);
                            }
                        };
                        h_flex()
                            .gap_3()
                            .items_center()
                            .children(label.map(|l| div().w(px(14.)).text_sm().text_color(muted).child(ui_text(l.to_string()))))
                            .child(Button::new(SharedString::from(down_id)).compact().label("−").on_click(
                                cx.listener(move |this, _, _, cx| apply(this, -step, cx)),
                            ))
                            .child(
                                div()
                                    .min_w(px(96.))
                                    .text_center()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(fg)
                                    .child(format!("{value:.0}")),
                            )
                            .child(Button::new(SharedString::from(up_id)).compact().label("+").on_click(
                                cx.listener(move |this, _, _, cx| apply(this, step, cx)),
                            ))
                    };
                    let mut card = section("Sensitivity (DPI)", cx).child(axis_row(unlinked.then_some("X"), x_now, false, cx));
                    if unlinked {
                        card = card.child(axis_row(Some("Y"), y_now, true, cx));
                    }
                    card = card.child(h_flex().child(presets));
                    if r.separate_axes {
                        card = card.child(
                            h_flex()
                                .gap_3()
                                .items_center()
                                .child(
                                    Switch::new("dpi-link").checked(!unlinked).on_change(cx.listener(move |this, linked: &bool, _, cx| {
                                        if *linked {
                                            // Re-linking puts Y back on X, so what is written is what is shown.
                                            let x = this.devices.staged.dpi.unwrap_or(current);
                                            this.devices.unlinked_axes = false;
                                            this.devices.staged.dpi_y = None;
                                            if (cur_y - x).abs() > 0.5 {
                                                this.edit_dpi(x, None, cx);
                                            }
                                        } else {
                                            this.devices.unlinked_axes = true;
                                        }
                                        cx.notify();
                                    })),
                                )
                                .child(div().text_sm().text_color(fg).child(crate::i18n::text("Link X and Y")))
                                .child(div().text_xs().text_color(muted).child(crate::i18n::text("Move both axes together"))),
                        );
                    }
                    let now = if (cur_y - current).abs() > 0.5 { crate::ui_format!("now {current:.0} (Y {cur_y:.0})", "сейчас {current:.0} (Y {cur_y:.0})") } else { crate::ui_format!("now {current:.0}", "сейчас {current:.0}") };
                    col = col.child(self.motion.row(card.child(div().text_xs().text_color(muted).child(ui_text(now)))));
                }

                for group in r.tabs.performance.iter().filter(|g| g.title == "DPI stages") {
                    let presets = r.controls.as_ref().map(|c| c.dpi_presets.as_slice()).unwrap_or_default();
                    col = col.child(self.motion.row(self.render_dpi_stages(group, presets, cx)));
                }

                if profile_mode && !tile.keyboard && crate::pointer_speed::SUPPORTED {
                    if let Some(card) = self.profile_pointer_speed(cx) {
                        col = col.child(self.motion.row(card));
                    }
                }

                if !r.polling_rates.is_empty() {
                    let shown = staged.polling.or(r.polling_hz.map(|hz| hz as u32));
                    // `pollingReadOnly`: the protocol says this rate can be read but not set.
                    let read_only = r.polling_read_only;
                    let mut row = segmented(cx);
                    for rate in r.polling_rates.iter().copied() {
                        row = row.child(self.chip(
                            format!("poll-{rate}"),
                            crate::ui_format!("{rate} Hz", "{rate} Гц"),
                            shown == Some(rate),
                            cx,
                            move |this, cx| {
                                if !read_only {
                                    this.edit("pollingRate", serde_json::json!(rate), cx)
                                }
                            },
                        ));
                    }
                    let mut card = section("Polling rate", cx).child(h_flex().child(row.when(read_only, |r| r.opacity(0.45))));
                    if read_only {
                        card = card.child(div().text_xs().text_color(muted).child(crate::i18n::text("This mouse reports its polling rate but doesn't let it be changed.")));
                    }
                    col = col.child(self.motion.row(card));
                }

                let lod_options: Vec<String> =
                    r.lod_options.iter().filter(|o| !(r.hide_lod_low && o.as_str() == "Low")).cloned().collect();
                if !lod_options.is_empty() {
                    let shown = staged.lod.clone().or_else(|| r.lod.clone());
                    // Lift-off only applies while a gaming surface mode is selected.
                    let surface_now = staged.surface.as_deref().or(r.surface.as_deref());
                    let disabled = r.lod_requires_surface && surface_now == Some("Off");
                    let mut row = segmented(cx);
                    for option in lod_options {
                        let picked = option.clone();
                        row = row.child(self.chip(
                            format!("lod-{option}"),
                            option.clone(),
                            shown.as_deref() == Some(option.as_str()),
                            cx,
                            move |this, cx| {
                                if !disabled {
                                    this.edit("liftOff", serde_json::json!(picked), cx)
                                }
                            },
                        ));
                    }
                    col = col.child(self.motion.row(section("Lift-off distance", cx).child(h_flex().child(row.when(disabled, |r| r.opacity(0.45)))).child(div().text_xs().text_color(muted).child(ui_text(if disabled {
                            "Available with a gaming surface mode selected - lift-off distance is ignored while surface tracking is off."
                        } else {
                            "How far you can lift the mouse before tracking stops. Higher values keep tracking a little longer."
                        })))));
                }

                if let (Some(current), Some(c)) = (&r.surface, &r.controls) {
                    let shown = staged.surface.clone().unwrap_or_else(|| current.clone());
                    let mut row = segmented(cx);
                    for mode in c.surface_modes.iter().cloned() {
                        row = row.child(self.chip(
                            format!("surface-{mode}"),
                            mode.clone(),
                            shown == mode,
                            cx,
                            move |this, cx| this.edit("surface", serde_json::json!(mode), cx),
                        ));
                    }
                    col = col.child(self.motion.row(section("Gaming surface mode", cx).child(h_flex().child(row)).child(div().text_xs().text_color(muted).child(crate::i18n::text("Tunes the sensor for gaming mouse pads. Auto lets the mouse decide; turn it off if tracking misbehaves on a non-gaming surface.")))));
                }

                // Everything else the device reports (sleep, motion sync, DPI stages,
                // debounce, low-power threshold, USB speed, primary button…), from the
                // shared JS with the Tauri tab's own gating. These apply immediately.
                for group in r.tabs.performance.iter().filter(|g| g.title != "DPI stages") {
                    if super::curve_panel::is_curve(group) {
                        col = col.child(self.motion.row(self.render_curve(group, cx)));
                        continue;
                    }
                    let mut card = section(&group.title, cx);
                    for (i, control) in group.controls.iter().enumerate() {
                        if i > 0 {
                            card = card.child(divider(cx));
                        }
                        card = card.child(self.render_control(control, cx));
                    }
                    col = col.child(self.motion.row(card));
                }

                if busy && instant {
                    col = col.child(self.motion.row(div().text_sm().text_color(muted).child(self.progress_label("Applying…"))));
                }
                if let Some(error) = &self.devices.write_error {
                    col = col.child(self.motion.row(div().text_sm().text_color(cx.theme().danger).child(crate::ui_format!("Could not apply: {error}", "Не удалось применить: {error}", error = crate::i18n::tr(&error.to_string())))));
                }
                col.into_any_element()
            }
            TileStatus::Failed(error) => self.motion.row(div()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(crate::ui_format!("Could not read this device: {error}", "Не удалось прочитать данные устройства: {error}", error = crate::i18n::tr(&super::device_io::display_failed_error(error))))),
            _ => self.motion.row(div().text_sm().text_color(muted).child(crate::i18n::text("Connecting…"))),
        };

        let firmware = match &tile.status {
            TileStatus::Connected(r) if !r.firmware.is_empty() => {
                Some(r.firmware.join(" · "))
            }
            _ => None,
        };
        let sidebar = self.sidebar_width();
        let available = (view_width - sidebar - 48.).min(1080.);

        let mut tab_bar = segmented(cx);
        // Only tabs this device has something for: Buttons if its driver (or a
        // Logitech profile) has remappable buttons, Lighting if it reports
        // lighting, Advanced if its brand has extras.
        let has_receiver = matches!(&tile.status, TileStatus::Connected(r) if !r.tabs.receiver.is_empty());
        let (has_buttons, has_lighting, has_advanced, has_profiles) = match &tile.status {
            TileStatus::Connected(r) => (
                !r.tabs.buttons.is_empty() || r.onboard_profiles || r.tabs.macros.is_some(),
                r.tabs.lighting.is_some() || !r.tabs.keyboard_lighting.is_empty(),
                !r.tabs.advanced.is_empty(),
                r.onboard_profiles,
            ),
            _ => (false, false, false, false),
        };
        let features = match &tile.status {
            TileStatus::Connected(r) if tile.keyboard => r.keyboard,
            _ => Default::default(),
        };
        // The key pages take the whole width; the picture makes way for them.
        let wide = tile.keyboard && (matches!(selected_tab, DeviceTab::Actuation | DeviceTab::Keys) || (selected_tab == DeviceTab::Lighting && features.lighting));
        let tabs: Vec<DeviceTab> = [
            (DeviceTab::Overview, !profile_mode),
            // A keyboard's polling rate is on its Overview.
            (DeviceTab::Performance, !tile.keyboard),
            (DeviceTab::Actuation, features.actuation),
            (DeviceTab::Keys, features.remap),
            (DeviceTab::Lighting, features.lighting),
            (DeviceTab::Buttons, has_buttons),
            (DeviceTab::Lighting, has_lighting && !features.lighting),
            (DeviceTab::Receiver, has_receiver),
            (DeviceTab::Advanced, has_advanced),
            (DeviceTab::Profiles, has_profiles && !profile_mode),
        ]
        .into_iter()
        .filter_map(|(tab, shown)| shown.then_some(tab))
        .collect();
        for tab in tabs {
            tab_bar = tab_bar.child(self.chip(
                format!("tab-{}", tab.id_key()),
                if tile.keyboard && tab == DeviceTab::Buttons { "Macros".to_string() } else { tab.label().to_string() },
                selected_tab == tab,
                cx,
                move |this, cx| {
                    this.devices.tab = tab;
                    if tab == DeviceTab::Buttons { this.load_macro_library(); }
                    if matches!(tab, DeviceTab::Actuation | DeviceTab::Keys) && (features.actuation || features.remap) || tab == DeviceTab::Lighting && features.lighting {
                        // Selections mean different things on each of these.
                        this.keyboard.clear_selection();
                        this.load_keyboard_tab(tab, cx);
                    }
                    // Logitech's stored profiles back both tabs; read them once.
                    if has_profiles
                        && matches!(tab, DeviceTab::Profiles | DeviceTab::Buttons | DeviceTab::Performance)
                        && this.onboard().is_none()
                    {
                        this.load_onboard_profiles(cx);
                    }
                    cx.notify();
                },
            ));
        }

        let compact = wide || available < 800. || view_height < 620.;
        let side = if compact { 64. } else { (available * 0.24).clamp(180., 254.) };
        let mut picture = div().relative().size(px(side)).flex_none().flex().items_center().justify_center();
        if tile.art.is_none() && !tile.keyboard {
            picture = picture.child(
                div().absolute().child(Icon::new(IconName::Mouse).size(px(side * 0.36)).text_color(muted)),
            );
        }
        let picture = picture.child(self.render_device_art_editable(tile, side, 1.13, cx));
        let tab_group = div().flex().flex_col().min_w_0().flex_1().gap_1().child(tab_bar);
        let mut navigation = h_flex().flex_none().gap_3().items_center();
        let mut columns = h_flex().w_full().flex_1().min_h_0().items_start().gap_5();
        if compact {
            navigation = navigation
                .child(picture.rounded_lg().bg(Hsla { a: 0.045, ..fg }))
                .child(tab_group.when_some(firmware, |group, version| group.child(
                    div().pl_1().text_xs().text_color(muted).child(crate::ui_format!("Firmware {version}", "Прошивка {version}")),
                )));
        } else {
            navigation = navigation.child(tab_group);
            let image_panel = panel(cx)
                .flex_none()
                .max_w(px(side + 26.))
                .p_3()
                .gap_3()
                .items_center()
                .child(picture)
                .when_some(firmware, |card, version| card
                    .child(divider(cx))
                    .child(
                        div().w_full().flex().flex_col().gap_1().px_1().pb_1()
                            .child(div().text_xs().text_color(muted).child(crate::i18n::text("Firmware")))
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(fg).child(version)),
                    ));
            columns = columns.child(self.motion.anchor(image_panel));
        }

        let pad_bottom = !profile_mode && !staged.is_empty();
        // Give each tab its own scrollbar identity, including during a route transition.
        let controls = div().id(SharedString::from(format!("device-scroll-{}-{}-{profile_mode}", tile.key, selected_tab.id_key())))
            .flex_1().min_w_0().h_full().child(div().size_full().overflow_y_scrollbar().pr_1()
            .when(pad_bottom, |scroll| scroll.pb(px(88.)))
            .child(content));
        div()
            .flex()
            .flex_col()
            .w_full()
            .flex_1()
            .min_h_0()
            .gap_4()
            .child(self.motion.anchor(navigation))
            .child(self.motion.anchor(divider(cx)))
            .child(columns.child(controls))
            .into_any_element()
    }
}

/// A hairline between the rows of a panel.
pub(super) fn divider(cx: &App) -> Div {
    div().h(px(1.)).w_full().flex_none().bg(Hsla { a: 0.72, ..cx.theme().border })
}
