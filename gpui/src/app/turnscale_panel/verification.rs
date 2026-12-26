//! Post-apply validation lives outside the editor so closing the window to
//! the tray cannot interrupt it. Only the result is serialized with the profile.
use super::*;
use crate::games::foreground::{still_foreground, Candidate};
use crate::turnscale_auto::Progress;
use crate::turnscale_check::{Check, TOLERANCE};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};

type Pair = (String, String);
struct Capture {
    pid: u32,
    path: std::path::PathBuf,
    stop: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<f64, String>>,
    progress: mpsc::Receiver<Progress>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

pub(in crate::app) struct Verification {
    target: Pair,
    saved: Check,
    previous: Option<f64>,
    job: Option<Capture>,
    progress: Option<Progress>,
    error: Option<String>,
}

impl Verification {
    pub(in crate::app) fn pending(&self) -> bool {
        self.error.is_none()
    }

    fn start(&mut self, front: &Candidate, service: crate::hid::HidService) -> Result<(), String> {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let path = front.path.clone();
        let pid = front.pid;
        let device = self.target.1.clone();
        let check = self.saved.clone();
        let (tx, result) = mpsc::sync_channel(1);
        let (events, progress) = mpsc::channel();
        std::thread::Builder::new()
            .name("turnscale-check".into())
            .spawn(move || {
                let verify = || {
                    if cancel.load(Ordering::Acquire) || !still_foreground(pid, &path) {
                        return Err("The foreground game changed.".to_owned());
                    }
                    learning::verify_reference_dpi(&service, &device, check.applied).map_err(|_| {
                        crate::ui_format!(
                            "The mouse did not confirm the applied DPI.",
                            "Мышь не подтвердила установленный DPI."
                        )
                    })
                };
                let measure = || {
                    verify()?;
                    // Never reuse a Steam setting or the first series of frames.
                    let exe = path.to_str().ok_or("Cannot read the game's executable path.")?;
                    let gain =
                        crate::turnscale_auto::learn_scoped(&[exe.to_owned()], &device, Some(pid), &cancel, |p| {
                            let _ = events.send(p);
                        })?;
                    verify()?;
                    check
                        .measured(gain)
                        .ok_or_else(|| crate::ui_format!("No reliable turns.", "Недостаточно согласованных поворотов."))
                };
                let _ = tx.send(measure());
            })
            .map_err(|e| e.to_string())?;
        self.job = Some(Capture {
            pid,
            path: front.path.clone(),
            stop,
            result,
            progress,
        });
        self.progress = None;
        Ok(())
    }
}

impl AppView {
    fn check_enabled(&self, device: &str, check: &Check) -> bool {
        let matching = self
            .settings
            .turnscale_auto_reference
            .as_ref()
            .is_some_and(|(_, mouse)| mouse == device)
            && self.settings.turnscale_reference_cm == Some(check.reference_cm);
        check.mode.allows_capture(matching)
    }

    pub(super) fn arm_transfer_check(
        &mut self,
        game: &str,
        device: &str,
        dpi: f64,
        previous: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        if !cfg!(windows) {
            return;
        }
        let Some(profile) = self.profile_for(game, device) else {
            return;
        };
        let Some(saved) = profile.turnscale_check.as_ref().filter(|c| {
            c.current(&profile)
                && c.applied == dpi
                && c.measured_cm.is_none()
                && !changes_dpi_stages(&profile)
                && self.check_enabled(device, c)
        }) else {
            return;
        };
        if self
            .verification
            .as_ref()
            .is_some_and(|v| v.target.0 == game && v.target.1 == device && &v.saved == saved && v.pending())
        {
            return;
        }
        self.verification = Some(Verification {
            target: (game.to_owned(), device.to_owned()),
            saved: saved.clone(),
            previous,
            job: None,
            progress: None,
            error: None,
        });
        self.sync_foreground_watch(cx);
        cx.notify();
    }

    pub(super) fn check_transfer_tick(&mut self, candidate: Option<&Candidate>, cx: &mut Context<Self>) {
        let Some(mut request) = self.verification.take() else {
            return;
        };
        let pair = request.target.clone();
        let (game, device) = &pair;
        let Some(profile) = self.profile_for(game, device) else {
            self.sync_foreground_watch(cx);
            return;
        };
        if profile.turnscale_check.as_ref() != Some(&request.saved)
            || !request.saved.current(&profile)
            || changes_dpi_stages(&profile)
            || !self.check_enabled(device, &request.saved)
            || !self.games.iter().any(|g| g.id == *game && g.running)
        {
            self.sync_foreground_watch(cx);
            cx.notify();
            return;
        }
        if !request.pending() {
            self.verification = Some(request);
            return;
        }
        let front = candidate.filter(|front| {
            front.pid != 0
                && front.path.is_absolute()
                && self
                    .games
                    .iter()
                    .any(|g| g.id == *game && crate::games::custom::matches_discovered_executable(g, &front.path))
                && self.in_force(game, &profile)
                && self.unambiguous_mouse(device)
                && self.devices.writing.is_none()
                && self.devices.queued.is_empty()
                && self.devices.staged.is_empty()
                && !self.turnscale_page.as_ref().is_some_and(MatchPage::is_learning)
                && !self.profile_inflight.iter().any(|(_, d)| d == device)
                && !self
                    .profile_overrides
                    .iter()
                    .any(|o| &o.device == device && &o.game_id != game)
                && self.devices.tiles.iter().any(|t| {
                    &t.key == device
                        && matches!(&t.status, TileStatus::Connected(r)
                    if r.values_verified && r.settings_ready && r.dpi == Some(request.saved.applied))
                })
        });
        if request
            .job
            .as_ref()
            .is_some_and(|j| front.is_none_or(|f| j.pid != f.pid || j.path != f.path))
        {
            request.job = None;
            cx.notify();
        }
        let Some(front) = front else {
            self.verification = Some(request);
            return;
        };
        let outcome = match &request.job {
            None => request.start(front, self.hid_service()).err().map(Err),
            Some(job) => {
                if let Some(progress) = job.progress.try_iter().last() {
                    request.progress = Some(progress);
                    if self.editing_profile().as_ref() == Some(&request.target) {
                        cx.notify();
                    }
                }
                match job.result.try_recv() {
                    Ok(value) => Some(value),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some(Err(crate::ui_format!("Check stopped.", "Проверка прервана.")))
                    }
                }
            }
        };
        let Some(outcome) = outcome else {
            self.verification = Some(request);
            return;
        };
        request.job = None;
        if !still_foreground(front.pid, &front.path) {
            self.verification = Some(request);
            return;
        }
        let result = outcome.and_then(|cm| {
            let mut checked = request.saved.clone();
            checked.measured_cm = Some(cm);
            if checked.previous_live.is_none() {
                checked.previous_live = request.previous;
            }
            let percent = checked.error_percent().ok_or("Invalid distance")?;
            self.try_edit_profile(game, device, |p| p.turnscale_check = Some(checked), cx)
                .map_err(|e| e.to_string())?;
            Ok(percent)
        });
        let name = self.game_name(game);
        match result {
            Ok(percent) => self.show_toast(
                crate::ui_format!(
                    "Sensitivity check in {name} · {percent:+.1}% from reference",
                    "Проверка в {name} · отклонение от эталона {percent:+.1}%"
                ),
                percent.abs() > TOLERANCE,
                cx,
            ),
            Err(reason) => {
                request.error = Some(reason);
                self.verification = Some(request);
            }
        }
        self.sync_foreground_watch(cx);
        cx.notify();
    }

    fn pause_transfer_check(&mut self, target: &Pair, cx: &mut Context<Self>) {
        let (game, device) = target;
        if let Err(e) = self.try_edit_profile(
            game,
            device,
            |profile| {
                if let Some(check) = profile.turnscale_check.as_mut().filter(|c| c.measured_cm.is_none()) {
                    check.mode = CheckMode::Paused;
                }
            },
            cx,
        ) {
            self.match_notice(e.to_string(), true, cx);
            return;
        }
        if self.verification.as_ref().is_some_and(|v| &v.target == target) {
            self.verification = None;
            self.sync_foreground_watch(cx);
        }
        cx.notify();
    }

    fn retry_transfer(&mut self, target: &Pair, cx: &mut Context<Self>) {
        let (game, device) = target;
        let Some(profile) = self.profile_for(game, device) else {
            return;
        };
        let Some(mut check) = profile
            .turnscale_check
            .clone()
            .filter(|c| c.current(&profile))
            .or_else(|| Check::legacy(self.settings.turnscale_reference_cm?, &profile))
        else {
            return;
        };
        check.measured_cm = None;
        check.mode = CheckMode::Requested;
        let dpi = check.applied;
        if let Err(e) = self.try_edit_profile(game, device, |p| p.turnscale_check = Some(check), cx) {
            self.match_notice(e.to_string(), true, cx);
            return;
        }
        self.arm_transfer_check(game, device, dpi, None, cx);
    }

    fn undo_transfer(&mut self, target: &Pair, cx: &mut Context<Self>) {
        let (game, device) = target;
        let Some(mut restored) = self.profile_for(game, device) else {
            return;
        };
        let Some(check) = restored.turnscale_check.clone() else {
            return;
        };
        if self.profile_inflight.iter().any(|(_, d)| d == device)
            || self.devices.writing.is_some()
            || !self.devices.queued.is_empty()
            || !check.revert(&mut restored)
        {
            return;
        }
        if let Err(e) = self.try_edit_profile(game, device, |p| *p = restored.clone(), cx) {
            self.match_notice(e.to_string(), true, cx);
            return;
        }
        if self.verification.as_ref().is_some_and(|v| &v.target == target) {
            self.verification = None;
            self.sync_foreground_watch(cx);
        }
        if self
            .profile_overrides
            .iter()
            .any(|o| &o.device == device && &o.game_id == game)
        {
            if !restored.auto_apply || !restored.is_meaningful() {
                self.profile_overrides
                    .retain(|o| &o.device != device || &o.game_id != game);
                self.sync_running_profiles(cx);
            } else if let Some(dpi) = check.previous_dpi() {
                let axes = crate::profiles::GameProfile {
                    dpi: Some(dpi),
                    dpi_y: restored.dpi_y,
                    ..Default::default()
                };
                self.apply_profile(game, device, axes, true, cx);
            }
        }
        self.match_notice(
            crate::ui_format!(
                "Transfer undone. Previous profile restored.",
                "Перенос отменён. Прежние настройки профиля восстановлены."
            ),
            false,
            cx,
        );
    }

    pub(super) fn transfer_check_card(&self, card: Div, target: &Pair, cx: &mut Context<Self>) -> Div {
        let Some(profile) = self.profile_for(&target.0, &target.1) else {
            return card;
        };
        if self.turnscale_page.as_ref().is_some_and(MatchPage::is_learning) || changes_dpi_stages(&profile) {
            return card;
        }
        let Some(check) = profile.turnscale_check.as_ref().filter(|c| c.current(&profile)) else {
            if self
                .settings
                .turnscale_reference_cm
                .and_then(|cm| Check::legacy(cm, &profile))
                .is_none()
            {
                return card;
            }
            let t = target.clone();
            return card.child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("turnscale-check-legacy")
                            .compact()
                            .label(crate::ui_format!("Check transfer", "Проверить перенос"))
                            .on_click(cx.listener(move |this, _, _, cx| this.retry_transfer(&t, cx))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(crate::ui_format!(
                                "Compare in-game turns with the saved reference.",
                                "Сравнить повороты в игре с сохранённым эталоном."
                            )),
                    ),
            );
        };
        let active = self
            .verification
            .as_ref()
            .filter(|v| &v.target == target && v.saved == *check);
        let percent = check.error_percent();
        let paused = percent.is_none() && !self.check_enabled(&target.1, check);
        let (title, accent) = match percent {
            Some(p) if p.abs() <= TOLERANCE => (crate::i18n::text("Within 5% of reference"), cx.theme().primary),
            Some(_) => (crate::i18n::text("More than 5% from reference"), cx.theme().warning),
            None if paused => (crate::i18n::text("Paused"), cx.theme().muted_foreground),
            None if active.is_some_and(|v| v.error.is_some()) => {
                (crate::i18n::text("Not enough data"), cx.theme().warning)
            }
            None if active.is_some_and(|v| v.job.is_some()) => {
                (crate::i18n::text("Checking turns"), cx.theme().primary)
            }
            _ => (crate::i18n::text("Waiting for game"), cx.theme().muted_foreground),
        };
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let mut panel = div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(Hsla { a: 0.045, ..fg })
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .flex_wrap()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(crate::i18n::text("Transfer check")),
                    )
                    .child(super::super::widgets::accent_badge(title, accent, fg)),
            );
        let unit = crate::i18n::text("cm/360°");
        if let (Some(measured), Some(delta)) = (check.measured_cm, percent) {
            panel = panel.child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .flex_wrap()
                    .child(match_metric(
                        crate::i18n::text("Reference"),
                        format!("{:.2}", check.reference_cm),
                        unit,
                        cx,
                    ))
                    .child(match_metric(
                        crate::i18n::text("Measured"),
                        format!("{measured:.2}"),
                        unit,
                        cx,
                    ))
                    .child(match_metric(
                        crate::i18n::text("Difference"),
                        format!("{delta:+.1}"),
                        "%",
                        cx,
                    )),
            );
            let note = if delta.abs() <= TOLERANCE {
                "Measured in game after applying DPI."
            } else if delta > 0. {
                "Turns are slower. Check that you were not aiming down sights."
            } else {
                "Turns are faster. Check the game’s sensitivity and acceleration."
            };
            panel = panel.child(div().text_xs().text_color(muted).child(crate::i18n::text(note)));
        } else if paused {
            panel = panel.child(div().text_xs().text_color(muted).child(crate::ui_format!(
                "The profile still applies. Checking is paused.",
                "Профиль продолжает работать. Сбор данных для проверки остановлен."
            )));
        } else {
            let text = active
                .and_then(|v| v.error.as_ref())
                .map(|s| crate::i18n::tr(s))
                .unwrap_or_else(|| {
                    crate::ui_format!(
                        "Play at {:.0} DPI. OpenMouse+ will compare new turns with {:.2} cm/360°.",
                        "Играйте с {:.0} DPI. OpenMouse+ сравнит новые повороты с эталоном {:.2} см/360°.",
                        check.applied,
                        check.reference_cm
                    )
                });
            panel = panel.child(div().text_xs().text_color(muted).child(text));
            if let Some(progress) = active.and_then(|v| v.progress) {
                panel = panel.child(div().text_xs().text_color(muted).child(progress.summary()));
            }
        }
        let mut actions = h_flex().gap_2().flex_wrap().w_full();
        if paused || percent.is_some() || active.is_some_and(|v| v.error.is_some()) {
            let t = target.clone();
            actions = actions.child(
                Button::new("turnscale-check")
                    .compact()
                    .label(crate::i18n::text("Check again"))
                    .on_click(cx.listener(move |this, _, _, cx| this.retry_transfer(&t, cx))),
            );
        }
        if !paused && percent.is_none() && active.is_none_or(|v| v.error.is_none()) {
            let t = target.clone();
            actions = actions.child(
                Button::new("turnscale-pause")
                    .compact()
                    .label(crate::ui_format!("Stop checking", "Остановить проверку"))
                    .on_click(cx.listener(move |this, _, _, cx| this.pause_transfer_check(&t, cx))),
            );
        }
        if check.verification_only {
            return card.child(panel.child(actions));
        }
        let t = target.clone();
        let label = check
            .previous_dpi()
            .map(|dpi| crate::ui_format!("Undo · {dpi:.0} DPI", "Вернуть {dpi:.0} DPI"))
            .unwrap_or_else(|| crate::i18n::tr("Undo transfer"));
        let busy = self.devices.writing.is_some()
            || !self.devices.queued.is_empty()
            || self.profile_inflight.iter().any(|(_, d)| d == &target.1);
        actions = actions.child(
            Button::new("turnscale-undo")
                .compact()
                .label(label)
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| this.undo_transfer(&t, cx))),
        );
        card.child(panel.child(actions))
    }
}
