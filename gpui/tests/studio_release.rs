//! Cross-check the Windows release channel and the language used by native widgets.
use openmouse_gpui::{i18n, update_check};

#[test]
fn switching_language_reaches_app_text_and_native_text_fields() {
    i18n::set_language("ru");
    assert_eq!(i18n::text("Language"), "Язык");
    assert_eq!(i18n::tr("Use global actuation"), "Общая точка срабатывания");
    assert_eq!(gpui_kit::component::_rust_i18n_translate("ru", "Input.Copy"), "Копировать");
    i18n::set_language("en");
    assert_eq!(i18n::text("Language"), "Language");
    assert_eq!(gpui_kit::component::_rust_i18n_translate("en", "Input.Copy"), "Copy");
}

#[test]
#[ignore = "checks the live public Windows release and downloads the installer without running it"]
#[cfg(all(windows, target_arch = "x86_64"))]
fn published_windows_release_downloads_and_matches_its_hash() {
    let manifest = update_check::fetch_latest().expect("public Studio latest.json");
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(manifest.version, version);
    let asset = manifest.current_platform_asset().expect("Windows x64 installer");
    assert_eq!(asset.url, format!("https://github.com/markwhite7881-cpu/OpenMouse-Studio/releases/download/v{version}/OpenMouseStudioSetup.exe"));
    let installer = update_check::download_and_verify(version, asset, |_| {}).expect("verified installer");
    assert_eq!(std::fs::metadata(&installer).unwrap().len(), asset.size.unwrap());
    update_check::verify_file_sha256(&installer, &asset.sha256).unwrap();
}
