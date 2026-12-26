//! Read-only acceptance test for a Logitech mouse. Never sends a setting or takeover.
#![cfg(windows)]
use futures::executor::block_on;
use openmouse_gpui::hid::HidService;

#[test]
#[ignore = "requires an awake Logitech mouse with DPI readback"]
fn reads_mouse_grid_without_writing() {
    let service = HidService::start();
    let candidates = block_on(service.list_candidates()).unwrap().unwrap();
    let mouse = candidates
        .iter()
        .find(|c| {
            c.kind != "keyboard" && c.info.vendor_id == 0x046d && c.brands.iter().any(|brand| brand == "Logitech")
        })
        .expect("Logitech mouse");
    let key = &mouse.info.key;
    let live = block_on(service.connect(key)).unwrap().unwrap();
    assert_eq!(&live.key, key);
    let dpi = live.status.get("dpi").and_then(|d| d.as_f64()).expect("live DPI");
    let controls = live.controls.expect("DPI controls");
    let grid = &controls.dpi;
    assert!(grid.min <= dpi && dpi <= grid.max);
    assert!(grid.options.windows(2).all(|p| p[0] <= p[1]));
    if !grid.options.is_empty() {
        assert!(grid.options.contains(&grid.nudge(dpi, grid.step)));
        assert!(controls.dpi_presets.iter().all(|p| grid.options.contains(p)));
    }
    let light = block_on(service.connect_battery(key)).unwrap().unwrap();
    assert_eq!(&light.key, key);
    if let Some(unit) = live.status.get("unitId") {
        assert_eq!(Some(unit), light.status.get("unitId"));
    }
    eprintln!(
        "{}; {} DPI steps, {} presets; battery read: {}, resolution read: {}",
        live.status.get("model").and_then(|m| m.as_str()).unwrap_or("Logitech"),
        grid.options.len(),
        controls.dpi_presets.len(),
        light.status.get("batteryPercent").is_some(),
        dpi
    );
}
