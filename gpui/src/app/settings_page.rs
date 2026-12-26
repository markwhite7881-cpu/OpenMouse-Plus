//! The Settings page.
//!
//! Each section is a heading over its own card, and each setting in a card is a
//! row: icon, title and description, then the control.

use crate::app::widgets::ui_text;
use super::battery::label as battery_text;
use super::*;
use gpui_kit::component::input::{Input, InputEvent};

/// Lines secondary controls up with the row's label.
pub(super) const ROW_INDENT: f32 = 36.0;

pub(super) fn page_heading(title: &'static str, description: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap_1()
        .child(div().text_size(px(28.)).font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().foreground).child(ui_text(title)))
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child(ui_text(description)))
}

/// The bordered surface that holds one section's settings.
pub(super) fn settings_card(cx: &App) -> Div {
    panel(cx).bg(settings_surface(cx)).px_4().py_3().gap_2()
}

fn settings_surface(cx: &App) -> Hsla {
    panel_surface(cx.theme().group_box, cx.theme().background.a, 0.45)
}

/// A section heading and its grouped preference rows.
fn settings_section(title: AnyElement, card: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(title)
        .child(card)
}

/// Icon, title and description, with the control (if any) on the right.
fn settings_row(icon: IconName, title: &'static str, description: impl Into<SharedString>, cx: &App) -> Div {
    let description: SharedString = description.into();
    h_flex()
        .items_center()
        .gap_3()
        .py_1p5()
        .child(
            div().size(px(24.)).flex_none().flex().items_center().justify_center()
                .child(Icon::new(icon).size(px(17.)).text_color(cx.theme().muted_foreground)),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .child(ui_text(title)),
                )
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(ui_text(description))),
        )
}

pub(super) fn settings_divider(cx: &App) -> Div {
    div().h(px(1.)).flex_none().w_full().bg(cx.theme().border)
}

impl AppView {
    fn motion_card(&self, cx: &App) -> Div {
        if self.motion.visible_rows().is_none() { return settings_card(cx); }
        let surface = div().absolute().inset_0().rounded(px(12.)).border_1()
            .border_color(cx.theme().border).bg(settings_surface(cx));
        div().relative().flex().flex_col().px_4().py_3().gap_2().border_1()
            .border_color(transparent_black()).child(self.motion.decoration(surface))
    }

    /// A [`settings_row`] with a [`Switch`]. `switch_id` selects which setting
    /// it drives.
    pub(super) fn render_switch_row(
        &self,
        switch_id: &'static str,
        icon: IconName,
        title: &'static str,
        description: &'static str,
        checked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let error = match switch_id {
            "startup-switch" => self.startup_error.clone(),
            "discord-switch" => self.discord_error.clone(),
            "obs-switch" => self.obs_error.clone(),
            _ => None,
        };
        let switch = Switch::new(switch_id)
            .checked(checked)
            .on_change(cx.listener(move |this, enabled: &bool, _, cx| {
                if switch_id == "startup-switch" {
                    this.set_launch_on_startup(*enabled);
                } else if switch_id == "auto-updates-switch" {
                    this.settings.auto_check_updates = *enabled;
                    if *enabled {
                        cx.spawn(async move |view, cx| {
                            let info = cx.background_executor().spawn(async { crate::update_check::fetch_latest() }).await;
                            if let Some(info) = info {
                                let _ = view.update(cx, |view, cx| view.note_update_available(info, cx));
                            }
                        })
                        .detach();
                    }
                } else if switch_id == "dock-switch" {
                    this.settings.show_in_dock = *enabled;
                    crate::tray::set_show_in_dock(*enabled);
                } else if switch_id == "discord-device" {
                    this.settings.discord_show_device = *enabled;
                    this.refresh_presence(cx);
                } else if switch_id == "discord-game" {
                    this.settings.discord_show_game = *enabled;
                    this.refresh_presence(cx);
                } else if switch_id == "discord-stats" {
                    this.settings.discord_show_stats = *enabled;
                    this.refresh_presence(cx);
                } else if switch_id.starts_with("obs-") {
                    let s = &mut this.settings;
                    match switch_id {
                        "obs-switch" => s.obs_overlay = *enabled,
                        "obs-dpi" => s.obs_show_dpi = *enabled,
                        "obs-polling" => s.obs_show_polling = *enabled,
                        "obs-battery" => s.obs_show_battery = *enabled,
                        "obs-art" => s.obs_show_art = *enabled,
                        _ => s.obs_show_brand = *enabled,
                    }
                    if switch_id == "obs-switch" {
                        this.set_obs(*enabled);
                    } else {
                        this.refresh_obs();
                    }
                } else if switch_id == "save-sound" {
                    this.settings.save_sound = *enabled;
                    if *enabled {
                        crate::audio::play(crate::audio::Chime::Success);
                    }
                } else if switch_id == "overlay-sound" {
                    this.settings.overlay_sound = *enabled;
                    if *enabled {
                        crate::audio::play(crate::audio::Chime::Success);
                    }
                } else if switch_id == "overlay-switch" {
                    this.settings.overlay_enabled = *enabled;
                    if *enabled {
                        this.announce("Game notifications are on.".into(), false, true, cx);
                    } else if let Some(open) = this.overlay.take() {
                        let _ = open.update(cx, |_, window, _| window.remove_window());
                    }
                } else if switch_id == "tray-battery-switch" {
                    this.settings.tray_battery_enabled = *enabled;
                    this.refresh_tray_battery();
                } else if switch_id == "tray-time-switch" {
                    this.settings.tray_battery_estimate = *enabled;
                    this.refresh_tray_battery();
                } else if switch_id == "full-charge-switch" {
                    this.settings.full_charge_alert = *enabled;
                    this.check_low_battery_alerts(cx);
                } else if switch_id == "autopilot-switch" {
                    this.settings.battery_autopilot_enabled = *enabled;
                    this.reconcile_battery_autopilot(cx);
                } else if switch_id == "autopilot-alert-switch" {
                    this.settings.autopilot_notifications = *enabled;
                } else if switch_id == "tray-pin-switch" {
                    this.settings.tray_pinned = *enabled;
                    crate::tray::pin(*enabled);
                } else if switch_id == "low-battery-switch" {
                    this.settings.low_battery_alert = *enabled;
                    this.battery.reset_alerts();
                    this.check_low_battery_alerts(cx);
                } else if switch_id == "instant-apply-switch" {
                    this.settings.instant_apply = *enabled;
                    if *enabled {
                        this.apply_staged(cx);
                    }
                } else {
                    this.settings.discord_presence = *enabled;
                    this.set_discord(*enabled, cx);
                }
                this.settings.save();
                cx.notify();
            }));
        let row = settings_row(icon, title, description, cx).child(switch);
        div()
            .flex()
            .flex_col()
            .child(row)
            .children(error.map(|error| div().pl(px(ROW_INDENT)).text_xs().text_color(cx.theme().danger).child(ui_text(error))))
            .into_any_element()
    }

    /// Theme, accent and backdrop. These keep their entities and save at once.
    fn render_appearance_card(&self, cx: &mut Context<Self>) -> Div {
        let selected = if self.local_theme.is_some() {
            None
        } else {
            THEME_CHOICES
                .iter()
                .position(|choice| *choice == self.settings.theme)
        };
        let show_vibrancy = self.local_theme.is_none() && self.settings.theme == ThemeChoice::Dynamic;
        let themes = RadioGroup::horizontal("theme-choice").flex_wrap()
            .children(THEME_CHOICES.into_iter().map(|choice| {
                let description = match choice {
                    ThemeChoice::System => {
                        if cfg!(target_os = "macos") {
                            "Follow macOS"
                        } else if cfg!(target_os = "windows") {
                            "Follow Windows"
                        } else {
                            "Follow system"
                        }
                    }
                    ThemeChoice::Dark => "Dark surfaces",
                    ThemeChoice::Oled => "True black",
                    ThemeChoice::Light => "Bright, clear",
                    ThemeChoice::Dynamic => "From wallpaper",
                };
                Radio::new(choice.label())
                    .label(ui_text(choice.label()))
                    .flex_1()
                    .min_w(px(106.))
                    .px_2p5()
                    .py_2()
                    .border_1()
                    .rounded(cx.theme().radius)
                    .border_color(if selected.is_some() && choice == self.settings.theme {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .when(selected.is_some() && choice == self.settings.theme, |this| {
                        this.bg(Hsla { a: 0.08, ..cx.theme().primary })
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(ui_text(description)),
                    )
            }))
            .selected_index(selected)
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                if let Some(choice) = THEME_CHOICES.get(*index) {
                    this.set_theme(*choice, window, cx);
                }
            }));
        let reset = self.settings.accent.is_some().then(|| {
            Button::new("accent-reset")
                .compact()
                .label(crate::i18n::text("Reset"))
                .on_click(cx.listener(|this, _, window, cx| this.set_accent(None, window, cx)))
        });
        let blur = Switch::new("background-blur")
            .checked(self.settings.panel_blur > 0.0)
            .on_change(cx.listener(|this, enabled: &bool, window, cx| {
                this.settings.panel_blur = if *enabled { MAX_BLUR } else { 0.0 };
                window.set_background_appearance(crate::native_window::backdrop(
                    this.settings.panel_blur,
                    this.settings.window_opacity,
                ));
                this.settings.save();
                cx.notify();
            }));
        let accents = self.render_accent_picker(cx);
        let description = match &self.local_theme {
            Some(theme) => crate::ui_format!("Active CSS theme: {}", "Текущая CSS-тема: {}", theme.name),
            None => "Use the system appearance or choose a preset.".to_string(),
        };
        self.motion_card(cx)
            .child(self.motion.row(settings_row(IconName::SunMoon, "Theme", description, cx)))
            .child(self.motion.row(themes))
            .child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(
                settings_row(
                    IconName::Pipette,
                    "Accent color",
                    "Override the theme's accent, or reset to use the theme's own.",
                    cx,
                )
                .children(reset)),
            )
            .child(self.motion.row(div().pl(px(ROW_INDENT)).child(accents)))
            .child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(self.render_effect_slider(
                IconName::Droplets,
                "Background opacity",
                "Lower the tint to reveal more of the desktop behind the window.",
                &self.opacity_slider,
                format!("{:.0}%", self.settings.window_opacity),
                cx,
            )))
            // Nothing shows through an opaque window, so there is nothing to blur.
            .when(self.settings.window_opacity < 100.0, |card| {
                card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(
                    settings_row(
                        IconName::Blend,
                        "Background blur",
                        if cfg!(windows) {
                            "Soften the desktop behind the window. Dragging the window may stutter."
                        } else {
                            "Soften the desktop behind the window. The system controls blur strength."
                        },
                        cx,
                    )
                    .child(blur)),
                )
            })
            .when(show_vibrancy, |card| {
                card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(self.render_effect_slider(
                    IconName::Sparkles,
                    "Vibrancy",
                    "Adjust the intensity of your wallpaper-derived colors.",
                    &self.vibrancy_slider,
                    format!("{:.0}%", self.settings.dynamic_vibrancy),
                    cx,
                )))
            })
    }

    fn render_general_card(&self, cx: &mut Context<Self>) -> Div {
        let language = RadioGroup::horizontal("interface-language")
            .child(Radio::new("language-ru").label("Русский"))
            .child(Radio::new("language-en").label("English"))
            .selected_index(Some(if crate::i18n::russian() { 0 } else { 1 }))
            .on_click(cx.listener(|this, index: &usize, window, cx| {
                this.settings.language = if *index == 0 { "ru".into() } else { "en".into() };
                crate::i18n::set_language(&this.settings.language);
                this.rebind_settings_search(window, cx);
                this.refresh_tray_battery();
                crate::tray::refresh_language();
                this.settings.save();
                cx.refresh_windows();
            }));
        let card = self.motion_card(cx)
            .child(self.motion.row(settings_row(IconName::Settings, crate::i18n::text("Language"), crate::i18n::text("Interface language"), cx).child(language)))
            .child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(self.render_switch_row(
                "startup-switch",
                IconName::Power,
                "Launch on startup",
                "Open OpenMouse+ automatically when you log in.",
                self.settings.launch_on_startup,
                cx,
            )))
            .child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(self.render_switch_row(
                "auto-updates-switch",
                IconName::Sparkles,
                "Automatic update checks",
                "Check for newer releases at startup and every 6 hours.",
                self.settings.auto_check_updates,
                cx,
            )));
        if cfg!(target_os = "macos") {
            card.child(settings_divider(cx)).child(self.render_switch_row(
                "dock-switch",
                IconName::AppWindow,
                "Show icon in Dock",
                "Keep OpenMouse+ in the Dock. Turn off to run from the menu bar only.",
                self.settings.show_in_dock,
                cx,
            ))
        } else {
            card
        }
    }

    fn render_devices_card(&self, cx: &mut Context<Self>) -> Div {
        let sound = self.render_switch_row(
            "save-sound",
            IconName::Volume2,
            "Sound when a change is saved",
            "A short, quiet chime once your mouse has accepted a change.",
            self.settings.save_sound,
            cx,
        );
        self.motion_card(cx).child(self.motion.row(self.render_switch_row(
            "instant-apply-switch",
            IconName::Zap,
            "Apply changes instantly",
            "On: every change is written to the mouse as you make it. Off: changes are held until you press Apply Changes in the bar at the bottom.",
            self.settings.instant_apply,
            cx,
        )))
        .child(self.motion.decoration(settings_divider(cx)))
        .child(self.motion.row(sound))
    }

    fn render_autopilot_card(&self, cx: &mut Context<Self>) -> Div {
        let settings = &self.settings;
        let mut card = self.motion_card(cx).child(self.motion.row(self.render_switch_row(
            "autopilot-switch",
            IconName::BatteryLow,
            battery_text("Lower the polling rate on low battery", "Снижать частоту опроса при низком заряде"),
            battery_text(
                "Changes supported mice only. Restores the previous rate when charging starts or you turn this off.",
                "Только для совместимых мышей. Прежняя частота вернётся при зарядке или отключении этой функции.",
            ),
            settings.battery_autopilot_enabled,
            cx,
        )));
        let recommended = Button::new("autopilot-recommended").compact()
            .label(battery_text("Use preset", "Применить"))
            .on_click(cx.listener(|this, _, _, cx| this.auto_configure_autopilot(cx)));
        if !settings.battery_autopilot_enabled || settings.autopilot_low_battery_threshold != 20
            || settings.autopilot_saver_polling_hz != 500 || !settings.autopilot_notifications
        {
            card = card.child(self.motion.decoration(settings_divider(cx)))
                .child(self.motion.row(settings_row(
                    IconName::BatteryMedium,
                    battery_text("Recommended preset", "Рекомендуемый режим"),
                    battery_text(
                        "Enable Autopilot with notifications and a 500 Hz limit at 20% charge.",
                        "Включить автопилот и уведомления. При заряде 20% частота снизится до 500 Гц.",
                    ),
                    cx,
                ).child(recommended)));
        }
        if !settings.battery_autopilot_enabled {
            return card;
        }
        let mut thresholds = segmented(cx);
        for level in [10u8, 15, 20, 25, 30, 35, 40] {
            thresholds = thresholds.child(self.chip(
                format!("autopilot-{level}"), format!("{level}%"),
                settings.autopilot_low_battery_threshold == level, cx,
                move |this, cx| {
                    this.settings.autopilot_low_battery_threshold = level;
                    this.settings.save();
                    this.reconcile_battery_autopilot(cx);
                    cx.notify();
                },
            ));
        }
        let restore = settings.autopilot_low_battery_threshold + 5;
        let mut rates = segmented(cx);
        for hz in [125u32, 250, 500, 1000] {
            rates = rates.child(self.named_chip(
                format!("autopilot-hz-{hz}"), crate::ui_format!("{hz} Hz", "{hz} Гц"),
                settings.autopilot_saver_polling_hz == hz, cx,
                move |this, cx| {
                    this.settings.autopilot_saver_polling_hz = hz;
                    this.settings.save();
                    this.reconcile_battery_autopilot(cx);
                    cx.notify();
                },
            ));
        }
        card.child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(settings_row(
                IconName::BatteryLow,
                battery_text("Start saving at", "Включать экономию при заряде"),
                crate::ui_format!(
                    "Without a cable, the original rate returns at {restore}%.",
                    "Без кабеля прежняя частота вернётся при заряде {restore}%.",
                ),
                cx,
            )))
            .child(self.motion.row(div().pl(px(ROW_INDENT)).child(thresholds)))
            .child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(settings_row(
                IconName::Mouse,
                battery_text("Polling rate limit", "Ограничение частоты опроса"),
                battery_text(
                    "Uses the nearest supported rate at or below this value, or the mouse’s lowest setting.",
                    "Автопилот выберет ближайшую доступную частоту в пределах лимита или минимальную для мыши.",
                ),
                cx,
            )))
            .child(self.motion.row(div().pl(px(ROW_INDENT)).child(rates)))
            .child(self.motion.decoration(settings_divider(cx)))
            .child(self.motion.row(self.render_switch_row(
                "autopilot-alert-switch", IconName::Bell,
                battery_text("Rate change notifications", "Уведомления о смене частоты"),
                battery_text(
                    "Show when Autopilot changes or restores the polling rate.",
                    "Сообщать, когда автопилот изменит или восстановит частоту опроса.",
                ),
                settings.autopilot_notifications, cx,
            )))
    }

    fn render_notifications_card(&self, cx: &mut Context<Self>) -> Div {
        let mut card = self.motion_card(cx).child(self.motion.row(self.render_switch_row(
            "tray-battery-switch",
            IconName::BatteryMedium,
            "Show battery in system tray",
            "Display the active wireless mouse's battery level in the tray icon and menu.",
            self.settings.tray_battery_enabled,
            cx,
        )));
        if cfg!(windows) {
            card = card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(self.render_switch_row(
                "tray-pin-switch",
                IconName::Pin,
                "Keep the icon on the taskbar",
                "Show the tray icon next to the clock instead of behind the ^ arrow.",
                self.settings.tray_pinned,
                cx,
            )));
        }
        if self.settings.tray_battery_enabled {
            card = card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(self.render_switch_row(
                "tray-time-switch",
                IconName::BatteryMedium,
                battery_text("Time estimate in the tooltip", "Прогноз в подсказке"),
                battery_text(
                    "Hover over the tray icon to see how long the battery will last or how soon it will be full.",
                    "Наведите курсор на значок в трее, чтобы узнать, на сколько хватит заряда или когда завершится зарядка.",
                ),
                self.settings.tray_battery_estimate,
                cx,
            )));
            let selected = crate::tray::TrayBatteryTheme::ALL
                .iter()
                .position(|t| *t == self.settings.tray_battery_theme);
            let themes = RadioGroup::horizontal("tray-battery-theme").flex_wrap()
                .children(crate::tray::TrayBatteryTheme::ALL.into_iter().map(|theme| {
                    let active = theme == self.settings.tray_battery_theme;
                    Radio::new(theme.as_str())
                        .label(ui_text(theme.label()))
                        .flex_1()
                        .min_w(rems(9.))
                        .p_3()
                        .border_1()
                        .rounded(cx.theme().radius)
                        .border_color(if active { cx.theme().primary } else { cx.theme().border })
                        .when(active, |this| this.bg(Hsla { a: 0.12, ..cx.theme().primary }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(ui_text(theme.description())),
                        )
                }))
                .selected_index(selected)
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    if let Some(&theme) = crate::tray::TrayBatteryTheme::ALL.get(*index) {
                        this.settings.tray_battery_theme = theme;
                        this.settings.save();
                        this.refresh_tray_battery();
                        cx.notify();
                    }
                }));
            card = card
                .child(self.motion.decoration(settings_divider(cx)))
                .child(self.motion.row(settings_row(
                    IconName::Palette,
                    "Tray icon theme",
                    "How the battery icon is drawn in the taskbar.",
                    cx,
                )))
                .child(self.motion.row(themes));
        }

        card = card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(self.render_switch_row(
            "low-battery-switch",
            IconName::BatteryLow,
            "Low battery alerts",
            battery_text(
                "Show a warning when the battery reaches the selected level.",
                "Предупреждать, когда заряд устройства снизится до выбранного уровня.",
            ),
            self.settings.low_battery_alert,
            cx,
        )));

        if self.settings.low_battery_alert {
            let threshold = self.settings.low_battery_threshold;
            let mut chips = segmented(cx);
            for level in [10u8, 15, 20, 25, 30] {
                chips = chips.child(self.chip(
                    format!("low-battery-{level}"),
                    format!("{level}%"),
                    threshold == level,
                    cx,
                    move |this, cx| {
                        this.settings.low_battery_threshold = level;
                        this.settings.save();
                        this.battery.reset_alerts();
                        this.refresh_tray_battery();
                        this.check_low_battery_alerts(cx);
                    },
                ));
            }
            let test = Button::new("test-low-battery")
                .compact()
                .label(crate::i18n::text("Test"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name = this
                        .active_battery_mouse_name()
                        .unwrap_or_else(|| battery_text("Wireless mouse", "Беспроводная мышь").to_owned());
                    this.notify_low_battery(&name, threshold, cx);
                }));
            card = card
                .child(self.motion.decoration(settings_divider(cx)))
                .child(self.motion.row(
                    settings_row(
                        IconName::Bell,
                        "Alert threshold",
                        "Notifies once at or below this level, then resets after charging.",
                        cx,
                    )
                    .child(test)),
                )
                .child(self.motion.row(div().pl(px(ROW_INDENT)).child(chips)));
        }

        card = card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(self.render_switch_row(
            "full-charge-switch",
            IconName::BatteryMedium,
            battery_text("Full charge notification", "Уведомление о полной зарядке"),
            battery_text(
                "Notify once when the battery reaches 100% while charging.",
                "Сообщать один раз за цикл зарядки, когда заряд достигнет 100%.",
            ),
            self.settings.full_charge_alert,
            cx,
        )));

        card = card.child(self.motion.decoration(settings_divider(cx))).child(self.motion.row(self.render_switch_row(
            "overlay-switch",
            IconName::Bell,
            "Game notifications",
            "Show a message on screen when a game with a profile launches or closes. Appears over the game without taking focus.",
            self.settings.overlay_enabled,
            cx,
        )));

        if self.settings.overlay_enabled || self.settings.low_battery_alert || self.settings.full_charge_alert
            || (self.settings.battery_autopilot_enabled && self.settings.autopilot_notifications)
        {
            let mut corners = segmented(cx);
            for corner in crate::native_window::OverlayCorner::ALL {
                corners = corners.child(self.chip(
                    format!("corner-{}", corner.as_str()),
                    corner.label().to_string(),
                    self.settings.overlay_corner == corner,
                    cx,
                    move |this, cx| {
                        this.settings.overlay_corner = corner;
                        this.settings.save();
                        // Show it where it will appear, even when only battery alerts are on.
                        this.overlay = crate::overlay::show(
                            cx,
                            this.overlay.take(),
                            "Notifications will appear here.".into(),
                            false,
                            corner,
                        );
                        if this.settings.overlay_sound {
                            crate::audio::play(crate::audio::Chime::Success);
                        }
                    },
                ));
            }
            card = card
                .child(self.motion.decoration(settings_divider(cx)))
                .child(self.motion.row(self.render_switch_row(
                    "overlay-sound",
                    IconName::Volume2,
                    "Play a sound",
                    "A short, quiet chime with each on-screen notification.",
                    self.settings.overlay_sound,
                    cx,
                )))
                .child(self.motion.decoration(settings_divider(cx)))
                .child(self.motion.row(settings_row(
                    IconName::PictureInPicture2,
                    "Notification position",
                    "Which corner of the screen notifications appear in.",
                    cx,
                )))
                .child(self.motion.row(div().pl(px(ROW_INDENT)).child(corners)));
        }

        card
    }

    /// The logs folder, with a button that opens it.
    fn render_troubleshooting_card(&self, cx: &mut Context<Self>) -> Div {
        let open = Button::new("open-logs").compact().label(crate::i18n::text("Open folder")).on_click(cx.listener(
            |this, _, _, cx| match crate::logging::dir().filter(|dir| std::fs::create_dir_all(dir).is_ok()) {
                Some(dir) => cx.open_with_system(&dir),
                None => this.show_toast("Couldn't open the logs folder.", true, cx),
            },
        ));
        self.motion_card(cx).child(self.motion.row(
            settings_row(
                IconName::FolderOpen,
                "Logs and crash reports",
                "Saved only on this computer. Nothing is sent.",
                cx,
            )
            .child(open)),
        )
    }

    pub(super) fn rebind_settings_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.settings_search.as_ref().map(|(state,_)| state.read(cx).value().to_string()).unwrap_or_default();
        let state = cx.new(|cx| InputState::new(window,cx)
            .placeholder(crate::i18n::text("Search settings")).default_value(query));
        let observe = cx.subscribe(&state, |_,_,event: &InputEvent,cx| {
            if matches!(event, InputEvent::Change) { cx.notify(); }
        });
        self.settings_search = Some((state,observe));
    }

    pub(super) fn render_settings(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let query = self.settings_search.as_ref().map(|(s,_)| s.read(cx).value().to_string()).unwrap_or_default();
        let words = normalized_search(&query);
        let muted = cx.theme().muted_foreground;
        let mut content = div().w_full().max_w(px(920.)).p(px(PAGE_PAD)).flex().flex_col().gap_5()
            .child(self.motion.row(page_heading("Settings", "Appearance, device behavior and notifications.", cx)));
        if let Some((input,_)) = &self.settings_search {
            content = content.child(self.motion.row(div().w_full().min_w_0().child(
                Input::new(input).cleanable(true).prefix(Icon::new(IconName::Search).size(px(15.)).text_color(muted))
            )));
        }
        let mut found = false;
        for (index, (title, keywords)) in SETTINGS_INDEX.iter().enumerate() {
            let title = if index == 4 { battery_text("Battery Autopilot", "Автопилот батареи") } else { *title };
            if !section_matches(&words, title, keywords) { continue; }
            found = true;
            let heading = div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().foreground).child(ui_text(title));
            let heading = self.motion.row(heading);
            // Render the real controls (including their dependent rows) in place.
            let card = match index {
                0 => self.render_appearance_card(cx),
                1 => self.render_general_card(cx),
                2 => self.render_devices_card(cx),
                3 => self.render_notifications_card(cx),
                4 => self.render_autopilot_card(cx),
                _ => self.render_troubleshooting_card(cx),
            };
            content = content.child(settings_section(heading, card));
        }
        if !found {
            content = content.child(self.motion.row(settings_card(cx).child(
                div().text_sm().text_color(muted).child(crate::i18n::text("No settings found. Try a shorter search."))
            )));
        }
        div().size_full().overflow_y_scrollbar().child(content).into_any_element()
    }

    fn render_effect_slider(
        &self,
        icon: IconName,
        label: &'static str,
        description: &'static str,
        state: &Option<Entity<SliderState>>,
        value_text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let slider = match state {
            Some(state) => div().child(Slider::new(state)).into_any_element(),
            None => div().into_any_element(),
        };
        let value = div()
            .font_family(cx.theme().mono_font_family.clone())
            .text_xs()
            .text_color(cx.theme().foreground)
            .child(ui_text(value_text));
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(settings_row(icon, label, description, cx).child(value))
            .child(div().pl(px(ROW_INDENT)).child(slider))
            .into_any_element()
    }
}

// The two vocabularies stay searchable even while switching language.
const SETTINGS_INDEX: &[(&str, &str)] = &[
    ("Appearance", "appearance theme dark light accent color colour background blur opacity vibrancy tint wallpaper внешний вид оформление тема темы светлая тёмная акцент цвет фона обои прозрачность размытие насыщенность"),
    ("General", "general language english russian startup launch automatic update checks updates dock windows основные общие язык интерфейса русский английский english автозапуск входе автоматически проверка обновления"),
    ("Devices", "devices save sound instant apply changes mouse устройство устройства мышь мыши звук при сохранении применять изменения сразу мгновенно"),
    ("Tray & notifications", "system tray battery full charge low alerts notifications game overlay sound position corner icon taskbar threshold estimate tooltip time прогноз время батареи зарядка заряд низкий полный уведомления оповещения значок трей трее панель задач угол игры игровых звук положение порог подсказка оверлей"),
    ("Battery Autopilot", "autopilot battery charge polling rate power saving low threshold restore limit hz 500 1000 автопилот батареи заряд низкий экономия энергии энергосбережение частота опроса частоты порог восстановление ограничение гц мышь"),
    ("Troubleshooting", "logs crash reports troubleshooting diagnostics журнал логи отчёты сбоях диагностика устранение неполадок ошибки"),
];

fn normalized_search(s: &str) -> String { s.trim().to_lowercase().replace('ё', "е") }

fn section_matches(words: &str, title: &str, keywords: &str) -> bool {
    if words.is_empty() { return true; }
    let haystack = normalized_search(&format!("{} {keywords}",crate::i18n::tr(title)));
    words.split_whitespace().all(|w| haystack.contains(w))
}

#[cfg(test)]
mod search_tests {
    use super::{SETTINGS_INDEX, section_matches, normalized_search};
    #[test]
    fn words_are_order_independent_in_both_languages() {
        let hits = |q| SETTINGS_INDEX.iter().filter(|(title, words)| section_matches(&normalized_search(q),title,words)).count();
        assert_eq!(hits("ОПРОСА  частота"),1);
        assert_eq!(hits("alerts BATTERY"),1);
        assert_eq!(hits("отчеты"),1);
        assert_eq!(hits(""), SETTINGS_INDEX.len());
        assert_eq!(hits("battery language"),0);
    }
}
