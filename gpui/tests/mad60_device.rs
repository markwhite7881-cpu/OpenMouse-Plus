//! Read-only acceptance test for the stock MAD60 connected to a Windows PC.
#![cfg(windows)]
use futures::executor::block_on;
use openmouse_gpui::hid::HidService;
use serde_json::{json, Value};

#[test]
#[ignore = "requires a physical MAD60 HE 373B:105D with stock firmware 1.06"]
fn reads_the_native_editors_and_exports_the_connected_keyboard() {
    const KEY: &str = "373b:105d";
    let service = HidService::start();
    let devices = block_on(service.list_candidates()).unwrap().unwrap();
    assert!(devices.iter().any(|d| d.info.key == KEY && d.kind == "keyboard" && d.brands.iter().any(|b| b == "MADLIONS")));
    let keyboard = block_on(service.connect(KEY)).unwrap().unwrap();
    let tabs = keyboard.tabs.unwrap();
    assert!(tabs.advanced.iter().any(|s| s.controls.iter().any(|c| c.id == "mad60.profile.save")));
    let ask = |op: &str, args| block_on(service.keyboard(KEY, op, args)).unwrap().unwrap();
    for layer in 0..4 {
        let page = ask("keys", json!({"layer": layer}));
        assert_eq!(page["keys"].as_array().unwrap().len(), 61);
        assert_eq!(page["layer"], layer);
    }
    let lighting=ask("lighting", json!({}));
    assert!(lighting["effects"].as_array().is_some_and(|e| !e.is_empty()));
    // A held sampling handle must be reusable and must yield to the normal editor.
    let start = std::time::Instant::now();
    for _ in 0..24 {
        let rows: [u16; 5] = serde_json::from_value(ask("switchMatrix", Value::Null)).unwrap();
        assert!(rows.iter().all(|row| row & !0x3fff == 0));
    }
    eprintln!("24 physical matrix reads in {:?}", start.elapsed());
    let colours=ask("keyColours", json!({}));
    assert_eq!(colours["keys"].as_array().unwrap().len(),61);
    for slot in 0..16 {
        let steps = block_on(service.macros(KEY,"read",json!({"slot": slot}))).unwrap().unwrap();
        assert!(steps.is_array());
    }
    let file=block_on(service.write(KEY,"MADLIONS","control:mad60.profile.save",Value::Null)).unwrap().unwrap();
    let data: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
    assert_eq!(data["layers"],4);
    assert_eq!(data["macros"].as_array().unwrap().len(),16);
    assert_eq!(data["keymap"].as_array().unwrap().len(),560);
    assert_eq!(data["advanced"]["pair"].as_array().unwrap().len(),20);
    let exchange = block_on(service.write(KEY,"MADLIONS","control:mad60.fgg.save",Value::Null)).unwrap().unwrap();
    let vendor_file=exchange.as_str().unwrap();
    assert!(vendor_file.len()>1000 && vendor_file.is_ascii());
    if let Some(path)=std::env::var_os("OPENMOUSE_MAD60_EXPORT") {
        std::fs::write(path,file.as_str().unwrap()).unwrap();
    }
}
