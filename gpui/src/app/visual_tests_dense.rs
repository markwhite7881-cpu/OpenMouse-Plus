//! Read-only native layout fixture for localized settings, including the reported 35,000 DPI row.
use super::*;

thread_local! {
    pub(in crate::app) static PROFILE_TITLE: std::cell::Cell<Option<Bounds<Pixels>>> =
        const { std::cell::Cell::new(None) };
    pub(in crate::app) static DPI_ROW: std::cell::Cell<Option<(Bounds<Pixels>, Bounds<Pixels>)>> =
        const { std::cell::Cell::new(None) };
}

#[::core::prelude::v1::test]
#[ignore = "checks native RU/EN layout and writes window captures"]
fn native_dense_layout_review() {
    run_windows_review(Review::Dense);
}

pub(super) async fn review(
    hwnd: usize, handle: AnyWindowHandle, view: Entity<AppView>, out: PathBuf, cx: &mut AsyncApp,
) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update_window(handle, |_, window, cx| {
        crate::theme::apply_choice(ThemeChoice::Dark, None, 100., 1., None, Some(window), cx);
    })?;
    view.update(cx, |app, _| {
        app.credits_refreshed = true;
        app.settings.turnscale_auto_reference = None;
        app.settings.tray_battery_enabled = true;
        app.settings.low_battery_alert = true;
        if let Some(game) = app.games.iter_mut().find(|g| g.id == GAME) {
            game.name = "Тренировочный полигон для проверки чувствительности мыши".into();
        }
        let TileStatus::Connected(mouse) = &mut app.devices.tiles[0].status else { unreachable!() };
        mouse.dpi = Some(35000.);
        mouse.polling_rates = vec![125, 250, 500, 1000, 2000, 4000, 8000];
        let controls = mouse.controls.as_mut().unwrap();
        controls.dpi.max = 35000.;
        controls.dpi_presets = vec![400., 800., 1600., 3200., 6400., 8000.];
        let TileStatus::Connected(keyboard) = &mut app.devices.tiles[1].status else { unreachable!() };
        keyboard.keyboard.actuation = true;
        keyboard.keyboard.remap = true;
        keyboard.keyboard.lighting = true;
        app.keyboard.set_layout_fixture();
        app.update_available = Some(serde_json::from_value(serde_json::json!({
            "version":"9.9.0", "notes":"Обновлены настройки чувствительности и совместимости устройств.",
            "platforms": { "windows-x86_64": { "url":"", "sha256":"" } }
        })).unwrap());
    });
    let mut single_line = true;
    for (language, width, height) in [("ru", 1180., 760.), ("ru", 1100., 700.), ("ru", 980., 640.), ("en", 980., 640.)] {
        crate::i18n::set_language(language);
        cx.update_window(handle, |_, window, _| window.resize(size(px(width), px(height))))?;
        for (screen, page, tile, tab) in [
            ("mouse", Page::Overview, Some(0), DeviceTab::Overview),
            ("games", Page::Games, None, DeviceTab::Overview),
            ("short-profile", Page::Games, None, DeviceTab::Performance),
            ("profile", Page::Games, None, DeviceTab::Performance),
            ("actuation", Page::Overview, Some(1), DeviceTab::Actuation),
            ("keys", Page::Overview, Some(1), DeviceTab::Keys),
            ("lighting", Page::Overview, Some(1), DeviceTab::Lighting),
            ("settings", Page::Settings, None, DeviceTab::Overview),
            ("updates", Page::Updates, None, DeviceTab::Overview),
            ("plugins", Page::Plugins, None, DeviceTab::Overview),
            ("about", Page::About, None, DeviceTab::Overview),
        ] {
            if width == 1100. && screen != "mouse" { continue; }
            DPI_ROW.set(None);
            PROFILE_TITLE.set(None);
            view.update(cx, |app, cx| {
                app.devices.selected = tile.unwrap_or(0);
                app.devices.open = tile.map(|index| app.devices.tiles[index].key.clone());
                app.devices.tab = tab;
                app.profile_editor = match screen {
                    "profile" => Some(GAME.into()),
                    "short-profile" => Some("deadlock".into()),
                    _ => None,
                };
                app.profile_device = app.profile_editor.as_ref().map(|_| MOUSE.into());
                app.set_page(page, cx);
                cx.notify();
            });
            still(hwnd, out.join(format!("{language}-{width}-{screen}.png")), cx).await?;
            if matches!(screen, "profile" | "short-profile") {
                let bounds = PROFILE_TITLE.get().context("game title was not drawn")?;
                let max_height = if screen == "short-profile" { px(44.) } else { px(120.) };
                ensure!(bounds.size.width >= px(235.) && bounds.size.height <= max_height,
                    "{language} {width} {screen}: unreadable game title {bounds:?}");
            }
            if screen == "settings" {
                for (section, delta) in [("notifications", -950.), ("end", -3000.)] {
                    cx.update_window(handle, |_, window, cx| {
                        let viewport = window.viewport_size();
                        window.dispatch_event(PlatformInput::ScrollWheel(ScrollWheelEvent {
                            position: point(viewport.width * 0.7, viewport.height * 0.7),
                            delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                            ..Default::default()
                        }), cx);
                    })?;
                    still(hwnd, out.join(format!("{language}-{width}-{screen}-{section}.png")), cx).await?;
                }
            }
            if screen == "mouse" {
                let (label, controls) = DPI_ROW.get().context("DPI controls not drawn")?;
                let scale = cx.update_window(handle, |_, window, _| window.scale_factor())?;
                eprintln!("{language} {width} at {scale}x: DPI label {label:?}, controls {controls:?}");
                // At text_sm a single line plus top padding fits in 27 logical pixels.
                single_line &= label.size.height <= px(27.);
                ensure!(label.right() <= controls.left() || label.bottom() <= controls.top(), "overlapping DPI controls");
                ensure!(controls.right() <= px(width), "DPI controls outside the window");
            }
        }
    }
    ensure!(single_line, "DPI label wrapped at a supported window width");
    ensure!(view.read_with(cx, |app, _| app.hid.is_none()), "fixture contacted a device");
    Ok(())
}
