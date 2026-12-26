//! The device library and its live hardware summary.

use crate::app::widgets::ui_text;
use super::*;

fn tile_name(tile: &Tile) -> &str {
    if tile.name.trim().is_empty() { "Unknown device" } else { &tile.name }
}

fn tile_kind(tile: &Tile) -> String {
    let kind = crate::i18n::text(if tile.keyboard { "Keyboard" } else { "Mouse" });
    if tile.display_brand.trim().is_empty() {
        kind.to_string()
    } else {
        format!("{} · {kind}", tile.display_brand)
    }
}

fn tile_action(tile: &Tile) -> &'static str {
    match tile.status {
        TileStatus::Connected(_) => "Configure",
        TileStatus::Connecting => "Connecting…",
        TileStatus::Failed(_) => "Retry",
        TileStatus::Idle => "Connect",
    }
}

fn connection_error(keyboard: bool, error: &str) -> String {
    if super::device_io::asleep(keyboard, error) {
        crate::ui_format!("{error} · Wake the device and retry.", "{error} · Разбудите устройство и повторите попытку.", error = crate::i18n::tr(&error.to_string()))
    } else {
        error.to_string()
    }
}

fn tile_status(tile: &Tile, cx: &App) -> Div {
    let (label, dot) = match &tile.status {
        TileStatus::Connected(_) => ("Connected", cx.theme().primary),
        TileStatus::Connecting => ("Connecting…", cx.theme().muted_foreground),
        TileStatus::Failed(_) => ("Connection failed", cx.theme().danger),
        TileStatus::Idle => ("Available", cx.theme().muted_foreground),
    };
    h_flex()
        .gap_2()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().foreground)
        .child(div().size(px(6.)).rounded_full().bg(dot))
        .child(ui_text(label))
}

impl AppView {
    pub(super) fn render_overview(&self, view_width: f32, cx: &mut Context<Self>) -> AnyElement {
        let devices = &self.devices;
        let visible: Vec<&Tile> = devices.tiles.iter().enumerate()
            .filter(|(i, _)| !self.hidden_twin(*i))
            .map(|(_, tile)| tile)
            .collect();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let sidebar = self.sidebar_width();
        let inner_width = (view_width - sidebar - 48.).clamp(230., 1080.);
        let scan = Button::new("overview-scan")
            .compact()
            .icon(IconName::RotateCcw)
            .label(ui_text(if devices.scanning { "Scanning…" } else { "Scan devices" }))
            .disabled(devices.scanning)
            .on_click(cx.listener(|this, _, _, cx| this.scan_devices(cx)));
        let header = h_flex()
            .flex_none()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(crate::i18n::text("Devices")))
                    .when(!visible.is_empty(), |title| title.child(
                        div().text_sm().text_color(muted).child(match visible.len() {
                            1 => crate::i18n::text("1 device detected").to_string(),
                            n => crate::ui_format!("{n} devices detected", "Обнаружено устройств: {n}"),
                        }),
                    )),
            )
            .child(scan);

        let mut page = div().flex().flex_col().w_full().max_w(px(1080.)).gap_5().child(self.motion.row(header));
        if !self.hid_blocked.is_empty() {
            page = page.child(self.motion.row(self.render_udev_card(cx)));
        }
        if let Some(error) = &devices.error {
            page = page.child(self.motion.row(
                panel(cx).child(div().text_sm().text_color(cx.theme().danger).child(crate::ui_format!("Could not scan for devices: {error}", "Не удалось найти устройства: {error}", error = crate::i18n::tr(&error.to_string()))))),
            );
        }

        // Keep the last selected device prominent when it is connected. A
        // sleeping receiver should never displace another device's live data.
        let selected = devices.tiles.get(self.wired_twin(devices.selected).unwrap_or(devices.selected))
            .filter(|t| visible.iter().any(|shown| shown.key == t.key));
        let featured = selected
            .filter(|tile| matches!(tile.status, TileStatus::Connected(_)))
            .or_else(|| visible.iter().copied().find(|tile| matches!(tile.status, TileStatus::Connected(_))))
            .or(selected)
            .or_else(|| visible.first().copied());
        if let Some(tile) = featured {
            page = page.child(self.motion.row(self.featured_device(tile, inner_width, cx)));
            if visible.len() > 1 {
                let mut list = panel(cx).p_0().gap_0().overflow_hidden();
                for (index, other) in visible.iter().filter(|other| other.key != tile.key).enumerate() {
                    if index > 0 {
                        list = list.child(div().pl(px(80.)).pr_4().child(divider(cx)));
                    }
                    list = list.child(self.library_row(other, cx));
                }
                page = page.child(self.motion.row(
                    div().flex().flex_col().gap_2()
                        .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(crate::i18n::text("Other devices")))
                        .child(list)),
                );
            }
        } else {
            let title = if devices.scanning { "Looking for devices…" } else { "Connect a device" };
            let side = (inner_width * 0.27).clamp(110., 210.);
            let empty = panel(cx)
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .p(px(28.))
                .child(
                    div().flex().flex_col().flex_1().min_w_0().gap_2()
                        .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(ui_text(title)))
                        .child(div().text_sm().max_w(px(330.)).text_color(muted).child(crate::i18n::text("Plug in a supported mouse, keyboard or wireless receiver. It will appear here automatically."))),
                )
                .child(self.library_art(None, side, cx));
            page = page.child(self.motion.row(empty));
        }

        let saved = self.games.iter().filter(|game| self.profiles.has_any(&game.id)).count();
        let detail = match (saved, self.settings.turnscale_reference_cm) {
            (0, None) => "Choose a game to match its sensitivity.".to_owned(),
            (n, distance) => {
                let count = games_page::games_with_profiles_label(n);
                distance.map_or(count.clone(), |cm| crate::ui_format!("{count} · Reference {cm:.2} cm/360°", "{count} · Эталон {cm:.2} см/360°"))
            }
        };
        let mut profiles = panel(cx).p_0().gap_0().overflow_hidden().child(
            h_flex().p_4().justify_between().gap_3()
                .child(div().flex().flex_col().min_w_0().gap_1()
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("Game profiles")))
                    .child(div().text_sm().text_color(muted).child(ui_text(detail))))
                .child(Button::new("overview-games").compact().label(crate::i18n::text("Browse games"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.profile_editor = None;
                        this.set_page(Page::Games, cx);
                    }))),
        );
        for game in self.games.iter().filter(|g| g.running || self.profiles.has_any(&g.id)).take(3) {
            let id = game.id.clone();
            let description = if game.running { "Running" } else { "Saved profile" };
            profiles = profiles.child(divider(cx)).child(h_flex()
                .id(SharedString::from(format!("overview-game-{id}"))).px_4().py_2().gap_3()
                .cursor_pointer().hover(move |row| row.bg(Hsla { a: 0.055, ..fg }))
                .child(games_page::game_artwork(game, 34., 37., cx))
                .child(div().flex_1().min_w_0().text_sm().truncate().child(game.name.clone()))
                .child(div().text_xs().text_color(muted).child(ui_text(description)))
                .child(Icon::new(IconName::ChevronRight).size(px(14.)).text_color(muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_page(Page::Games, cx);
                    this.open_profile(&id, cx);
                })));
        }
        page = page.child(self.motion.row(profiles));

        div().size_full().overflow_y_scrollbar().child(
            div().w_full().flex().justify_center().px_6().py_6().child(page),
        ).into_any_element()
    }

    /// The matte field stays behind the product, including a custom picture.
    /// Missing mouse artwork gets a neutral device symbol.
    fn library_art(&self, tile: Option<&Tile>, side: f32, cx: &App) -> Div {
        let fg = cx.theme().foreground;
        let mut frame = div()
            .size(px(side))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div().absolute().size(px(side * 0.91)).rounded_full()
                    .bg(Hsla { a: 0.035, ..fg })
                    .border_1().border_color(Hsla { a: 0.09, ..fg }),
            );
        if let Some(tile) = tile.filter(|t| t.art.is_some() || t.keyboard) {
            frame = frame.child(self.device_art(tile, side, 1.13));
        } else {
            frame = frame.child(Icon::new(IconName::Mouse).size(px(side * 0.39)).text_color(cx.theme().muted_foreground));
        }
        frame
    }

    fn featured_device(&self, tile: &Tile, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let key = tile.key.clone();
        let button_key = key.clone();
        let side = (width * 0.31).clamp(125., 258.);
        let configure = Button::new(SharedString::from(format!("tile-action-{key}")))
            .primary()
            .label(ui_text(tile_action(tile)))
            .disabled(matches!(tile.status, TileStatus::Connecting))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open_device(&button_key, cx);
            }));
        let mut summary = div().flex().flex_col().min_w_0().flex_1().gap_4()
            .child(tile_status(tile, cx))
            .child(
                div().flex().flex_col().gap_1()
                    .child(div().text_size(px(if width < 740. { 27. } else { 33. })).font_weight(FontWeight::SEMIBOLD)
                        .line_height(px(if width < 740. { 32. } else { 39. })).text_color(fg).child(tile_name(tile).to_string()))
                    .child(div().text_sm().text_color(muted).child(ui_text(tile_kind(tile)))),
            );
        if let TileStatus::Failed(error) = &tile.status {
            summary = summary.child(div().text_sm().text_color(cx.theme().danger).child(ui_text(connection_error(tile.keyboard, error))));
        }
        summary = summary.child(h_flex().child(configure));

        let mut hero = panel(cx)
            .id(SharedString::from(format!("tile-{key}")))
            .p_0()
            .gap_0()
            .cursor_pointer()
            .child(
                h_flex()
                    .justify_between()
                    .px(px(if width < 740. { 22. } else { 32. }))
                    .py_4()
                    .gap_4()
                    .child(summary)
                    .child(self.library_art(Some(tile), side, cx)),
            );
        if let TileStatus::Connected(r) = &tile.status {
            let mut stats = Vec::new();
            let value = |text: String| div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(ui_text(text));
            if let Some(dpi) = r.dpi.filter(|dpi| *dpi > 0.) {
                stats.push(("Sensitivity", value(format!("{dpi:.0} DPI"))));
            }
            if r.polling_read_only && r.polling_rates.is_empty() {
                stats.push(("Polling rate", value("Perfect Polling".to_string())));
            } else if let Some(rate) = r.polling_hz {
                stats.push(("Polling rate", value(crate::ui_format!("{rate:.0} Hz", "{rate:.0} Гц"))));
            }
            if let Some(percent) = r.battery {
                let label = if r.charging { "Battery · charging" } else { "Battery" };
                stats.push((label, status_icons::battery(percent, r.charging, cx).self_start()));
            }
            if let Some(link) = &r.connection {
                stats.push(("Connection", value(link.clone())));
            }
            if !stats.is_empty() {
                let mut strip = h_flex().w_full().items_start().px_2().py_4();
                for (i, (label, value)) in stats.into_iter().enumerate() {
                    strip = strip.child(
                        div().flex().flex_col().min_w_0().flex_1().px_4().gap_1()
                            .when(i > 0, |metric| metric.border_l_1().border_color(cx.theme().border))
                            .child(div().text_xs().text_color(muted).child(ui_text(label)))
                            .child(value),
                    );
                }
                hero = hero.child(div().px_6().child(divider(cx))).child(strip);
            }
        }
        hero.on_click(cx.listener(move |this, _, _, cx| this.open_device(&key, cx))).into_any_element()
    }

    fn library_row(&self, tile: &Tile, cx: &mut Context<Self>) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let key = tile.key.clone();
        let button_key = key.clone();
        let subtitle = h_flex().gap_1p5().flex_wrap().text_xs().text_color(muted).child(ui_text(tile_kind(tile)));
        let subtitle = match &tile.status {
            TileStatus::Connected(r) => {
                let mut row = subtitle;
                if let Some(link) = &r.connection {
                    row = row.child(format!("· {}", crate::i18n::tr(link)));
                }
                if let Some(battery) = r.battery {
                    row = row.child(status_icons::battery(battery, r.charging, cx))
                        .when(r.charging, |row| row.child(crate::i18n::text("charging")));
                }
                if let Some(rate) = r.polling_hz {
                    row = row.child(crate::ui_format!("· {rate:.0} Hz", "· {rate:.0} Гц"));
                }
                row
            }
            TileStatus::Connecting => subtitle.child(crate::i18n::text("· Connecting…")),
            TileStatus::Failed(error) => subtitle.child(format!("· {}", crate::i18n::tr(&connection_error(tile.keyboard, error)))),
            TileStatus::Idle => subtitle,
        };
        h_flex()
            .id(SharedString::from(format!("tile-{key}")))
            .gap_4()
            .px_4()
            .py_2()
            .cursor_pointer()
            .hover(move |row| row.bg(Hsla { a: 0.045, ..fg }))
            .child(self.library_art(Some(tile), 48., cx))
            .child(
                div().flex().flex_col().min_w_0().flex_1().gap_1()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(tile_name(tile).to_string()))
                    .child(subtitle),
            )
            .child(
                Button::new(SharedString::from(format!("tile-action-{key}")))
                    .compact()
                    .label(ui_text(tile_action(tile)))
                    .disabled(matches!(tile.status, TileStatus::Connecting))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_device(&button_key, cx);
                    })),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open_device(&key, cx)))
            .into_any_element()
    }

    /// Linux-only card shown when USB mice/receivers have root-only `/dev/hidraw*`
    /// permissions: explains why, offers one-click `pkexec` install, and falls
    /// back to copying the manual terminal command if `pkexec` fails.
    fn render_udev_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let running = matches!(self.udev_fix, UdevFix::Running);
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(border)
            .bg(Hsla { a: 0.06, ..fg })
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(crate::i18n::text("Mouse access is blocked")),
                    )
                    .child(
                        Button::new("fix-hid-permissions")
                            .primary()
                            .small()
                            .label(ui_text(if running { "Waiting…" } else { "Fix permissions" }))
                            .disabled(running)
                            .on_click(cx.listener(|this, _, _, cx| this.fix_hid_permissions(cx))),
                    ),
            )
            .child(
                div().text_xs().text_color(muted).child(crate::i18n::text("Linux needs a udev rule to let OpenMouse+ open supported mice. Fixing it asks for your password once.")),
            );
        if let UdevFix::Failed { error, command } = &self.udev_fix {
            card = card.child(div().text_xs().text_color(cx.theme().danger).child(ui_text(error.clone())));
            if let Some(command) = command.clone() {
                card = card.child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .text_xs()
                        .text_color(muted)
                        .child(div().flex_1().truncate().child(crate::i18n::text("Or run it in a terminal")))
                        .child(
                            Button::new("copy-udev-command")
                                .ghost()
                                .small()
                                .icon(IconName::Copy)
                                .label(crate::i18n::text("Copy command"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(command.clone()));
                                    this.show_toast("Copied udev install command", false, cx);
                                })),
                        ),
                );
            }
        }
        card.into_any_element()
    }

    fn fix_hid_permissions(&mut self, cx: &mut Context<Self>) {
        if matches!(self.udev_fix, UdevFix::Running) {
            return;
        }
        self.udev_fix = UdevFix::Running;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async {
                    crate::hid_access::install_rule().map_err(|error| {
                        let command = crate::hid_access::save_rule_files()
                            .ok()
                            .map(|dir| crate::hid_access::manual_command(&dir));
                        (error.to_string(), command)
                    })
                })
                .await;
            let _ = view.update(cx, |v: &mut Self, cx| {
                match result {
                    Ok(()) => {
                        v.udev_fix = UdevFix::Idle;
                        v.hid_blocked.clear();
                        v.show_toast("Permissions updated - scanning for mice", false, cx);
                        v.scan_devices(cx);
                    }
                    Err((error, command)) => {
                        crate::logging::log(&format!("[hid] udev rule install failed: {error}"));
                        v.udev_fix = UdevFix::Failed { error, command };
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
