use super::*;

const CHECK: Duration = Duration::from_millis(500);
const MAX_PROBE_RETRIES: u32 = 3;
const RETRY_BASE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct MouseTwins {
    watching: bool,
    probing: std::collections::HashSet<String>,
    failed: std::collections::HashMap<String, (u32, std::time::Instant)>,
    /// Keep the confirmed ID as well as both USB keys. A different unit can
    /// be paired to a receiver while the original mouse is on its cable.
    pair: Option<(String, String, String)>,
}

impl MouseTwins {
    fn exhausted(&self, key: &str) -> bool {
        self.failed.get(key).is_some_and(|(attempts, _)| *attempts >= MAX_PROBE_RETRIES)
    }

    pub(super) fn clear_pair_unless(&mut self, key: &str) {
        if self.pair.as_ref().is_some_and(|(wired, _, _)| wired != key) {
            self.pair = None;
        }
    }
}

fn readout(t: &Tile) -> Option<&DeviceReadout> {
    match &t.status {
        TileStatus::Connected(r) if !t.keyboard => Some(r),
        _ => None,
    }
}

fn unit_id(t: &Tile) -> Option<&String> {
    readout(t).and_then(|r| r.unit_id.as_ref())
}

fn same_mouse(a: &Tile, b: &Tile) -> bool {
    if a.key == b.key || a.keyboard || b.keyboard || a.brand != b.brand {
        return false;
    }
    match (readout(a).is_some(), readout(b).is_some()) {
        (true, true) => matches!((unit_id(a), unit_id(b)), (Some(x), Some(y)) if x == y),
        (true, false) => unit_id(a).is_some() && a.default_name == b.default_name,
        (false, true) => unit_id(b).is_some() && a.default_name == b.default_name,
        (false, false) => false,
    }
}

impl AppView {
    pub(super) fn hidden_twin(&self, i: usize) -> bool {
        if self.wired_twin(i).is_some() {
            return true;
        }
        let tiles = &self.devices.tiles;
        let Some(tile) = tiles.get(i) else { return false };
        if self.twins.exhausted(&tile.key) {
            return false;
        }
        matches!(tile.status, TileStatus::Idle | TileStatus::Connecting)
            && self.devices.open.as_deref() != Some(tile.key.as_str())
            && tiles.iter().any(|t| readout(t).is_some() && same_mouse(tile, t))
    }

    pub(super) fn wired_twin(&self, i: usize) -> Option<usize> {
        let tiles = &self.devices.tiles;
        let tile = tiles.get(i)?;
        // A remembered name hides a transient placeholder only. Never transfer
        // staged settings until both endpoints have confirmed the same unit ID.
        if unit_id(tile).is_none() || readout(tile)?.connection.as_deref() == Some("Wired") {
            return None;
        }
        tiles.iter().position(|t| same_mouse(tile, t) && readout(t).and_then(|r| r.connection.as_deref()) == Some("Wired"))
    }

    pub(super) fn watch_twins(&mut self, cx: &mut Context<Self>) {
        if self.twins.watching {
            return;
        }
        self.twins.watching = true;
        cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(CHECK).await;
            let Ok(()) = view.update(cx, |v: &mut Self, cx| {
                let present: std::collections::HashSet<String> = v.devices.tiles.iter().map(|t| t.key.clone()).collect();
                v.twins.failed.retain(|k, _| present.contains(k));
                v.follow_wired_twin(cx);
                if v.battery_input_busy() {
                    return;
                }
                let connected_brands: Vec<String> = v
                    .devices
                    .tiles
                    .iter()
                    .filter(|t| unit_id(t).is_some())
                    .map(|t| t.brand.clone())
                    .collect();
                let now = std::time::Instant::now();
                let to_probe: Vec<String> = v
                    .devices
                    .tiles
                    .iter()
                    .filter(|t| {
                        !t.keyboard
                            && matches!(t.status, TileStatus::Idle)
                            && connected_brands.contains(&t.brand)
                            && !v.twins.probing.contains(&t.key)
                            && v.twins
                                .failed
                                .get(&t.key)
                                .is_none_or(|(attempts, next)| *attempts < MAX_PROBE_RETRIES && now >= *next)
                    })
                    .map(|t| t.key.clone())
                    .collect();
                for key in to_probe {
                    v.probe_twin(key, cx);
                }
            }) else {
                return;
            };
        })
        .detach();
    }

    fn probe_twin(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(tile) = self.devices.tiles.iter_mut().find(|t| t.key == key) else { return };
        if !matches!(tile.status, TileStatus::Idle) {
            return;
        }
        tile.status = TileStatus::Connecting;
        self.twins.probing.insert(key.clone());
        let service = self.hid_service();
        service.set_prefs(self.settings.link_left_right);
        cx.notify();
        cx.spawn(async move |view, cx| {
            crate::logging::log(&format!("[device] probing {key} for a twin"));
            let result = service.connect(&key).await;
            let mut new_name = None;
            let _ = view.update(cx, |v: &mut Self, cx| {
                v.twins.probing.remove(&key);
                let custom_name = v.settings.device_overrides.get(&key).and_then(|o| o.name.clone());
                let Some(tile) = v.devices.tiles.iter_mut().find(|t| t.key == key) else { return };
                match result {
                    Ok(Ok(device)) => {
                        v.twins.failed.remove(&key);
                        if let Some(name) = device
                            .status
                            .get("name")
                            .and_then(|n| n.as_str())
                            .filter(|n| !n.is_empty() && *n != tile.default_name)
                        {
                            tile.default_name = name.to_string();
                            tile.name = custom_name.unwrap_or_else(|| name.to_string());
                            new_name = Some(tile.default_name.clone());
                        }
                        tile.brand = device.brand.clone();
                        tile.display_brand = device
                            .display_brand
                            .clone()
                            .filter(|b| !b.is_empty())
                            .unwrap_or_else(|| device.brand.clone());
                        tile.status = TileStatus::Connected(DeviceReadout::from_status(
                            &device.status,
                            device.controls.clone(),
                            device.tabs.clone().unwrap_or_default(),
                        ));
                        crate::logging::log(&format!("[device] checked {key} for a cable twin"));
                        v.remember_name(&key);
                        v.reapply_host(&key, Some(&device.status), cx);
                        v.sample_battery(&key, false);
                        v.sync_running_profiles(cx);
                        v.refresh_presence(cx);
                        v.follow_wired_twin(cx);
                        cx.notify();
                    }
                    Ok(Err(error)) => {
                        crate::logging::log(&format!("[device] twin probe {key} failed: {error}"));
                        let attempts = v.twins.failed.get(&key).map_or(0, |(n, _)| *n) + 1;
                        let backoff = RETRY_BASE * (1u32 << (attempts - 1).min(4));
                        v.twins.failed.insert(key.clone(), (attempts, std::time::Instant::now() + backoff));
                        if matches!(tile.status, TileStatus::Connecting) {
                            if v.devices.open.as_deref() == Some(key.as_str()) {
                                tile.status = TileStatus::Failed(error);
                            } else {
                                tile.status = TileStatus::Idle;
                            }
                        }
                        cx.notify();
                    }
                    Err(_) => {
                        let attempts = v.twins.failed.get(&key).map_or(0, |(n, _)| *n) + 1;
                        let backoff = RETRY_BASE * (1u32 << (attempts - 1).min(4));
                        v.twins.failed.insert(key.clone(), (attempts, std::time::Instant::now() + backoff));
                        if matches!(tile.status, TileStatus::Connecting) {
                            if v.devices.open.as_deref() == Some(key.as_str()) {
                                tile.status = TileStatus::Failed("device runtime stopped".into());
                            } else {
                                tile.status = TileStatus::Idle;
                            }
                        }
                        cx.notify();
                    }
                }
            });
            if let Some(name) = new_name {
                Self::load_art(&service, &key, &name, &view, cx).await;
            }
        })
        .detach();
    }

    pub(super) fn follow_wired_twin(&mut self, cx: &mut Context<Self>) -> Option<String> {
        if let Some((wired, wireless, unit)) = self.twins.pair.clone() {
            let same_receiver = self.devices.tiles.iter().any(|t| t.key == wireless && unit_id(t) == Some(&unit));
            if self.devices.open.as_deref() != Some(wired.as_str()) || !same_receiver {
                self.twins.pair = None;
            } else if !self.devices.tiles.iter().any(|t| t.key == wired) {
                self.twins.pair = None;
                crate::logging::log(&format!("[device] {wired} came off its cable; back to {wireless}"));
                if self.handoff_device(&wired, &wireless, true, cx) {
                    return Some(wireless);
                }
                return None;
            }
        }
        let open = self.devices.open.clone()?;
        let i = self.devices.tiles.iter().position(|t| t.key == open)?;
        if let Some(wired) = self.wired_twin(i) {
            let key = self.devices.tiles[wired].key.clone();
            crate::logging::log(&format!("[device] {open} is on its cable now; showing {key}"));
            self.twins.pair = Some((key.clone(), open.clone(), unit_id(&self.devices.tiles[wired])?.clone()));
            self.handoff_device(&open, &key, false, cx);
            return None;
        }
        if self.twins.pair.is_none() {
            let wired = &self.devices.tiles[i];
            if let Some(twin) = (0..self.devices.tiles.len()).find(|&j| self.wired_twin(j) == Some(i)) {
                self.twins.pair = Some((wired.key.clone(), self.devices.tiles[twin].key.clone(), unit_id(wired)?.clone()));
            }
        }
        None
    }

    fn handoff_device(&mut self, from: &str, to: &str, refresh: bool, cx: &mut Context<Self>) -> bool {
        let tab = self.devices.tab;
        let staged = self.devices.staged.clone();
        let unlinked_axes = self.devices.unlinked_axes;
        let mut queued = std::mem::take(&mut self.devices.queued);
        for edit in &mut queued {
            edit.rekey(from, to);
        }
        self.open_device(to, cx);
        // Keep the active page when this endpoint supports it. Certain wired
        // connections cannot expose a receiver's own settings.
        if self.devices.tiles.iter().find(|t| t.key == to).and_then(readout).is_some_and(|r| match tab {
            DeviceTab::Overview | DeviceTab::Performance => true,
            DeviceTab::Buttons => !r.tabs.buttons.is_empty() || r.onboard_profiles || r.tabs.macros.is_some(),
            DeviceTab::Lighting => r.tabs.lighting.is_some(),
            DeviceTab::Receiver => !r.tabs.receiver.is_empty(),
            DeviceTab::Advanced => !r.tabs.advanced.is_empty(),
            DeviceTab::Profiles => r.onboard_profiles,
            _ => false,
        }) {
            self.devices.tab = tab;
        }
        self.devices.staged = staged;
        self.devices.unlinked_axes = unlinked_axes;
        self.devices.queued = queued;
        let refreshed = refresh
            && self
                .devices
                .tiles
                .iter()
                .any(|t| t.key == to && matches!(t.status, TileStatus::Connected(_)));
        if refreshed {
            self.connect_tile(to, true, cx);
        }
        self.next_write(cx);
        refreshed
    }
}

#[cfg(test)]
mod tests {
    use super::{same_mouse, AppView, DeviceReadout, Tile, TileStatus};

    fn mouse(key: &str, unit: Option<&str>, connection: &str) -> Tile {
        Tile {
            key: key.to_string(),
            keyboard: false,
            brand: "Logitech".into(),
            display_brand: "Logitech".into(),
            name: "My mouse".into(),
            default_name: "PRO X".into(),
            stock_art: None,
            art: None,
            status: TileStatus::Connected(DeviceReadout::from_status(
                &serde_json::json!({"unitId": unit, "connectionType": connection}),
                None,
                Default::default(),
            )),
        }
    }

    #[test]
    fn confirmed_cable_hides_only_its_own_receiver() {
        let mut view = AppView::default();
        view.devices.tiles = vec![
            mouse("046d:c547", Some("1A2B"), "Wireless"),
            mouse("046d:c548", Some("3C4D"), "Wireless"),
            mouse("046d:c101", Some("1A2B"), "Wired"),
        ];
        assert_eq!(view.wired_twin(0), Some(2));
        assert!(view.hidden_twin(0));
        assert!(!view.hidden_twin(1));
        assert!(!view.hidden_twin(2));
        assert_eq!(view.connected_battery_devices().len(), 2);
        view.devices.tiles.pop();
        assert!(!view.hidden_twin(0));
    }

    #[test]
    fn a_remembered_name_hides_only_a_placeholder_and_never_rekeys_edits() {
        let mut view = AppView::default();
        let mut receiver = mouse("046d:c547", None, "Wireless");
        receiver.status = TileStatus::Connecting;
        view.devices.tiles = vec![receiver, mouse("046d:c101", Some("A001"), "Wired")];
        assert!(view.hidden_twin(0));
        assert!(view.wired_twin(0).is_none());
        view.devices.tiles[0] = mouse("046d:c547", Some("B002"), "Wireless");
        assert!(!view.hidden_twin(0));
    }

    #[test]
    fn same_name_is_insufficient_without_an_id_and_keyboards_never_pair() {
        let a = mouse("046d:c547", None, "Wireless");
        let b = mouse("046d:c101", None, "Wired");
        assert!(!same_mouse(&a, &b));
        let a = mouse("046d:c547", Some("00000000"), "Wireless");
        let b = mouse("046d:c101", Some("00000000"), "Wired");
        assert!(!same_mouse(&a, &b));
        let a = mouse("046d:c547", Some("1234"), "Wireless");
        let mut b = mouse("046d:c101", Some("1234"), "Wired");
        b.keyboard = true;
        assert!(!same_mouse(&a, &b));
    }
}
