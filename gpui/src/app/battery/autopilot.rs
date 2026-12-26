//! Low battery polling policy. Keep a rollback record until the driver confirms
//! the restore, including across disconnects and application restarts.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SavedRate {
    pub(super) original: u32,
    applied: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Save { original: u32, target: u32 },
    Restore(u32),
    Forget,
}

fn action(
    r: &DeviceReadout,
    saved: Option<SavedRate>,
    enabled: bool,
    threshold: u8,
    limit: u32,
) -> Option<Action> {
    if r.polling_read_only || !r.settings_ready || !r.values_verified || r.polling_rates.is_empty() {
        return None;
    }
    let current = r.polling_hz.filter(|v| *v > 0.0)?.round() as u32;
    let wired = r.connection.as_deref() == Some("Wired");
    let powered = wired || r.charging || r.full;
    let percent = r.battery.map(|v| v.round() as u8);
    if let Some(previous) = saved {
        // A cable can have a different set of rates. Never replace it with the
        // receiver's old rate unless it actually reports the lowered setting.
        if wired && current != previous.applied {
            return None;
        }
        if current != previous.applied && current != previous.original {
            return Some(Action::Forget);
        }
        let recovered = powered || percent.is_some_and(|v| v >= threshold.saturating_add(5));
        if !enabled || recovered {
            if current == previous.original {
                return Some(Action::Forget);
            }
            return r.polling_rates.contains(&previous.original).then_some(Action::Restore(previous.original));
        }
    }
    if !enabled || powered || percent? > threshold {
        return None;
    }
    let rates = r.polling_rates.iter().copied().filter(|hz| *hz > 0);
    let target = rates.clone().filter(|hz| *hz <= limit).max().or_else(|| rates.min())?;
    let original = saved.map_or(current, |s| s.original);
    if !r.polling_rates.contains(&original) || target >= current {
        return None;
    }
    Some(Action::Save { original, target })
}

impl AppView {
    pub(in crate::app) fn autopilot_host_rate(&self, key: &str, r: &DeviceReadout) -> Option<u32> {
        if !self.settings.battery_autopilot_enabled || r.full || r.charging {
            return None;
        }
        self.battery.saved.get(&polling_key(key, r)).map(|saved| saved.applied)
    }

    pub(in crate::app) fn auto_configure_autopilot(&mut self, cx: &mut Context<Self>) {
        self.settings.battery_autopilot_enabled = true;
        self.settings.autopilot_low_battery_threshold = 20;
        self.settings.autopilot_saver_polling_hz = 500;
        self.settings.autopilot_notifications = true;
        self.settings.save();
        self.reconcile_battery_autopilot(cx);
        cx.notify();
    }

    fn retry_autopilot(&mut self, wait: Duration, cx: &mut Context<Self>) {
        if self.battery.autopilot_retry {
            return;
        }
        self.battery.autopilot_retry = true;
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _ = view.update(cx, |v: &mut Self, cx| {
                v.battery.autopilot_retry = false;
                v.reconcile_battery_autopilot(cx);
            });
        }).detach();
    }

    /// Serialise background writes with the user's writes. A game profile
    /// owns its rate until the game's own restore has finished.
    pub(in crate::app) fn reconcile_battery_autopilot(&mut self, cx: &mut Context<Self>) {
        let enabled = self.settings.battery_autopilot_enabled;
        if !enabled && self.battery.saved.is_empty() {
            return;
        }
        #[cfg(windows)]
        if crate::turnscale_capture::listening() {
            self.retry_autopilot(Duration::from_secs(5), cx);
            return;
        }
        if self.devices.writing.is_some() || !self.devices.queued.is_empty()
            || self.host_tries.values().any(|attempt| matches!(attempt, crate::app::host_reapply::HostTry::Running(_))) {
            self.retry_autopilot(Duration::from_secs(2), cx);
            return;
        }
        if self.focused_game.is_some() || !self.profile_inflight.is_empty() || !self.profile_overrides.is_empty() {
            return;
        }
        let mut retry = false;
        for (i, tile) in self.devices.tiles.iter().enumerate() {
            if tile.keyboard || self.wired_twin(i).is_some() {
                continue;
            }
            let TileStatus::Connected(r) = &tile.status else { continue };
            let id = polling_key(&tile.key, r);
            let Some(plan) = action(
                r, self.battery.saved.get(&id).copied(), enabled,
                self.settings.autopilot_low_battery_threshold, self.settings.autopilot_saver_polling_hz,
            ) else { continue };
            let hz = match plan {
                Action::Forget => {
                    self.battery.saved.remove(&id);
                    self.battery.save();
                    continue;
                }
                Action::Save { target, .. } => target,
                Action::Restore(target) => target,
            };
            if self.battery.autopilot_failed.get(&id).is_some_and(|when| when.elapsed() < Duration::from_secs(30)) {
                retry = true;
                continue;
            }
            let key = tile.key.clone();
            let brand = tile.brand.clone();
            let name = tile.name.clone();
            self.devices.writing = Some("pollingRate".to_owned());
            let service = self.hid_service();
            cx.spawn(async move |view, cx| {
                let result = service.write(&key, &brand, "pollingRate", serde_json::json!(hz)).await;
                let _ = view.update(cx, |v: &mut Self, cx| {
                    v.devices.writing = None;
                    let applied = result.ok().and_then(Result::ok).and_then(|v| v.as_f64()).map(|v| v.round() as u32);
                    if let Some(rate) = applied.filter(|rate| *rate == hz) {
                        v.battery.autopilot_failed.remove(&id);
                        match plan {
                            Action::Save { original, .. } => {
                                v.battery.saved.insert(id.clone(), SavedRate { original, applied: rate });
                            }
                            Action::Restore(_) => { v.battery.saved.remove(&id); }
                            Action::Forget => unreachable!(),
                        }
                        v.battery.save();
                        let same = v.devices.tiles.iter().any(|t| t.key == key &&
                            matches!(&t.status, TileStatus::Connected(r) if polling_key(&key, r) == id));
                        if same {
                            v.patch_readout(&key, "pollingRate", &serde_json::json!(rate), cx);
                            v.sample_battery(&key, false);
                            v.refresh_obs();
                        }
                        if v.settings.autopilot_notifications {
                            let message = if matches!(plan, Action::Restore(_)) {
                                crate::ui_format!("Restored {hz} Hz · {name}", "Восстановлено {hz} Гц · {name}")
                            } else {
                                crate::ui_format!("Battery saver · {hz} Hz · {name}", "Экономия заряда · {hz} Гц · {name}")
                            };
                            // Keep the low battery warning readable if triggered by the same sample.
                            if !v.overlay.is_some_and(|handle| handle.update(cx, |_, _, _| ()).is_ok()) {
                                v.overlay = crate::overlay::show(cx, v.overlay.take(), message, false, v.settings.overlay_corner);
                                if v.settings.overlay_sound {
                                    crate::audio::play(crate::audio::Chime::Success);
                                }
                            } else {
                                v.show_toast(message, false, cx);
                            }
                        }
                    } else {
                        v.battery.autopilot_failed.insert(id, Instant::now());
                        crate::logging::log(&format!("[battery] {key} did not confirm {hz} Hz"));
                        v.show_toast(crate::ui_format!(
                            "Could not set {hz} Hz on {name}. Autopilot will retry.",
                            "Не удалось установить {hz} Гц для {name}. Автопилот повторит попытку."
                        ), true, cx);
                    }
                    v.next_write(cx);
                    v.reconcile_battery_autopilot(cx);
                    cx.notify();
                });
            }).detach();
            return;
        }
        if retry {
            self.retry_autopilot(Duration::from_secs(30), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{action, Action, DeviceReadout, SavedRate};

    fn mouse() -> DeviceReadout {
        DeviceReadout::from_status(&serde_json::json!({
            "pollingRateHz": 2000,
            "supportedPollingRates": [125, 250, 1000, 2000],
            "connectionType": "Wireless",
            "batteryPercent": 20,
        }), None, Default::default())
    }

    #[test]
    fn chooses_a_supported_rate_and_restores_only_after_recovery() {
        let mut r = mouse();
        assert_eq!(action(&r, None, true, 20, 500), Some(Action::Save { original: 2000, target: 250 }));
        assert_eq!(action(&r, None, true, 20, 100), Some(Action::Save { original: 2000, target: 125 }));
        let saved = Some(SavedRate { original: 2000, applied: 250 });
        r.polling_hz = Some(250.0);
        assert_eq!(action(&r, saved, true, 20, 500), None);
        assert_eq!(action(&r, saved, true, 20, 125), Some(Action::Save { original: 2000, target: 125 }));
        r.battery = Some(24.0);
        assert_eq!(action(&r, saved, true, 20, 500), None);
        r.battery = Some(25.0);
        assert_eq!(action(&r, saved, true, 20, 500), Some(Action::Restore(2000)));
        r.battery = Some(18.0);
        assert_eq!(action(&r, saved, false, 20, 500), Some(Action::Restore(2000)));
        r.charging = true;
        assert_eq!(action(&r, saved, true, 20, 500), Some(Action::Restore(2000)));
    }

    #[test]
    fn restart_keeps_the_original_rate_until_restore_succeeds() {
        let mut log = super::BatteryLog::default();
        let saved = SavedRate { original: 2000, applied: 250 };
        log.saved.insert("wireless".into(), saved);
        let file = std::env::temp_dir().join(format!("openmouse-battery-restart-{}.json", std::process::id()));
        log.save_to(&file);
        let reloaded = super::BatteryLog::load_from(&file, 1_800_000_000);
        let _ = std::fs::remove_file(file);
        assert_eq!(reloaded.saved.get("wireless"), Some(&saved));
        let mut r = mouse();
        r.polling_hz = Some(250.0);
        assert_eq!(action(&r, reloaded.saved.get("wireless").copied(), false, 20, 500), Some(Action::Restore(2000)));
    }

    #[test]
    fn avoids_increasing_the_rate_or_touching_unverified_mice() {
        let mut r = mouse();
        assert_eq!(action(&r, None, false, 20, 500), None);
        r.polling_hz = Some(125.0);
        assert_eq!(action(&r, None, true, 20, 500), None);
        let mut r = mouse();
        r.polling_read_only = true;
        assert_eq!(action(&r, None, true, 20, 500), None);
        r.polling_read_only = false;
        r.values_verified = false;
        assert_eq!(action(&r, None, true, 20, 500), None);
        r.values_verified = true;
        r.connection = Some("Wired".into());
        assert_eq!(action(&r, None, true, 20, 500), None);
    }
}
