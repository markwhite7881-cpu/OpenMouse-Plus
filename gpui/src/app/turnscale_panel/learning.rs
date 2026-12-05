use super::*;
use crate::profiles::GameProfile;
use futures::StreamExt;
use std::sync::atomic::{AtomicBool, Ordering};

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
    consistent: usize,
}

impl Drop for Learning {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn verify_reference_dpi(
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
    pub(super) fn is_learning(&self) -> bool {
        self.job.is_some()
    }
}

impl AppView {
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
        let note = |message: String| div().text_xs().text_color(muted).child(message);
        let name = self.game_name(&target.0);
        if let Some(job) = &page.job {
            let action = match job.purpose {
                Purpose::Match { .. } => "Learning this game's sensitivity",
                Purpose::Reference { .. } => "Learning your reference",
            };
            return card
                .child(div().text_sm().child(format!("{action} · {} consistent samples", job.consistent)))
                .child(note(format!("Play {name} with this mouse. Make short left and right turns at different speeds, pausing briefly between them. Stay at hip fire and keep the sensitivity and DPI fixed.")))
                .child(h_flex().child(Button::new("turnscale-stop").compact().label("Cancel learning")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(page) = &mut this.turnscale_page {
                            page.job = None;
                            page.notice = Some("Learning cancelled.".into());
                        }
                        cx.notify();
                    }))));
        }
        if let Some(notice) = &page.notice {
            card = card.child(div().text_sm().child(notice.clone()));
        }
        let selected = self.selected_reference(target, readout, cx);
        let gain = profile
            .and_then(|p| p.turnscale_gain)
            .filter(|v| v.is_finite() && *v > 0.);
        if let Some((source, requested)) = selected {
            let label = source.map(|i| SOURCES[i].1).unwrap_or("Physical reference");
            card = card.child(note(format!("{label} · {requested:.2} cm/360°")));
        } else if page.sources.is_none() {
            card = card.child(note("Reading saved reference games…".into()));
        } else {
            card = card.child(note("Open the profile of a game whose sensitivity feels right. Select “Use this game as reference” and play while OpenMouse observes your turns.".into()));
        }
        if let (Some(gain), Some((_, cm))) = (gain, selected) {
            if let Some(result) = hardware_match(cm, 1., gain, bounds) {
                card = card.child(note(format!("Learned for this game · {:.0} DPI gives {:.2} cm/360°. Re-learn if you change its in-game sensitivity.", result.dpi, result.achieved)));
            }
        } else if selected.is_some() {
            card = card.child(note(format!("Play {name} and turn both ways at hip fire. OpenMouse reads the game window and mouse movement to match this travel.")));
        }
        let enabled = readout.values_verified;
        if !enabled {
            card = card.child(note("Reconnect the mouse to verify its current DPI before learning or applying a match.".into()));
        }
        let mut actions = h_flex().flex_wrap().gap_2();
        if gain.is_some() {
            actions = actions.child(
                Button::new("turnscale-apply-learned")
                    .primary()
                    .compact()
                    .label("Apply reference")
                    .disabled(!enabled || selected.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.use_learned_gain(cx))),
            );
        }
        let learn = Button::new("turnscale-learn")
            .compact()
            .label(if gain.is_some() {
                "Re-learn while playing"
            } else {
                "Auto-match while playing"
            })
            .disabled(!enabled || selected.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.start_learning(false, cx)));
        actions = actions
            .child(if gain.is_none() {
                learn.primary()
            } else {
                learn
            })
            .child(
                Button::new("turnscale-learn-reference")
                    .compact()
                    .label("Use this game as reference")
                    .disabled(!enabled)
                    .on_click(cx.listener(|this, _, _, cx| this.start_learning(true, cx))),
            );
        let editing = self.turnscale.is_some();
        let advanced = self.turnscale.as_ref().is_some_and(|e| e.advanced);
        card.child(actions).child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("turnscale-reference")
                        .ghost()
                        .compact()
                        .label(if editing && !advanced {
                            "Close reference"
                        } else {
                            "Choose reference"
                        })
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
                        .label(if advanced {
                            "Close calculator"
                        } else if yaw(&target.0).is_some() {
                            "Calculate DPI"
                        } else {
                            "Advanced"
                        })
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
        self.finish_learning(&target, Purpose::Match { requested }, gain, cx);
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
            && !profile.is_some_and(|p| p.auto_apply && p.dpi.is_some_and(|planned| planned != dpi))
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
                .any(|g| &g.id == game && g.executables == job.executables)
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
                page.job = None;
                page.notice = Some(reason.into());
            }
            cx.notify();
        }
    }

    pub(super) fn save_reference(&mut self, requested: f64) -> std::io::Result<()> {
        if self.settings.turnscale_reference_cm == Some(requested) {
            return Ok(());
        }
        let old = self.settings.turnscale_reference_cm.replace(requested);
        if let Err(error) = self.settings.try_save() {
            self.settings.turnscale_reference_cm = old;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn match_notice(&mut self, message: String, error: bool, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.turnscale_page {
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
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) {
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
            (Some(problem), _) => format!("The live switch failed. The profile is saved for the next launch. {problem}"),
            (None, Some(dpi)) => format!("Active in game at {dpi:.0} DPI. Your previous mouse settings will return when it closes."),
            (None, None) => "The profile will apply on the next launch.".to_owned(),
        };
        page.notice = Some(format!("{saved} {state}"));
        cx.notify();
    }

    fn start_learning(&mut self, reference: bool, cx: &mut Context<Self>) {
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
        let purpose = if reference {
            let Some(dpi) = r.dpi else { return };
            if !self.reference_dpi_is_stable(&target, profile.as_ref(), dpi) {
                self.match_notice("Open the reference game and wait for its mouse profile to finish applying, then try again.".into(), true, cx);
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
            .map(|g| g.executables.clone())
            .filter(|exes| !exes.is_empty())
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
            Progress(usize),
            Finished(Result<f64, String>),
        }
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let device = target.1.clone();
        let exes = executables.clone();
        let verify = match purpose {
            Purpose::Reference { dpi } => Some((self.hid_service(), dpi)),
            Purpose::Match { .. } => None,
        };
        let thread = std::thread::Builder::new()
            .name("turnscale-learning".into())
            .spawn(move || {
                let read_dpi = || match &verify {
                    Some((service, dpi)) => verify_reference_dpi(service, &device, *dpi),
                    None => Ok(()),
                };
                let result = (|| {
                    read_dpi()?;
                    if stop.load(Ordering::Acquire) {
                        return Err("Learning cancelled.".into());
                    }
                    let gain = crate::turnscale_auto::learn(&exes, &device, &stop, |count| {
                        let _ = tx.unbounded_send(Update::Progress(count));
                    })?;
                    read_dpi()?;
                    Ok(gain)
                })();
                let _ = tx.unbounded_send(Update::Finished(result));
            });
        if let Err(error) = thread {
            self.match_notice(format!("Could not start learning: {error}"), true, cx);
            return;
        }
        let page = self.turnscale_page.as_mut().unwrap();
        page.notice = None;
        page.job = Some(Learning {
            cancel: cancel.clone(),
            purpose,
            profile,
            executables,
            consistent: 0,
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
                    Update::Progress(count) => {
                        job.consistent = count;
                        cx.notify();
                        true
                    }
                    Update::Finished(result) => {
                        page.job = None;
                        match result {
                            Ok(gain) => v.finish_learning(&target, purpose, gain, cx),
                            Err(message) => v.match_notice(message, true, cx),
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
                    self.store_match(target, matched, Some(gain), cx);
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
                match self.save_reference(cm) {
                    Ok(()) => {
                        self.turnscale = None;
                        let game = self.game_name(&target.0);
                        self.match_notice(format!("Reference saved from {game} at {dpi:.0} DPI · {cm:.2} cm/360°. Open the game you want to match."), false, cx);
                    }
                    Err(error) => self.match_notice(
                        format!("Could not save the reference: {error}"),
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
                        .is_some_and(|p| p.auto_apply && p.is_meaningful())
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
        view.page = Page::Games;
        view.profile_editor = Some(game.id.clone());
        view.devices.tiles.push(Tile {
            key: device.clone(),
            name: device.clone(),
            default_name: device.clone(),
            brand: String::new(),
            display_brand: String::new(),
            keyboard: false,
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
                consistent: 0,
            }),
        });
        view.games.push(game);
        view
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
                device: key.into(),
            });
        assert!(!view.can_switch_profile(game, key, &learned));
        assert!(!view.can_switch_profile(game, key, &legacy));
        view.profile_overrides.clear();
        assert!(view.can_switch_profile(game, key, &learned));
    }
}
