use crate::app::widgets::ui_text;
use super::*;
use crate::profiles::GameProfile;
use crate::turnscale_auto::Progress;
use futures::StreamExt;
use std::sync::atomic::{AtomicBool, Ordering};

struct GrainClock {
    started: std::time::Instant,
    frame_pending: std::cell::Cell<bool>,
}

// A fixed set of grains flows from a dense source into a thinning tail.
// This is an activity glyph; accepted movements are reported by Progress.
fn grain_position(index: usize, phase: f32) -> (f32, f32, f32) {
    let seed = (index * 37 % 97) as f32 / 97.;
    let travel = (phase + seed).rem_euclid(1.);
    let x = travel * travel;
    let lane = (index * 29 % 61) as f32 / 60. - 0.5;
    let y = 0.5 + lane * (0.65 + 0.27 * x)
        + 0.03 * (std::f32::consts::TAU * (travel + seed)).sin();
    let alpha = (travel * 14.).min(1.) * (1. - x) * (0.45 + 0.45 * seed);
    (x, y, alpha)
}

fn learning_grains(color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            if !window.is_visible() || !window.content_mask().bounds.intersects(&bounds) {
                return;
            }
            let mut phase = 0.35;
            if !cx.reduce_motion() && window.is_window_active() {
                let clock = window.use_keyed_state("learning-grain-clock", cx, |_, _| GrainClock {
                    started: std::time::Instant::now(),
                    frame_pending: std::cell::Cell::new(false),
                });
                let state = clock.read(cx);
                phase = (state.started.elapsed().as_millis() % 1800) as f32 / 1800.;
                if !state.frame_pending.replace(true) {
                    let clock = clock.downgrade();
                    let view = window.current_view();
                    window.spawn(cx, async move |cx| {
                        cx.background_executor().timer(Duration::from_millis(56)).await;
                        let _ = cx.update(|window, cx| {
                            if let Some(clock) = clock.upgrade() {
                                clock.read(cx).frame_pending.set(false);
                                if window.is_visible() && window.is_window_active() && !cx.reduce_motion() {
                                    cx.notify(view);
                                }
                            }
                        });
                    }).detach();
                }
            }
            for i in 0..64 {
                let (x, y, alpha) = grain_position(i, phase);
                let diameter = px(if i % 3 == 0 { 1.8 } else { 1.3 });
                let origin = bounds.origin + point(
                    (bounds.size.width - diameter) * x, (bounds.size.height - diameter) * y,
                );
                window.paint_quad(
                    fill(Bounds::new(origin, size(diameter, diameter)), Hsla { a: alpha, ..color })
                        .corner_radii(diameter / 2.),
                );
            }
        },
    ).w(px(74.)).h(px(17.)).flex_none()
}

pub(super) struct LocalSources {
    pub(super) steam: [Option<f64>; SOURCES.len()],
    pub(super) calibration: Option<Arc<Calibration>>,
}

#[derive(Clone, Copy)]
enum Purpose {
    Match { requested: f64 },
    Reference { dpi: f64 },
}

struct Learning {
    cancel: Arc<AtomicBool>,
    purpose: Purpose,
    profile: Option<GameProfile>,
    executables: Vec<String>,
    progress: Option<Progress>,
}

impl Drop for Learning {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Learning {
    fn end_notice(&self, reason: &str) -> String {
        self.progress
            .map(|p| format!("{reason} {}", p.summary()))
            .unwrap_or_else(|| reason.to_owned())
    }
}

fn acquire_gain(
    cancel: &AtomicBool,
    verify: impl Fn() -> Result<(), String>,
    acquire: impl FnOnce() -> Result<(f64, Option<f64>), String>,
) -> Result<(f64, Option<f64>), String> {
    let active = || {
        if cancel.load(Ordering::Acquire) {
            Err("Learning cancelled.".to_owned())
        } else {
            Ok(())
        }
    };
    active()?;
    verify()?;
    active()?;
    let result = acquire()?;
    active()?;
    verify()?;
    active()?;
    Ok(result)
}

pub(super) fn verify_reference_dpi(
    service: &crate::hid::HidService,
    device: &str,
    expected: f64,
) -> Result<(), String> {
    let connected = futures::executor::block_on(service.connect(device))
        .map_err(|_| "The mouse service stopped while reading the reference DPI.".to_owned())??;
    let r = DeviceReadout::from_status(&connected.status, None, Default::default());
    if connected.key != device || !r.values_verified || !r.settings_ready || r.dpi != Some(expected)
    {
        return Err("Could not confirm the same active DPI on this mouse. Refresh its settings and learn the reference again.".into());
    }
    Ok(())
}

pub(in crate::app) struct MatchPage {
    target: (String, String),
    pub(super) sources: Option<LocalSources>,
    _source_reader: Task<()>,
    job: Option<Learning>,
    notice: Option<String>,
    pending_apply: Option<String>,
}

impl MatchPage {
    pub(super) fn is_target(&self, target: &(String, String)) -> bool {
        &self.target == target
    }

    #[cfg(all(test, windows))]
    pub(in crate::app) fn visual_fixture(target: (String, String)) -> Self {
        Self {
            target,
            sources: Some(LocalSources { steam: [None; SOURCES.len()], calibration: None }),
            _source_reader: Task::ready(()),
            job: None,
            notice: None,
            pending_apply: None,
        }
    }

    #[cfg(all(test, windows))]
    pub(in crate::app) fn visual_learning(&mut self, profile: Option<GameProfile>, executables: Vec<String>) {
        self.job = Some(Learning {
            cancel: Arc::new(AtomicBool::new(false)),
            purpose: Purpose::Match { requested: 38.1 },
            profile,
            executables,
            progress: Some(Progress::default()),
        });
    }

    pub(super) fn is_learning(&self) -> bool {
        self.job.is_some()
    }

    fn stop(&mut self, reason: &str) {
        if let Some(job) = self.job.take() {
            let message = job.end_notice(reason);
            crate::logging::log(&format!("[turnscale] {message}"));
            self.notice = Some(message);
        }
    }
}

impl AppView {
    pub(super) fn render_background_reference(
        &self,
        card: Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some((game, device)) = &self.settings.turnscale_auto_reference else {
            return card;
        };
        let mouse = self.devices.tiles.iter().find(|tile| &tile.key == device)
            .map(|tile| tile.name.as_str())
            .or_else(|| self.settings.known_devices.get(device).map(|known| known.name.as_str()))
            .unwrap_or(device);
        card.child(h_flex().w_full().gap_2().flex_wrap()
            .child(div().text_sm().child(crate::ui_format!(
                "Background matching is on for {mouse}. Reference: {}.", "Фоновый подбор включён для {mouse}. Эталон: {}.", self.game_name(game)
            )))
            .child(Button::new("turnscale-disable-background")
                .compact()
                .label(crate::i18n::text("Turn off"))
                .on_click(cx.listener(|this, _, _, cx| this.turn_off_background_matching(cx)))))
    }

    fn turn_off_background_matching(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.persist_reference(self.settings.turnscale_reference_cm, None, cx) {
            self.match_notice(crate::ui_format!("Could not turn off background matching: {error}", "Не удалось отключить фоновый подбор: {error}", error = crate::i18n::tr(&error.to_string())), true, cx);
            return;
        }
        if let Some(page) = self.turnscale_page.as_mut().filter(|page| {
            page.job.as_ref().is_some_and(|job| matches!(job.purpose, Purpose::Reference { .. }))
        }) {
            page.stop("Reference learning cancelled.");
        }
        self.verification = None;
        self.sync_foreground_watch(cx);
        self.match_notice("Background matching is off.".into(), false, cx);
    }

    pub(super) fn render_auto_match(
        &self,
        mut card: Div,
        target: &(String, String),
        readout: &DeviceReadout,
        bounds: &DpiBounds,
        profile: Option<&GameProfile>,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(page) = self.turnscale_page.as_ref() else {
            return card;
        };
        let muted = cx.theme().muted_foreground;
        let note = |message: String| div().text_xs().text_color(muted).child(ui_text(message));
        let name = self.game_name(&target.0);
        let steam_game = crate::turnscale_steam::supports(&target.0);
        if let Some(job) = &page.job {
            let action = match job.purpose {
                Purpose::Match { .. } => "Learning this game's sensitivity",
                Purpose::Reference { .. } => "Learning your reference",
            };
            let mut activity = div().w_full().flex().flex_col().gap_2().p_3().rounded(px(8.))
                .bg(Hsla { a: 0.05, ..cx.theme().foreground })
                .child(h_flex().w_full().gap_2().justify_between().flex_wrap()
                    .child(div().whitespace_nowrap().text_sm().font_weight(FontWeight::SEMIBOLD).child(action))
                    .child(learning_grains(cx.theme().primary)));
            if let Some(progress) = job.progress {
                activity = activity
                    .child(div().text_sm().child(crate::ui_format!("Play {name}. {}", "Запустите {name}. {}", progress.guidance())))
                    .child(note(progress.summary()));
            } else {
                activity = activity.child(note(crate::ui_format!(
                    "Checking mouse and game settings for {name}…", "Проверяем настройки мыши и игры {name}…"
                )));
            }
            return card.child(activity).child(
                h_flex().child(
                    Button::new("turnscale-stop")
                        .compact()
                        .label(crate::i18n::text("Cancel learning"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(page) = &mut this.turnscale_page {
                                page.stop("Learning cancelled.");
                            }
                            cx.notify();
                        })),
                ),
            );
        }
        if let Some(notice) = &page.notice {
            card = card.child(match_status(notice.clone(), cx));
        }
        if self.settings.turnscale_auto_reference.is_none() {
            card = card.child(note("Background matching is off. Select “Use this game as reference” to automatically match other games on this mouse.".into()));
        }
        let selected = self.selected_reference(target, readout, cx);
        let gain = profile
            .and_then(|p| p.turnscale_gain)
            .filter(|v| v.is_finite() && *v > 0.);
        let mut metrics = h_flex().w_full().flex_wrap().gap_2();
        if let Some((source, requested)) = selected {
            let label = source.map(|i| crate::ui_format!("{} reference", "Эталон: {}", SOURCES[i].1)).unwrap_or("Reference distance".into());
            metrics = metrics.child(match_metric(label, format!("{requested:.2}"), "cm/360°", cx));
        } else if page.sources.is_none() {
            card = card.child(note("Reading saved reference games…".into()));
        }
        let verified_dpi = readout.dpi.filter(|_| readout.values_verified);
        if let Some(dpi) = verified_dpi {
            metrics = metrics.child(match_metric("Current mouse setting", format!("{dpi:.0}"), "DPI", cx));
        }
        if selected.is_some() || verified_dpi.is_some() {
            card = card.child(metrics);
        }
        if let (Some(gain), Some((_, cm))) = (gain, selected) {
            if let Some(result) = hardware_match(cm, 1., gain, bounds) {
                card = card.child(
                    h_flex().items_baseline().gap_2().flex_wrap()
                        .child(match_label("Previous match", cx))
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(
                            crate::ui_format!("{:.0} DPI · {:.2} cm/360°", "{:.0} DPI · {:.2} см/360°", result.dpi, result.achieved),
                        )),
                );
            }
        }
        if steam_game {
            card = card.child(note(crate::ui_format!("OpenMouse reads {name}’s saved Steam sensitivity when available. For an in-game measurement, make short left and right turns.", "OpenMouse считывает чувствительность {name} из Steam, если она сохранена. Для измерения в игре выполните несколько коротких поворотов влево и вправо.")));
        } else {
            card = card.child(note(crate::ui_format!("To measure {name}, play at hip fire and make short left and right turns at different speeds.", "Для измерения в {name} не используйте прицел. Выполните несколько коротких поворотов вправо и влево с разной скоростью.")));
        }
        let enabled = readout.values_verified;
        if !enabled {
            card = card.child(match_status("Reconnect the mouse to verify its current DPI before learning or applying a match.", cx));
        }
        let mut actions = h_flex().w_full().flex_wrap().gap_2();
        if gain.is_some() {
            actions = actions.child(
                Button::new("turnscale-apply-learned")
                    .when(selected.is_some(), |button| button.primary())
                    .compact()
                    .label(crate::i18n::text("Apply reference"))
                    .disabled(!enabled || selected.is_none())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if steam_game {
                            this.start_learning(false, false, cx);
                        } else {
                            this.use_learned_gain(cx);
                        }
                    })),
            );
        }
        let learn = Button::new("turnscale-learn")
            .compact()
            .label(ui_text(if gain.is_some() {
                "Measure again"
            } else {
                "Auto-match DPI"
            }))
            .disabled(!enabled || selected.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.start_learning(false, false, cx)));
        if gain.is_none() {
            actions = actions.child(learn.when(selected.is_some(), |button| button.primary()));
        } else if !steam_game {
            actions = actions.child(learn);
        }
        actions = actions.child(
            Button::new("turnscale-learn-reference")
                .when(selected.is_none(), |button| button.primary())
                .compact()
                .label(crate::i18n::text("Use this game as reference"))
                .disabled(!enabled)
                .on_click(cx.listener(|this, _, _, cx| this.start_learning(true, false, cx))),
        );
        let editing = self.turnscale.is_some();
        let advanced = self.turnscale.as_ref().is_some_and(|e| e.advanced);
        if steam_game && advanced {
            actions = actions
                .child(
                    Button::new("turnscale-camera-match")
                        .compact()
                        .label(crate::i18n::text("Measure DPI match in game"))
                        .disabled(!enabled || selected.is_none())
                        .on_click(
                            cx.listener(|this, _, _, cx| this.start_learning(false, true, cx)),
                        ),
                )
                .child(
                    Button::new("turnscale-camera-reference")
                        .compact()
                        .label(crate::i18n::text("Measure reference in game"))
                        .disabled(!enabled)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.start_learning(true, true, cx)),
                        ),
                );
            if gain.is_some() {
                actions = actions.child(
                    Button::new("turnscale-reuse-match")
                        .compact()
                        .label(crate::i18n::text("Use previous match"))
                        .disabled(!enabled || selected.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.use_learned_gain(cx))),
                );
            }
        }
        card.child(actions).child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .pt_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(
                    Button::new("turnscale-reference")
                        .ghost()
                        .compact()
                        .label(ui_text(if editing && !advanced {
                            "Close reference"
                        } else {
                            "Choose reference"
                        }))
                        .disabled(page.sources.is_none())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if editing && !advanced {
                                this.turnscale = None;
                                cx.notify();
                            } else {
                                this.open_turnscale(false, window, cx);
                            }
                        })),
                )
                .child(
                    Button::new("turnscale-advanced")
                        .ghost()
                        .compact()
                        .label(ui_text(if advanced {
                            "Close calculator"
                        } else if yaw(&target.0).is_some() {
                            "Calculate DPI"
                        } else {
                            "Advanced calculator"
                        }))
                        .disabled(page.sources.is_none())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if advanced {
                                this.turnscale = None;
                                cx.notify();
                            } else {
                                this.open_turnscale(true, window, cx);
                            }
                        })),
                ),
        )
    }

    fn use_learned_gain(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.editing_profile() else {
            return;
        };
        let profile = self.profile_for(&target.0, &target.1);
        let Some(gain) = profile.as_ref().and_then(|p| p.turnscale_gain) else {
            return;
        };
        let Some(tile) = self.devices.tiles.iter().find(|t| t.key == target.1) else {
            return;
        };
        let Ok((readout, _)) = eligibility(tile, profile.as_ref()) else {
            return;
        };
        let Some((_, requested)) = self.selected_reference(&target, readout, cx) else {
            return;
        };
        self.finish_learning(&target, Purpose::Match { requested }, gain, None, cx);
    }

    pub(in crate::app) fn ensure_turnscale_page(&mut self, cx: &mut Context<Self>) {
        let target = self.editing_profile().filter(|_| {
            self.profile_target()
                .and_then(|i| self.devices.tiles.get(i))
                .is_some_and(|t| !t.keyboard)
        });
        if self.turnscale_page.as_ref().map(|p| &p.target) == target.as_ref() {
            self.check_learning(cx);
            return;
        }
        self.turnscale_page = None;
        self.turnscale = None;
        let Some(target) = target else { return };
        let game = self.game_name(&target.0);
        let unknown = yaw(&target.0).is_none();
        let key = target.clone();
        let reader = cx.spawn(async move |view, cx| {
            let sources = cx
                .background_executor()
                .spawn(async move {
                    LocalSources {
                        steam: SOURCES.map(|(id, _)| crate::turnscale_steam::sensitivity(id)),
                        calibration: if unknown {
                            crate::turnscale_import::calibration(&game).map(Arc::new)
                        } else {
                            None
                        },
                    }
                })
                .await;
            let _ = view.update(cx, |v: &mut Self, cx| {
                if let Some(page) = v.turnscale_page.as_mut().filter(|p| p.target == key) {
                    page.sources = Some(sources);
                    cx.notify();
                }
            });
        });
        self.turnscale_page = Some(MatchPage {
            target,
            sources: None,
            _source_reader: reader,
            job: None,
            notice: None,
            pending_apply: None,
        });
    }

    fn selected_reference(
        &self,
        target: &(String, String),
        r: &DeviceReadout,
        cx: &App,
    ) -> Option<(Option<usize>, f64)> {
        if let Some(editor) = self.turnscale.as_ref().filter(|e| e.target == *target) {
            return Some((editor.source, editor.reference_distance(cx)?));
        }
        self.default_reference(target, r)
    }

    fn reference_dpi_is_stable(
        &self,
        target: &(String, String),
        profile: Option<&GameProfile>,
        dpi: f64,
    ) -> bool {
        !self.profile_inflight.iter().any(|(_, d)| d == &target.1)
            && self.devices.writing.is_none()
            && !self
                .profile_overrides
                .iter()
                .any(|p| p.device == target.1 && p.game_id != target.0)
            && !profile.is_some_and(|p| {
                p.dpi.is_some_and(|planned| planned != dpi)
                    && (p.auto_apply || !self.games.iter().any(|g| g.id == target.0 && g.running))
            })
    }

    fn learning_problem(&self) -> Option<&'static str> {
        let page = self.turnscale_page.as_ref()?;
        let job = page.job.as_ref()?;
        let (game, device) = &page.target;
        if self.editing_profile().as_ref() != Some(&page.target)
            || self.profile_for(game, device) != job.profile
            || !self
                .games
                .iter()
                .any(|g| &g.id == game && g.matching_executables() == job.executables)
        {
            return Some("Learning stopped because the selected game, mouse or profile changed.");
        }
        let readout = self
            .devices
            .tiles
            .iter()
            .find(|t| &t.key == device)
            .and_then(|t| eligibility(t, job.profile.as_ref()).ok())
            .map(|(r, _)| r);
        let Some(r) = readout.filter(|r| r.values_verified) else {
            return Some(
                "Learning stopped because the mouse settings could no longer be verified.",
            );
        };
        if let Purpose::Reference { dpi } = job.purpose {
            if r.dpi != Some(dpi)
                || !self.reference_dpi_is_stable(&page.target, job.profile.as_ref(), dpi)
            {
                return Some("The active DPI changed. Wait for the game profile to settle, then learn the reference again.");
            }
        }
        None
    }

    pub(in crate::app) fn check_learning(&mut self, cx: &mut Context<Self>) {
        if let Some(reason) = self.learning_problem() {
            if let Some(page) = self.turnscale_page.as_mut() {
                page.stop(reason);
            }
            cx.notify();
        }
    }

    pub(super) fn save_reference(&mut self, requested: f64, cx: &mut Context<Self>) -> std::io::Result<()> {
        if self.settings.turnscale_reference_cm == Some(requested) {
            return Ok(());
        }
        self.persist_reference(Some(requested), None, cx)
    }

    fn persist_reference(
        &mut self,
        cm: Option<f64>,
        binding: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) -> std::io::Result<()> {
        if self.settings.turnscale_reference_cm == cm && self.settings.turnscale_auto_reference == binding {
            return Ok(());
        }
        let old_cm = std::mem::replace(&mut self.settings.turnscale_reference_cm, cm);
        let old_binding = std::mem::replace(&mut self.settings.turnscale_auto_reference, binding);
        if let Err(error) = self.settings.try_save() {
            self.settings.turnscale_reference_cm = old_cm;
            self.settings.turnscale_auto_reference = old_binding;
            return Err(error);
        }
        self.cancel_background_match();
        self.sync_foreground_watch(cx);
        Ok(())
    }

    pub(super) fn match_notice(&mut self, message: String, error: bool, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.turnscale_page {
            crate::logging::log(&format!("[turnscale] {} profile: {message}", page.target.0));
            page.notice = Some(message.clone());
        }
        self.show_toast(message, error, cx);
    }

    pub(super) fn track_live_match(&mut self, saved: String) {
        if let Some(page) = &mut self.turnscale_page {
            page.pending_apply = Some(saved);
        }
    }

    pub(in crate::app) fn profile_changed_during_match(
        &mut self,
        game: &str,
        device: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(page) = self
            .turnscale_page
            .as_mut()
            .filter(|p| p.target.0 == game && p.target.1 == device)
        {
            // A late acknowledgement for the earlier write must not replace the
            // status of the profile the user just edited.
            page.pending_apply = None;
        }
        self.check_learning(cx);
    }

    pub(in crate::app) fn report_live_match(
        &mut self,
        game: &str,
        device: &str,
        active_dpi: Option<f64>,
        prev_dpi: Option<f64>,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if let (None, Some(dpi)) = (error, active_dpi) {
            self.arm_transfer_check(game, device, dpi, prev_dpi, cx);
        }
        let Some(page) = self
            .turnscale_page
            .as_mut()
            .filter(|p| p.target.0 == game && p.target.1 == device)
        else {
            return;
        };
        let Some(saved) = page.pending_apply.take() else {
            return;
        };
        let state = match (error, active_dpi) {
            (Some(problem), _) => crate::ui_format!("The live switch failed. The profile is saved for the next launch. {problem}", "Не удалось переключиться сразу. Профиль сохранён для следующего запуска. {problem}", problem = crate::i18n::tr(&problem.to_string())),
            (None, Some(dpi)) => crate::ui_format!("Active in game at {dpi:.0} DPI. Your previous mouse settings will return when it closes.", "В игре действует {dpi:.0} DPI. При выходе прежние настройки мыши восстановятся."),
            (None, None) => "The profile will apply on the next launch.".to_owned(),
        };
        crate::logging::log(&format!("[turnscale] {game} profile: {state}"));
        page.notice = Some(format!("{saved} {state}"));
        cx.notify();
    }

    fn start_learning(&mut self, reference: bool, camera_only: bool, cx: &mut Context<Self>) {
        let Some(target) = self.editing_profile() else {
            return;
        };
        if !self
            .turnscale_page
            .as_ref()
            .is_some_and(|p| p.target == target && p.job.is_none())
        {
            return;
        }
        let profile = self.profile_for(&target.0, &target.1);
        let Some(tile) = self.devices.tiles.iter().find(|t| t.key == target.1) else {
            return;
        };
        let Ok((r, _)) = eligibility(tile, profile.as_ref()) else {
            return;
        };
        if !r.values_verified {
            return;
        }
        if !self.unambiguous_mouse(&target.1) {
            self.match_notice(crate::ui_format!("Two mice share a receiver identity. Disconnect one before measuring.", "У двух мышей одинаковый идентификатор. Отключите одну перед замером."), true, cx);
            return;
        }
        let purpose = if reference {
            let Some(dpi) = r.dpi else { return };
            if !self.reference_dpi_is_stable(&target, profile.as_ref(), dpi) {
                self.match_notice("Start the reference game with the DPI you use to play. After its mouse profile has finished applying, try again.".into(), true, cx);
                return;
            }
            Purpose::Reference { dpi }
        } else {
            let Some((_, requested)) = self.selected_reference(&target, r, cx) else {
                return;
            };
            Purpose::Match { requested }
        };
        let Some(executables) = self
            .games
            .iter()
            .find(|g| g.id == target.0)
            .map(|g| g.matching_executables())
        else {
            self.match_notice(
                "Add the game's executable through Games → Add game or app, then use that profile."
                    .into(),
                true,
                cx,
            );
            return;
        };
        enum Update {
            Progress(Progress),
            Finished(Result<(f64, Option<f64>), String>),
        }
        self.verification = None;
        self.sync_foreground_watch(cx);
        self.cancel_background_match();
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let device = target.1.clone();
        let game_id = target.0.clone();
        let exes = executables.clone();
        let verify = match purpose {
            Purpose::Reference { dpi } => Some((self.hid_service(), dpi)),
            Purpose::Match { .. } => None,
        };
        let thread = std::thread::Builder::new()
            .name("turnscale-learning".into())
            .spawn(move || {
                let operation = if reference { "reference" } else { "DPI match" };
                crate::logging::log(&format!("[turnscale] Started {operation} for {game_id}."));
                let read_dpi = || match &verify {
                    Some((service, dpi)) => verify_reference_dpi(service, &device, *dpi),
                    None => Ok(()),
                };
                let mut last_progress = None;
                let mut last_log = std::time::Instant::now();
                let result = acquire_gain(&stop, read_dpi, || {
                    let mut observe = || {
                        if exes.iter().all(|exe| exe.trim().is_empty()) {
                            return Err("Add the game's executable through Games → Add game or app, then use that profile.".into());
                        }
                        crate::logging::log(&format!("[turnscale] Waiting for {game_id} and the selected mouse."));
                        last_progress = Some(Progress::default());
                        let _ = tx.unbounded_send(Update::Progress(Progress::default()));
                        crate::turnscale_auto::learn(&exes, &device, &stop, |progress| {
                            last_progress = Some(progress);
                            if last_log.elapsed() >= std::time::Duration::from_secs(15) {
                                crate::logging::log(&format!(
                                    "[turnscale] {game_id}: {}",
                                    progress.summary()
                                ));
                                last_log = std::time::Instant::now();
                            }
                            let _ = tx.unbounded_send(Update::Progress(progress));
                        })
                    };
                    if camera_only {
                        observe().map(|gain| (gain, None))
                    } else {
                        crate::turnscale_steam::automatic_gain(&game_id, observe)
                    }
                });
                let outcome = match &result {
                    Ok((_, Some(sensitivity))) => {
                        crate::ui_format!("Read saved Steam sensitivity {sensitivity}.", "Считана сохранённая в Steam чувствительность {sensitivity}.")
                    }
                    Ok((_, None)) => "Camera measurement complete.".into(),
                    Err(reason) => reason.clone(),
                };
                let summary = last_progress
                    .map(|p| format!(" {}", p.summary()))
                    .unwrap_or_default();
                crate::logging::log(&format!(
                    "[turnscale] {operation} for {game_id}: {outcome}{summary}"
                ));
                let _ = tx.unbounded_send(Update::Finished(result));
            });
        if let Err(error) = thread {
            self.match_notice(crate::ui_format!("Could not start learning: {error}", "Не удалось начать измерение: {error}", error = crate::i18n::tr(&error.to_string())), true, cx);
            return;
        }
        let page = self.turnscale_page.as_mut().unwrap();
        page.notice = None;
        page.pending_apply = None;
        page.job = Some(Learning {
            cancel: cancel.clone(),
            purpose,
            profile,
            executables,
            progress: None,
        });
        cx.notify();

        cx.spawn(async move |view, cx| loop {
            let event = rx.next().await.unwrap_or_else(|| {
                Update::Finished(Err("The learning worker stopped unexpectedly.".into()))
            });
            let keep_going = view.update(cx, |v: &mut Self, cx| {
                v.check_learning(cx);
                let Some(page) = &mut v.turnscale_page else {
                    return false;
                };
                let Some(job) = page
                    .job
                    .as_mut()
                    .filter(|j| Arc::ptr_eq(&j.cancel, &cancel))
                else {
                    return false;
                };
                match event {
                    Update::Progress(progress) => {
                        job.progress = Some(progress);
                        cx.notify();
                        true
                    }
                    Update::Finished(result) => {
                        let job = page.job.take().unwrap();
                        match result {
                            Ok((gain, saved)) => {
                                v.finish_learning(&target, purpose, gain, saved, cx)
                            }
                            Err(message) => v.match_notice(job.end_notice(&message), true, cx),
                        }
                        false
                    }
                }
            });
            if !matches!(keep_going, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    fn finish_learning(
        &mut self,
        target: &(String, String),
        purpose: Purpose,
        gain: f64,
        saved_sensitivity: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        match purpose {
            Purpose::Match { requested } => {
                let profile = self.profile_for(&target.0, &target.1);
                let matched = self
                    .devices
                    .tiles
                    .iter()
                    .find(|t| t.key == target.1)
                    .and_then(|t| eligibility(t, profile.as_ref()).ok())
                    .and_then(|(_, bounds)| hardware_match(requested, 1., gain, bounds));
                if let Some(matched) = matched {
                    self.store_match(target, matched, Some(gain), saved_sensitivity, CheckMode::Requested, cx);
                } else {
                    self.match_notice(
                        "Could not match the reference within this mouse’s supported DPI range."
                            .into(),
                        true,
                        cx,
                    );
                }
            }
            Purpose::Reference { dpi } => {
                let Some(cm) = distance(dpi, 1., gain) else {
                    self.match_notice(
                        "Could not calculate a reference from these turns.".into(),
                        true,
                        cx,
                    );
                    return;
                };
                match self.persist_reference(Some(cm), Some(target.clone()), cx) {
                    Ok(()) => {
                        self.turnscale = None;
                        let game = self.game_name(&target.0);
                        let source = saved_sensitivity
                            .map(|s| crate::ui_format!(" Used saved Steam sensitivity {s}.", " Использована сохранённая в Steam чувствительность {s}."))
                            .unwrap_or_default();
                        self.match_notice(crate::ui_format!("Reference saved from {game} at {dpi:.0} DPI · {cm:.2} cm/360°.{source} Background matching is on for this mouse.", "Сохранён эталон {game}: {dpi:.0} DPI · {cm:.2} см/360°.{source} Для этой мыши включён фоновый подбор."), false, cx);
                    }
                    Err(error) => self.match_notice(
                        crate::ui_format!("Could not save the reference: {error}", "Не удалось сохранить эталон: {error}", error = crate::i18n::tr(&error.to_string())),
                        true,
                        cx,
                    ),
                }
            }
        }
    }

    pub(super) fn apply_learned_profile(
        &mut self,
        game: &str,
        device: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.games.iter().any(|g| g.id == game && g.running)
            || self.profile_inflight.iter().any(|(_, d)| d == device)
            || self
                .profile_overrides
                .iter()
                .any(|o| o.device == device && o.game_id != game)
            || self.devices.writing.is_some()
            || !self.devices.staged.is_empty()
            || self.games.iter().any(|g| {
                g.id != game
                    && g.running
                    && self
                        .profile_for(&g.id, device)
                        .is_some_and(|p| p.auto_apply && p.is_meaningful() && self.in_force(&g.id, &p))
            })
        {
            return false;
        }
        let Some(mut profile) = self.profile_for(game, device) else {
            return false;
        };
        if !self.can_switch_profile(game, device, &profile) {
            return false;
        }
        if self
            .profile_overrides
            .iter()
            .any(|o| o.device == device && o.game_id == game)
        {
            // Only the axes changed. The regular apply path extends the existing
            // restore snapshot with any axis that the previous profile didn't set.
            profile = GameProfile {
                dpi: profile.dpi,
                dpi_y: profile.dpi_y,
                turnscale_gain: profile.turnscale_gain,
                ..Default::default()
            };
        }
        self.apply_profile(game, device, profile, true, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{
        distance, AppView, DeviceReadout, Game, GameProfile, Learning, LocalSources, MatchPage,
        Page, Purpose, Task, Tile, TileStatus,
    };
    use serde_json::json;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    #[test]
    fn activity_grains_stay_in_bounds_and_loop_continuously() {
        for i in 0..64 {
            for step in 0..32 {
                let phase = step as f32 / 32.;
                let (x, y, alpha) = super::grain_position(i, phase);
                assert!([x, y, alpha].iter().all(|v| (0.0..=1.0).contains(v)));
                let (next_x, next_y, next_alpha) = super::grain_position(i, phase + 1.);
                assert!((x - next_x).abs() < 1e-5);
                assert!((y - next_y).abs() < 1e-5);
                assert!((alpha - next_alpha).abs() < 1e-5);
            }
        }
        assert_eq!(super::grain_position(0, 0.).2, 0.);
        assert!(super::grain_position(0, 0.999).2 < 0.01);
    }

    fn learning_view() -> AppView {
        let game: Game = serde_json::from_value(json!({
            "id": "custom-test", "name": "Test Game", "executables": ["test-game.exe"]
        }))
        .unwrap();
        let device = "1234:abcd".to_owned();
        let controls = serde_json::from_value(json!({
            "dpi": {"min": 100, "max": 6400, "step": 50},
            "dpiPresets": [], "surfaceModes": []
        }))
        .unwrap();
        let r = DeviceReadout::from_status(
            &json!({"dpi": 800, "methods": ["setDpi"]}),
            Some(controls),
            Default::default(),
        );
        let mut view = AppView::new();
        // AppView loads the user's settings. These fixtures start before a reference is chosen.
        view.settings.turnscale_reference_cm = None;
        view.settings.turnscale_auto_reference = None;
        view.page = Page::Games;
        view.profile_editor = Some(game.id.clone());
        view.devices.tiles.push(Tile {
            key: device.clone(),
            name: device.clone(),
            default_name: device.clone(),
            brand: String::new(),
            display_brand: String::new(),
            keyboard: false,
            stock_art: None,
            art: None,
            status: TileStatus::Connected(r),
        });
        view.turnscale_page = Some(MatchPage {
            target: (game.id.clone(), device),
            sources: Some(LocalSources {
                steam: [None, Some(2.), None],
                calibration: None,
            }),
            _source_reader: Task::ready(()),
            notice: None,
            pending_apply: None,
            job: Some(Learning {
                cancel: Arc::new(AtomicBool::new(false)),
                purpose: Purpose::Reference { dpi: 800. },
                profile: None,
                executables: game.executables.clone(),
                progress: None,
            }),
        });
        view.games.push(game);
        view
    }

    #[test]
    fn accepts_saved_settings_only_between_two_verified_reference_reads() {
        use std::cell::Cell;
        let reads = Cell::new(0);
        let cancel = AtomicBool::new(false);
        let saved = (0.0022, Some(0.05));
        let result = super::acquire_gain(
            &cancel,
            || {
                reads.set(reads.get() + 1);
                Ok(())
            },
            || {
                assert_eq!(reads.get(), 1);
                Ok(saved)
            },
        );
        assert_eq!(reads.get(), 2);
        assert_eq!(result, Ok(saved));
        reads.set(0);
        let result = super::acquire_gain(
            &cancel,
            || {
                reads.set(reads.get() + 1);
                if reads.get() == 2 {
                    Err("active DPI changed".into())
                } else {
                    Ok(())
                }
            },
            || Ok(saved),
        );
        assert_eq!(result, Err("active DPI changed".into()));
        assert!(super::acquire_gain(
            &cancel,
            || Err("read failed".into()),
            || panic!("acquired after failed verification")
        )
        .is_err());
    }

    #[test]
    fn cancelled_measurement_keeps_the_last_capture_summary_on_the_profile() {
        let mut view = learning_view();
        let page = view.turnscale_page.as_mut().unwrap();
        let job = page.job.as_mut().unwrap();
        let stop = job.cancel.clone();
        assert_eq!(job.end_notice("Learning cancelled."), "Learning cancelled.");
        job.progress = Some(Default::default());
        page.stop("Learning cancelled.");
        assert!(stop.load(Ordering::Acquire));
        assert!(page
            .notice
            .as_ref()
            .unwrap()
            .contains("Learning cancelled. Game window waiting"));
        assert!(super::acquire_gain(
            &stop,
            || panic!("verified after cancel"),
            || panic!("acquired after cancel")
        )
        .is_err());
    }

    #[test]
    fn closed_manual_reference_game_with_other_dpi_needs_an_in_game_read() {
        let mut view = learning_view();
        let target = view.turnscale_page.as_ref().unwrap().target.clone();
        let profile = GameProfile {
            dpi: Some(1600.),
            auto_apply: false,
            ..Default::default()
        };
        assert!(!view.reference_dpi_is_stable(&target, Some(&profile), 800.));
        assert!(view.reference_dpi_is_stable(&target, Some(&profile), 1600.));
        view.games[0].running = true;
        assert!(view.reference_dpi_is_stable(&target, Some(&profile), 800.));
    }

    #[test]
    fn rejects_a_stale_result_and_cancels_when_the_view_is_dropped() {
        let mut view = learning_view();
        assert!(view.learning_problem().is_none());
        let stop = view
            .turnscale_page
            .as_ref()
            .unwrap()
            .job
            .as_ref()
            .unwrap()
            .cancel
            .clone();
        view.page = Page::Overview;
        assert!(view.learning_problem().is_some());
        view.page = Page::Games;
        view.games[0].executables.push("another.exe".into());
        assert!(view.learning_problem().is_some());
        view.games[0].executables.pop();
        view.profiles.set(
            "custom-test",
            "1234:abcd",
            GameProfile {
                dpi: Some(900.),
                ..Default::default()
            },
            false,
        );
        assert!(view.learning_problem().is_some());
        drop(view);
        assert!(stop.load(Ordering::Acquire));
    }

    #[test]
    fn reference_requires_stable_dpi_and_prefers_saved_travel_or_a_readable_game() {
        let mut view = learning_view();
        let TileStatus::Connected(r) = &view.devices.tiles[0].status else {
            unreachable!()
        };
        let target = &view.turnscale_page.as_ref().unwrap().target;
        assert_eq!(
            view.default_reference(target, r),
            Some((Some(1), distance(800., 2., 0.044).unwrap()))
        );
        view.settings.turnscale_reference_cm = Some(32.);
        assert_eq!(view.default_reference(target, r), Some((None, 32.)));
        let TileStatus::Connected(r) = &mut view.devices.tiles[0].status else {
            unreachable!()
        };
        r.dpi = Some(900.);
        assert!(view.learning_problem().is_some());
    }

    #[test]
    fn automatic_reference_never_guesses_an_inactive_manual_game_dpi() {
        let mut view = learning_view();
        let key = "1234:abcd";
        let profile = GameProfile {
            dpi: Some(3200.),
            ..Default::default()
        };
        view.profiles.set("deadlock", key, profile.clone(), false);
        let TileStatus::Connected(r) = &view.devices.tiles[0].status else {
            unreachable!()
        };
        let target = &view.turnscale_page.as_ref().unwrap().target;
        assert_eq!(view.default_reference(target, r), None);
        view.profiles.set(
            "deadlock",
            key,
            GameProfile {
                auto_apply: true,
                ..profile
            },
            false,
        );
        assert_eq!(
            view.default_reference(target, r),
            Some((Some(1), distance(3200., 2., 0.044).unwrap()))
        );
    }

    #[test]
    fn learned_profiles_wait_for_verifiable_axes_and_an_available_mouse() {
        let mut view = learning_view();
        let key = "1234:abcd";
        let game = "custom-test";
        let learned = GameProfile {
            dpi: Some(900.),
            turnscale_gain: Some(0.04),
            ..Default::default()
        };
        let legacy = GameProfile {
            dpi: Some(800.),
            ..Default::default()
        };
        for (ready, verified, x, split, y, expected) in [
            (false, true, Some(800.), false, None, false),
            (true, false, Some(800.), false, None, false),
            (true, true, None, false, None, false),
            (true, true, Some(f64::NAN), false, None, false),
            (true, true, Some(800.), true, None, false),
            (true, true, Some(800.), true, Some(0.), false),
            (true, true, Some(800.), true, Some(1600.), true),
            (true, true, Some(800.), false, None, true),
        ] {
            let TileStatus::Connected(r) = &mut view.devices.tiles[0].status else {
                unreachable!()
            };
            (
                r.settings_ready,
                r.values_verified,
                r.dpi,
                r.separate_axes,
                r.dpi_y,
            ) = (ready, verified, x, split, y);
            assert_eq!(view.can_switch_profile(game, key, &learned), expected);
            assert!(view.can_switch_profile(game, key, &legacy));
        }
        view.profile_inflight.push(("other".into(), key.into()));
        assert!(!view.can_switch_profile(game, key, &learned));
        assert!(view.can_switch_profile(game, key, &legacy));
        view.profiles.set("other", key, learned.clone(), false);
        assert!(!view.can_switch_profile(game, key, &legacy));
        view.profile_inflight.clear();
        view.profile_overrides
            .push(crate::app::profile_ui::ProfileOverride {
                game_id: "other".into(),
                game_name: "Other game".into(),
                pointer_speed: false,
                pending_pointer_speed: None,
                device: key.into(),
            });
        assert!(!view.can_switch_profile(game, key, &learned));
        assert!(!view.can_switch_profile(game, key, &legacy));
        view.profile_overrides.clear();
        assert!(view.can_switch_profile(game, key, &learned));
    }
}
