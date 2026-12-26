//! Per-game profiles: applying them as games start and stop, and their 1:1
//! device settings editor (reusing `render_device_body` directly with the
//! profile's saved overrides overlaid on top of the connected device).

use crate::app::widgets::ui_text;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// Reflects the values a profile apply confirmed (`applied`, from JS — see
/// `applyProfile` in `js/entry.ts`) onto a tile's tab controls, so the next
/// snapshot/restore reads what the device holds without a re-read.
fn patch_applied_controls(view: &mut AppView, key: &str, applied: &serde_json::Value) {
    let mut patches: std::collections::BTreeMap<String, serde_json::Value> = applied
        .get("controls")
        .and_then(|c| c.as_object())
        .map(|c| c.iter().map(|(id, value)| (id.clone(), value.clone())).collect())
        .unwrap_or_default();
    let Some(tile) = view.devices.tiles.iter_mut().find(|t| t.key == key) else { return };
    let TileStatus::Connected(r) = &mut tile.status else { return };
    // A dpi write changes the ACTIVE stage's value (setDpi semantics), which
    // is what its stage control shows; keep it in step or a later
    // snapshot/restore would offer the pre-apply value as current. Only as
    // a fallback: a confirmed perf.stage.x value for that stage was written
    // after the dpi write and must not be overwritten by it.
    if let Some(dpi) = applied.get("dpi").and_then(|d| d.as_f64()) {
        if let Some(active) = r.tabs.controls().find(|c| c.id == "perf.dpiStage").and_then(|c| c.current.as_u64()) {
            let stage_id = format!("perf.stage.x.{active}");
            if !patches.contains_key(&stage_id) {
                patches.insert(stage_id, serde_json::json!(dpi));
            }
        }
    }
    if patches.is_empty() {
        return;
    }
    // The readout's headline DPI is the final active stage's value: a stage
    // switch, an active-stage edit, or a dpi write can each change it, and
    // patch_readout only saw the dpi field. Snapshots read r.dpi, so
    // refresh it from the confirmed stage table (patched values first,
    // then the tile's existing stage rows).
    let final_active = patches
        .get("perf.dpiStage")
        .and_then(|v| v.as_u64())
        .or_else(|| r.tabs.controls().find(|c| c.id == "perf.dpiStage").and_then(|c| c.current.as_u64()));
    if let Some(active) = final_active {
        let stage_id = format!("perf.stage.x.{active}");
        let value = patches
            .get(&stage_id)
            .and_then(|v| v.as_f64())
            .or_else(|| r.tabs.controls().find(|c| c.id == stage_id).and_then(|c| c.current.as_f64()));
        if let Some(value) = value {
            r.dpi = Some(value);
        }
    }
    for section in [
        &mut r.tabs.performance,
        &mut r.tabs.buttons,
        &mut r.tabs.advanced,
        &mut r.tabs.receiver,
        &mut r.tabs.keyboard_lighting,
    ] {
        for s in section.iter_mut() {
            for c in s.controls.iter_mut() {
                if let Some(value) = patches.get(&c.id) {
                    c.current = value.clone();
                }
            }
        }
    }
    // Sliders cache their position (and slider_live) at creation and prefer
    // it over c.current, so drop this device's cached sliders to rebuild
    // them from the confirmed values, as show_read_back does.
    view.reset_sliders(key);
}

fn snapshot_lighting(spec: &crate::hid::LightingSpec) -> Option<serde_json::Value> {
    let mut obj = serde_json::Map::new();
    if let Some(m) = &spec.mode {
        obj.insert("mode".into(), serde_json::json!(m));
    }
    if let Some(c) = &spec.color {
        obj.insert("color".into(), serde_json::json!(c));
    }
    if let Some(c2) = &spec.color2 {
        obj.insert("color2".into(), serde_json::json!(c2));
    }
    if let Some(s) = spec.speed {
        obj.insert("speed".into(), serde_json::json!(s));
    }
    (!obj.is_empty()).then_some(serde_json::Value::Object(obj))
}

/// Returns a clone of `tile` with `profile`'s saved overrides overlaid onto its
/// readout so `render_device_body` displays the profile's exact settings 1:1.
fn tile_with_profile(tile: &Tile, profile: &crate::profiles::GameProfile) -> Tile {
    let mut copy = tile.clone();
    let TileStatus::Connected(r) = &mut copy.status else {
        return copy;
    };
    if let Some(dpi) = profile.dpi {
        r.dpi = Some(dpi);
    }
    if let Some(dpi_y) = profile.dpi_y {
        r.dpi_y = Some(dpi_y);
    }
    if let Some(hz) = profile.polling {
        r.polling_hz = Some(hz as f64);
    }
    if let Some(lod) = &profile.lod {
        r.lod = Some(lod.clone());
    }
    if let Some(surface) = &profile.surface {
        r.surface = Some(surface.clone());
    }
    for control in r.tabs.controls_mut() {
        if let Some(val) = profile.controls.get(&control.id) {
            control.current = val.clone();
        }
    }
    if let (Some(spec), Some(obj)) = (&mut r.tabs.lighting, profile.lighting.as_ref().and_then(|v| v.as_object())) {
        if let Some(m) = obj.get("mode").and_then(|v| v.as_str()) {
            spec.mode = Some(m.to_string());
        }
        if let Some(c) = obj.get("color").and_then(|v| v.as_str()) {
            spec.color = Some(c.to_string());
        }
        if let Some(c2) = obj.get("color2").and_then(|v| v.as_str()) {
            spec.color2 = Some(c2.to_string());
        }
        if let Some(s) = obj.get("speed").and_then(|v| v.as_f64()) {
            spec.speed = Some(s);
        }
    }
    if let Some(mag) = &mut r.tabs.magnetic {
        let apply_mag = |buttons: &mut [crate::hid::MagneticButton], field: &str, target: &str, val: &serde_json::Value| {
            let indices: Vec<usize> = match target {
                "both" => (0..buttons.len()).collect(),
                other => other.parse::<usize>().ok().filter(|&i| i < buttons.len()).into_iter().collect(),
            };
            for i in indices {
                let b = &mut buttons[i];
                match field {
                    "switch" => b.switch_type = val.as_str().map(str::to_string),
                    "trigger" => b.trigger_point = val.as_i64(),
                    "release" => b.release_point = val.as_i64(),
                    "rtOn" => {
                        if let Some(on) = val.as_bool() {
                            b.rapid_trigger_enabled = on;
                        }
                    }
                    "rt" => b.rapid_trigger = val.as_i64(),
                    _ => {}
                }
            }
        };
        // Apply `both` overrides first so per-button (`0`/`1`) overrides win on top.
        for pass_both in [true, false] {
            for (id, val) in &profile.controls {
                let Some(rest) = id.strip_prefix("mag.") else { continue };
                let Some((field, target)) = rest.split_once('.') else { continue };
                if (target == "both") == pass_both {
                    apply_mag(&mut mag.buttons, field, target, val);
                }
            }
        }
    }
    copy
}

pub(super) struct ProfileOverride {
    pub(super) game_id: String,
    pub(super) game_name: String,
    /// The device the profile was applied to (and will be restored on).
    pub(super) device: String,
    /// Whether this applied override actually wrote Windows' global pointer speed.
    pub(super) pointer_speed: bool,
    /// Pointer speed whose write was deferred because another device owned the
    /// OS-global setting when this override landed; promoted once no sibling
    /// holds ownership.
    pub(super) pending_pointer_speed: Option<u8>,
}

const ART_RETRY_COOLDOWN: Duration = Duration::from_secs(60);
const ART_MANUAL_RETRY_COOLDOWN: Duration = Duration::from_secs(15);
const ART_MAX_AUTO_ATTEMPTS: u32 = 3;

struct ArtAttempt {
    last_attempt: std::time::Instant,
    attempts: u32,
    in_flight: bool,
    token: u64,
}

/// Bounded retry state for discovered game artwork downloads so covers that
/// fail offline or appear later in launcher metadata are retried after a
/// cooldown without repeatedly fetching permanently missing covers.
#[derive(Default)]
pub(super) struct ArtRetryTracker {
    entries: std::collections::HashMap<(String, String), ArtAttempt>,
    next_token: u64,
}

impl ArtRetryTracker {
    pub(super) fn select_due(
        &mut self,
        games: &[Game],
        manual: bool,
        now: std::time::Instant,
        is_cached: impl Fn(&Game) -> bool,
    ) -> (u64, Vec<Game>) {
        let active_keys: std::collections::HashSet<(String, String)> = games
            .iter()
            .filter(|g| g.discovered && g.installed)
            .filter_map(|g| g.art_url().map(|url| (g.id.clone(), url)))
            .collect();
        self.entries.retain(|k, _| active_keys.contains(k));

        self.next_token = self.next_token.wrapping_add(1);
        let token = self.next_token;
        let mut due = Vec::new();
        for game in games.iter().filter(|g| g.discovered && g.installed) {
            let Some(url) = game.art_url() else { continue };
            let key = (game.id.clone(), url);
            if is_cached(game) {
                self.entries.remove(&key);
                continue;
            }
            let eligible = match self.entries.get(&key) {
                None => true,
                Some(state) if state.in_flight => false,
                Some(state) if manual => {
                    now.saturating_duration_since(state.last_attempt) >= ART_MANUAL_RETRY_COOLDOWN
                }
                Some(state) => {
                    state.attempts < ART_MAX_AUTO_ATTEMPTS
                        && now.saturating_duration_since(state.last_attempt) >= ART_RETRY_COOLDOWN
                }
            };
            if eligible {
                let entry = self.entries.entry(key).or_insert(ArtAttempt {
                    last_attempt: now,
                    attempts: 0,
                    in_flight: false,
                    token,
                });
                entry.last_attempt = now;
                entry.attempts = entry.attempts.saturating_add(1);
                entry.in_flight = true;
                entry.token = token;
                due.push(game.clone());
            }
        }
        (token, due)
    }

    pub(super) fn finish_batch(
        &mut self,
        token: u64,
        batch: &[Game],
        now: std::time::Instant,
        is_cached: impl Fn(&Game) -> bool,
    ) {
        for game in batch {
            let Some(url) = game.art_url() else { continue };
            let key = (game.id.clone(), url);
            if is_cached(game) {
                self.entries.remove(&key);
            } else if let Some(state) = self.entries.get_mut(&key) {
                if state.token == token {
                    state.in_flight = false;
                    state.last_attempt = now;
                }
            }
        }
    }
}

impl AppView {
    /// Returns `(game_id, device_key)` when the Games profile editor is active,
    /// so device controls route edits into the profile instead of hardware.
    pub(super) fn editing_profile(&self) -> Option<(String, String)> {
        if self.page != Page::Games {
            return None;
        }
        let game_id = self.profile_editor.clone()?;
        let device = self.devices.tiles.get(self.profile_target()?)?.key.clone();
        Some((game_id, device))
    }

    /// Seeds a `LightEdit` from a game profile's saved lighting override (or the
    /// device's current lighting).
    pub(super) fn profile_light_edit(
        &self,
        game_id: &str,
        device: &str,
        spec: &crate::hid::LightingSpec,
    ) -> LightEdit {
        let obj = self
            .profile_for(game_id, device)
            .and_then(|p| p.lighting)
            .and_then(|v| v.as_object().cloned());
        LightEdit {
            mode: obj
                .as_ref()
                .and_then(|o| o.get("mode"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| spec.mode.clone()),
            color: obj
                .as_ref()
                .and_then(|o| o.get("color"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| spec.color.clone()),
            color2: obj
                .as_ref()
                .and_then(|o| o.get("color2"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| spec.color2.clone()),
            speed: obj
                .as_ref()
                .and_then(|o| o.get("speed"))
                .and_then(|v| v.as_f64())
                .or(spec.speed),
        }
    }

    pub(crate) fn apply_game_updates(
        &mut self,
        updates: &[crate::game_watcher::GameUpdate],
        // None leaves focus untouched. Some(None) means the desktop now has focus.
        focus: Option<Option<String>>,
        cx: &mut Context<Self>,
    ) {
        // Edges, found by comparing with what was known before this batch.
        let mut started = Vec::new();
        let mut closed = Vec::new();
        for update in updates {
            let Some(running) = update.running else { continue };
            let was = self.games.iter().find(|g| g.id == update.id).map(|g| g.running);
            match (was, running) {
                (Some(false), true) => started.push(update.id.clone()),
                (Some(true), false) => closed.push(update.id.clone()),
                _ => {}
            }
        }
        if crate::game_watcher::apply_updates(&mut self.games, updates) {
            if crate::game_watcher::clear_stopped_uninstalled_dirs(&mut self.games) {
                if let Some(watcher) = &self._game_watcher {
                    watcher.sync_catalog(self.games.clone());
                }
            }
            cx.notify();
            self.refresh_presence(cx);
        }
        if let Some(focused) = focus {
            let focused = focused.filter(|id| self.games.iter().any(|game| game.id == *id && game.running));
            if focused != self.focused_game {
                self.apply_focus_settle(focused, cx);
            }
        }
        for id in closed {
            self.on_game_closed(&id, cx);
        }
        for id in started {
            self.on_game_started(&id, cx);
        }
    }

    pub(crate) fn apply_install_scan(
        &mut self,
        scan: crate::game_watcher::InstallScan,
        manual: bool,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        if !crate::game_watcher::accept_install_scan(&mut self.last_install_scan_seq, scan.seq) {
            if manual {
                let (token, to_fetch) = self.art_retries.select_due(
                    &self.games,
                    true,
                    std::time::Instant::now(),
                    |g| crate::games::card_art_path(g).is_some(),
                );
                if !to_fetch.is_empty() {
                    self.prefetch_discovered_art(token, to_fetch, cx);
                }
            }
            return None;
        }
        let outcome = crate::game_watcher::reconcile_install_scan(&mut self.games, scan, |id| {
            self.profiles.has_any(id) || self.profile_editor.as_deref() == Some(id)
        });
        if outcome.matcher_dirty {
            if let Some(watcher) = &self._game_watcher {
                watcher.sync_catalog(self.games.clone());
            }
        }
        let _ = (&outcome.newly_discovered, &outcome.art_updated);
        let (token, to_fetch) = self.art_retries.select_due(
            &self.games,
            manual,
            std::time::Instant::now(),
            |g| crate::games::card_art_path(g).is_some(),
        );
        if !to_fetch.is_empty() {
            self.prefetch_discovered_art(token, to_fetch, cx);
        }
        if outcome.changed {
            cx.notify();
        }
        Some(outcome.updated_count)
    }

    fn prefetch_discovered_art(&self, token: u64, to_fetch: Vec<Game>, cx: &mut Context<Self>) {
        if to_fetch.is_empty() {
            return;
        }
        cx.spawn(async move |view, cx| {
            // Fetch in small batches so cover art populates progressively on
            // large Steam libraries instead of waiting for every download.
            for chunk in to_fetch.chunks(8) {
                let batch = chunk.to_vec();
                let completed = batch.clone();
                cx.background_executor()
                    .spawn(async move { crate::games::prefetch_art(&batch) })
                    .await;
                if view
                    .update(cx, |this, cx| {
                        this.art_retries.finish_batch(
                            token,
                            &completed,
                            std::time::Instant::now(),
                            |g| crate::games::card_art_path(g).is_some(),
                        );
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    // ── toasts ───────────────────────────────────────────────────────────

    /// The device that inherits a profile saved before profiles were per-device:
    /// the first mouse-like (has a DPI) connected one.
    pub(super) fn legacy_heir(&self) -> Option<String> {
        self.connected_devices().into_iter().find(|(_, r)| r.dpi.is_some()).map(|(k, _)| k)
    }

    /// The profile a game has for this device (its own, or the inherited legacy one).
    pub(super) fn profile_for(&self, game_id: &str, device: &str) -> Option<crate::profiles::GameProfile> {
        let heir = self.legacy_heir().as_deref() == Some(device);
        self.profiles.effective(game_id, device, heir).cloned()
    }

    pub(super) fn game_name(&self, id: &str) -> String {
        self.games.iter().find(|g| g.id == id).map(|g| g.name.clone()).unwrap_or_else(|| id.to_string())
    }

    /// A game launched: announce profiles that don't auto-apply, and apply the
    /// ones that do.
    pub(super) fn on_game_started(&mut self, id: &str, cx: &mut Context<Self>) {
        let notice = self
            .connected_devices()
            .iter()
            .filter_map(|(key, _)| self.profile_for(id, key))
            .find(|p| p.is_meaningful() && !p.auto_apply)
            .map(|p| p.describe());
        if let Some(described) = notice {
            let text = crate::ui_format!("\"{}\" has a profile ({described}). Apply it from the Games page.", "Для «{}» есть профиль ({described}). Примените его в разделе «Игры».", self.game_name(id));
            self.announce(text, false, true, cx);
        }
        self.sync_running_profiles(cx);
    }

    /// Applies every auto-apply profile that should be in force: for each game
    /// that is running and each connected device, unless that pair is already
    /// applied or being applied. Safe to call whenever a game starts or a
    /// device connects - a device that shows up after the game launched is
    /// picked up here too.
    pub(super) fn sync_running_profiles(&mut self, cx: &mut Context<Self>) {
        self.sync_profiles(None, cx);
    }

    pub(super) fn in_force(&self, game: &str, profile: &crate::profiles::GameProfile) -> bool {
        profile.in_force(self.games.iter().any(|g| g.id == game && g.running), self.focused_game.as_deref() == Some(game))
    }

    fn apply_focus_settle(&mut self, focused: Option<String>, cx: &mut Context<Self>) {
        let Some(left) = std::mem::replace(&mut self.focused_game, focused) else {
            self.sync_profiles(None, cx);
            self.reconcile_battery_autopilot(cx);
            return;
        };
        let name = self.game_name(&left);
        let why = if self.games.iter().any(|g| g.id == left && g.running) { "in background" } else { "closed" };
        self.sync_profiles(Some((name.as_str(), why)), cx);
        cx.notify();
        self.reconcile_battery_autopilot(cx);
    }

    /// Look up the saved rule again after asynchronous onboard reads and HID
    /// writes. A game may still be open after its user disabled the profile.
    fn wanted_auto_profile(&self, game: &str, device: &str) -> bool {
        self.profile_for(game, device).is_some_and(|profile| {
            profile.auto_apply && self.in_force(game, &profile)
                && (profile.has_device_overrides() || profile.pointer_speed.is_some())
        })
    }

    /// A departing profile can have overwritten controls of a still-running
    /// game on the same mouse. Rebuild that mouse's HID settings from the
    /// saved desktop snapshot and the surviving games, in application order.
    /// A speed-only departure needs no HID replay.
    fn release_inactive_profiles(&mut self, devices: &[String]) {
        let mut replay = BTreeSet::new();
        let mut owners = std::mem::take(&mut self.profile_overrides);
        owners.retain(|owner| {
            let active = devices.contains(&owner.device) && self.wanted_auto_profile(&owner.game_id, &owner.device);
            if !active && self.profile_for(&owner.game_id, &owner.device).is_none_or(|p| p.has_device_overrides()) {
                replay.insert(owner.device.clone());
            }
            active
        });
        owners.retain(|owner| !replay.contains(&owner.device));
        self.profile_overrides = owners;
    }

    fn sync_profiles(&mut self, closed: Option<(&str, &str)>, cx: &mut Context<Self>) {
        self.sync_game_macros(cx);
        let mut running: Vec<String> = self.games.iter().filter(|g| g.running).map(|g| g.id.clone()).collect();
        // Apply any background rules first, leaving the foreground game last.
        running.sort_by_key(|game| self.focused_game.as_ref() == Some(game));
        let devices: Vec<String> = self.connected_devices().into_iter().map(|(k, _)| k).collect();
        // Disconnected devices no longer own the global Windows speed. Their HID
        // snapshots stay on disk for the next connection.
        self.release_inactive_profiles(&devices);
        // If an active override had its pointer-speed write deferred while
        // another device owned the OS setting, promote it once no sibling holds
        // ownership — before starting new applies or restoring defaults.
        if let Some((idx, device, speed)) = self.next_deferred_pointer_speed(&running, &devices) {
            let all_restores = crate::profiles::restores();
            let mut entry = all_restores.get(&device).cloned().unwrap_or_default();
            if entry.pointer_speed.is_none() {
                entry.pointer_speed = all_restores
                    .values()
                    .find_map(|saved| saved.pointer_speed)
                    .or_else(crate::pointer_speed::get);
                if entry.pointer_speed.is_some() {
                    crate::profiles::set_restore(&device, Some(entry.clone()));
                }
            }
            let applied = entry.pointer_speed
                .ok_or_else(|| "Windows pointer speed is unavailable".to_string())
                .and_then(|_| crate::pointer_speed::set(speed));
            match applied {
                Ok(_) => {
                    self.profile_overrides[idx].pointer_speed = true;
                    self.profile_overrides[idx].pending_pointer_speed = None;
                }
                Err(err) => {
                    crate::logging::log(&format!(
                        "[profiles] couldn't apply deferred Windows pointer speed {speed} on {device}: {err}"
                    ));
                }
            }
        }
        for game in running {
            for device in &devices {
                let Some(profile) = self.profile_for(&game, device) else { continue };
                if !profile.auto_apply || !self.in_force(&game, &profile)
                    || !(profile.has_device_overrides() || profile.pointer_speed.is_some()) {
                    continue;
                }
                let taken = self.profile_overrides.iter().any(|o| o.game_id == game && &o.device == device);
                // A single device must finish its previous confirmed write
                // before we capture another baseline or switch to a new game.
                if taken || self.profile_inflight.iter().any(|(_, key)| key == device) {
                    continue;
                }
                self.apply_profile(&game, device, profile, true, cx);
            }
        }
        // Restore the OS setting independently, even if a following HID
        // transaction has to wait, fails or the mouse has been unplugged.
        for (device, mut restore) in crate::profiles::restores() {
            if self.profile_inflight.contains(&(String::new(), device.clone())) {
                continue;
            }
            let device_wants_speed = self.device_owns_pointer_speed(&device)
                || self
                    .profile_overrides
                    .iter()
                    .any(|o| o.device == device && o.pending_pointer_speed.is_some());
            if device_wants_speed {
                continue;
            }
            let Some(orig) = restore.pointer_speed else { continue };
            if self.other_device_overrides_pointer_speed(&device) {
                restore.pointer_speed = None;
                crate::profiles::set_restore(&device, restore.is_meaningful().then_some(restore));
            } else if let Err(err) = crate::pointer_speed::set(orig) {
                crate::logging::log(&format!(
                    "[profiles] couldn't restore Windows pointer speed to {orig} for {device}: {err}"
                ));
            } else {
                restore.pointer_speed = None;
                crate::profiles::set_restore(&device, restore.is_meaningful().then_some(restore));
            }
        }
        let restores = crate::profiles::restores();
        for device in devices {
            let Some(mut restore) = restores.get(&device).cloned() else { continue };
            if self.profile_overrides.iter().any(|o| o.device == device) || self.profile_inflight.iter().any(|(_, d)| d == &device) {
                continue;
            }
            if restore.pointer_speed.is_some() && self.other_device_overrides_pointer_speed(&device) {
                restore.pointer_speed = None;
            }
            if !restore.is_meaningful() {
                crate::profiles::set_restore(&device, None);
                continue;
            }
            let text = match closed {
                Some((name, "in background")) => crate::ui_format!("{name} is in the background. Defaults restored.", "Игра «{name}» свёрнута. Настройки восстановлены."),
                Some((name, _)) => crate::ui_format!("{name} closed. Defaults restored.", "Игра «{name}» закрыта. Настройки восстановлены."),
                None => crate::ui_format!("Defaults restored.", "Настройки восстановлены."),
            };
            self.profile_inflight.push((String::new(), device.clone()));
            self.apply_profile_inner("", closed.map_or("default", |(name, _)| name), &device, restore, None, Some(text), true, cx);
        }
    }

    /// Finds the most recently applied active override whose pointer speed was
    /// deferred (or superseded by a newer game on the same device) and is now
    /// eligible to claim OS pointer speed.
    fn next_deferred_pointer_speed(&self, running: &[String], devices: &[String]) -> Option<(usize, String, u8)> {
        if self.profile_overrides.iter().any(|o| o.pointer_speed) || !self.pointer_speed_inflight.is_empty() {
            return None;
        }
        for (idx, o) in self.profile_overrides.iter().enumerate().rev() {
            if o.pending_pointer_speed.is_none() {
                continue;
            }
            if !running.iter().any(|g| g == &o.game_id) || !devices.iter().any(|d| d == &o.device) {
                continue;
            }
            if self.profile_inflight.iter().any(|(_, d)| d == &o.device) {
                continue;
            }
            let Some(profile) = self.profile_for(&o.game_id, &o.device) else { continue };
            if !profile.auto_apply || !self.in_force(&o.game_id, &profile) {
                continue;
            }
            let Some(speed) = profile.pointer_speed else { continue };
            return Some((idx, o.device.clone(), speed));
        }
        None
    }

    /// Demotes any existing active pointer-speed override on `device` to
    /// pending so it will reapply once a superseding game on the same device
    /// departs.
    fn demote_same_device_pointer_speed(&mut self, device: &str) {
        for i in 0..self.profile_overrides.len() {
            if self.profile_overrides[i].device == device && self.profile_overrides[i].pointer_speed {
                let prev_speed = self
                    .profile_for(&self.profile_overrides[i].game_id, device)
                    .and_then(|p| p.pointer_speed);
                self.profile_overrides[i].pointer_speed = false;
                self.profile_overrides[i].pending_pointer_speed = prev_speed;
            }
        }
    }

    /// True if `device` itself holds an applied override that wrote Windows'
    /// global pointer speed, or has an in-flight pointer-speed apply whose
    /// restore baseline has already been saved.
    fn device_owns_pointer_speed(&self, device: &str) -> bool {
        self.profile_overrides.iter().any(|o| o.device == device && o.pointer_speed)
            || self.pointer_speed_inflight.iter().any(|(_, d)| d == device)
    }

    /// True if another device holds an applied override that wrote Windows'
    /// global pointer speed, or has an in-flight apply whose restore baseline
    /// has already been saved. Never inspects editable `profile_for` entries.
    fn other_device_overrides_pointer_speed(&self, excluding_device: &str) -> bool {
        let active = self
            .profile_overrides
            .iter()
            .any(|o| o.device != excluding_device && o.pointer_speed);
        let inflight = self
            .pointer_speed_inflight
            .iter()
            .any(|(_, dev)| dev != excluding_device);
        active || inflight
    }

    pub(super) fn sync_game_macros(&mut self, cx: &mut Context<Self>) {
        let hosts: BTreeSet<String> = self.devices.tiles.iter().map(|t| t.key.clone()).filter(|key| self.host_chosen(key)).collect();
        let (all, lent) = self.app_macros(&hosts);
        crate::macro_runner::global(&self.hid_service()).set_all_game_macros(all, hosts);
        let before = std::mem::replace(&mut self.lent_to_game, lent);
        for key in before.into_keys().filter(|key| !self.lent_to_game.contains_key(key) && !self.host_chosen(key)).collect::<Vec<_>>() {
            self.forget_onboard(&key);
            self.show_handed_back(&key, "Onboard".into(), cx);
        }
    }

    fn forget_onboard(&mut self, key: &str) {
        if self.devices.onboard_key.as_deref() == Some(key) {
            self.devices.onboard = None;
        }
    }

    pub(super) fn app_macros(&self, hosts: &BTreeSet<String>) -> AppMacros {
        let running: Vec<String> = self.games.iter().filter(|g| g.running).map(|g| g.id.clone()).collect();
        let devices: Vec<String> = self.devices.tiles.iter().map(|t| t.key.clone()).collect();
        let mut all: BTreeMap<String, crate::macro_runner::Macros> = hosts
            .iter()
            .filter_map(|key| Some((key.clone(), self.profile_for(crate::profiles::HOST_PROFILE, key)?.button_macros)))
            .collect();
        let mut lent = BTreeMap::new();
        for game in &running {
            for device in &devices {
                if let Some(profile) = self.profile_for(game, device).filter(|p| self.in_force(game, p)) {
                    if !hosts.contains(device) && profile.button_macros.keys().any(|c| crate::macro_runner::HOST_BUTTONS.contains(c)) {
                        lent.insert(device.clone(), self.game_name(game));
                    }
                    all.entry(device.clone()).or_default().extend(profile.button_macros);
                }
            }
        }
        (all, lent)
    }

    /// The game closed: put back what each of its profiles replaced.
    pub(super) fn on_game_closed(&mut self, id: &str, cx: &mut Context<Self>) {
        let name = self.game_name(id);
        self.sync_profiles(Some((&name, "closed")), cx);
    }

    pub(super) fn can_switch_profile(&self, game: &str, device: &str, profile: &crate::profiles::GameProfile) -> bool {
        let learned = profile.turnscale_gain.is_some();
        if learned && !self.devices.tiles.iter().any(|tile| tile.key == device && matches!(&tile.status, TileStatus::Connected(r) if r.can_restore_dpi())) {
            return false;
        }
        let busy_with_other = |owner: &str, key: &str| {
            key == device && owner != game && (learned || self.profile_for(owner, key).is_some_and(|p| p.turnscale_gain.is_some()))
        };
        !self.profile_overrides.iter().any(|o| busy_with_other(&o.game_id, &o.device))
            && !self.profile_inflight.iter().any(|(g, d)| busy_with_other(g, d))
    }

    /// Pushes a profile to one connected device. `auto` marks a launch-triggered
    /// apply, which remembers the pre-game settings to restore on close.
    pub(super) fn apply_profile(&mut self, game_id: &str, device: &str, mut profile: crate::profiles::GameProfile, auto: bool, cx: &mut Context<Self>) {
        if auto {
            if !self.can_switch_profile(game_id, device, &profile) {
                return;
            }
            drop_covered_buttons(&mut profile);
        }
        let wants_buttons = auto
            && profile.controls.keys().any(|id| id.starts_with(ONBOARD_BUTTON));
        if !wants_buttons {
            return self.apply_profile_with(game_id, device, profile, auto, None, cx);
        }
        let pair = (game_id.to_string(), device.to_string());
        self.profile_inflight.push(pair.clone());
        let read = self.hid_service().onboard_profiles(device);
        let (game_id, device) = pair.clone();
        cx.spawn(async move |view, cx| {
            let buttons = read.await.ok().and_then(Result::ok).map(|list| onboard_buttons(&list));
            let _ = view.update(cx, |v: &mut Self, cx| {
                v.profile_inflight.retain(|p| p != &pair);
                if !v.wanted_auto_profile(&game_id, &device) {
                    v.report_live_match(&game_id, &device, None, None, None, cx);
                    v.sync_running_profiles(cx);
                    return;
                }
                v.apply_profile_with(&game_id, &device, profile, auto, buttons, cx);
            });
        })
        .detach();
    }

    fn apply_profile_with(
        &mut self,
        game_id: &str,
        device: &str,
        mut profile: crate::profiles::GameProfile,
        auto: bool,
        buttons: Option<std::collections::BTreeMap<String, serde_json::Value>>,
        cx: &mut Context<Self>,
    ) {
        let Some(r) = self.connected_devices().into_iter().find(|(k, _)| k == device).map(|(_, r)| r) else {
            self.announce(crate::i18n::text("Connect this device to apply a profile.").into(), true, auto, cx);
            self.report_live_match(game_id, device, None, None, None, cx);
            return;
        };
        // An async read of the onboard buttons may have outlived the original device or game.
        if auto && !self.can_switch_profile(game_id, device, &profile) {
            self.report_live_match(game_id, device, None, None, None, cx);
            return;
        }
        let name = self.game_name(game_id);
        let described = profile.describe();
        let override_ = if auto {
            let all_restores = crate::profiles::restores();
            // Pointer speed is OS-global: reuse any already-saved pre-game
            // baseline so a second overlapping profile never captures an
            // already-overridden game speed as the desktop default.
            let saved_pointer_speed = all_restores.values().find_map(|saved| saved.pointer_speed);
            let snapshot = {
                let mut controls = std::collections::BTreeMap::new();
                for id in profile.controls.keys() {
                    if let Some(spec) = r.tabs.controls().find(|c| &c.id == id) {
                        if !spec.current.is_null() {
                            controls.insert(id.clone(), spec.current.clone());
                        }
                    } else if let (Some(rest), Some(mag)) = (id.strip_prefix("mag."), &r.tabs.magnetic) {
                        if let Some((field, target)) = rest.split_once('.') {
                            let indices: Vec<usize> = match target {
                                "both" => (0..mag.buttons.len()).collect(),
                                other => other.parse::<usize>().ok().filter(|&i| i < mag.buttons.len()).into_iter().collect(),
                            };
                            for i in indices {
                                let b = &mag.buttons[i];
                                let val = match field {
                                    "switch" => b.switch_type.as_ref().map(|s| serde_json::json!(s)),
                                    "trigger" => b.trigger_point.map(|v| serde_json::json!(v)),
                                    "release" => Some(b.release_point.map_or(serde_json::Value::Null, |v| serde_json::json!(v))),
                                    "rtOn" => Some(serde_json::json!(b.rapid_trigger_enabled)),
                                    "rt" => b.rapid_trigger.map(|v| serde_json::json!(v)),
                                    _ => None,
                                };
                                if let Some(v) = val {
                                    controls.insert(format!("mag.{field}.{i}"), v);
                                }
                            }
                        }
                    }
                }
                for (id, action) in buttons.into_iter().flatten() {
                    if profile.controls.contains_key(&id) {
                        controls.entry(id).or_insert(action);
                    }
                }
                let lighting = profile
                    .lighting
                    .as_ref()
                    .and_then(|_| r.tabs.lighting.as_ref().and_then(snapshot_lighting));
                let pointer_speed = profile
                    .pointer_speed
                    .and_then(|_| saved_pointer_speed.or_else(crate::pointer_speed::get));
                crate::profiles::GameProfile {
                    dpi: profile.dpi.and(r.dpi),
                    // Some drivers write both axes when the profile supplies only X.
                    // Preserve the actual desktop Y so restoration also works after
                    // the user changes to split axes between saving and launching.
                    dpi_y: if profile.dpi.is_some() && r.separate_axes {
                        r.dpi_y.or(r.dpi)
                    } else {
                        profile.dpi_y.and(r.dpi_y.or(r.dpi))
                    },
                    polling: profile.polling.and(r.polling_hz.map(|hz| hz as u32)),
                    lod: profile.lod.as_ref().and(r.lod.clone()),
                    surface: profile.surface.as_ref().and(r.surface.clone()),
                    controls,
                    lighting,
                    pointer_speed,
                    ..Default::default()
                }
            };
            let mut restore = match all_restores.get(device).cloned() {
                Some(saved) => saved.or(&snapshot),
                None => snapshot,
            };
            // Never replace the global Windows speed without a value to restore.
            if profile.pointer_speed.is_some() && restore.pointer_speed.is_none() {
                self.announce(crate::ui_format!("Could not read Windows pointer speed.", "Не удалось прочитать скорость указателя Windows."), true, auto, cx);
                self.report_live_match(game_id, device, None, None, Some("Windows pointer speed is unavailable"), cx);
                return;
            }
            // Switching directly to a game that doesn't override pointer speed:
            // restore the saved OS speed right away unless an active or in-flight
            // override (on this device or another) still holds one.
            if profile.pointer_speed.is_none() && !self.device_owns_pointer_speed(device) {
                if let Some(orig) = restore.pointer_speed {
                    if self.other_device_overrides_pointer_speed(device) {
                        restore.pointer_speed = None;
                    } else if let Err(err) = crate::pointer_speed::set(orig) {
                        crate::logging::log(&format!("[profiles] couldn't restore Windows pointer speed to {orig}: {err}"));
                    } else {
                        restore.pointer_speed = None;
                    }
                }
            }
            let buttons = profile.controls.len();
            profile.controls.retain(|id, _| !id.starts_with(ONBOARD_BUTTON) || restore.controls.contains_key(id));
            if profile.controls.len() < buttons {
                crate::logging::log(&format!("[profiles] {name} on {device}: buttons left alone, the profile they belong to could not be read"));
            }
            aim_buttons(&mut profile, &restore);
            if !self.profile_overrides.iter().any(|o| o.device == device) {
                if let Some(prior) = all_restores.get(device) {
                    profile = fill_desktop_settings(profile, prior);
                    drop_covered_buttons(&mut profile);
                }
            }
            if restore.is_meaningful() {
                crate::profiles::set_restore(device, Some(restore));
            } else {
                crate::profiles::set_restore(device, None);
            }
            Some(ProfileOverride {
                game_id: game_id.to_string(),
                game_name: name.clone(),
                device: device.to_string(),
                pointer_speed: profile.pointer_speed.is_some(),
                pending_pointer_speed: None,
            })
        } else {
            None
        };
        if auto {
            let pair = (game_id.to_string(), device.to_string());
            self.profile_inflight.push(pair.clone());
            // Only claim in-flight pointer-speed ownership AFTER `set_restore`
            // above has persisted the pre-game baseline, so a closing sibling
            // never drops the only baseline while an onboard-profile read is
            // still pending.
            if profile.pointer_speed.is_some() {
                self.pointer_speed_inflight.push(pair);
            }
        }
        let text = if auto {
            crate::ui_format!("{name} profile applied", "Применён профиль «{name}»")
        } else {
            crate::ui_format!("Applied \"{name}\" profile - {described}.", "Профиль «{name}» применён. {described}.")
        };
        self.apply_profile_inner(game_id, &name, device, profile, override_, Some(text), auto, cx);
    }

    pub(super) fn apply_profile_inner(
        &mut self,
        game_id: &str,
        name: &str,
        device: &str,
        profile: crate::profiles::GameProfile,
        override_: Option<ProfileOverride>,
        success: Option<String>,
        overlay: bool,
        cx: &mut Context<Self>,
    ) {
        if !overlay {
            if self.busy(cx) {
                return;
            }
            self.devices.writing = Some("profile".into());
        }
        let (game_id, name, key) = (game_id.to_string(), name.to_string(), device.to_string());
        let prev_dpi = self.connected_devices().into_iter()
            .find(|(device, _)| device == &key)
            .and_then(|(_, readout)| readout.dpi);
        let os_only = !profile.has_device_overrides();
        // A return to the game during the mouse-idle wait supersedes a queued
        // desktop restore. Ignore rules already blocked when it was queued,
        // otherwise an unready mouse could repeatedly cancel its own restore.
        let check_for_return = game_id.is_empty()
            && !self.games.iter().any(|g| g.running && self.wanted_auto_profile(&g.id, &key));
        let service = self.hid_service();
        cx.spawn(async move |view, cx| {
            if overlay {
                if !os_only {
                    // An auto apply/restore is one confirmed device transaction
                    // the receiver stalls input for (seconds on the X11). Land
                    // it between slides, not mid-slide or mid-click: wait for
                    // the physical mouse to quiet down, capped so a constantly
                    // moving mouse cannot starve the transition forever.
                    let executor = cx.background_executor().clone();
                    let started = std::time::Instant::now();
                    while started.elapsed() < std::time::Duration::from_millis(2500)
                        && !crate::active_mouse::quiet_for(std::time::Duration::from_millis(600))
                    {
                        executor.timer(std::time::Duration::from_millis(100)).await;
                    }
                }
                // The wait can outlive the transition that queued this
                // apply (game closed, focus moved on, restore superseded):
                // revalidate before writing anything. A stale apply is
                // dropped — inflight cleared and profiles resynced, which
                // runs the restore/orphan cleanup the write would have —
                // instead of landing the old profile on the device.
                let eligible = view.update(cx, |v: &mut Self, _| {
                    let connected = v.connected_devices().iter().any(|(k, _)| *k == key);
                    let wanted = if game_id.is_empty() {
                        crate::profiles::restores().contains_key(&key)
                            && !v.profile_overrides.iter().any(|o| o.device == key)
                            && !(check_for_return && v.games.iter().any(|g| g.running && v.wanted_auto_profile(&g.id, &key)))
                    } else {
                        v.wanted_auto_profile(&game_id, &key)
                    };
                    connected && wanted
                });
                if !matches!(eligible, Ok(true)) {
                    let _ = view.update(cx, |v: &mut Self, cx| {
                        v.profile_inflight.retain(|(g, d)| !(g == &game_id && d == &key));
                        v.pointer_speed_inflight.retain(|(g, d)| !(g == &game_id && d == &key));
                        v.report_live_match(&game_id, &key, None, prev_dpi, None, cx);
                        v.sync_running_profiles(cx);
                    });
                    return;
                }
            }
            let mut applied_pointer_speed = false;
            let mut deferred_pointer_speed = false;
            let mut pointer_speed_err: Option<String> = None;
            // A pointer-only profile never starts a configuration transaction.
            let mut result = if os_only {
                Ok(Ok(serde_json::json!({})))
            } else {
                service.apply_profile(&key, profile.to_js()).await
            };
            if let Some(speed) = profile.pointer_speed.filter(|_| matches!(result, Ok(Ok(_)))) {
                // Revalidate ownership after the HID await. A sibling device may
                // have claimed the same global setting while the mouse was busy.
                let (allowed, deferred) = if !overlay {
                    (true, false)
                } else {
                    view.update(cx, |v: &mut Self, _| {
                        let sibling = v.other_device_overrides_pointer_speed(&key);
                        if game_id.is_empty() {
                            let current = crate::profiles::restores().contains_key(&key)
                                && !v.profile_overrides.iter().any(|o| o.device == key);
                            (current && !sibling, false)
                        } else {
                            let active = v.wanted_auto_profile(&game_id, &key)
                                && v.connected_devices().iter().any(|(device, _)| device == &key);
                            (active && !sibling, active && sibling)
                        }
                    }).unwrap_or((false, false))
                };
                if allowed {
                    match crate::pointer_speed::set(speed) {
                        Ok(_) => applied_pointer_speed = true,
                        Err(err) if os_only => result = Ok(Err(err)),
                        Err(err) => pointer_speed_err = Some(err),
                    }
                } else {
                    deferred_pointer_speed = deferred;
                }
            }
            let _ = view.update(cx, |v: &mut Self, cx| {
                if !overlay {
                    v.devices.writing = None;
                }
                v.profile_inflight.retain(|(g, d)| !(g == &game_id && d == &key));
                v.pointer_speed_inflight.retain(|(g, d)| !(g == &game_id && d == &key));
                let restoring = game_id.is_empty();
                let running = (if overlay {
                    v.wanted_auto_profile(&game_id, &key)
                } else {
                    v.in_force(&game_id, &profile)
                })
                    && v.connected_devices().iter().any(|(device, _)| device == &key);
                let orphaned = override_.is_some() && !running;
                let applied_auto = override_.is_some() && running && matches!(result, Ok(Ok(_)));
                let restored = restoring && matches!(result, Ok(Ok(_))) && pointer_speed_err.is_none();
                let mut claim_deferred_speed = false;
                let mut skip_read_back = os_only;
                match result {
                    Ok(Ok(applied)) => {
                        for (field, action) in [
                            ("dpi", "dpi"),
                            ("pollingRateHz", "pollingRate"),
                            ("liftOffDistance", "liftOff"),
                            ("gamingSurfaceMode", "surface"),
                        ] {
                            if let Some(value) = applied.get(field) {
                                v.patch_readout(&key, action, value, cx);
                                if let Some(y) = applied.get("dpiY").and_then(serde_json::Value::as_f64).filter(|_| action == "dpi") {
                                    v.patch_dpi_y(&key, y);
                                }
                                if override_.is_none() && !restoring {
                                    v.remember_host(&key, action, value);
                                }
                            }
                        }
                        if let Some(light) = profile.lighting.as_ref().filter(|_| override_.is_none() && !restoring) {
                            v.remember_host(&key, "lighting", light);
                        }
                        // X11 (wired 0xfa55 / receiver 0xfa60): the apply's
                        // batched edit was ACK-confirmed by the device and
                        // JS returned every confirmed value, so patch the
                        // tile from them and skip the read-back below. That
                        // read-back is a full connect — on this receiver a
                        // second, multi-second configuration scan right
                        // after the write, i.e. input dead for seconds after
                        // every profile landing. Lighting profiles still
                        // read back: their values are confirmed separately
                        // and are not part of `applied`. Structural
                        // stage-count changes also read back: they add or
                        // remove stage rows, which patching the tile's
                        // existing controls cannot rebuild.
                        let all_recorded = profile.controls.keys().all(|id| {
                            applied
                                .get("controls")
                                .and_then(|c| c.as_object())
                                .is_some_and(|c| c.contains_key(id))
                        });
                        if !os_only
                            && (key == "1d57:fa55" || key == "1d57:fa60")
                            && profile.lighting.is_none()
                            && all_recorded
                            && !profile.controls.contains_key("perf.stageCount")
                        {
                            skip_read_back = true;
                            patch_applied_controls(v, &key, &applied);
                        }
                        let active_dpi = applied.get("dpi").and_then(|d| d.as_f64()).filter(|_| running).map(|confirmed| {
                            // An X11 stage switch can supersede the base DPI write.
                            v.connected_devices().into_iter().find(|(device, _)| device == &key)
                                .and_then(|(_, r)| r.dpi).unwrap_or(confirmed)
                        });
                        v.report_live_match(&game_id, &key, active_dpi, prev_dpi, None, cx);
                        if applied_pointer_speed && override_.is_some() {
                            v.demote_same_device_pointer_speed(&key);
                        }
                        // Only take over once the write is confirmed to have landed.
                        if let Some(mut o) = override_.filter(|_| running) {
                            o.pointer_speed = applied_pointer_speed;
                            o.pending_pointer_speed = profile
                                .pointer_speed
                                .filter(|_| deferred_pointer_speed);
                            claim_deferred_speed = o.pending_pointer_speed.is_some()
                                && !v.profile_overrides.iter().any(|x| x.pointer_speed)
                                && v.pointer_speed_inflight.is_empty();
                            // A fresh TurnScale measurement can update just the
                            // axes of an already active profile. Keep its ownership.
                            if let Some(previous) = v.profile_overrides.iter_mut().find(|p| p.game_id == o.game_id && p.device == o.device) {
                                if profile.pointer_speed.is_some() {
                                    previous.pointer_speed = o.pointer_speed;
                                    previous.pending_pointer_speed = o.pending_pointer_speed;
                                }
                            } else {
                                v.profile_overrides.push(o);
                            }
                        }
                        if restoring {
                            if pointer_speed_err.is_some() {
                                // HID fields were restored, but the OS pointer
                                // speed write failed — keep only the pointer-speed
                                // baseline so a subsequent sync can retry it.
                                let remaining = crate::profiles::GameProfile {
                                    pointer_speed: profile.pointer_speed,
                                    ..Default::default()
                                };
                                crate::profiles::set_restore(&key, remaining.is_meaningful().then_some(remaining));
                            } else {
                                crate::profiles::set_restore(&key, None);
                            }
                            v.forget_onboard(&key);
                        }
                        if let Some(err) = pointer_speed_err {
                            crate::logging::log(&format!(
                                "[profiles] couldn't set Windows pointer speed for {name} on {key}: {err}"
                            ));
                            v.announce(
                                crate::ui_format!("Couldn’t set Windows pointer speed for {name}.", "Не удалось изменить скорость указателя Windows для «{name}»."),
                                true,
                                overlay,
                                cx,
                            );
                        } else if let Some(text) = success.filter(|_| !orphaned && !(os_only && deferred_pointer_speed)) {
                            v.announce(text, false, overlay, cx);
                        }
                        v.refresh_presence(cx);
                        cx.notify();
                    }
                    Ok(Err(error)) => {
                        let problem = crate::write_safety::problem(&error);
                        v.report_live_match(&game_id, &key, None, prev_dpi, Some(&problem), cx);
                        v.announce(crate::ui_format!("Couldn't apply \"{name}\" profile. {problem}", "Не удалось применить профиль «{name}». {problem}", problem = crate::i18n::tr(&problem.to_string())), true, overlay, cx);
                    }
                    Err(_) => {
                        let problem = crate::write_safety::problem("device runtime stopped");
                        v.report_live_match(&game_id, &key, None, prev_dpi, Some(&problem), cx);
                        v.announce(crate::ui_format!("Couldn't apply \"{name}\" profile. {problem}", "Не удалось применить профиль «{name}». {problem}", problem = crate::i18n::tr(&problem.to_string())), true, overlay, cx);
                    }
                }
                let queued = applied_auto && v.games.iter().any(|game| {
                    game.running && v.wanted_auto_profile(&game.id, &key)
                        && !v.profile_overrides.iter().any(|o| o.game_id == game.id && o.device == key)
                        && v.profile_for(&game.id, &key).is_some_and(|p| v.can_switch_profile(&game.id, &key, &p))
                });
                if orphaned || restored || claim_deferred_speed || queued {
                    if key.starts_with("mock:") {
                        v.sync_running_profiles(cx);
                    } else if skip_read_back {
                        // No read-back follows to trigger the sync; do it
                        // now, as read_back's completion would have.
                        v.devices.sync_after_read.remove(&key);
                        v.sync_running_profiles(cx);
                    } else {
                        v.devices.sync_after_read.insert(key.clone());
                    }
                }
                if os_only {
                    // No HID settings were written, so skip device read-back.
                } else if skip_read_back {
                    // Invalidate any older pending read-back timer so it doesn't
                    // run a scan or compare against pre-apply expectations.
                    *v.devices.write_rounds.entry(key.clone()).or_default() += 1;
                    crate::logging::log(&format!(
                        "[profiles] {name} on {key}: confirmed values patched, skipping the X11 read-back scan"
                    ));
                } else {
                    v.read_back(&key, Vec::new(), cx);
                }
                v.next_write(cx);
            });
        })
        .detach();
    }

    /// Edits (and persists) one game's profile for one device.
    pub(super) fn edit_profile(&mut self, game_id: &str, device: &str, change: impl FnOnce(&mut crate::profiles::GameProfile), cx: &mut Context<Self>) {
        if let Err(error) = self.try_edit_profile(game_id, device, change, cx) {
            self.show_toast(crate::ui_format!("Could not save the game profile: {error}", "Не удалось сохранить профиль игры: {error}", error = crate::i18n::tr(&error.to_string())), true, cx);
        }
    }

    pub(super) fn try_edit_profile(&mut self, game_id: &str, device: &str, change: impl FnOnce(&mut crate::profiles::GameProfile), cx: &mut Context<Self>) -> std::io::Result<()> {
        let mut profile = self.profile_for(game_id, device).unwrap_or_default();
        change(&mut profile);
        if profile.turnscale_check.as_ref().is_some_and(|c| !c.current(&profile) || turnscale_panel::changes_dpi_stages(&profile)) {
            profile.turnscale_check = None;
        }
        let heir = self.legacy_heir().as_deref() == Some(device);
        let mut next = self.profiles.clone();
        next.set(game_id, device, profile, heir);
        next.try_save()?;
        self.profiles = next;
        self.profile_changed_during_match(game_id, device, cx);
        if game_id == crate::profiles::HOST_PROFILE || self.games.iter().any(|g| g.id == game_id && g.running) {
            self.sync_game_macros(cx);
        }
        cx.notify();
        Ok(())
    }

    /// Only the Games editor renders this row. Changing the controls saves
    /// the profile, leaving the live Windows session untouched until apply.
    pub(super) fn profile_pointer_speed(&self, cx: &mut Context<Self>) -> Option<Div> {
        use crate::pointer_speed::{clamp, get, DEFAULT, MAX, MIN};
        let (game, device) = self.editing_profile()?;
        let active = self.profile_for(&game, &device).and_then(|profile| profile.pointer_speed).map(clamp);
        let current = get();
        let shown = active.or(current).unwrap_or(DEFAULT);
        let (fg, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
        let edit = |next: u8| {
            let (game, device) = (game.clone(), device.clone());
            move |view: &mut Self, cx: &mut Context<Self>| {
                view.edit_profile(&game, &device, |profile| profile.pointer_speed = Some(clamp(next)), cx);
            }
        };
        let (down, up) = (edit(shown - 1), edit(shown + 1));
        let stepper = h_flex().gap_2().items_center()
            .child(Button::new("ptr-speed-down").compact().label("−")
                .accessibility_label(crate::ui_format!("Decrease pointer speed", "Уменьшить скорость указателя"))
                .disabled(shown == MIN).on_click(cx.listener(move |view, _, _, cx| down(view, cx))))
            .child(div().min_w(px(74.)).text_center().text_xl().font_weight(FontWeight::SEMIBOLD)
                .text_color(if active.is_some() { fg } else { muted }).child(format!("{shown} / {MAX}")))
            .child(Button::new("ptr-speed-up").compact().label("+")
                .accessibility_label(crate::ui_format!("Increase pointer speed", "Увеличить скорость указателя"))
                .disabled(shown == MAX).on_click(cx.listener(move |view, _, _, cx| up(view, cx))));
        let mut presets = segmented(cx);
        for value in [4, 6, 8, 10, 12, 14, 16, 20] {
            presets = presets.child(self.chip(format!("ptr-speed-{value}"), value.to_string(), active == Some(value), cx, edit(value)));
        }
        let note = match current {
            Some(value) => crate::ui_format!(
                "Windows uses {value}/20 now. This setting affects all mice. The standard speed is 10.",
                "Сейчас в Windows {value}/20. Настройка действует на все мыши. Стандартное значение — 10."
            ),
            None => crate::ui_format!(
                "This setting affects all mice in Windows. The standard speed is 10.",
                "Настройка действует на все мыши в Windows. Стандартное значение — 10."
            ),
        };
        let header = h_flex().justify_between().items_center().flex_wrap().gap_2()
            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(fg)
                .child(crate::ui_format!("Windows pointer speed", "Скорость указателя Windows")))
            .child(h_flex().gap_2().items_center()
                .child(div().text_xs().text_color(muted).child(crate::ui_format!("Use in this profile", "Задать для профиля")))
                .child(Switch::new("profile-pointer-speed").checked(active.is_some())
                    .on_change(cx.listener(move |view, enabled: &bool, _, cx| {
                        view.edit_profile(&game, &device, |profile| profile.pointer_speed = enabled.then_some(shown), cx);
                    }))));
        Some(panel(cx).child(header)
            .child(h_flex().items_center().flex_wrap().gap_3().child(stepper).child(presets))
            .child(div().text_xs().text_color(muted).child(note)))
    }

    /// The device the profile screen is editing: the one picked, else the first
    /// connected, else the first listed.
    pub(super) fn profile_target(&self) -> Option<usize> {
        let tiles = &self.devices.tiles;
        self.profile_device
            .as_ref()
            .and_then(|key| tiles.iter().position(|t| &t.key == key))
            .or_else(|| tiles.iter().position(|t| matches!(t.status, TileStatus::Connected(_))))
            .or(if tiles.is_empty() { None } else { Some(0) })
    }

    /// One game's device profile: renders the exact 1:1 Devices page UI for the
    /// selected device, saving every edit into the game's profile instead of
    /// writing live to hardware.
    pub(super) fn render_profile_editor(
        &self,
        game_id: &str,
        view_width: f32,
        view_height: f32,
        tab: DeviceTab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let name = self.game_name(game_id);
        let target = self.profile_target();
        let game = self.games.iter().find(|g| g.id == game_id);
        let custom = game.is_some_and(|g| g.custom);
        let art = game.map(|entry| {
            let artwork = super::games_page::GameArtwork::for_game(entry);
            let frame = artwork.render(42., 54., cx);
            if entry.custom && !cx.reduce_motion() {
                self.removal_dust.observe(frame, entry.id.clone(), artwork)
            } else {
                frame
            }
        });

        let target_tile = target.and_then(|i| self.devices.tiles.get(i));
        let active_profile = target_tile
            .map(|t| self.profile_for(game_id, &t.key).unwrap_or_default())
            .unwrap_or_default();
        let program = custom
            .then(|| game.and_then(|g| g.executables.first().cloned()))
            .flatten()
            .filter(|s| !s.is_empty());
        let subtitle = match (program, active_profile.is_meaningful()) {
            (Some(exe), true) => format!("{exe} · {}", active_profile.describe()),
            (Some(exe), false) => exe,
            (None, true) => active_profile.describe(),
            (None, false) => "No profile changes yet".to_string(),
        };
        let live = target_tile.and_then(|tile| {
            if self.profile_inflight.iter().any(|(id, key)| id == game_id && *key == tile.key) {
                Some("Applying profile")
            } else if self.profile_overrides.iter().any(|entry| entry.game_id == game_id && entry.device == tile.key) {
                Some("Profile active")
            } else if game.is_some_and(|g| g.running) {
                Some("Game running")
            } else {
                None
            }
        });

        let mut toolbar = h_flex()
            .flex_none()
            .gap_2p5()
            .items_center()
            .flex_wrap()
            .max_w_full()
            .px_2p5()
            .py_2()
            .rounded(px(9.))
            .border_1()
            .border_color(border)
            .bg(cx.theme().sidebar);
        let mut has_toolbar = false;
        if let Some(tile) = target_tile {
            if matches!(tile.status, TileStatus::Connected(_)) {
                has_toolbar = true;
                let device = tile.key.clone();
                let (gid_auto, dev_auto) = (game_id.to_string(), device.clone());
                let (gid_apply, dev_apply, applying) = (game_id.to_string(), device.clone(), active_profile.clone());
                let (gid_clear, dev_clear) = (game_id.to_string(), device.clone());
                toolbar = toolbar
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(fg).child(crate::i18n::text("Apply on launch")))
                            .child(
                                Switch::new("profile-auto")
                                    .checked(active_profile.auto_apply)
                                    .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                        let on = *on;
                                        this.edit_profile(&gid_auto, &dev_auto, |p| p.auto_apply = on, cx);
                                        this.sync_running_profiles(cx);
                                    })),
                            ),
                    )
                    .when(active_profile.auto_apply && crate::proc::knows_focus(), |row| {
                        let (gid, dev) = (game_id.to_string(), device.clone());
                        row.child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(fg).child(crate::ui_format!("Only in focus", "Только в фокусе")))
                                .child(
                                    Switch::new("profile-focus-only")
                                        .checked(active_profile.focus_only)
                                        .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                            let on = *on;
                                            this.edit_profile(&gid, &dev, |p| p.focus_only = on, cx);
                                            this.sync_running_profiles(cx);
                                        })),
                                ),
                        )
                    })
                    .child(div().w(px(1.)).h(px(18.)).bg(border))
                    .child(
                        Button::new("profile-apply")
                            .primary()
                            .compact()
                            .label(crate::i18n::text("Apply now"))
                            .disabled((!active_profile.has_device_overrides() && active_profile.pointer_speed.is_none())
                                || self.profile_inflight.iter().any(|(_, key)| key == &tile.key))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if applying.has_device_overrides() || applying.pointer_speed.is_some() {
                                    this.apply_profile(&gid_apply, &dev_apply, applying.clone(), false, cx);
                                }
                            })),
                    )
                    .when(active_profile.is_meaningful(), |row| {
                        row.child(
                            Button::new("profile-clear")
                                .compact()
                                .label(crate::i18n::text("Clear"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ask_before_clearing_profile(&gid_clear, &dev_clear, cx);
                                })),
                        )
                    });
            }
        }
        if custom {
            has_toolbar = true;
            let gid_remove = game_id.to_string();
            toolbar = toolbar.child(
                Button::new("custom-remove")
                    .compact()
                    .label(crate::i18n::text("Remove"))
                    .on_click(cx.listener(move |this, _, _, cx| this.ask_before_removing_game(&gid_remove, cx))),
            );
        }

        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(self.render_profile_title(game_id, name, cx))
            .child(
                h_flex().min_w_0().gap_2().flex_wrap()
                    .when_some(live, |row, state| row.child(
                        h_flex().gap_1p5()
                            .child(div().size(px(6.)).rounded_full().bg(cx.theme().success))
                            .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(fg).child(ui_text(state))),
                    ))
                    .child(div().text_xs().text_color(muted).truncate().child(ui_text(subtitle))),
            );
        #[cfg(all(test, windows))]
        let title = title.on_children_prepainted(|children, _, _| {
            super::visual_tests::dense::PROFILE_TITLE.set(children.first().copied());
        });

        let header = h_flex()
            .gap_3()
            .flex_none()
            .flex_wrap()
            .pb_4()
            .border_b_1()
            .border_color(border)
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .flex_grow(1.)
                    .flex_basis(rems(27.))
                    .gap_3()
                    .items_center()
                    .min_w_0()
                    .max_w_full()
                    .child(
                        Button::new("profile-back")
                            .ghost()
                            .icon(IconName::ArrowLeft)
                            .tooltip(crate::i18n::text("Back to games"))
                            .accessibility_label(crate::i18n::text("Back to games"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.profile_editor = None;
                                this.control_sliders.clear();
                                this.slider_live.clear();
                                cx.notify();
                            })),
                    )
                    .children(art)
                    .child(title),
            )
            .when(has_toolbar, |row| row.child(toolbar));

        // Device picker: only shown when there are multiple devices to choose from.
        let picker: Option<AnyElement> = (self.devices.tiles.len() > 1).then(|| {
            let mut row = segmented(cx);
            for (i, tile) in self.devices.tiles.iter().enumerate() {
                let key = tile.key.clone();
                let has_profile = self.profiles.get(game_id, &tile.key).is_some_and(|p| p.is_meaningful());
                let label = match (tile.name.as_str(), tile.display_brand.as_str()) {
                    ("", "") => "Unknown device".to_string(),
                    ("", brand) => crate::ui_format!("{brand} device", "Устройство {brand}"),
                    (name, _) => name.to_string(),
                };
                row = row.child(self.named_chip(
                    format!("pf-device-{}", tile.key),
                    if has_profile { crate::ui_format!("{label} · Profile", "{label} · Профиль") } else { label },
                    target == Some(i),
                    cx,
                    move |this, cx| {
                        this.profile_device = Some(key.clone());
                        this.control_sliders.clear();
                        this.slider_live.clear();
                        if let Some(t) = this.devices.tiles.iter().find(|t| t.key == key) {
                            if matches!(t.status, TileStatus::Idle | TileStatus::Failed(_)) {
                                this.connect_tile(&key, false, cx);
                            }
                        }
                        cx.notify();
                    },
                ));
            }
            h_flex().flex_none().gap_3().flex_wrap()
                .child(div().text_xs().text_color(muted).child(crate::i18n::text("Device")))
                .child(row).into_any_element()
        });

        let body: AnyElement = match target_tile {
            None => self.motion.row(h_flex().p_4().gap_3().rounded(px(10.)).bg(cx.theme().sidebar)
                .border_1().border_color(border)
                .child(Icon::new(IconName::Mouse).size(px(22.)).text_color(muted))
                .child(
                    div().flex().flex_col().gap_0p5()
                        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("Connect a mouse")))
                        .child(div().text_xs().text_color(muted).child(crate::i18n::text("Its settings will appear here for this profile."))),
                )
                ),
            Some(tile) => {
                let virtual_tile = tile_with_profile(tile, &active_profile);
                self.render_device_body(&virtual_tile, view_width, view_height, true, tab, cx)
            }
        };

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .px_5()
            .py_4()
            .gap_4()
            .overflow_hidden()
            .child(self.motion.anchor(header))
            .children(picker.map(|p| self.motion.anchor(p)))
            .child(body)
            // The device body's button rows open their picker here too.
            .children(self.render_button_modal(cx))
            .children(self.render_macro_modal(cx))
            .into_any_element()
    }
}

/// During a direct A → B switch, undo settings touched only by A in the same
/// write as B. Pointer speed has its own ownership, and a new single-axis DPI
/// sets both axes on some mice, so a desktop Y must not override it.
fn fill_desktop_settings(
    profile: crate::profiles::GameProfile,
    desktop: &crate::profiles::GameProfile,
) -> crate::profiles::GameProfile {
    let mut fallback = desktop.clone();
    fallback.pointer_speed = None;
    if profile.dpi.is_some() {
        fallback.dpi_y = None;
    }
    profile.or(&fallback)
}

const ONBOARD_BUTTON: &str = "logi.button.primary.";

type AppMacros = (BTreeMap<String, crate::macro_runner::Macros>, BTreeMap<String, String>);

fn onboard_buttons(list: &crate::hid::OnboardProfiles) -> BTreeMap<String, serde_json::Value> {
    let Some(running) = list.profiles.iter().find(|p| p.is_current) else { return Default::default() };
    running
        .button_assignments
        .iter()
        .enumerate()
        .filter_map(|(n, a)| Some((format!("{ONBOARD_BUTTON}{n}"), serde_json::json!({ "sector": running.sector, "raw": a.get("raw")? }))))
        .collect()
}

fn aim_buttons(profile: &mut crate::profiles::GameProfile, restore: &crate::profiles::GameProfile) {
    for (id, value) in profile.controls.iter_mut().filter(|(id, _)| id.starts_with(ONBOARD_BUTTON)) {
        if let Some(sector) = restore.controls.get(id).and_then(|old| old.get("sector")) {
            *value = serde_json::json!({ "sector": sector, "command": value });
        }
    }
}

fn drop_covered_buttons(profile: &mut crate::profiles::GameProfile) {
    for (n, control) in (3..).zip(crate::macro_runner::HOST_BUTTONS) {
        if profile.button_macros.contains_key(&control) {
            profile.controls.remove(&format!("{ONBOARD_BUTTON}{n}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{aim_buttons, drop_covered_buttons, onboard_buttons, ArtRetryTracker};
    use crate::games::Game;
    use serde_json::json;

    #[test]
    fn a_game_remembers_the_stored_record_of_each_button_and_its_profile() {
        let profile = |sector: u32, current: bool, raw: [u8; 4]| {
            json!({ "sector": sector, "enabled": true, "isCurrent": current, "buttonAssignments": [{ "action": "Macro", "raw": raw }, { "action": "Custom", "raw": [0x90, 0x12, 0, 0] }] })
        };
        let read = |current| serde_json::from_value(json!({ "profiles": [profile(1, false, [0, 6, 0, 0]), profile(2, current, [0, 7, 0, 0])] })).unwrap();
        let buttons = onboard_buttons(&read(true));
        assert_eq!(buttons["logi.button.primary.0"], json!({ "sector": 2, "raw": [0, 7, 0, 0] }));
        assert_eq!(buttons["logi.button.primary.1"], json!({ "sector": 2, "raw": [0x90, 0x12, 0, 0] }));
        assert!(onboard_buttons(&read(false)).is_empty());
    }

    #[test]
    fn host_mode_macros_play_only_where_host_mode_was_chosen_and_a_games_macros_go_first() {
        let macros = |key: &str| -> crate::macro_runner::Macros { serde_json::from_value(json!({ "8": { "steps": [{ "key": key, "down": true, "delay": 0 }], "delays": "after" } })).unwrap() };
        let profile = |key: &str| crate::profiles::GameProfile { button_macros: macros(key), ..Default::default() };
        let mut view = super::AppView::new();
        view.devices.tiles = vec![super::Tile {
            keyboard: false,
            key: "046d:c54f".into(),
            name: String::new(),
            default_name: String::new(),
            brand: "Logitech".into(),
            display_brand: "Logitech".into(),
            art: None,
            stock_art: None,
            status: super::TileStatus::Idle,
        }];
        view.profiles.set(crate::profiles::HOST_PROFILE, "046d:c54f", profile("A"), false);
        view.profiles.set("steam-1", "046d:c54f", profile("B"), false);
        let (none, chosen) = (Default::default(), ["046d:c54f".to_string()].into());
        assert!(view.app_macros(&none).0.is_empty());
        assert_eq!(view.app_macros(&chosen).0["046d:c54f"], macros("A"));
        view.games = vec![Game { running: true, ..discovered_game("steam-1", None, None) }];
        let (all, lent) = view.app_macros(&none);
        assert_eq!((&all["046d:c54f"], lent.get("046d:c54f").map(String::as_str)), (&macros("B"), Some("steam-1")));
        let (all, lent) = view.app_macros(&chosen);
        assert_eq!((&all["046d:c54f"], lent.len()), (&macros("B"), 0));
    }

    #[test]
    fn direct_focus_switch_restores_only_fields_the_new_game_is_not_overriding() {
        use crate::profiles::GameProfile;
        let desktop = GameProfile {
            dpi: Some(1600.), dpi_y: Some(1200.), polling: Some(500),
            pointer_speed: Some(10), controls: [("perf.motionSync".into(), json!(true))].into(),
            ..Default::default()
        };
        let second = GameProfile { dpi: Some(800.), pointer_speed: Some(9), ..Default::default() };
        let merged = super::fill_desktop_settings(second, &desktop);
        assert_eq!((merged.dpi, merged.dpi_y, merged.polling), (Some(800.), None, Some(500)));
        assert_eq!(merged.pointer_speed, Some(9));
        assert_eq!(merged.controls["perf.motionSync"], true);
        let second = GameProfile { polling: Some(1000), ..Default::default() };
        let merged = super::fill_desktop_settings(second, &desktop);
        assert_eq!((merged.dpi, merged.dpi_y, merged.polling), (Some(1600.), Some(1200.), Some(1000)));
        assert_eq!(merged.pointer_speed, None);
        assert_eq!(desktop.pointer_speed, Some(10));
    }

    #[test]
    fn foreground_and_saved_settings_are_both_rechecked_before_an_auto_write() {
        let mut view = super::AppView::new();
        view.games = vec![Game { running: true, ..discovered_game("one", None, None) }];
        let mut rule = crate::profiles::GameProfile {
            dpi: Some(800.), auto_apply: true, focus_only: true, ..Default::default()
        };
        view.profiles.set("one", "mouse", rule.clone(), false);
        view.focused_game = Some("one".into());
        assert!(view.wanted_auto_profile("one", "mouse"));
        view.focused_game = None;
        assert_eq!(view.wanted_auto_profile("one", "mouse"), !crate::proc::knows_focus());
        view.focused_game = Some("one".into());
        rule.auto_apply = false;
        view.profiles.set("one", "mouse", rule, false);
        assert!(!view.wanted_auto_profile("one", "mouse"));
        view.profiles.clear("one", "mouse");
        assert!(!view.wanted_auto_profile("one", "mouse"));
    }

    #[test]
    fn a_departing_hid_profile_replays_survivors_only_on_that_mouse() {
        let mut view = super::AppView::new();
        let rule = crate::profiles::GameProfile { dpi: Some(800.), auto_apply: true, ..Default::default() };
        for (game, running) in [("first", true), ("second", false)] {
            view.games.push(Game { running, ..discovered_game(game, None, None) });
        }
        for (game, device) in [("first", "one"), ("second", "one"), ("first", "two")] {
            view.profiles.set(game, device, rule.clone(), false);
            view.profile_overrides.push(super::ProfileOverride {
                game_id: game.into(), game_name: game.into(), device: device.into(),
                pointer_speed: false, pending_pointer_speed: None,
            });
        }
        view.release_inactive_profiles(&["one".into(), "two".into()]);
        assert_eq!(view.profile_overrides.len(), 1);
        assert_eq!(view.profile_overrides[0].device, "two");
        assert!(view.wanted_auto_profile("first", "one"));
        assert!(!view.wanted_auto_profile("second", "one"));
    }

    #[test]
    fn other_device_pointer_speed_override_detects_active_and_inflight_siblings() {
        let mut view = super::AppView::new();
        view.profiles.set(
            "cs2",
            "dev-a",
            crate::profiles::GameProfile { pointer_speed: Some(6), ..Default::default() },
            false,
        );
        assert!(!view.other_device_overrides_pointer_speed("dev-b"));

        // Editing dev-a's saved profile to add `pointer_speed` does NOT make an
        // already-applied DPI-only override claim OS pointer-speed ownership.
        view.profile_overrides.push(super::ProfileOverride {
            game_id: "cs2".into(),
            game_name: "CS2".into(),
            device: "dev-a".into(),
            pointer_speed: false,
            pending_pointer_speed: None,
        });
        assert!(!view.other_device_overrides_pointer_speed("dev-b"));
        assert!(!view.device_owns_pointer_speed("dev-a"));

        // An applied override that actually wrote pointer speed protects it.
        view.profile_overrides[0].pointer_speed = true;
        assert!(view.other_device_overrides_pointer_speed("dev-b"));
        assert!(!view.other_device_overrides_pointer_speed("dev-a"));
        assert!(view.device_owns_pointer_speed("dev-a"));

        // A pending onboard-profile read (`profile_inflight` only, before baseline
        // capture) must NOT claim ownership and cause dev-b to drop the baseline.
        view.profile_overrides.clear();
        view.profile_inflight.push(("cs2".into(), "dev-a".into()));
        assert!(!view.other_device_overrides_pointer_speed("dev-b"));
        assert!(!view.device_owns_pointer_speed("dev-a"));

        // Once dev-a has persisted its baseline (`pointer_speed_inflight`), it
        // protects OS pointer speed from both sibling restores and same-device
        // DPI-only applies.
        view.pointer_speed_inflight.push(("cs2".into(), "dev-a".into()));
        assert!(view.other_device_overrides_pointer_speed("dev-b"));
        assert!(!view.other_device_overrides_pointer_speed("dev-a"));
        assert!(view.device_owns_pointer_speed("dev-a"));
    }

    #[test]
    fn deferred_pointer_speed_promotes_when_sibling_owner_departs() {
        let mut view = super::AppView::new();
        view.games = vec![
            Game { running: true, ..discovered_game("game-a", None, None) },
            Game { running: true, ..discovered_game("game-b", None, None) },
        ];
        view.profiles.set(
            "game-b",
            "dev-b",
            crate::profiles::GameProfile {
                pointer_speed: Some(14),
                auto_apply: true,
                focus_only: false,
                ..Default::default()
            },
            false,
        );
        view.profile_overrides.push(super::ProfileOverride {
            game_id: "game-a".into(),
            game_name: "Game A".into(),
            device: "dev-a".into(),
            pointer_speed: true,
            pending_pointer_speed: None,
        });
        view.profile_overrides.push(super::ProfileOverride {
            game_id: "game-b".into(),
            game_name: "Game B".into(),
            device: "dev-b".into(),
            pointer_speed: false,
            pending_pointer_speed: Some(14),
        });
        let running = vec!["game-a".to_string(), "game-b".to_string()];
        let devices = vec!["dev-a".to_string(), "dev-b".to_string()];

        // While dev-a still owns OS pointer speed, dev-b stays deferred.
        assert_eq!(view.next_deferred_pointer_speed(&running, &devices), None);

        // Once dev-a's override departs, dev-b is selected to claim pointer speed 14.
        view.profile_overrides.remove(0);
        assert_eq!(
            view.next_deferred_pointer_speed(&running, &devices),
            Some((0, "dev-b".to_string(), 14))
        );
    }

    #[test]
    fn same_device_superseded_pointer_speed_recovers_when_later_game_departs() {
        let mut view = super::AppView::new();
        view.games = vec![
            Game { running: true, ..discovered_game("game-1", None, None) },
            Game { running: true, ..discovered_game("game-2", None, None) },
        ];
        view.profiles.set(
            "game-1",
            "dev-a",
            crate::profiles::GameProfile {
                pointer_speed: Some(6),
                auto_apply: true,
                focus_only: false,
                ..Default::default()
            },
            false,
        );
        view.profiles.set(
            "game-2",
            "dev-a",
            crate::profiles::GameProfile {
                pointer_speed: Some(14),
                auto_apply: true,
                focus_only: false,
                ..Default::default()
            },
            false,
        );
        view.profile_overrides.push(super::ProfileOverride {
            game_id: "game-1".into(),
            game_name: "Game 1".into(),
            device: "dev-a".into(),
            pointer_speed: true,
            pending_pointer_speed: None,
        });

        // Game 2 lands on the same mouse: Game 1 is demoted to pending while Game 2 owns speed.
        view.demote_same_device_pointer_speed("dev-a");
        view.profile_overrides.push(super::ProfileOverride {
            game_id: "game-2".into(),
            game_name: "Game 2".into(),
            device: "dev-a".into(),
            pointer_speed: true,
            pending_pointer_speed: None,
        });
        assert!(!view.profile_overrides[0].pointer_speed);
        assert_eq!(view.profile_overrides[0].pending_pointer_speed, Some(6));

        let running = vec!["game-1".to_string(), "game-2".to_string()];
        let devices = vec!["dev-a".to_string()];
        // While Game 2 is active, Game 1 does not clobber it.
        assert_eq!(view.next_deferred_pointer_speed(&running, &devices), None);

        // Once Game 2 closes, Game 1 is promoted to reapply speed 6.
        view.profile_overrides.remove(1);
        assert_eq!(
            view.next_deferred_pointer_speed(&running, &devices),
            Some((0, "dev-a".to_string(), 6))
        );
    }

    #[test]
    fn a_button_the_games_macro_plays_on_is_not_written_to_the_mouse() {
        let mut profile: crate::profiles::GameProfile = serde_json::from_value(json!({
            "controls": { "logi.button.primary.3": "Back", "logi.button.primary.4": "Forward", "logi.button.primary.2": "Back" },
            "button_macros": { "8": { "steps": [{ "key": "A", "down": true, "delay": 0 }] } },
        }))
        .unwrap();
        drop_covered_buttons(&mut profile);
        assert_eq!(profile.controls.keys().collect::<Vec<_>>(), ["logi.button.primary.2", "logi.button.primary.4"]);
        let restore = serde_json::from_value(json!({ "controls": { "logi.button.primary.2": { "sector": 3, "raw": [0, 6, 0, 0] }, "logi.button.primary.4": "Forward" } })).unwrap();
        aim_buttons(&mut profile, &restore);
        assert_eq!(profile.controls["logi.button.primary.2"], json!({ "sector": 3, "command": "Back" }));
        assert_eq!(profile.controls["logi.button.primary.4"], json!("Forward"));
    }
    use std::time::{Duration, Instant};

    fn discovered_game(id: &str, steam: Option<u32>, artwork: Option<&str>) -> Game {
        Game {
            id: id.into(),
            name: id.into(),
            artwork: artwork.map(str::to_string),
            steam_app_id: steam,
            epic_id: None,
            riot_id: None,
            executables: vec![],
            installed: true,
            running: false,
            custom: false,
            discovered: true,
            install_dir: None,
        }
    }

    #[test]
    fn art_retry_tracker_retries_failed_covers_after_cooldown_and_tracks_url_updates() {
        let mut tracker = ArtRetryTracker::default();
        let t0 = Instant::now();
        let steam_game = discovered_game("steam-100", Some(100), None);
        let mut epic_game = discovered_game("epic-foo", None, None);

        // Initial discovery selects Steam game (has CDN URL), skips Epic game (no art URL yet).
        let (tok1, due) = tracker.select_due(&[steam_game.clone(), epic_game.clone()], false, t0, |_| false);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, "steam-100");

        // While in flight, it is not selected again.
        assert!(tracker.select_due(&[steam_game.clone()], true, t0 + Duration::from_secs(30), |_| false).1.is_empty());

        // Download failed offline.
        tracker.finish_batch(tok1, &due, t0 + Duration::from_secs(1), |_| false);

        // Before cooldown expires, neither periodic nor manual retries it.
        assert!(tracker.select_due(&[steam_game.clone()], false, t0 + Duration::from_secs(10), |_| false).1.is_empty());
        assert!(tracker.select_due(&[steam_game.clone()], true, t0 + Duration::from_secs(10), |_| false).1.is_empty());

        // Manual rescan after manual cooldown retries it.
        let (tok2, retry) = tracker.select_due(&[steam_game.clone()], true, t0 + Duration::from_secs(20), |_| false);
        assert_eq!(retry.len(), 1);
        tracker.finish_batch(tok2, &retry, t0 + Duration::from_secs(21), |_| false);

        // Auto retries stop after ART_MAX_AUTO_ATTEMPTS.
        let (tok3, retry2) = tracker.select_due(&[steam_game.clone()], false, t0 + Duration::from_secs(90), |_| false);
        assert_eq!(retry2.len(), 1);
        tracker.finish_batch(tok3, &retry2, t0 + Duration::from_secs(91), |_| false);
        assert!(tracker.select_due(&[steam_game.clone()], false, t0 + Duration::from_secs(200), |_| false).1.is_empty());

        // Once cached, even manual rescan skips it.
        assert!(tracker.select_due(&[steam_game.clone()], true, t0 + Duration::from_secs(300), |_| true).1.is_empty());

        // When Epic game gains an artwork URL later, it is immediately scheduled.
        epic_game.artwork = Some("https://cdn.epicgames.com/v1.jpg".into());
        let (tok4, epic_due) = tracker.select_due(&[epic_game.clone()], false, t0 + Duration::from_secs(300), |_| false);
        assert_eq!(epic_due.len(), 1);
        assert_eq!(epic_due[0].id, "epic-foo");
        tracker.finish_batch(tok4, &epic_due, t0 + Duration::from_secs(301), |_| true);

        // When its artwork URL changes to a new cover, the new URL is immediately scheduled.
        epic_game.artwork = Some("https://cdn.epicgames.com/v2.jpg".into());
        let (tok5, epic_v2) = tracker.select_due(&[epic_game.clone()], false, t0 + Duration::from_secs(302), |_| false);
        assert_eq!(epic_v2.len(), 1);
        assert_eq!(epic_v2[0].artwork.as_deref(), Some("https://cdn.epicgames.com/v2.jpg"));

        // Stale completion token must not clear a newer in-flight attempt.
        tracker.finish_batch(tok4, &epic_v2, t0 + Duration::from_secs(303), |_| false);
        assert!(tracker.select_due(&[epic_game], true, t0 + Duration::from_secs(400), |_| false).1.is_empty());
        let _ = tok5;
    }
}
