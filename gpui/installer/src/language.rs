use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Preference {
    language: String,
}

fn uses_english(settings: &[u8]) -> bool {
    serde_json::from_slice::<Preference>(settings)
        .is_ok_and(|settings| settings.language == "en")
}

/// Use the same preference as Studio when it is already installed. On a
/// first install or a damaged settings file the wizard opens in Russian.
pub fn text(english: &'static str, russian: &'static str) -> &'static str {
    static ENGLISH: OnceLock<bool> = OnceLock::new();
    if *ENGLISH.get_or_init(|| {
        dirs::config_dir()
            .and_then(|root| std::fs::read(root.join("openmouse/settings.json")).ok())
            .is_some_and(|bytes| uses_english(&bytes))
    }) { english } else { russian }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_app_language_and_defaults_to_russian() {
        assert!(uses_english(br#"{"language":"en","theme":"dark"}"#));
        assert!(!uses_english(br#"{"language":"ru"}"#));
        assert!(!uses_english(br#"{"theme":"light"}"#));
        assert!(!uses_english(b""));
    }
}
