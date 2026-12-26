//! UI language is stored with the user's other preferences. Device identifiers and
//! saved protocol values stay independent of the presentation language.
use std::sync::atomic::{AtomicBool, Ordering};
static RUSSIAN: AtomicBool = AtomicBool::new(false);
pub fn default_language() -> String { "ru".into() }
pub fn set_language(value: &str) {
    use gpui_kit::component as gpui_component;
    static REGISTER: std::sync::Once = std::sync::Once::new();
    REGISTER.call_once(|| rust_i18n::extend!(gpui_component));
    let russian = value != "en";
    gpui_component::set_locale(if russian { "ru" } else { "en" });
    RUSSIAN.store(russian, Ordering::Relaxed);
}
pub fn russian() -> bool { RUSSIAN.load(Ordering::Relaxed) }
pub use russian as is_russian;

fn fixed(source: &str) -> Option<&'static str> {
    match source {
        "First Windows release of OpenMouse+, based on OpenMouse Desktop 1.4.0." => Some("Первая Windows-версия OpenMouse+ на основе OpenMouse Desktop 1.4.0."),
        "Russian and English interfaces for the app, installer and device editors." => Some("Русский и английский языки в приложении, установщике и редакторах устройств."),
        "Automatic DPI matching from a reference game and local MADLIONS MAD60 HE configuration." => Some("Автоподбор DPI по эталонной игре и локальный редактор MADLIONS MAD60 HE."),
        "Installed game detection, device catalog and USB connection recovery." => Some("Поиск установленных игр, каталог устройств и восстановление USB-соединений."),
        "Language" => Some("Язык"),
        "Interface language" => Some("Язык интерфейса"),
        "Monochrome" => Some("Монохромная"),
        "Device catalog" => Some("Каталог устройств"),
        "Connected hardware and drivers" => Some("Подключённые устройства и драйверы"),
        _ => crate::i18n_app::lookup(source).or_else(|| crate::i18n_device::lookup(source)).or_else(|| crate::i18n_keyboard::lookup(source)).or_else(|| crate::i18n_updates::lookup(source)),
    }
}
pub fn text(source: &'static str) -> &'static str {
    if russian() { fixed(source).unwrap_or(source) } else { source }
}
pub fn tr(source: &str) -> String {
    if !russian() { return source.to_owned(); }
    if let Some(word) = fixed(source) { return word.to_owned(); }
    crate::i18n_keyboard::dynamic(source).or_else(|| crate::i18n_app::dynamic(source)).or_else(|| crate::i18n_device::dynamic(source)).unwrap_or_else(|| source.to_owned())
}

/// Release manifests carry Markdown bullet lines; translate each known note individually.
pub fn release_notes(raw: &str) -> String {
    if !russian() { return raw.to_string(); }
    raw.lines().map(|line| {
        let Some(body) = line.strip_prefix("- ") else { return tr(line); };
        let (kind, note) = crate::changelog::split_kind(body);
        let label = match kind {
            Some(crate::changelog::Kind::New) => "Новое. ",
            Some(crate::changelog::Kind::Improved) => "Улучшено. ",
            Some(crate::changelog::Kind::Fixed) => "Исправлено. ",
            None => "",
        };
        format!("• {label}{}", tr(note))
    }).collect::<Vec<_>>().join("\n")
}

pub use text as t;
pub fn lookup(source: &str) -> Option<&'static str> { russian().then(|| fixed(source)).flatten() }
pub fn tf(template: &'static str, args: &[(&str, &str)]) -> String {
    // Scan the template once and append values literally, so a value that
    // itself contains "{name}" (e.g. a device name) is never substituted.
    let template = t(template);
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => match args.iter().find(|(name, _)| *name == &after[..close]) {
                Some((_, value)) => {
                    out.push_str(value);
                    rest = &after[close + 1..];
                }
                None => {
                    out.push('{');
                    rest = after;
                }
            },
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}
