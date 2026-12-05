//! Read the main player's saved horizontal sensitivity from a local Source 2 config.

fn config_path(game_id: &str) -> Option<&'static str> {
    match game_id {
        "counter-strike-2" => Some("730/local/cfg/cs2_user_convars_0_slot0.vcfg"),
        "deadlock" => Some("1422450/local/cfg/user_convars_0_slot0.vcfg"),
        _ => None,
    }
}

pub(crate) fn supports(game_id: &str) -> bool {
    cfg!(windows) && config_path(game_id).is_some()
}

pub(crate) fn automatic_gain(
    game_id: &str,
    observe: impl FnOnce() -> Result<f64, String>,
) -> Result<(f64, Option<f64>), String> {
    select_gain(game_id, sensitivity(game_id), observe)
}

fn select_gain(
    game_id: &str,
    saved: Option<f64>,
    observe: impl FnOnce() -> Result<f64, String>,
) -> Result<(f64, Option<f64>), String> {
    if let (Some(yaw), Some(sensitivity)) = (crate::turnscale::yaw(game_id), saved) {
        let gain = yaw * sensitivity;
        if gain.is_finite() && gain > 0.0 {
            return Ok((gain, Some(sensitivity)));
        }
    }
    observe().map(|gain| (gain, None))
}

#[cfg(test)]
mod automatic_tests {
    use super::select_gain;

    #[test]
    fn readable_deadlock_settings_finish_without_camera_samples() {
        let saved = 0.049999997;
        let (gain, source) =
            select_gain("deadlock", Some(saved), || Err("0 camera samples".into())).unwrap();
        assert_eq!(source, Some(saved));
        assert!((gain - saved * 0.044).abs() < 1e-12);
    }

    #[test]
    fn unsupported_or_unreadable_settings_use_the_camera() {
        for (game, saved) in [
            ("custom", Some(0.1)),
            ("deadlock", None),
            ("deadlock", Some(f64::NAN)),
        ] {
            assert_eq!(select_gain(game, saved, || Ok(0.05)), Ok((0.05, None)));
            assert!(select_gain(game, saved, || Err("no game window".into())).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires a local Steam game and its expected saved sensitivity"]
    fn reads_installed_game_through_the_automatic_path() {
        let game = std::env::var("OPENMOUSE_TEST_STEAM_GAME").unwrap();
        let expected: f64 = std::env::var("OPENMOUSE_TEST_STEAM_SENSITIVITY")
            .unwrap()
            .parse()
            .unwrap();
        let (gain, source) =
            super::automatic_gain(&game, || Err("config was not used".into())).unwrap();
        assert_eq!(source, Some(expected));
        assert_eq!(gain, crate::turnscale::yaw(&game).unwrap() * expected);
    }
}

#[cfg(windows)]
pub fn sensitivity(game_id: &str) -> Option<f64> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    let config = config_path(game_id)?;
    let roots = crate::games::steam_client_roots();
    // Two distinct client installations may have unrelated login histories.
    let [root] = roots.as_slice() else {
        return None;
    };
    let active = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam\ActiveProcess")
        .ok()
        .and_then(|key| key.get_value::<u32, _>("ActiveUser").ok())
        .filter(|&id| id != 0);
    local::read(root, active, config)
}

#[cfg(not(windows))]
pub fn sensitivity(_game_id: &str) -> Option<f64> {
    None
}

#[cfg(any(windows, test))]
mod local {
    use crate::games::vdf;
    use std::fs;
    use std::io::{self, Read};
    use std::path::Path;

    fn read_text(path: &Path) -> io::Result<String> {
        const LIMIT: u64 = 1024 * 1024;
        let mut text = String::new();
        fs::File::open(path)?
            .take(LIMIT + 1)
            .read_to_string(&mut text)?;
        if text.len() as u64 > LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "oversized Steam config",
            ));
        }
        Ok(text)
    }

    fn login_account(text: &str) -> Option<u32> {
        const INDIVIDUAL_STEAM_ID_BASE: u64 = 76561197960265728;
        let doc = vdf::parse(text)?;
        let users = doc.map("users")?;
        let mut accounts = Vec::new();
        let mut recent = None;
        for key in users.keys() {
            let id = u32::try_from(
                key.parse::<u64>()
                    .ok()?
                    .checked_sub(INDIVIDUAL_STEAM_ID_BASE)?,
            )
            .ok()?;
            if id == 0 {
                return None;
            }
            let user = users.map(key)?;
            match user.text("mostrecent") {
                Some("1") if recent.is_none() => recent = Some(id),
                None if user.map("mostrecent").is_none() => {}
                Some("0") => {}
                _ => return None,
            }
            accounts.push(id);
        }
        recent.or_else(|| match accounts.as_slice() {
            [only] => Some(*only),
            _ => None,
        })
    }

    fn single_userdata_account(root: &Path) -> Option<u32> {
        let mut only = None;
        for entry in fs::read_dir(root.join("userdata")).ok()? {
            let entry = entry.ok()?;
            if !entry.file_type().ok()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            if id != 0 && only.replace(id).is_some() {
                return None;
            }
        }
        only
    }

    fn saved_sensitivity(text: &str) -> Option<f64> {
        let doc = vdf::parse(text)?;
        let convars = doc.map("config")?.map("convars")?;
        // Both games save 0.022 as their standard m_yaw. Deadlock doubles
        // horizontal movement in-game. A custom or missing factor needs calibration.
        let yaw: f64 = convars.text("m_yaw")?.parse().ok()?;
        if yaw != 0.022 {
            return None;
        }
        let value: f64 = convars.text("sensitivity")?.parse().ok()?;
        (value.is_finite() && value > 0.0).then_some(value)
    }

    pub(super) fn read(root: &Path, active: Option<u32>, config: &str) -> Option<f64> {
        let account = match active {
            Some(id) => id,
            None => match read_text(&root.join("config/loginusers.vdf")) {
                Ok(text) => login_account(&text)?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => single_userdata_account(root)?,
                Err(_) => return None,
            },
        };
        let path = root.join("userdata").join(account.to_string()).join(config);
        saved_sensitivity(&read_text(&path).ok()?)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::turnscale_steam::config_path;

        fn convars(yaw: &str, sensitivity: &str) -> String {
            format!(
                r#""config" {{ "convars" {{ "m_yaw" "{yaw}" "sensitivity" "{sensitivity}" }} }}"#
            )
        }

        #[test]
        fn reads_only_standard_horizontal_settings() {
            assert_eq!(
                saved_sensitivity(&convars("0.022000", "0.049999997")),
                Some(0.049999997)
            );
            for value in ["0", "-2", "inf", "NaN", "", "1,2"] {
                assert_eq!(saved_sensitivity(&convars("0.022", value)), None);
            }
            for yaw in ["0.044", "-0.022", "NaN", ""] {
                assert_eq!(saved_sensitivity(&convars(yaw, "1")), None);
            }
            for text in [
                "config { convars { sensitivity 1 } }",
                "config { convars { sensitivity 1 m_yaw 0.022 sensitivity 2 } }",
                "config { convars { zoom_sensitivity_ratio 3 m_yaw 0.022 } }",
                "config { convars { sensitivity 2 m_yaw 0.022 }",
            ] {
                assert_eq!(saved_sensitivity(text), None);
            }
        }

        #[test]
        fn resolves_only_unambiguous_login_users() {
            const TWO: &str =
                "users { 76561197960265729 { MostRecent 0 } 76561197960265730 { MostRecent 1 } }";
            assert_eq!(login_account(TWO), Some(2));
            assert_eq!(
                login_account(&TWO.replace("MostRecent 0", "MostRecent 1")),
                None
            );
            assert_eq!(
                login_account(&TWO.replace("MostRecent 1", "MostRecent 0")),
                None
            );
            assert_eq!(login_account("users { 76561197960265731 {} }"), Some(3));
            assert_eq!(login_account("users { ../../4 { MostRecent 1 } }"), None);
        }

        #[test]
        fn reads_selected_local_profile_and_never_substitutes_a_different_account_or_cloud_copy() {
            let root = std::env::temp_dir().join(format!(
                "openmouse-turnscale-steam-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            let put = |path: &Path, text: &str| {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            };
            let cs = config_path("counter-strike-2").unwrap();
            let deadlock = config_path("deadlock").unwrap();
            assert!(config_path("valorant").is_none());
            put(&root.join("userdata/1").join(cs), &convars("0.022", "2.5"));
            assert_eq!(read(&root, None, cs), Some(2.5));
            put(
                &root.join("userdata/2").join(deadlock),
                &convars("0.022", "0.75"),
            );
            put(
                &root.join("userdata/2/730/remote/cs2_user_convars.vcfg"),
                &convars("0.022", "8"),
            );
            assert_eq!(read(&root, None, cs), None);
            put(
                &root.join("config/loginusers.vdf"),
                "users { 76561197960265729 { MostRecent 1 } 76561197960265730 {} }",
            );
            assert_eq!(read(&root, None, cs), Some(2.5));
            assert_eq!(read(&root, None, deadlock), None);
            assert_eq!(read(&root, Some(2), deadlock), Some(0.75));
            assert_eq!(read(&root, Some(2), cs), None);
            put(&root.join("config/loginusers.vdf"), "truncated");
            assert_eq!(read(&root, None, cs), None);
            fs::remove_dir_all(root).unwrap();
        }
    }
}
