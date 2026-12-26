//! Read-only layout fixtures for the fork's 1.5.0 interactions.
use super::*;

#[::core::prelude::v1::test]
#[ignore = "writes Windows render captures from simulated profile and mouse readings"]
fn native_plus_review() {
    run_windows_review(Review::Plus);
}

pub(super) async fn review(
    hwnd: usize,
    handle: AnyWindowHandle,
    view: Entity<AppView>,
    out: PathBuf,
    cx: &mut AsyncApp,
) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    cx.update_window(handle, |_, window, cx| {
        crate::theme::apply_choice(ThemeChoice::Dark, None, 100., 1., None, Some(window), cx);
        view.update(cx, |app, cx| {
            app.rebind_settings_search(window, cx);
            app.settings_search
                .as_ref()
                .unwrap()
                .0
                .update(cx, |s, cx| s.set_value("опроса", window, cx));
            app.set_page(Page::Settings, cx);
        });
    })?;
    still(hwnd, out.join("autopilot-search.png"), cx).await?;
    view.update(cx, |app, cx| {
        let mut profile = app.profile_for(GAME, MOUSE).unwrap();
        let mut check =
            crate::turnscale_check::Check::pending(38.1, &profile, &Default::default(), Some(1600.)).unwrap();
        check.measured_cm = Some(38.44);
        profile.turnscale_check = Some(check);
        app.profiles.set(GAME, MOUSE, profile, false);
        app.profile_editor = Some(GAME.into());
        app.profile_device = Some(MOUSE.into());
        app.devices.tab = DeviceTab::Performance;
        app.turnscale_page = Some(turnscale_panel::MatchPage::visual_fixture((GAME.into(), MOUSE.into())));
        app.set_page(Page::Games, cx);
    });
    still(hwnd, out.join("transfer.png"), cx).await?;
    cx.update_window(handle, |_, window, _| window.resize(size(px(980.), px(640.))))?;
    still(hwnd, out.join("transfer-compact.png"), cx).await?;
    use crate::turnscale_check::CheckMode;
    for (name, mode, measured) in [
        ("transfer-warning", CheckMode::Requested, Some(30.48)),
        ("transfer-waiting", CheckMode::Requested, None),
        ("transfer-paused", CheckMode::Paused, None),
    ] {
        view.update(cx, |app, cx| {
            let mut profile = app.profile_for(GAME, MOUSE).unwrap();
            let check = profile.turnscale_check.as_mut().unwrap();
            check.mode = mode;
            check.measured_cm = measured;
            app.profiles.set(GAME, MOUSE, profile, false);
            cx.notify();
        });
        still(hwnd, out.join(format!("{name}.png")), cx).await?;
    }
    view.update(cx, |app, cx| {
        app.profile_editor = None;
        app.devices.open = Some(MOUSE.into());
        app.devices.tab = DeviceTab::Overview;
        app.set_page(Page::Overview, cx);
    });
    still(hwnd, out.join("device.png"), cx).await?;
    for (screen, delta) in [("history", -460.), ("usage", -1800.)] {
        scroll(handle, delta, cx)?;
        still(hwnd, out.join(format!("{screen}.png")), cx).await?;
    }
    let art = dirs::cache_dir()
        .unwrap()
        .join("openmouse/device-art/logitech-pro-x2-superstrike@768p.png");
    if art.is_file() {
        view.update(cx,|app,cx| {
            let tile = &mut app.devices.tiles[0];
            tile.name = "PRO X2 SUPERSTRIKE".into();
            tile.stock_art = Some(art.clone());
            tile.art=Some(LoadedArt {path:art,placement:None});
            let TileStatus::Connected(r) = &mut tile.status else {unreachable!()};
            r.onboard_profiles = true;
            r.onboard_profiles_writable = true;
            r.mode=Some("Onboard".into());
            app.devices.onboard_key=Some(MOUSE.into());
            let buttons = ["Left click","Right click","Middle click","Back","Forward"].map(|a| serde_json::json!({"action":a}));
            app.devices.onboard = Some(serde_json::from_value(serde_json::json!({
                "profiles":[{"sector":1,"enabled":true,"isCurrent":true,"buttonAssignments":buttons,"gShiftAssignments":buttons}]
            })).unwrap());
            app.devices.tab=DeviceTab::Buttons;
            cx.notify();
        });
        still(hwnd, out.join("buttons.png"), cx).await?;
        view.update(cx, |app, cx| {
            app.devices.button_gshift = true;
            cx.notify();
        });
        scroll(handle, -340., cx)?;
        still(hwnd, out.join("g-shift.png"), cx).await?;
        view.update(cx, |app, cx| app.pick_button(4, true, None, cx));
        still(hwnd, out.join("assignment.png"), cx).await?;
    }
    ensure!(
        view.read_with(cx, |app, _| app.hid.is_none()),
        "fixture contacted a device"
    );
    Ok(())
}

fn scroll(handle: AnyWindowHandle, delta: f32, cx: &mut AsyncApp) -> Result<()> {
    cx.update_window(handle, |_, window, cx| {
        let viewport = window.viewport_size();
        window.dispatch_event(
            PlatformInput::ScrollWheel(ScrollWheelEvent {
                position: point(viewport.width * 0.67, viewport.height * 0.8),
                delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                ..Default::default()
            }),
            cx,
        );
    })?;
    Ok(())
}
