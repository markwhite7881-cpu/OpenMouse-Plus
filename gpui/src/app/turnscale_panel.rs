//! Match horizontal hip-fire travel through the selected game's mouse profile.

use crate::app::widgets::ui_text;
use super::*;
use crate::hid::DpiBounds;
use crate::turnscale::{distance, match_dpi, yaw};
use crate::turnscale_import::Calibration;
use crate::turnscale_check::CheckMode;
use gpui_kit::component::input::{Input, InputEvent};
use std::sync::Arc;

mod background;
mod learning;
mod verification;
pub(super) use verification::Verification;
pub(super) use background::BackgroundMatch;
pub(super) use learning::MatchPage;

const SOURCES: [(&str, &str); 3] = [
    ("counter-strike-2", "CS2"),
    ("deadlock", "Deadlock"),
    ("valorant", "VALORANT"),
];

fn match_label(label: impl Into<SharedString>, cx: &App) -> Div {
    div().text_xs().font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground).child(ui_text(label))
}

fn match_metric(label: impl Into<SharedString>, value: String, unit: &'static str, cx: &App) -> Div {
    div().flex_1().min_w(px(118.)).flex().flex_col().gap_1()
        .px_3().py_2p5().rounded(px(8.))
        .bg(Hsla { a: 0.05, ..cx.theme().foreground })
        .child(match_label(label, cx))
        .child(
            h_flex().gap_1p5().items_baseline()
                .child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).child(value))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(ui_text(unit))),
        )
}

fn match_status(message: impl Into<SharedString>, cx: &App) -> Div {
    h_flex().w_full().items_start().gap_2().p_3().rounded(px(8.))
        .border_1().border_color(cx.theme().border)
        .bg(Hsla { a: 0.035, ..cx.theme().foreground })
        .child(Icon::new(IconName::MessageCircle).size(px(15.)).text_color(cx.theme().muted_foreground))
        .child(div().flex_1().min_w_0().text_sm().child(ui_text(message)))
}

struct Field {
    input: Entity<InputState>,
    _change: Subscription,
}

impl Field {
    fn new(value: Option<f64>, window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let text = value.map(|v| v.to_string()).unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let change = cx.subscribe(&input, |_: &mut AppView, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            input,
            _change: change,
        }
    }

    fn number(&self, cx: &App) -> Option<f64> {
        let value = self
            .input
            .read(cx)
            .value()
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()?;
        (value.is_finite() && value > 0.).then_some(value)
    }

    fn render(&self, label: &str, cx: &App) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .min_w(px(116.))
            .flex_1()
            .child(match_label(label.to_owned(), cx))
            .child(Input::new(&self.input))
    }
}

struct Reference {
    game: &'static str,
    dpi: Field,
    sensitivity: Field,
    origin: String,
}

pub(super) struct MatchEditor {
    pub(super) target: (String, String),
    advanced: bool,
    /// None selects direct physical distance.
    source: Option<usize>,
    references: Vec<Reference>,
    reference_cm: Field,
    target_sensitivity: Field,
    target_steam: Option<f64>,
    target_calibration: Option<Arc<Calibration>>,
    manual_yaw: Field,
}

struct Match {
    dpi: f64,
    requested: f64,
    achieved: f64,
}

impl Match {
    fn profile(
        &self,
        mut profile: crate::profiles::GameProfile,
        readout: &DeviceReadout,
        unlinked_axes: bool,
        gain: Option<f64>,
    ) -> crate::profiles::GameProfile {
        // Preserve explicit Y overrides. A new profile also inherits an
        // independently configured hardware Y when replacing only X.
        if readout.separate_axes && profile.dpi_y.is_none() && profile.dpi.is_none() {
            profile.dpi_y = readout.dpi_y.filter(|y| {
                unlinked_axes || readout.dpi.is_some_and(|x| (*y - x).abs() >= 0.5)
            });
        }
        profile.dpi = Some(self.dpi);
        profile.turnscale_gain = gain;
        profile.auto_apply = true;
        profile
    }
}

impl MatchEditor {
    fn reference_distance(&self, cx: &App) -> Option<f64> {
        match self.source {
            Some(i) => {
                let source = self.references.get(i)?;
                distance(
                    source.dpi.number(cx)?,
                    source.sensitivity.number(cx)?,
                    yaw(source.game)?,
                )
            }
            None => self.reference_cm.number(cx),
        }
    }

    fn target_yaw(&self, cx: &App) -> Option<f64> {
        yaw(&self.target.0)
            .or_else(|| self.target_calibration.as_ref().map(|c| c.yaw))
            .or_else(|| self.manual_yaw.number(cx))
    }

    fn preview(&self, limits: &DpiBounds, cx: &App) -> Option<Match> {
        let requested = self.reference_distance(cx)?;
        let sensitivity = self.target_sensitivity.number(cx)?;
        let yaw = self.target_yaw(cx)?;
        hardware_match(requested, sensitivity, yaw, limits)
    }
}

fn hardware_match(requested: f64, sensitivity: f64, yaw: f64, limits: &DpiBounds) -> Option<Match> {
    let (dpi, achieved) = if limits.options.is_empty() {
        match_dpi(
            requested,
            sensitivity,
            yaw,
            limits.min,
            limits.max,
            limits.step,
        )?
    } else {
        // Some Logitech sensors expose a sparse list with changing increments.
        limits
            .options
            .iter()
            .copied()
            .filter(|d| *d >= limits.min && *d <= limits.max)
            .filter_map(|d| Some((d, distance(d, sensitivity, yaw)?)))
            .min_by(|(_, a), (_, b)| (a - requested).abs().total_cmp(&(b - requested).abs()))?
    };
    Some(Match {
        dpi,
        requested,
        achieved,
    })
}

#[cfg(test)]
mod tests {
    use super::{changes_dpi_stages, distance, hardware_match, DpiBounds};

    #[test]
    fn matches_a_supported_stage_and_preserves_measured_travel_error() {
        let bounds = DpiBounds {
            min: 400.,
            max: 3200.,
            step: 50.,
            options: vec![400., 1600., 3200.],
        };
        let requested = distance(1200., 1., 0.022).unwrap();
        let matched = hardware_match(requested, 1., 0.022, &bounds).unwrap();
        assert_eq!(matched.dpi, 1600.);
        assert!((matched.achieved / requested - 0.75).abs() < 1e-10);
    }

    #[test]
    fn detects_either_axis_of_a_stage_override() {
        for id in [
            "perf.dpiStage",
            "perf.cpi.x.0",
            "perf.cpi.y.0",
            "perf.stage.y.1",
        ] {
            let mut p = crate::profiles::GameProfile::default();
            p.controls.insert(id.into(), serde_json::json!(400));
            assert!(changes_dpi_stages(&p));
        }
    }
}

pub(super) fn changes_dpi_stages(profile: &crate::profiles::GameProfile) -> bool {
    profile.controls.keys().any(|id| {
        matches!(id.as_str(), "perf.dpiStage" | "perf.stageCount")
            || [
                "perf.stage.x.",
                "perf.stage.y.",
                "perf.cpi.x.",
                "perf.cpi.y.",
            ]
            .iter()
            .any(|prefix| id.starts_with(prefix))
    })
}

fn eligibility<'a>(
    tile: &'a Tile,
    profile: Option<&crate::profiles::GameProfile>,
) -> Result<(&'a DeviceReadout, &'a DpiBounds), &'static str> {
    let TileStatus::Connected(readout) = &tile.status else {
        return Err("Connect this mouse to match its DPI.");
    };
    if !readout.settings_ready {
        return Err("Wake the mouse to read its DPI settings.");
    }
    if tile.keyboard || !tile.key.starts_with("mock:") && !readout.can_set_dpi {
        return Err("This device driver cannot write a game profile’s DPI.");
    }
    // Stage overrides run after the direct DPI write in applyGameProfile.
    if profile.is_some_and(changes_dpi_stages) {
        return Err(
            "This profile sets its own DPI stages. Use its stage controls to set the active DPI.",
        );
    }
    let limits = readout
        .controls
        .as_ref()
        .map(|c| &c.dpi)
        .filter(|d| {
            d.min.is_finite()
                && d.max.is_finite()
                && d.min > 0.
                && d.max >= d.min
                && (!d.options.is_empty() || d.step.is_finite() && d.step > 0.)
        })
        .ok_or("The driver did not report a usable DPI range.")?;
    if !readout.dpi.is_some_and(|dpi| dpi.is_finite() && dpi > 0.) {
        return Err("This mouse did not report its current DPI.");
    }
    Ok((readout, limits))
}

impl AppView {
    fn unambiguous_mouse(&self, key: &str) -> bool {
        let base = key.split_once('#').map_or(key, |(base, _)| base);
        !self.devices.tiles.iter().any(|t| !t.keyboard && t.key != key
            && crate::active_mouse::key_matches_active(&t.key, base)
            && matches!(t.status, TileStatus::Connected(_)))
    }

    fn reference_dpi(
        &self,
        id: &str,
        device: &str,
        readout: &DeviceReadout,
    ) -> (Option<f64>, &'static str) {
        let profile = self.profile_for(id, device);
        if self.profile_inflight.iter().any(|(_, d)| d == device) {
            return (None, "Waiting for the game profile switch.");
        }
        let owners: Vec<_> = self
            .profile_overrides
            .iter()
            .filter(|p| p.device == device)
            .collect();
        let live = readout.dpi.filter(|v| {
            readout.settings_ready && readout.values_verified && v.is_finite() && *v > 0.
        });
        if let [owner] = owners.as_slice() {
            if owner.game_id == id {
                return (live, "Active reference game");
            }
        }
        if profile.as_ref().is_some_and(changes_dpi_stages) {
            return (
                None,
                "Enter the active DPI stage used in the reference game.",
            );
        }
        if let Some(profile) = profile.filter(|p| p.dpi.is_some()) {
            if !profile.auto_apply {
                return (None, "This profile applies manually. Enter the DPI you used, or learn the reference in that game.");
            }
            if owners.is_empty() || !self.games.iter().any(|g| g.id == id && g.running) {
                return (
                    profile.dpi.filter(|v| v.is_finite() && *v > 0.),
                    "Automatic game profile",
                );
            }
        }
        if !owners.is_empty() {
            return (
                None,
                "Another game controls this mouse. Choose a reference or learn it in the game.",
            );
        }
        match live {
            Some(dpi) => (Some(dpi), "Desktop mouse DPI"),
            None => (None, "Enter the mouse DPI used in the reference game."),
        }
    }

    fn default_reference(
        &self,
        target: &(String, String),
        readout: &DeviceReadout,
    ) -> Option<(Option<usize>, f64)> {
        if let Some(cm) = self
            .settings
            .turnscale_reference_cm
            .filter(|v| v.is_finite() && *v > 0.)
        {
            return Some((None, cm));
        }
        let sources = self.turnscale_page.as_ref()?.sources.as_ref()?;
        SOURCES.iter().enumerate().find_map(|(i, &(id, _))| {
            if id == target.0 {
                return None;
            }
            let dpi = self.reference_dpi(id, &target.1, readout).0?;
            Some((Some(i), distance(dpi, sources.steam[i]?, yaw(id)?)?))
        })
    }

    fn open_turnscale(&mut self, advanced: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.editing_profile() else {
            return;
        };
        if let Some(editor) = self.turnscale.as_mut().filter(|e| e.target == target) {
            editor.advanced = advanced;
            cx.notify();
            return;
        }
        let Some(tile) = self
            .profile_target()
            .and_then(|i| self.devices.tiles.get(i))
        else {
            return;
        };
        let target_profile = self.profile_for(&target.0, &target.1);
        let Ok((readout, _)) = eligibility(tile, target_profile.as_ref()) else {
            return;
        };
        let Some(sources) = self
            .turnscale_page
            .as_ref()
            .and_then(|p| p.sources.as_ref())
        else {
            return;
        };
        let mut references = Vec::new();
        let mut target_steam = None;
        for (i, (id, _)) in SOURCES.into_iter().enumerate() {
            let (dpi, origin) = self.reference_dpi(id, &target.1, readout);
            let sensitivity = sources.steam[i];
            if target.0 == id {
                target_steam = sensitivity;
            }
            let mut origin = dpi
                .map(|v| format!("{origin} · {v} DPI"))
                .unwrap_or_else(|| origin.to_owned());
            if let Some(s) = sensitivity {
                origin.push_str(&crate::ui_format!(" · Steam sensitivity {s}", " · Чувствительность в Steam: {s}"));
            }
            references.push(Reference {
                game: id,
                dpi: Field::new(dpi, window, cx),
                sensitivity: Field::new(sensitivity, window, cx),
                origin,
            });
        }
        let calibration = sources.calibration.clone();
        let target_sens = target_steam.or_else(|| calibration.as_ref().map(|c| c.sens));
        let last_cm = self
            .settings
            .turnscale_reference_cm
            .filter(|cm| cm.is_finite() && *cm > 0.);
        let source = self
            .default_reference(&target, readout)
            .map(|(index, _)| index)
            .unwrap_or_else(|| SOURCES.iter().position(|(id, _)| *id != target.0));
        self.turnscale = Some(MatchEditor {
            target,
            advanced,
            source,
            references,
            reference_cm: Field::new(last_cm, window, cx),
            target_sensitivity: Field::new(target_sens, window, cx),
            target_steam,
            target_calibration: calibration,
            manual_yaw: Field::new(None, window, cx),
        });
        cx.notify();
    }

    fn save_turnscale(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.turnscale else {
            return;
        };
        let Some(target) = self.editing_profile().filter(|pair| pair == &editor.target) else {
            return;
        };
        let Some(tile) = self
            .profile_target()
            .and_then(|i| self.devices.tiles.get(i))
        else {
            return;
        };
        let profile = self.profile_for(&target.0, &target.1);
        let Ok((_, limits)) = eligibility(tile, profile.as_ref()) else {
            return;
        };
        let Some(result) = editor.preview(limits, cx) else {
            return;
        };
        self.store_match(&target, result, None, None, CheckMode::Requested, cx);
    }

    fn store_match(
        &mut self,
        target: &(String, String),
        result: Match,
        gain: Option<f64>,
        steam_sensitivity: Option<f64>,
        check_mode: CheckMode,
        cx: &mut Context<Self>,
    ) {
        let (game, device) = target;
        let profile = self.profile_for(game, device);
        let Some(tile) = self.devices.tiles.iter().find(|t| &t.key == device) else {
            return;
        };
        let Ok((readout, _)) = eligibility(tile, profile.as_ref()) else {
            return;
        };
        if !readout.values_verified {
            return;
        }
        let x = result.dpi;
        let old = profile.unwrap_or_default();
        let mut updated = result.profile(old.clone(), readout, self.devices.unlinked_axes, gain);
        updated.turnscale_skip = false;
        updated.turnscale_check = crate::turnscale_check::Check::pending(result.requested, &updated, &old, readout.dpi);
        if let Some(check) = &mut updated.turnscale_check { check.mode = check_mode; }
        let page_is_target = self.turnscale_page.as_ref().is_some_and(|page| page.is_target(target));
        if let Err(error) = self.try_edit_profile(
            game,
            device,
            |p| *p = updated,
            cx,
        ) {
            let message = crate::ui_format!("Could not save the DPI profile: {error}", "Не удалось сохранить профиль DPI: {error}", error = crate::i18n::tr(&error.to_string()));
            if page_is_target {
                self.match_notice(message, true, cx);
            } else {
                self.show_toast(message, true, cx);
            }
            return;
        }
        let reference_error = self.save_reference(result.requested, cx).err();
        if self.turnscale.as_ref().is_some_and(|editor| &editor.target == target) {
            self.turnscale = None;
        }
        let applying = gain.is_some() && self.apply_learned_profile(game, device, cx);
        let game_name = self.game_name(game);
        let mut saved = crate::ui_format!("Saved {x:.0} DPI · {:.2} cm/360°.", "Сохранено: {x:.0} DPI · {:.2} см/360°.", result.achieved);
        if let Some(sensitivity) = steam_sensitivity {
            saved.push_str(&crate::ui_format!(" Used saved Steam sensitivity {sensitivity}.", " Использована сохранённая чувствительность Steam: {sensitivity}."));
        }
        if let Some(error) = &reference_error {
            saved.push_str(&crate::ui_format!(" Could not save the default reference: {error}", " Не удалось сохранить эталон по умолчанию: {error}", error = crate::i18n::tr(&error.to_string())));
        }
        let text = if applying {
            if page_is_target {
                self.track_live_match(saved.clone());
            }
            crate::ui_format!("{saved} Applying to {game_name}.", "{saved} Применение для {game_name}.")
        } else {
            crate::ui_format!("{saved} The profile will apply on the next launch of {game_name}.", "{saved} Профиль будет применён при следующем запуске {game_name}.")
        };
        if page_is_target {
            self.match_notice(text, reference_error.is_some(), cx);
        } else {
            self.show_toast(text, reference_error.is_some(), cx);
        }
    }

    pub(super) fn render_turnscale(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_xs().text_color(muted).child(ui_text(text));
        let mut card = panel(cx).w_full().flex_none().gap_3().child(
            div().relative().w_full().min_h(px(36.)).pl(px(48.)).flex().flex_col().justify_center()
                .child(
                    div().absolute().left_0().top_0().size(px(36.)).flex().items_center().justify_center()
                        .rounded(px(9.)).bg(Hsla { a: 0.07, ..cx.theme().foreground })
                        .child(Icon::new(IconName::Gauge).size(px(20.)).text_color(muted)),
                )
                .child(div().w_full().whitespace_nowrap().text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("Match sensitivity")))
                .child(div().w_full().text_xs().text_color(muted)
                    .child(crate::i18n::text("Match the distance your mouse travels for a full turn."))),
        );
        if cfg!(windows) {
            card = self.render_background_reference(card, cx);
        }
        let Some(target) = self.editing_profile() else {
            return card.into_any_element();
        };
        let Some(tile) = self
            .profile_target()
            .and_then(|i| self.devices.tiles.get(i))
        else {
            return card.into_any_element();
        };
        let profile = self.profile_for(&target.0, &target.1);
        if cfg!(windows) { card = self.transfer_check_card(card, &target, cx); }
        let (readout, bounds) = match eligibility(tile, profile.as_ref()) {
            Ok(device) => device,
            Err(reason) => return card.child(match_status(reason, cx)).into_any_element(),
        };
        let automatic = cfg!(windows);
        if automatic {
            card = self.render_auto_match(card, &target, readout, bounds, profile.as_ref(), cx);
            if self
                .turnscale_page
                .as_ref()
                .is_some_and(|p| p.is_learning())
            {
                return card.into_any_element();
            }
        }
        let Some(editor) = self
            .turnscale
            .as_ref()
            .filter(|editor| editor.target == target)
        else {
            if automatic {
                return card.into_any_element();
            }
            return card
                .child(
                    h_flex().child(
                        Button::new("turnscale-open")
                            .compact()
                            .label(crate::i18n::text("Calculate DPI"))
                            .disabled(
                                self.turnscale_page
                                    .as_ref()
                                    .is_none_or(|p| p.sources.is_none()),
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_turnscale(true, window, cx)
                            })),
                    ),
                )
                .into_any_element();
        };
        let mut choices = segmented(cx);
        for (source, label) in SOURCES
            .iter()
            .enumerate()
            .map(|(i, (_, name))| (Some(i), *name))
            .chain(std::iter::once((None, "cm/360")))
        {
            choices = choices.child(self.chip(
                format!("turnscale-source-{label}"),
                label.to_owned(),
                editor.source == source,
                cx,
                move |this, cx| {
                    if let Some(editor) = &mut this.turnscale {
                        editor.source = source;
                    }
                    cx.notify();
                },
            ));
        }
        card = card.child(divider(cx)).child(match_label("Reference source", cx)).child(choices);
        if let Some(reference) = editor.source.and_then(|i| editor.references.get(i)) {
            card = card
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(reference.dpi.render("Reference DPI (X)", cx))
                        .child(reference.sensitivity.render("In-game sensitivity", cx)),
                )
                .child(note(reference.origin.clone()));
        } else {
            card = card.child(
                editor
                    .reference_cm
                    .render("Reference distance (cm/360°)", cx),
            );
            if let Some(cm) = self
                .settings
                .turnscale_reference_cm
                .filter(|cm| cm.is_finite() && *cm > 0.)
            {
                card = card.child(note(crate::ui_format!("Saved distance: {cm:.2} cm/360°", "Сохранённое расстояние: {cm:.2} см/360°")));
            }
        }
        if automatic && !editor.advanced {
            return card.into_any_element();
        }
        let target_label = crate::ui_format!("{} hip-fire sensitivity", "Чувствительность без прицела в {}", self.game_name(&target.0));
        card = card
            .child(divider(cx))
            .child(editor.target_sensitivity.render(&target_label, cx));
        if let Some(yaw) = yaw(&target.0) {
            let mut hint = crate::ui_format!("Default horizontal yaw · {yaw}° per count at sensitivity 1.", "Базовый коэффициент горизонтального поворота: {yaw}° на отсчёт при чувствительности 1.");
            if let Some(s) = editor.target_steam {
                hint.push_str(&crate::ui_format!(" Steam sensitivity {s}.", " Чувствительность в Steam: {s}."));
            }
            card = card.child(note(hint));
        } else if let Some(c) = &editor.target_calibration {
            card = card.child(note(crate::ui_format!(
                "From saved Turnscale measurement · linear estimate. {:.2} cm/360° at {} DPI and sensitivity {}.", "По сохранённому замеру Turnscale, линейная оценка: {:.2} см/360° при {} DPI и чувствительности {}.",
                c.cm, c.dpi, c.sens)));
        } else {
            card = card.child(editor.manual_yaw.render("Measured horizontal yaw (° per count at sensitivity 1)", cx))
                .child(note("No preset or saved measurement for this game. Use a measured coefficient for linear hip-fire input.".into()));
        }
        let preview = editor.preview(bounds, cx);
        if let Some(result) = &preview {
            let error = 100. * (result.achieved - result.requested) / result.requested;
            card = card
                .child(divider(cx))
                .child(
                    h_flex().flex_wrap().gap_2()
                        .child(match_metric("Matched setting", format!("{:.0}", result.dpi), "DPI", cx))
                        .child(match_metric("Actual travel", format!("{:.2}", result.achieved), "cm/360°", cx)),
                )
                .child(note(crate::ui_format!(
                    "Reference {:.2} cm/360° · travel error {error:+.2}%", "Эталон {:.2} см/360° · погрешность {error:+.2}%",
                    result.requested
                )));
        } else {
            card = card.child(note(
                "Enter a positive value in each field to preview the match.".into(),
            ));
        }
        card = card.child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("turnscale-save")
                        .primary()
                        .compact()
                        .label(crate::i18n::text("Save & apply on launch"))
                        .disabled(preview.is_none() || !readout.values_verified)
                        .on_click(cx.listener(|this, _, _, cx| this.save_turnscale(cx))),
                )
                .child(
                    Button::new("turnscale-close")
                        .compact()
                        .label(crate::i18n::text("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.turnscale = None;
                            cx.notify();
                        })),
                ),
        );
        if !readout.values_verified {
            card = card.child(note("The driver could not verify the current DPI for restoration. Reconnect the mouse to enable automatic switching.".into()));
        }
        let current_dpi = readout.dpi.filter(|_| readout.values_verified);
        if let (Some(dpi), Some(cm), Some(yaw)) = (
            current_dpi,
            editor.reference_distance(cx),
            editor.target_yaw(cx),
        ) {
            if let Some(sensitivity) = distance(cm, dpi, yaw) {
                let formatted = if sensitivity >= 1e-7 && sensitivity < 1e8 {
                    format!("{sensitivity:.8}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                } else {
                    sensitivity.to_string()
                };
                card = card.child(divider(cx)).child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(note(crate::ui_format!(
                            "Keep {dpi:.0} DPI · set in-game sensitivity to {formatted}", "Оставьте {dpi:.0} DPI и выставьте в игре чувствительность {formatted}"
                        )))
                        .child(
                            Button::new("turnscale-copy")
                                .ghost()
                                .compact()
                                .label(crate::i18n::text("Copy value"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        formatted.clone(),
                                    ));
                                    this.show_toast("Sensitivity copied.", false, cx);
                                })),
                        ),
                );
            }
        }
        card.into_any_element()
    }
}
