//! A second, independent series of rotations. The calculated gain and the
//! preview are never used as evidence that a transfer actually worked.
use crate::profiles::GameProfile;
use serde::{Deserialize, Serialize};

pub const TOLERANCE: f64 = 5.;

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CheckMode {
    #[default]
    Requested,
    Background,
    Paused,
}

impl CheckMode {
    pub fn allows_capture(self, background_enabled: bool) -> bool {
        match self {
            Self::Requested => true,
            Self::Background => background_enabled,
            Self::Paused => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    #[serde(default)]
    pub mode: CheckMode,
    pub reference_cm: f64,
    pub applied: f64,
    expected_y: Option<f64>,
    pub measured_cm: Option<f64>,
    previous: Option<f64>,
    previous_y: Option<f64>,
    previous_gain: Option<f64>,
    previous_auto: bool,
    pub previous_live: Option<f64>,
    #[serde(default)]
    pub verification_only: bool,
}

impl Check {
    pub fn pending(reference_cm: f64, new: &GameProfile, old: &GameProfile, live: Option<f64>) -> Option<Self> {
        let applied = new.dpi?;
        if ![applied, reference_cm].into_iter().all(|n| n.is_finite() && n > 0.) {
            return None;
        }
        Some(Self {
            mode: CheckMode::Requested,
            reference_cm,
            applied,
            expected_y: new.dpi_y,
            measured_cm: None,
            previous: old.dpi,
            previous_y: old.dpi_y,
            previous_gain: old.turnscale_gain,
            previous_auto: old.auto_apply,
            previous_live: live,
            verification_only: false,
        })
    }

    /// Older profiles have no trustworthy undo snapshot. Offer a check only.
    pub fn legacy(reference_cm: f64, profile: &GameProfile) -> Option<Self> {
        profile.turnscale_gain.filter(|gain| *gain > 0. && gain.is_finite())?;
        let mut check = Self::pending(reference_cm, profile, profile, None)?;
        check.verification_only = true;
        Some(check)
    }

    pub fn current(&self, profile: &GameProfile) -> bool {
        profile.dpi == Some(self.applied)
            && profile.dpi_y == self.expected_y
            && self.reference_cm.is_finite()
            && self.reference_cm > 0.
            && self.applied.is_finite()
            && self.applied > 0.
    }

    pub fn measured(&self, gain: f64) -> Option<f64> {
        crate::turnscale::distance(self.applied, 1., gain).filter(|cm| cm.is_finite() && *cm > 0.)
    }

    pub fn error_percent(&self) -> Option<f64> {
        let cm = self.measured_cm?;
        let delta = (cm / self.reference_cm - 1.) * 100.;
        (cm > 0. && delta.is_finite()).then_some(delta)
    }

    pub fn previous_dpi(&self) -> Option<f64> {
        self.previous
            .or(self.previous_live)
            .filter(|d| d.is_finite() && *d > 0.)
    }

    /// Only undo settings touched by the transfer. Preserve later edits to
    /// buttons, lighting and polling, including a new auto-apply preference.
    pub fn revert(&self, profile: &mut GameProfile) -> bool {
        if self.verification_only || !self.current(profile) || profile.turnscale_check.as_ref() != Some(self) {
            return false;
        }
        profile.dpi = self.previous;
        profile.dpi_y = self.previous_y;
        profile.turnscale_gain = self.previous_gain;
        if !self.previous_auto {
            profile.auto_apply = false;
        }
        profile.turnscale_check = None;
        // An intentional undo in a newly discovered game must survive the
        // next foreground scan, without applying a dummy DPI profile.
        profile.turnscale_skip = !profile.is_meaningful() && !profile.auto_apply;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suspended_checks_never_start_on_profile_reapply() {
        assert!(!CheckMode::Background.allows_capture(false));
        assert!(CheckMode::Background.allows_capture(true));
        assert!(CheckMode::Requested.allows_capture(false));
        let profile = GameProfile {
            dpi: Some(800.),
            ..Default::default()
        };
        let mut saved = Check::pending(20., &profile, &GameProfile::default(), None).unwrap();
        saved.mode = CheckMode::Paused;
        let restored: Check = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert!(!restored.mode.allows_capture(true));
        assert!(!restored.mode.allows_capture(false));
    }

    #[test]
    fn legacy_profiles_offer_verification_without_inventing_an_undo_target() {
        let mut p: GameProfile =
            serde_json::from_str(r#"{"dpi":1200,"turnscale_gain":0.02,"auto_apply":true}"#).unwrap();
        let c = Check::legacy(38.1, &p).unwrap();
        p.turnscale_check = Some(c.clone());
        assert!(!c.revert(&mut p));
        assert_eq!(p.to_js(), serde_json::json!({"dpi":1200.0,"autoApply":true}));
    }

    #[test]
    fn measurement_uses_new_camera_data_and_reports_both_directions() {
        let new = GameProfile {
            dpi: Some(1200.),
            turnscale_gain: Some(0.003),
            ..Default::default()
        };
        let mut check = Check::pending(38.1, &new, &GameProfile::default(), Some(800.)).unwrap();
        assert_eq!(check.error_percent(), None);
        assert_eq!(check.measured(0.), None);
        assert_eq!(check.measured(f64::NAN), None);
        for (gain, expected) in [(0.02, 0.), (0.025, -20.), (0.016, 25.)] {
            check.measured_cm = check.measured(gain);
            assert!((check.error_percent().unwrap() - expected).abs() < 0.00001);
        }
    }

    #[test]
    fn cannot_undo_over_a_new_axis_edit_and_does_not_rearm_an_undone_game() {
        let mut new = GameProfile {
            dpi: Some(1600.),
            auto_apply: true,
            ..Default::default()
        };
        let check = Check::pending(20., &new, &GameProfile::default(), Some(800.)).unwrap();
        new.turnscale_check = Some(check.clone());
        new.dpi_y = Some(1500.);
        assert!(!check.revert(&mut new));
        new.dpi_y = None;
        assert!(check.revert(&mut new));
        assert!(!new.auto_apply && !new.is_meaningful() && new.turnscale_skip);
        let mut profiles = crate::profiles::Profiles::default();
        profiles.set("a", "mouse", new, false);
        assert!(profiles.get("a", "mouse").is_some());
    }

    #[test]
    fn restoring_dpi_keeps_new_polling_and_the_previous_xy_pair() {
        let old = GameProfile {
            dpi: Some(800.),
            dpi_y: Some(950.),
            auto_apply: true,
            ..Default::default()
        };
        let mut new = GameProfile {
            dpi: Some(1600.),
            polling: Some(2000),
            ..old.clone()
        };
        let check = Check::pending(30., &new, &old, old.dpi).unwrap();
        new.turnscale_check = Some(check.clone());
        let mut saved: GameProfile = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
        assert!(check.revert(&mut saved));
        assert_eq!(
            saved,
            GameProfile {
                polling: Some(2000),
                ..old
            }
        );
    }
}
