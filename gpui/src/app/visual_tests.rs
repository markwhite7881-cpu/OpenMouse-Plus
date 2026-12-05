//! Opt-in Windows render capture. Run only this ignored test in its own process.
//! The fixture bypasses startup, device discovery, game watchers, profiles on
//! disk and the tray. A transparent input shield keeps the fixture read-only.

use super::*;
use anyhow::{anyhow, ensure, Context as _, Result};
use futures::channel::oneshot;
use image::RgbaImage;
use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use std::path::{Path, PathBuf};
use std::time::Instant;

const MOUSE: &str = "mock:visual-mx-master";
const GAME: &str = "counter-strike-2";
const PRACTICE: &str = "mock-visual-practice-range";
const INTERVAL: Duration = Duration::from_millis(40);

struct ReviewWindow(Entity<AppView>);

impl Render for ReviewWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .capture_key_down(|_, _, cx| cx.stop_propagation())
            .child(self.0.clone())
            .child(div().absolute().inset_0().occlude())
    }
}

fn fixture(cx: &mut Context<AppView>) -> AppView {
    let mut app = AppView::default();
    app.settings.theme = ThemeChoice::Dark;
    app.settings.turnscale_reference_cm = Some(38.1);
    app.update_available = None;
    app.installed_themes.clear();
    app.opacity_slider = Some(cx.new(|_| SliderState::new().min(MIN_OPACITY).max(100.).step(1.).default_value(100.)));
    app.vibrancy_slider = Some(cx.new(|_| SliderState::new().min(0.).max(MAX_VIBRANCY).step(1.).default_value(100.)));
    app.games = games::load_catalog();
    for game in &mut app.games {
        game.installed = matches!(game.id.as_str(), GAME | "valorant" | "apex-legends" | "deadlock");
    }
    app.profiles.set(
        GAME,
        MOUSE,
        crate::profiles::GameProfile {
            dpi: Some(1200.),
            turnscale_gain: Some(0.022),
            auto_apply: true,
            ..Default::default()
        },
        false,
    );
    let status = serde_json::json!({
        "dpi": 1600, "pollingRateHz": 125, "batteryPercent": 82, "connectionType": "Wireless",
        "firmware": ["12.0.3"], "methods": ["setDpi"], "supportedPollingRates": []
    });
    let controls = crate::hid::Controls {
        dpi: crate::hid::DpiBounds {
            min: 200.,
            max: 8000.,
            step: 50.,
            options: Vec::new(),
        },
        dpi_presets: vec![400., 800., 1200., 1600., 3200.],
        surface_modes: Vec::new(),
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../public/devices");
    let tile = |key: &str, name: &str, brand: &str, file: &str, keyboard, status| Tile {
        keyboard,
        key: key.into(),
        name: name.into(),
        default_name: name.into(),
        brand: brand.into(),
        display_brand: brand.into(),
        art: Some(LoadedArt {
            path: dir.join(file),
            placement: None,
        }),
        status,
    };
    app.devices.tiles = vec![
        tile(
            MOUSE,
            "MX Master 4",
            "Logitech",
            "logitech-mx-master-4.png",
            false,
            TileStatus::Connected(DeviceReadout::from_status(&status, Some(controls), Default::default())),
        ),
        tile(
            "mock:visual-ace68",
            "ACE68 V2",
            "MCHOSE",
            "mchose-ace68-v2.png",
            true,
            TileStatus::Connected(DeviceReadout::from_status(
                &serde_json::json!({"connectionType":"USB","pollingRateHz":1000}),
                None,
                Default::default(),
            )),
        ),
    ];
    app
}

fn first_frame(capture: &crate::turnscale_wgc::WindowCapture) -> Result<RgbaImage> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(frame) = capture.review_frame()? {
            ensure!(
                frame.width() >= 720 && frame.height() >= 450,
                "unexpected window size {:?}",
                frame.dimensions()
            );
            let (lo, hi) = frame
                .as_raw()
                .chunks_exact(4)
                .step_by(29)
                .fold((255u8, 0u8), |(lo, hi), p| (lo.min(p[0]), hi.max(p[0])));
            if hi.saturating_sub(lo) > 60 {
                return Ok(frame);
            }
        }
        ensure!(Instant::now() < deadline, "no painted frame from the fixture window");
        std::thread::sleep(Duration::from_millis(8));
    }
}

async fn still(hwnd: usize, path: PathBuf, cx: &AsyncApp) -> Result<()> {
    futures_timer::Delay::new(Duration::from_millis(850)).await;
    cx.background_executor()
        .spawn(async move {
            let capture = crate::turnscale_wgc::WindowCapture::new(hwnd).map_err(|e| anyhow!(e))?;
            first_frame(&capture)?
                .save(&path)
                .with_context(|| format!("save {}", path.display()))
        })
        .await
}

/// Keep the reader on its own thread while GPUI continues to draw at the
/// display's refresh rate. Encode PNGs only after the transition finishes.
async fn motion_frames(
    hwnd: usize,
    output: PathBuf,
    samples: u32,
    cx: &mut AsyncApp,
    start_motion: impl FnOnce(&mut AsyncApp),
) -> Result<()> {
    let (ready, wait_ready) = oneshot::channel();
    let (start, go) = std::sync::mpsc::channel();
    let worker = cx.background_executor().spawn(async move {
        let capture = crate::turnscale_wgc::WindowCapture::new(hwnd).map_err(|e| anyhow!(e))?;
        let mut latest = first_frame(&capture)?;
        let mut frames = vec![latest.clone()];
        let _ = ready.send(());
        go.recv_timeout(Duration::from_secs(5))?;
        let origin = Instant::now();
        for index in 1..=samples {
            std::thread::sleep((origin + INTERVAL * index).saturating_duration_since(Instant::now()));
            if let Some(next) = capture.review_frame()? {
                latest = next;
            }
            frames.push(latest.clone());
        }
        std::fs::create_dir_all(&output)?;
        let changes = frames.windows(2).filter(|pair| pair[0] != pair[1]).count();
        ensure!(
            changes >= 2,
            "{} expected an intermediate animation frame, saw {changes} changes", output.display()
        );
        for (i, image) in frames.into_iter().enumerate() {
            image.save(output.join(format!("frame-{i:02}.png")))?;
        }
        Ok::<_, anyhow::Error>(())
    });
    if wait_ready.await.is_err() {
        return worker.await;
    }
    start_motion(cx);
    start.send(())?;
    worker.await
}

async fn review(hwnd: usize, handle: AnyWindowHandle, view: Entity<AppView>, out: PathBuf, cx: &mut AsyncApp) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    for (palette, name) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light")] {
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |app, cx| {
                app.settings.theme = palette;
                app.devices.open = None;
                app.profile_editor = None;
                app.set_page(Page::Overview, cx);
            });
            crate::theme::apply_choice(palette, None, 100., 1., None, Some(window), cx);
        })?;
        still(hwnd, out.join(format!("{name}-devices.png")), cx).await?;
        view.update(cx, |app, cx| {
            app.devices.open = Some(MOUSE.into());
            app.devices.tab = DeviceTab::Overview;
            cx.notify();
        });
        still(hwnd, out.join(format!("{name}-device-settings.png")), cx).await?;
        view.update(cx, |app, cx| {
            app.devices.open = None;
            cx.notify();
        });
        if palette == ThemeChoice::Dark {
            futures_timer::Delay::new(Duration::from_millis(750)).await;
            motion_frames(hwnd, out.join("motion"), 16, cx, |cx| {
                view.update(cx, |app, cx| app.set_page(Page::Games, cx));
            })
            .await?;
        } else {
            view.update(cx, |app, cx| app.set_page(Page::Games, cx));
        }
        still(hwnd, out.join(format!("{name}-games.png")), cx).await?;
        view.update(cx, |app, cx| {
            app.profile_editor = Some(GAME.into());
            app.profile_device = Some(MOUSE.into());
            app.devices.tab = DeviceTab::Performance;
            app.turnscale_page = Some(turnscale_panel::MatchPage::visual_fixture((GAME.into(), MOUSE.into())));
            cx.notify();
        });
        still(hwnd, out.join(format!("{name}-profile.png")), cx).await?;
        view.update(cx, |app, cx| {
            let profile = app.profile_for(GAME, MOUSE);
            let executables = app.games.iter().find(|g| g.id == GAME).unwrap().executables.clone();
            app.turnscale_page.as_mut().unwrap().visual_learning(profile, executables);
            cx.notify();
        });
        still(hwnd, out.join(format!("{name}-learning.png")), cx).await?;
        if palette == ThemeChoice::Dark {
            motion_frames(hwnd, out.join("learning-motion"), 16, cx, |_| {}).await?;
            view.update(cx, |app, cx| {
                let mut practice = app.games.iter().find(|g| g.id == GAME).unwrap().clone();
                practice.id = PRACTICE.into();
                practice.name = "Practice range".into();
                practice.artwork = None;
                practice.steam_app_id = None;
                practice.executables = vec!["practice-fixture.exe".into()];
                practice.custom = true;
                app.games.push(practice);
                app.profile_editor = Some(PRACTICE.into());
                app.turnscale_page = Some(turnscale_panel::MatchPage::visual_fixture((PRACTICE.into(), MOUSE.into())));
                cx.notify();
            });
            // Let the actual profile header record its artwork and screen bounds.
            futures_timer::Delay::new(Duration::from_millis(850)).await;
            motion_frames(hwnd, out.join("dust-motion"), 20, cx, |cx| {
                view.update(cx, |app, cx| {
                    app.removal_dust.start(PRACTICE, cx.reduce_motion());
                    app.profile_editor = None;
                    app.games.retain(|game| game.id != PRACTICE);
                    cx.notify();
                });
            }).await?;
        }
        view.update(cx, |app, cx| {
            app.profile_editor = None;
            app.set_page(Page::Settings, cx);
        });
        still(hwnd, out.join(format!("{name}-settings.png")), cx).await?;
    }
    cx.update_window(handle, |_, window, cx| {
        window.resize(size(px(980.), px(640.)));
        view.update(cx, |app, cx| {
            app.set_page(Page::Games, cx);
            app.profile_editor = Some(GAME.into());
            app.profile_device = Some(MOUSE.into());
            app.devices.tab = DeviceTab::Performance;
            app.turnscale_page = Some(turnscale_panel::MatchPage::visual_fixture((GAME.into(), MOUSE.into())));
            cx.notify();
        });
    })?;
    still(hwnd, out.join("compact-profile.png"), cx).await?;
    let frame = cx.update_window(handle, |_, window, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            app.set_page(Page::Overview, cx);
            let route = motion::Route::of(app);
            app.motion.frame(route, window, cx.reduce_motion())
        })
    })?;
    ensure!(
        frame.opacity == 1. && frame.offset == 0. && frame.outgoing.is_none(),
        "reduced motion must reach the destination immediately"
    );
    still(hwnd, out.join("reduced-motion.png"), cx).await?;
    ensure!(view.read_with(cx, |app, _| app.hid.is_none()), "unexpected device service");
    Ok(())
}

#[::core::prelude::v1::test]
#[ignore = "opens a native Windows render fixture and writes PNG frames"]
fn native_windows_review() {
    let output = std::env::var_os("OPENMOUSE_VISUAL_DIR")
        .map(PathBuf::from)
        .expect("set OPENMOUSE_VISUAL_DIR to the output directory");
    let result = std::rc::Rc::new(std::cell::RefCell::new(None));
    let completed = result.clone();
    application().with_assets(assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(false);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1180.), px(760.)), cx))),
            focus: true,
            window_background: WindowBackgroundAppearance::Opaque,
            ..TitleBar::window_options()
        };
        let view = cx.new(fixture);
        let inner = view.clone();
        let (handle, _) =
            gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| ReviewWindow(inner))).expect("open fixture");
        cx.activate(true);
        let hwnd = cx
            .update_window(handle, |_, window, _| {
                window.set_window_title("OpenMouse visual review");
                let RawWindowHandle::Win32(raw) = window.window_handle().unwrap().as_raw() else {
                    unreachable!()
                };
                raw.hwnd.get() as usize
            })
            .unwrap();
        cx.spawn(async move |cx| {
            let capture = review(hwnd, handle, view, output, cx).await;
            completed.replace(Some(capture));
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    result.take().expect("capture result").expect("native visual review");
}
