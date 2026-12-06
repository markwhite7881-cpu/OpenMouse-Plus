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

fn first_frame(capture: &crate::turnscale_wgc::WindowCapture) -> Result<(i64, RgbaImage)> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some((stamp, frame)) = capture.review_sample()? {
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
                return Ok((stamp, frame));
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
            first_frame(&capture)?.1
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
        let mut latest = first_frame(&capture)?.1;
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

/// Record only distinct WGC presentations and their compositor timestamps. The
/// fixed-rate GIF fixture duplicates frames, so its loop counter cannot time a spring.
async fn selection_trace(
    hwnd: usize,
    view: &Entity<AppView>,
    from: Page,
    to: Page,
    out: PathBuf,
    scale: f32,
    cx: &mut AsyncApp,
) -> Result<()> {
    use crate::turnscale_wgc::WindowCapture;
    view.update(cx, |app, cx| app.set_page(from, cx));
    futures_timer::Delay::new(Duration::from_millis(800)).await;
    let (ready, armed) = oneshot::channel();
    let (stamp, command) = std::sync::mpsc::channel();
    let worker = cx.background_executor().spawn(async move {
        let capture = WindowCapture::new(hwnd).map_err(|e| anyhow!(e))?;
        let (settled_stamp, settled) = first_frame(&capture)?;
        ready.send(()).ok();
        let origin: i64 = command.recv_timeout(Duration::from_secs(4))?;
        let deadline = Instant::now() + Duration::from_millis(850);
        let mut last_stamp = 0;
        let mut rows = Vec::new();
        let x = (184. * scale) as u32;
        let record = |image: &RgbaImage, stamp: i64| {
            // This column is inside the selection and clear of text in both rails.
            let mut longest = (0u32, 0u32);
            let mut start = None;
            for y in (50. * scale) as u32..image.height() {
                let bright = image.get_pixel(x, y)[0] > 180;
                if bright {
                    start.get_or_insert(y);
                } else if let Some(first) = start.take() {
                    if y - first > longest.1 - longest.0 {
                        longest = (first, y);
                    }
                }
            }
            let rail =
                image::imageops::crop_imm(image, 0, 0, (220. * scale) as u32, image.height())
                    .to_image();
            let snippet = image::imageops::crop_imm(
                image,
                (220. * scale) as u32,
                (30. * scale) as u32,
                (222. * scale) as u32,
                (200. * scale) as u32,
            )
            .to_image();
            (stamp, longest, snippet, rail)
        };
        rows.push(record(&settled, settled_stamp));
        while Instant::now() < deadline {
            if let Some((ts, image)) = capture.review_sample()? {
                if ts >= origin && ts > last_stamp {
                    rows.push(record(&image, ts));
                    last_stamp = ts;
                }
            } else {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        ensure!(rows.len() > 5, "too few actual compositor presentations");
        std::fs::create_dir_all(&out)?;
        let mut csv = String::from("frame,ms,top_px,bottom_px,scale\n");
        for (i, (ts, (top, bottom), image, rail)) in rows.into_iter().enumerate() {
            csv.push_str(&format!(
                "{i},{:.3},{top},{bottom},{scale}\n",
                (ts - origin) as f64 / 10_000.
            ));
            image.save(out.join(format!("frame-{i:03}.png")))?;
            rail.save(out.join(format!("rail-{i:03}.png")))?;
        }
        std::fs::write(out.join("frames.csv"), csv)?;
        Ok::<(), anyhow::Error>(())
    });
    if armed.await.is_err() {
        return worker.await;
    }
    let origin = WindowCapture::review_clock()?;
    view.update(cx, |app, cx| app.set_page(to, cx));
    stamp.send(origin)?;
    worker.await
}

async fn review(hwnd: usize, handle: AnyWindowHandle, view: Entity<AppView>, out: PathBuf, cx: &mut AsyncApp) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    for (palette, name) in [(ThemeChoice::Dark, "dark"), (ThemeChoice::Light, "light"), (ThemeChoice::Monochrome, "monochrome")] {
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
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |app, cx| {
            app.devices.open = None;
            app.profile_editor = None;
            app.settings.theme = ThemeChoice::Dark;
            app.set_page(Page::Overview, cx);
        });
        crate::theme::apply_choice(ThemeChoice::Dark, None, 100., 1., None, Some(window), cx);
    })?;
    let scale = cx.update_window(handle, |_, window, _| window.scale_factor())?;
    selection_trace(
        hwnd,
        &view,
        Page::Overview,
        Page::Games,
        out.join("trace-down"),
        scale,
        cx,
    )
    .await?;
    selection_trace(
        hwnd,
        &view,
        Page::Settings,
        Page::Games,
        out.join("trace-up"),
        scale,
        cx,
    )
    .await?;
    view.update(cx, |app, cx| app.show_toast("Settings saved.", false, cx));
    futures_timer::Delay::new(Duration::from_millis(350)).await;
    motion_frames(hwnd, out.join("toast-replacement"), 10, cx, |cx| {
        view.update(cx, |app, cx| app.show_toast("Profile ready.", false, cx));
    })
    .await?;
    view.update(cx, |app, cx| app.ask_before_removing_game(PRACTICE, cx));
    futures_timer::Delay::new(Duration::from_millis(350)).await;
    motion_frames(hwnd, out.join("cancel-confirmation"), 9, cx, |cx| {
        view.update(cx, |app, cx| app.answer_confirm(false, cx));
    })
    .await?;
    motion_frames(hwnd, out.join("open-game-picker"), 9, cx, |cx| {
        view.update(cx, |app, cx| app.open_fixture_picker(cx));
    })
    .await?;
    motion_frames(hwnd, out.join("dismiss-game-picker"), 9, cx, |cx| {
        view.update(cx, |app, cx| {
            assert!(app.close_app_picker(cx));
            assert!(!app.close_app_picker(cx));
        });
    })
    .await?;
    ensure!(view.read_with(cx, |app, _| app.app_picker.is_none()),
        "dismissed game picker retained its modal layer");
    // Switch back while the first page is still entering. The selection keeps
    // sliding, but a second content cascade would flash the old destination.
    view.update(cx, |app, cx| app.set_page(Page::Settings, cx));
    futures_timer::Delay::new(Duration::from_millis(90)).await;
    view.update(cx, |app, cx| app.set_page(Page::Games, cx));
    futures_timer::Delay::new(Duration::from_millis(75)).await;
    ensure!(
        view.read_with(cx, |app, _| app.page == Page::Games
            && app.motion.visible_rows().is_none()),
        "rapid navigation restarted a second page cascade"
    );
    futures_timer::Delay::new(Duration::from_millis(500)).await;
    motion_frames(hwnd, out.join("sidebar-collapse"), 10, cx, |cx| {
        view.update(cx, |app, cx| app.toggle_sidebar(cx));
    })
    .await?;
    ensure!(
        view.read_with(cx, |app, _| app.sidebar_collapsed),
        "sidebar did not collapse"
    );
    view.update(cx, |app, cx| app.toggle_sidebar(cx));
    futures_timer::Delay::new(Duration::from_millis(450)).await;
    let frame = cx.update_window(handle, |_, window, cx| {
        cx.set_reduce_motion(true);
        view.update(cx, |app, cx| {
            app.set_page(Page::Overview, cx);
            let route = motion::Route::of(app);
            app.motion.frame(route, window, cx.reduce_motion())
        })
    })?;
    ensure!(
        frame.outgoing.is_none()
            && view.read_with(cx, |app, _| app.motion.visible_rows().is_none()),
        "reduced motion must reach the destination immediately"
    );
    still(hwnd, out.join("reduced-motion.png"), cx).await?;
    ensure!(view.read_with(cx, |app, _| app.hid.is_none()), "unexpected device service");
    Ok(())
}

#[::core::prelude::v1::test]
#[ignore = "opens a native Windows render fixture and writes PNG frames"]
fn native_windows_review() {
    run_windows_review(Review::App);
}

#[::core::prelude::v1::test]
#[ignore = "renders the local editors with a connected MAD60 HE; read-only"]
fn native_mad60_review() {
    run_windows_review(Review::Keyboard);
}

#[::core::prelude::v1::test]
#[ignore = "captures the native monochrome settings UI and checks its rendered colours"]
fn native_monochrome_review() {
    run_windows_review(Review::Monochrome);
}

enum Review {
    App,
    Keyboard,
    Monochrome,
}

async fn monochrome_review(
    hwnd: usize, handle: AnyWindowHandle, view: Entity<AppView>, out: PathBuf, cx: &mut AsyncApp,
) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |app, cx| {
            app.settings.theme = ThemeChoice::Monochrome;
            app.set_page(Page::Settings, cx);
        });
        // A vivid stored override must not colour the neutral preset.
        crate::theme::apply_choice(ThemeChoice::Monochrome, None, 100., 1., Some((0, 170, 255)), Some(window), cx);
    })?;
    let path = out.join("monochrome-settings.png");
    still(hwnd, path.clone(), cx).await?;
    let img = image::open(path)?.to_rgb8();
    let (w, h) = img.dimensions();
    // Exclude the OS frame, shadows and separate sidebar artwork.
    let field = image::imageops::crop_imm(&img, w / 4, h / 8, w * 7 / 10, h * 3 / 4).to_image();
    let mut dark = 0usize;
    let mut bright = 0usize;
    for pixel in field.pixels() {
        let [r, g, b] = pixel.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        dark += usize::from(max < 70);
        bright += usize::from(min > 205);
    }
    let pixels = (field.width() * field.height()) as usize;
    ensure!(dark > pixels / 2 && bright > 50, "missing neutral surfaces or bright controls");
    // ClearType paints different RGB subpixels at glyph boundaries, even for
    // pure white text. Average across those subpixels before testing visible
    // UI colours. Large saturated controls or tinted surfaces still register.
    let surface = image::imageops::resize(&field, field.width()/6, field.height()/6, image::imageops::FilterType::Triangle);
    let tinted = surface.pixels().filter(|p| {
        let [r, g, b] = p.0;
        r.max(g).max(b) - r.min(g).min(b) > 16
    }).count();
    ensure!(tinted < 5, "{tinted} tinted patches in the monochrome settings");
    Ok(())
}

async fn mad60_review(hwnd: usize, view: Entity<AppView>, out: PathBuf, cx: &mut AsyncApp) -> Result<()> {
    let key = "373b:105d";
    let service = view.update(cx, |app, _| app.hid_service());
    let listed = service.list_candidates().await?.map_err(|error| anyhow!(error))?;
    ensure!(listed.iter().any(|device| device.info.key == key), "keyboard disconnected");
    let device = service.connect(key).await?.map_err(|error| anyhow!(error))?;
    std::fs::create_dir_all(&out)?;
    view.update(cx, |app, cx| {
        let tile = &mut app.devices.tiles[1];
        tile.key = key.into();
        tile.brand = "MADLIONS".into();
        tile.display_brand = tile.brand.clone();
        tile.name = "MADLIONS MAD60 HE".into();
        tile.default_name = tile.name.clone();
        tile.art = None;
        tile.status = TileStatus::Connected(DeviceReadout::from_status(&device.status,device.controls,device.tabs.unwrap_or_default()));
        app.devices.selected = 1;
        app.devices.open = Some(key.into());
        app.set_page(Page::Overview, cx);
    });
    for tab in [DeviceTab::Actuation,DeviceTab::Keys,DeviceTab::Lighting,DeviceTab::Buttons,DeviceTab::Advanced] {
        view.update(cx, |app,cx| {
            app.devices.tab = tab;
            if matches!(tab, DeviceTab::Actuation | DeviceTab::Keys | DeviceTab::Lighting) {
                app.load_keyboard_tab(tab,cx);
            }
            cx.notify();
        });
        futures_timer::Delay::new(Duration::from_millis(900)).await;
        still(hwnd,out.join(format!("mad60-{}.png",tab.label())),cx).await?;
    }
    Ok(())
}

fn run_windows_review(kind: Review) {
    crate::i18n::set_language("ru");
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
            let capture = match kind {
                Review::App => review(hwnd, handle, view, output, cx).await,
                Review::Keyboard => mad60_review(hwnd, view, output, cx).await,
                Review::Monochrome => monochrome_review(hwnd, handle, view, output, cx).await,
            };
            completed.replace(Some(capture));
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    result.take().expect("capture result").expect("native visual review");
}
