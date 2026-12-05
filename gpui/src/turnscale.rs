//! Horizontal, unzoomed rotation at standard yaw and with acceleration disabled.
//! Change the device profile's DPI to keep the target game's existing sensitivity.

/// Degrees per relative mouse count at sensitivity 1. The IDs are OpenMouse's
/// game catalog IDs. Deadlock's default effective yaw is twice that of CS2.
/// Reference: swiiftex/Source2AllSensitivityConverter, Services/GameCatalog.cs.
pub fn yaw(id: &str) -> Option<f64> {
    match id {
        "counter-strike-2" => Some(0.022),
        "deadlock" => Some(0.044),
        "valorant" => Some(0.07),
        _ => None,
    }
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

pub fn distance(dpi: f64, sens: f64, yaw: f64) -> Option<f64> {
    if ![dpi, sens, yaw].into_iter().all(positive) {
        return None;
    }
    let cm = 360.0 * 2.54 / (dpi * sens * yaw);
    positive(cm).then_some(cm)
}

/// Return the available DPI that minimizes the error in actual cm per turn.
/// OpenMouse's device controls round to a multiple of step and clamp to limits.
pub fn match_dpi(
    cm: f64,
    sens: f64,
    yaw: f64,
    min: f64,
    max: f64,
    step: f64,
) -> Option<(f64, f64)> {
    if ![min, max, step].into_iter().all(positive) || min > max {
        return None;
    }
    let ideal = distance(cm, sens, yaw)?.clamp(min, max);
    let index = ideal / step;
    let candidates = [
        (index.floor() * step).clamp(min, max),
        (index.ceil() * step).clamp(min, max),
    ];
    candidates
        .into_iter()
        .filter_map(|dpi| Some((dpi, distance(dpi, sens, yaw)?)))
        .min_by(|a, b| (a.1 - cm).abs().total_cmp(&(b.1 - cm).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_at_its_minimum_can_match_by_lowering_only_dpi() {
        let reference = distance(6400., 0.5, yaw("counter-strike-2").unwrap()).unwrap();
        let (dpi, actual) =
            match_dpi(reference, 1., yaw("deadlock").unwrap(), 100., 32000., 50.).unwrap();
        assert_eq!(dpi, 1600.);
        assert!((actual - reference).abs() < 1e-10);
    }

    #[test]
    fn reports_actual_distance_when_hardware_range_or_step_limits_the_match() {
        let reference = distance(50., 1., 0.022).unwrap();
        let (dpi, actual) = match_dpi(reference, 1., 0.022, 100., 3200., 100.).unwrap();
        assert_eq!((dpi, actual), (100., reference / 2.));
        let reference = distance(145., 1., 0.022).unwrap();
        assert_eq!(
            match_dpi(reference, 1., 0.022, 100., 3200., 100.)
                .unwrap()
                .0,
            200.
        );
    }

    #[test]
    fn no_silent_default_for_unknown_games_or_invalid_inputs() {
        assert!(yaw("bodycam").is_none());
        assert!(distance(0., 1., 0.07).is_none());
        assert!(match_dpi(40., f64::NAN, 0.07, 100., 3200., 50.).is_none());
        assert!(match_dpi(40., 1., 0.07, 100., 50., 1.).is_none());
    }
}
