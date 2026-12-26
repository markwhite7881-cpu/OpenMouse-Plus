//! Foreground matching belongs to the application, independent of its current page.
use super::*;
use crate::games::foreground::{still_foreground, Candidate};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

const RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq)]
struct Target {
    path: PathBuf,
    pid: u32,
    game: Option<String>,
    reference: String,
    device: String,
    reference_cm: f64,
    current_dpi: f64,
    current_y: Option<f64>,
}

type Measurement = Result<(f64, Option<f64>), String>;

struct Job {
    target: Target,
    cancel: Arc<AtomicBool>,
    result: Receiver<Measurement>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[derive(Default)]
pub(in crate::app) struct BackgroundMatch {
    job: Option<Job>,
    /// Keep the cooldown across alt-tab, even if another game gets a turn.
    retry_after: Vec<(Target, Instant)>,
}

impl BackgroundMatch {
    fn reconcile(&mut self, target: Option<&Target>, now: Instant) {
        self.retry_after.retain(|(_, until)| *until > now);
        if self.job.as_ref().is_some_and(|j| Some(&j.target) != target) {
            self.job = None;
        }
    }

    fn defer(&mut self, target: Target, now: Instant) {
        self.retry_after.push((target, now + RETRY_DELAY));
    }

    fn measurement(&mut self, target: &Target, now: Instant) -> Option<Measurement> {
        let Some(job) = &self.job else {
            if !self.retry_after.iter().any(|(last, _)| last == target) {
                self.start(target.clone());
            }
            return None;
        };
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("The foreground measurement stopped.".into()),
        };
        self.job = None;
        // Includes transient disk or device failures during registration/saving.
        // A successfully saved profile is excluded from subsequent ticks.
        self.defer(target.clone(), now);
        Some(result)
    }

    fn start(&mut self, target: Target) {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let work = target.clone();
        let (sender, result) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("foreground-match".into())
            .spawn(move || {
                let active =
                    || !stop.load(Ordering::Acquire) && still_foreground(work.pid, &work.path);
                let result = if active() {
                    crate::turnscale_steam::automatic_gain(
                        work.game.as_deref().unwrap_or(""),
                        || {
                            if !active() {
                                return Err("The foreground game changed.".into());
                            }
                            let exe = work
                                .path
                                .to_str()
                                .ok_or("Cannot read the game's executable path.")?;
                            crate::turnscale_auto::learn_scoped(
                                &[exe.to_owned()],
                                &work.device,
                                Some(work.pid),
                                &stop,
                                |_| {},
                            )
                        },
                    )
                } else {
                    Err("The foreground game changed.".into())
                };
                let _ = sender.send(result);
            });
        match spawned {
            Ok(_) => {
                self.job = Some(Job {
                    target,
                    cancel,
                    result,
                })
            }
            Err(error) => {
                crate::logging::log(&format!(
                    "[turnscale] Could not start foreground match: {error}"
                ));
                self.defer(target, Instant::now());
            }
        }
    }
}

impl AppView {
    pub(in crate::app) fn cancel_background_match(&mut self) {
        self.background_match = BackgroundMatch::default();
    }

    fn background_target(&self, candidate: &Candidate) -> Option<Target> {
        let (reference, device) = self.settings.turnscale_auto_reference.as_ref()?;
        let reference_cm = self
            .settings
            .turnscale_reference_cm
            .filter(|v| v.is_finite() && *v > 0.)?;
        if !self.unambiguous_mouse(device) || candidate.pid == 0
            || !candidate.path.is_absolute()
            || !self.games.iter().any(|g| &g.id == reference)
            || self
                .turnscale_page
                .as_ref()
                .is_some_and(MatchPage::is_learning)
            || self.devices.writing.is_some()
            || !self.devices.staged.is_empty()
            || self.profile_inflight.iter().any(|(_, d)| d == device)
            || self.profile_overrides.iter().any(|o| &o.device == device)
        {
            return None;
        }
        let mut matches = self
            .games
            .iter()
            .filter(|g| crate::games::custom::matches_discovered_executable(g, &candidate.path));
        let game = matches.next();
        if matches.next().is_some() || (!candidate.game_evidence && game.is_none_or(|g| g.custom)) {
            return None;
        }
        // The established profile switcher owns existing profiles, including
        // manually applied profiles and profiles inherited by the first mouse.
        if game.is_some_and(|g| &g.id == reference || self.profile_for(&g.id, device).is_some())
            || self.games.iter().any(|g| {
                g.running
                    && self
                        .profile_for(&g.id, device)
                        .is_some_and(|p| p.auto_apply && p.is_meaningful() && self.in_force(&g.id, &p))
            })
        {
            return None;
        }
        let tile = self.devices.tiles.iter().find(|t| &t.key == device)?;
        let (readout, _) = eligibility(tile, None).ok()?;
        if !readout.can_restore_dpi() {
            return None;
        }
        Some(Target {
            path: candidate.path.clone(),
            pid: candidate.pid,
            game: game.map(|g| g.id.clone()),
            reference: reference.clone(),
            device: device.clone(),
            reference_cm,
            current_dpi: readout.dpi?,
            current_y: readout.dpi_y.filter(|_| readout.separate_axes),
        })
    }

    pub(crate) fn foreground_match_tick(
        &mut self,
        candidate: Option<Candidate>,
        cx: &mut Context<Self>,
    ) {
        self.check_transfer_tick(candidate.as_ref(), cx);
        let target = candidate
            .as_ref()
            .and_then(|front| self.background_target(front));
        let now = Instant::now();
        self.background_match.reconcile(target.as_ref(), now);
        let Some(target) = target else { return };
        let Some(result) = self.background_match.measurement(&target, now) else {
            return;
        };
        let (gain, saved_sensitivity) = match result {
            Ok(values) => values,
            Err(error) => {
                crate::logging::log(&format!("[turnscale] Foreground match stopped: {error}"));
                return;
            }
        };
        let Some(matched) = self
            .devices
            .tiles
            .iter()
            .find(|t| t.key == target.device)
            .and_then(|tile| eligibility(tile, None).ok())
            .and_then(|(_, limits)| hardware_match(target.reference_cm, 1., gain, limits))
        else {
            return;
        };
        if !still_foreground(target.pid, &target.path) {
            return;
        }
        let game = match target.game {
            Some(id) => id,
            None => {
                let Some(id) = self.register_discovered_game(&target.path, cx) else {
                    return;
                };
                id
            }
        };
        if self.profile_for(&game, &target.device).is_some() {
            return;
        }
        self.foreground_match_running(&game, cx);
        if !still_foreground(target.pid, &target.path) {
            return;
        }
        self.store_match(
            &(game, target.device),
            matched,
            Some(gain),
            saved_sensitivity,
            CheckMode::Background,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{
        distance, eligibility, hardware_match, mpsc, AppView, Arc, AtomicBool, BackgroundMatch,
        Candidate, DeviceReadout, Instant, Job, Measurement, Ordering, Target, Tile, TileStatus,
        RETRY_DELAY,
    };
    use crate::profiles::{GameProfile, Profiles};
    use serde_json::json;

    fn fixture() -> (AppView, Candidate) {
        let mut app = AppView::new();
        let device = "1234:abcd";
        app.settings.turnscale_auto_reference = Some(("reference".into(), device.into()));
        app.settings.turnscale_reference_cm = distance(1600., 1., 0.05);
        app.games = ["reference", "target"]
            .map(|id| {
                serde_json::from_value(json!({
                    "id": id, "name": id, "executables": [format!("{id}.exe")]
                }))
                .unwrap()
            })
            .into();
        let controls = serde_json::from_value(json!({
            "dpi": {"min": 100, "max": 6400, "step": 50},
            "dpiPresets": [], "surfaceModes": []
        }))
        .unwrap();
        let readout = DeviceReadout::from_status(
            &json!({"dpi": 800, "methods": ["setDpi"]}),
            Some(controls),
            Default::default(),
        );
        app.devices.tiles.push(Tile {
            key: device.into(),
            name: device.into(),
            default_name: device.into(),
            brand: String::new(),
            display_brand: String::new(),
            keyboard: false,
            stock_art: None,
            art: None,
            status: TileStatus::Connected(readout),
        });
        let candidate = Candidate {
            pid: 42,
            path: std::env::temp_dir().join("target.exe"),
            game_evidence: false,
        };
        (app, candidate)
    }

    fn fake_job(target: Target, answer: Measurement) -> (Job, Arc<AtomicBool>) {
        let (sender, result) = mpsc::sync_channel(1);
        sender.send(answer).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        (
            Job {
                target,
                cancel: cancel.clone(),
                result,
            },
            cancel,
        )
    }

    #[test]
    fn matches_without_a_profile_page_and_keeps_the_saved_mouse_profile() {
        let (mut app, candidate) = fixture();
        assert!(app.turnscale_page.is_none());
        let now = Instant::now();
        let target = app.background_target(&candidate).unwrap();
        let (job, _) = fake_job(target.clone(), Ok((0.05, None)));
        app.background_match.job = Some(job);
        app.background_match.reconcile(Some(&target), now);
        let (gain, _) = app
            .background_match
            .measurement(&target, now)
            .unwrap()
            .unwrap();
        let (readout, bounds) = eligibility(&app.devices.tiles[0], None).unwrap();
        let matched = hardware_match(target.reference_cm, 1., gain, bounds).unwrap();
        let profile = matched.profile(GameProfile::default(), readout, false, Some(gain));
        let game = target.game.unwrap();
        app.profiles.set(&game, &target.device, profile, true);
        // Use the real profiles file format without touching the local settings.
        let saved: Profiles =
            serde_json::from_value(serde_json::to_value(&app.profiles).unwrap()).unwrap();
        let saved = saved.get(&game, &target.device).unwrap();
        assert_eq!(saved.dpi, Some(1600.));
        assert!(saved.auto_apply);
        assert_eq!(saved.turnscale_gain, Some(0.05));
        assert_eq!(
            distance(saved.dpi.unwrap(), 1., gain),
            Some(target.reference_cm)
        );
        assert!(app.background_target(&candidate).is_none());
    }

    #[test]
    fn ignores_every_existing_profile_and_requires_game_evidence_for_unknown_or_custom_apps() {
        let (mut app, mut candidate) = fixture();
        app.games[1].custom = true;
        assert!(app.background_target(&candidate).is_none());
        candidate.game_evidence = true;
        let target = app.background_target(&candidate).unwrap();
        app.profiles.set(
            "target",
            &target.device,
            GameProfile {
                polling: Some(500),
                ..Default::default()
            },
            true,
        );
        assert!(app.background_target(&candidate).is_none());
        candidate.path.set_file_name("unlisted.exe");
        candidate.game_evidence = false;
        assert!(app.background_target(&candidate).is_none());
        candidate.game_evidence = true;
        assert!(app.background_target(&candidate).unwrap().game.is_none());
        candidate.path.set_file_name("reference.exe");
        assert!(app.background_target(&candidate).is_none());
        candidate.path.set_file_name("unlisted.exe");
        app.settings.turnscale_auto_reference = None;
        assert!(app.background_target(&candidate).is_none());
    }

    #[test]
    fn discards_stale_completions_and_retries_timeouts_after_a_cooldown() {
        let (app, candidate) = fixture();
        let target = app.background_target(&candidate).unwrap();
        let now = Instant::now();
        let mut background = BackgroundMatch::default();
        let mut changed_pid = target.clone();
        changed_pid.pid += 1;
        let mut changed_distance = target.clone();
        changed_distance.reference_cm *= 2.;
        for current in [None, Some(&changed_pid), Some(&changed_distance)] {
            let (job, cancel) = fake_job(target.clone(), Ok((0.05, None)));
            background.job = Some(job);
            background.reconcile(current, now);
            assert!(cancel.load(Ordering::Acquire));
            assert!(background.job.is_none());
        }
        background.job = Some(fake_job(target.clone(), Err("No camera samples".into())).0);
        assert!(background.measurement(&target, now).unwrap().is_err());
        background.reconcile(None, now);
        assert!(background.measurement(&target, now).is_none());
        assert!(background.job.is_none());
        background.reconcile(Some(&target), now + RETRY_DELAY);
        assert!(background.retry_after.is_empty());
    }
}
