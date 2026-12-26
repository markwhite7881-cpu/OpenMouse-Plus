//! A keyboard's actuation, key and lighting tabs: the board drawn from its own
//! layout, with the settings of what is selected under it. The data and every
//! change come from the selected keyboard driver.

use crate::app::widgets::ui_text;
use super::*;
use gpui_kit::component::input::{Input, InputEvent};

mod actuation;
mod lighting_preview;
mod via;
use super::widgets::panel;
use serde::Deserialize;
use serde_json::{json, Value};
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use std::collections::{BTreeMap, BTreeSet};

/// The colour painted on keys until another is picked.
const WHITE: [u8; 3] = [255, 255, 255];

/// Height of one row of keys.
const KEY_H: f32 = 44.0;

/// One actuation setting: its name in the data, on screen, and its range in mm.
const FIELDS: [(&str, &str, &str, f64, f64); 5] = [
    ("travel", "Actuation point", "How far a key goes down before it registers.", 0.1, 4.0),
    ("rtPress", "Rapid trigger: press", "How far back down it registers again.", 0.1, 2.0),
    ("rtRelease", "Rapid trigger: release", "How far up it lets go.", 0.1, 2.0),
    ("deadPress", "Top dead zone", "Travel ignored at the top.", 0.0, 3.9),
    ("deadRelease", "Bottom dead zone", "Travel ignored at the bottom.", 0.0, 3.9),
];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(super) struct Key {
    row: u8,
    col: u8,
    /// Position and width, in widths of an ordinary key.
    x: f32,
    y: f32,
    w: f32,
    h: Option<f32>,
    code: u32,
    label: String,
    /// What the key does as the board ships.
    standard: u32,
    #[serde(rename = "standardLabel")]
    standard_label: String,
    /// Millimetres, by the names in `FIELDS`.
    actuation: Option<BTreeMap<String, f64>>,
    /// The key's own backlight colour, where the keyboard has one.
    colour: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Choice {
    code: u32,
    label: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Category {
    name: String,
    keys: Vec<Choice>,
}

/// One way a key can trigger (off, quick trigger, ...), where a board has them.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct TriggerMode {
    value: u32,
    label: String,
}

/// Missing units denote millimetres. An explicit empty unit is a raw value.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Field {
    id: String,
    name: String,
    hint: String,
    min: f64,
    max: f64,
    step: Option<f64>,
    unit: Option<String>,
    reset: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct Board {
    layer: u8,
    layers: u8,
    width: f32,
    keys: Vec<Key>,
    categories: Vec<Category>,
    /// Wuque omits this field. Some Wooting firmware exposes modes only.
    #[serde(default)]
    fields: Option<Vec<Field>>,
    /// What the layers are called; "Layer N" where a board does not say.
    #[serde(default, rename = "layerNames")]
    layer_names: Vec<String>,
    /// How a key can trigger; a key's own is the "mode" among its settings.
    #[serde(default)]
    modes: Vec<TriggerMode>,
    #[serde(rename = "modeTitle")]
    mode_title: Option<String>,
    #[serde(rename = "modeHint")]
    mode_hint: Option<String>,
    #[serde(rename = "actuationReadOnly")]
    actuation_read_only: Option<String>,
    #[serde(default)]
    compose: bool,
    /// Changes are in the keyboard as soon as they are made, so nothing needs saving.
    #[serde(default)]
    stored: bool,
    #[serde(default, rename = "liveTravel")]
    live_travel: bool,
}

impl Board {
    fn fields(&self) -> Vec<Field> {
        if let Some(fields) = &self.fields {
            return fields.clone();
        }
        FIELDS
            .iter()
            .map(|&(id, name, hint, min, max)| Field {
                id: id.into(), name: name.into(), hint: hint.into(), min, max, step: None, unit: None, reset: None,
            })
            .collect()
    }
}

/// One backlight effect a keyboard offers, with the settings it responds to.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct Effect {
    value: u32,
    name: String,
    speed: bool,
    colour: bool,
    /// What the keyboard's two directions are called, when it has them.
    #[serde(default)]
    directions: Option<[String; 2]>,
}

/// The backlight. Wuque Studio boards choose a colour from a palette and name
/// their effects by number; MCHOSE boards list their effects (`effects`) and
/// take any colour (`rgb`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub(super) struct Lights {
    on: bool,
    effect: u32,
    brightness: u32,
    #[serde(rename = "brightnessMax")]
    brightness_max: u32,
    #[serde(rename = "brightnessMin")]
    brightness_min: u32,
    #[serde(rename = "brightnessStep")]
    brightness_step: u32,
    #[serde(rename = "speedMin")]
    speed_min: u32,
    speed: u32,
    colour: u32,
    palette: Vec<[u8; 3]>,
    effects: Vec<Effect>,
    #[serde(rename = "speedMax")]
    speed_max: u32,
    direction: u32,
    /// Cycle through colours instead of using `rgb`.
    rainbow: bool,
    rgb: Option<[u8; 3]>,
    #[serde(rename = "multiColour")]
    multi_colour: bool,
    #[serde(rename = "saveColours")]
    save_colours: bool,
}

impl Default for Lights {
    fn default() -> Self {
        Lights {
            on: true,
            effect: 0,
            brightness: 0,
            brightness_max: 100,
            brightness_min: 0,
            brightness_step: 10,
            speed_min: 0,
            speed: 0,
            colour: 0,
            palette: Vec::new(),
            effects: Vec::new(),
            speed_max: 100,
            direction: 0,
            rainbow: false,
            rgb: None,
            multi_colour: true,
            save_colours: false,
        }
    }
}

#[derive(Deserialize)]
struct TravelSample {
    row: u8,
    col: u8,
    mm: f32,
    adc: u16,
}

#[derive(Default)]
pub(super) struct KeyboardPanel {
    board: Option<Board>,
    lights: Option<Lights>,
    /// Selected keys, by matrix row and column.
    selected: BTreeSet<(u8, u8)>,
    live_key: Option<(u8, u8)>,
    live_session: u64,
    live_sample: Option<TravelSample>,
    live_peak: f32,
    live_error: Option<String>,
    /// Actuation values chosen but not yet written.
    draft: BTreeMap<String, f64>,
    sliders: BTreeMap<String, (Entity<SliderState>, Subscription)>,
    assignment_search: Option<(Entity<InputState>, Subscription)>,
    via: via::Editor,
    preview_started: Option<std::time::Instant>,
    choosing_effect: bool,
    lighting_presses: BTreeMap<(u8, u8), std::time::Instant>,
    matrix_sampler: Option<(u32, Task<()>)>,
    matrix_unavailable: bool,
    writing_lights: Option<Lights>,
    /// The group of assignable keys on show.
    category: usize,
    busy: bool,
    error: Option<String>,
    /// Counts openings, so a late answer for another page is dropped.
    round: u64,
    /// The colour picker of a keyboard that takes any colour.
    colour: Option<(Entity<ColorPickerState>, Subscription)>,
    /// Every key's own colour, for keyboards that colour keys one by one.
    colours: Option<Board>,
    /// The colour the next "paint" puts on keys (white until one is picked),
    /// and the picker that chooses it.
    paint: Option<[u8; 3]>,
    paint_picker: Option<(Entity<ColorPickerState>, Subscription)>,
    pending_rgb: Option<[u8; 3]>,
}

impl KeyboardPanel {
    #[cfg(all(test, windows))]
    pub(super) fn set_layout_fixture(&mut self) {
        self.board = Some(serde_json::from_value(json!({
            "layer":0, "layers":3, "width":3,
            "keys":[{"row":0,"col":0,"x":0,"y":0,"w":1,"label":"A","standardLabel":"A",
                     "actuation":{"travel":1.5}}, {"col":1,"x":1,"w":1,"label":"S"}, {"col":2,"x":2,"w":1,"label":"D"}],
            "categories":[{"name":"Navigation","keys":[{"code":41,"label":"Escape"}]}],
            "layerNames":["Standard","Function","Multimedia"], "stored":true
        })).unwrap());
        self.lights = Some(Lights { palette: vec![[255, 255, 255]; 8], ..Default::default() });
        self.selected.insert((0,0));
    }

    fn stop_live(&mut self) {
        self.preview_started = None;
        self.live_key = None;
        self.live_session = self.live_session.wrapping_add(1);
        self.live_sample = None;
        self.live_peak = 0.0;
        self.live_error = None;
    }

    pub(super) fn reset(&mut self) {
        *self = KeyboardPanel { round: self.round + 1, ..Default::default() };
    }

    pub(super) fn drop_board(&mut self) {
        self.stop_live();
        self.board = None;
        self.via = via::Editor::default();
        self.sliders.clear();
        self.writing_lights = None;
        self.busy = false;
        self.round += 1;
    }

    pub(super) fn forget_device_data(&mut self) {
        self.drop_board();
        self.lights = None;
        self.lighting_presses.clear();
        self.matrix_sampler = None;
        self.matrix_unavailable = false;
        self.choosing_effect = false;
        self.colours = None;
        self.colour = None;
        self.pending_rgb = None;
    }

    pub(super) fn clear_selection(&mut self) {
        self.stop_live();
        self.selected.clear();
        self.draft.clear();
        self.sliders.clear();
        self.via.clear_assignment();
        self.error = None;
    }

    /// The value the selected keys share for a setting; none if they differ.
    fn shared(&self, field: &str) -> Option<f64> {
        let board = self.board.as_ref()?;
        let mut values = board
            .keys
            .iter()
            .filter(|k| self.selected.contains(&(k.row, k.col)))
            .map(|k| k.actuation.as_ref().and_then(|a| a.get(field)).copied());
        let first = values.next()??;
        values.all(|v| v.is_some_and(|v| (v - first).abs() < 0.0005)).then_some(first)
    }
}

/// An 8-bit colour as the picker holds it.
fn rgb_hsla([r, g, b]: [u8; 3]) -> Hsla {
    Hsla::from(Rgba { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a: 1.0 })
}

/// A picked colour in 8-bit channels.
fn hsla_rgb(colour: Hsla) -> [u8; 3] {
    let rgb = Rgba::from(colour);
    let part = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    [part(rgb.r), part(rgb.g), part(rgb.b)]
}

impl AppView {
    /// Runs one keyboard operation for the open page and hands its answer to
    /// `apply`. One at a time.
    fn keyboard_run(
        &mut self,
        op: &'static str,
        args: Value,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, Value, &mut Context<Self>) -> Result<(), String> + 'static,
    ) {
        let Some(key) = self.devices.open.clone() else { return };
        if self.keyboard.busy {
            return;
        }
        self.keyboard.busy = true;
        self.keyboard.error = None;
        let round = self.keyboard.round;
        let service = self.hid_service();
        cx.notify();
        cx.spawn(async move |view, cx| {
            let answer = service.keyboard(&key, op, args).await;
            let _ = view.update(cx, |v: &mut Self, cx| {
                if v.keyboard.round != round {
                    return;
                }
                v.keyboard.busy = false;
                v.keyboard.writing_lights = None;
                let result = match answer {
                    Ok(Ok(value)) => apply(v, value, cx),
                    Ok(Err(error)) => Err(error),
                    Err(_) => Err("device runtime stopped".to_string()),
                };
                if let Err(error) = result {
                    if op == "setActuation" {
                        if let Some(layer) = v.keyboard.board.as_ref().map(|b| b.layer) {
                            v.load_layer(layer, cx);
                        }
                    }
                    v.keyboard.error = Some(error);
                }
                if let Some(rgb) = v.keyboard.pending_rgb.take() {
                    if v.keyboard.lights.as_ref().and_then(|l| l.rgb) != Some(rgb) {
                        v.send_rgb(rgb, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads what a tab shows, unless it is already here.
    pub(super) fn load_keyboard_tab(&mut self, tab: DeviceTab, cx: &mut Context<Self>) {
        if tab == DeviceTab::Actuation && self.keyboard.selected.is_empty() {
            if let Some(key) = self.keyboard.board.as_ref().and_then(KeyboardPanel::initial_key) {
                self.keyboard.selected.insert(key);
            }
        }
        if tab == DeviceTab::Lighting {
            match &self.keyboard.lights {
                None => self.keyboard_run("lighting", json!({}), cx, |v, value, cx| {
                    let lights: Lights = serde_json::from_value(value).map_err(|e| e.to_string())?;
                    // A keyboard that lists its effects can also colour keys one by one.
                    let per_key = !lights.effects.is_empty();
                    v.keyboard.lights = Some(lights);
                    if per_key {
                        v.load_key_colours(cx);
                    }
                    Ok(())
                }),
                Some(lights) if !lights.effects.is_empty() && self.keyboard.colours.is_none() => self.load_key_colours(cx),
                Some(_) => {}
            }
        } else if self.keyboard.board.as_ref().is_none_or(|b| tab == DeviceTab::Actuation && b.layer != 0) {
            self.load_layer(0, cx);
        }
    }

    fn load_key_colours(&mut self, cx: &mut Context<Self>) {
        self.keyboard_run("keyColours", json!({}), cx, |v, value, _| {
            v.keyboard.colours = Some(serde_json::from_value(value).map_err(|e| e.to_string())?);
            Ok(())
        });
    }

    /// Puts the chosen colour on the selected keys (or on every key).
    fn paint_keys(&mut self, all: bool, cx: &mut Context<Self>) {
        let Some(board) = &self.keyboard.colours else { return };
        let slots: Vec<u8> = board
            .keys
            .iter()
            .filter(|k| all || self.keyboard.selected.contains(&(k.row, k.col)))
            .map(|k| k.col)
            .collect();
        if slots.is_empty() {
            return;
        }
        let args = json!({ "keys": slots, "rgb": self.keyboard.paint.unwrap_or(WHITE) });
        self.keyboard_run("setKeyColours", args, cx, |v, value, cx| {
            #[derive(Deserialize)]
            struct Painted {
                col: u8,
                colour: [u8; 3],
            }
            #[derive(Deserialize)]
            struct Done {
                keys: Vec<Painted>,
                lights: Lights,
            }
            let done: Done = serde_json::from_value(value).map_err(|e| e.to_string())?;
            let count = done.keys.len();
            if let Some(board) = &mut v.keyboard.colours {
                for painted in done.keys {
                    if let Some(key) = board.keys.iter_mut().find(|k| k.col == painted.col) {
                        key.colour = Some(painted.colour);
                    }
                }
            }
            v.keyboard.lights = Some(done.lights);
            v.show_toast(if crate::i18n::russian() { format!("Окрашено клавиш: {count}.") } else { format!("Coloured {count} {}.", if count == 1 { "key" } else { "keys" }) }, false, cx);
            Ok(())
        });
    }

    fn load_layer(&mut self, layer: u8, cx: &mut Context<Self>) {
        if self.is_via_keyboard() {
            self.keyboard.via.saved = self.devices.open.as_deref().is_some_and(crate::hid::has_saved_via_definition);
        }
        self.keyboard_run("keys", json!({ "layer": layer }), cx, |v, value, _| {
            let board: Board = serde_json::from_value(value).map_err(|e| e.to_string())?;
            v.keyboard.via.clear_assignment();
            if v.keyboard.category >= board.categories.len() {
                v.keyboard.category = 0;
            }
            if v.keyboard.board.is_none() && v.keyboard.selected.is_empty() && v.devices.tab == DeviceTab::Actuation {
                if let Some(key) = KeyboardPanel::initial_key(&board) { v.keyboard.selected.insert(key); }
            }
            v.keyboard.board = Some(board);
            Ok(())
        });
    }

    fn apply_actuation(&mut self, cx: &mut Context<Self>) {
        if self.keyboard.draft.is_empty() || self.keyboard.selected.is_empty()
            || self.keyboard.board.as_ref().is_none_or(|board| board.actuation_read_only.is_some())
        {
            return;
        }
        let keys: Vec<[u8; 2]> = self.keyboard.selected.iter().map(|&(r, c)| [r, c]).collect();
        let args = json!({ "keys": keys, "patch": self.keyboard.draft });
        self.keyboard_run("setActuation", args, cx, |v, value, cx| {
            #[derive(Deserialize)]
            struct Done {
                row: u8,
                col: u8,
                actuation: BTreeMap<String, f64>,
            }
            let done: Vec<Done> = serde_json::from_value(value).map_err(|e| e.to_string())?;
            let count = done.len();
            if let Some(board) = &mut v.keyboard.board {
                for change in done {
                    if let Some(key) = board.keys.iter_mut().find(|k| (k.row, k.col) == (change.row, change.col)) {
                        key.actuation = Some(change.actuation);
                    }
                }
            }
            v.keyboard.draft.clear();
            v.show_toast(if crate::i18n::russian() { format!("Изменено клавиш: {count}.") } else { format!("Changed {count} {}.", if count == 1 { "key" } else { "keys" }) }, false, cx);
            Ok(())
        });
    }

    fn assign_key(&mut self, row: u8, col: u8, code: u32, cx: &mut Context<Self>) {
        self.send_key(row, col, json!({ "code": code }), cx);
    }

    pub(super) fn confirm_keyboard_key(&mut self, device: &str, layer: u8, row: u8, col: u8, code: u32, cx: &mut Context<Self>) {
        if self.devices.open.as_deref() != Some(device) || self.devices.tab != DeviceTab::Keys
            || !self.keyboard.board.as_ref().is_some_and(|b| b.layer == layer)
            || !self.keyboard.selected.contains(&(row, col))
        {
            self.show_toast("That device is no longer open. Nothing was changed.", true, cx);
            return;
        }
        self.send_key(row, col, json!({ "code": code, "confirmed": true }), cx);
    }

    fn send_key(&mut self, row: u8, col: u8, mut args: Value, cx: &mut Context<Self>) {
        let Some(layer) = self.keyboard.board.as_ref().map(|b| b.layer) else { return };
        let code = args.get("code").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
        args["layer"] = json!(layer);
        args["row"] = json!(row);
        args["col"] = json!(col);
        self.keyboard_run("setKey", args, cx, move |v, value, cx| {
            if let (Some(code), Some(warnings)) = (code, value.get("warnings")) {
                let warnings: Vec<String> = serde_json::from_value(warnings.clone()).map_err(|e| e.to_string())?;
                v.ask_before_key(layer, row, col, code, warnings, cx);
                return Ok(());
            }
            let done: Choice = serde_json::from_value(value).map_err(|e| e.to_string())?;
            let key = v.keyboard.board.as_mut().and_then(|b| b.keys.iter_mut().find(|k| (k.row, k.col) == (row, col)));
            if let Some(key) = key {
                key.code = done.code;
                key.label = done.label;
            }
            v.keyboard.via.clear_assignment();
            Ok(())
        });
    }

    fn send_rgb(&mut self, rgb: [u8; 3], cx: &mut Context<Self>) {
        self.set_lights(|l| l.rgb = Some(rgb), cx);
    }

    fn set_lights(&mut self, change: impl FnOnce(&mut Lights), cx: &mut Context<Self>) {
        let Some(mut wanted) = self.keyboard.lights.clone() else { return };
        if self.keyboard.busy || self.devices.open.is_none() { return; }
        change(&mut wanted);
        self.keyboard.writing_lights = Some(wanted.clone());
        let args = json!({
            "on": wanted.on, "effect": wanted.effect, "brightness": wanted.brightness,
            "speed": wanted.speed, "colour": wanted.colour,
            "direction": wanted.direction, "rainbow": wanted.rainbow, "rgb": wanted.rgb,
        });
        self.keyboard_run("setLighting", args, cx, |v, value, _| {
            v.keyboard.lights = Some(serde_json::from_value(value).map_err(|e| e.to_string())?);
            Ok(())
        });
    }

    fn save_button(&self, scope: &'static str, cx: &mut Context<Self>) -> Div {
        let no_save = match self.devices.tiles.get(self.devices.selected).map(|t| &t.status) {
            Some(TileStatus::Connected(r)) => r.keyboard.no_save,
            _ => false,
        };
        if no_save {
            return div().text_xs().text_color(cx.theme().muted_foreground).child(crate::i18n::text("Changes are saved on the keyboard at once."));
        }
        h_flex()
            .flex_wrap()
            .gap_x_3()
            .gap_y_1()
            .items_center()
            .child(
                Button::new(SharedString::from(format!("kb-save-{scope}")))
                    .compact()
                    .label(crate::i18n::text("Save to keyboard"))
                    .disabled(self.keyboard.busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.keyboard_run("save", json!({ "scope": scope }), cx, |v, _, cx| {
                            v.show_toast("Saved to the keyboard.", false, cx);
                            Ok(())
                        })
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .flex_basis(rems(12.))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(crate::i18n::text("Changes work at once. Saving keeps them after the keyboard is unplugged.")),
            )
    }

    /// The keys where the board puts them. `caption` is the small second line.
    fn key_grid(
        &self,
        board: &Board,
        caption: impl Fn(&Key) -> Option<String>,
        marked: impl Fn(&Key) -> bool,
        cx: &mut Context<Self>,
        on_click: fn(&mut Self, u8, u8, bool, &mut Context<Self>),
    ) -> Div {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().primary;
        let bottom = board.keys.iter().map(|k| k.y + k.h.unwrap_or(1.0)).fold(0.0, f32::max);
        let mut grid = div().relative().w_full().h(px(bottom.ceil() * KEY_H));
        let preview = self.mad60_lighting();
        if preview {
            if let Some(lights) = self.keyboard.writing_lights.as_ref().or(self.keyboard.lights.as_ref()) {
                let mut shown = lights.clone();
                if let Some(rgb) = self.keyboard.pending_rgb { shown.rgb = Some(rgb); }
                grid = grid.child(lighting_preview::layer(board, &shown, &self.keyboard.lighting_presses));
            }
        }
        for key in &board.keys {
            let paint = key.colour.filter(|c| !preview && *c != [0, 0, 0]);
            let (row, col) = (key.row, key.col);
            let selected = self.keyboard.selected.contains(&(row, col));
            let face = div()
                .id(SharedString::from(format!("key-{row}-{col}")))
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded_md()
                .border_1()
                .border_color(if selected { accent } else { Hsla { a: 0.11, ..fg } })
                .when(selected && key.colour.is_some(), |face| face.border_2())
                .bg(match paint {
                    Some(c) => rgb_hsla(c),
                    None if preview => Hsla { a: 0.04, ..fg },
                    None if selected => Hsla { a: 0.22, ..accent },
                    None => Hsla { a: 0.07, ..fg },
                })
                .cursor_pointer()
                .when(!selected && key.colour.is_none(), |face| face.hover(move |face| face.bg(Hsla { a: 0.13, ..fg })))
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(match paint {
                            // Dark letters on a light key, light letters on a dark one.
                            Some([r, g, b]) => if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 140_000 { gpui::black() } else { gpui::white() },
                            None if marked(key) => accent,
                            None => fg,
                        })
                        .child(if key.label == key.standard_label { key.label.clone() } else { crate::i18n::tr(&key.label) }),
                )
                .children(caption(key).map(|text| div().text_size(px(9.)).text_color(muted).child(ui_text(text))))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if !this.keyboard.busy { on_click(this, row, col, window.modifiers().control, cx); }
                }));
            grid = grid.child(
                div()
                    .absolute()
                    .left(relative(key.x / board.width))
                    .w(relative(key.w / board.width))
                    .top(px(key.y * KEY_H))
                    .h(px(key.h.unwrap_or(1.0) * KEY_H))
                    .p_0p5()
                    .child(face),
            );
        }
        grid
    }

    pub(super) fn render_keyboard(&self, tab: DeviceTab, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut col = div().flex().flex_col().gap_3().flex_1().min_w_0().max_w(px(900.));
        let lighting = tab == DeviceTab::Lighting;
        let ready = if lighting { self.keyboard.lights.is_some() } else { self.keyboard.board.is_some() };
        if !ready {
            col = col.child(self.motion.row(div().text_sm().text_color(muted).child(ui_text(if self.keyboard.busy {
                "Reading the keyboard…"
            } else {
                "The keyboard has not been read yet."
            }))));
            if !self.keyboard.busy {
                col = col.child(self.motion.row(h_flex().child(Button::new("kb-retry").compact().label(crate::i18n::text("Read again")).on_click(
                    cx.listener(|this, _, _, cx| {
                        let tab = this.devices.tab;
                        this.load_keyboard_tab(tab, cx);
                    }),
                ))));
            }
        } else if lighting {
            col = col.children(self.keyboard.lights.as_ref().map(|lights| self.motion.row(self.render_key_lights(lights, cx))));
        } else if let Some(board) = &self.keyboard.board {
            col = if tab == DeviceTab::Keys {
                col.children(self.render_key_assignments(board, cx).into_iter().map(|r| self.motion.row(r)))
            } else {
                col.children(self.render_actuation(board, cx).into_iter().map(|r| self.motion.row(r)))
            };
        }
        if ready && self.keyboard.busy {
            col = col.child(self.motion.row(div().text_sm().text_color(muted).child(crate::i18n::text("Working…"))));
        }
        if let Some(error) = &self.keyboard.error {
            col = col.child(self.motion.row(div().text_sm().text_color(cx.theme().danger).child(ui_text(error.clone()))));
        }
        if tab == DeviceTab::Keys && self.is_via_keyboard() {
            col = col.child(self.motion.row(self.via_layout_panel(cx)));
        }
        col.into_any_element()
    }

    fn start_key_travel(&mut self, row: u8, col: u8, cx: &mut Context<Self>) {
        let Some(device) = self.devices.open.clone() else { return };
        self.keyboard.stop_live();
        self.keyboard.live_key = Some((row, col));
        let session = self.keyboard.live_session;
        let round = self.keyboard.round;
        let service = self.hid_service();
        cx.notify();
        cx.spawn(async move |view, cx| {
            loop {
                let ready = view.update(cx, |v: &mut Self, cx| {
                    if v.keyboard.round != round || v.keyboard.live_session != session { return None; }
                    if v.page != Page::Overview || v.devices.tab != DeviceTab::Actuation
                        || v.devices.open.as_ref() != Some(&device) || !crate::activity::ACTIVITY.is_active()
                    {
                        v.keyboard.stop_live();
                        cx.notify();
                        return None;
                    }
                    Some(!v.keyboard.busy && v.devices.writing.is_none())
                });
                match ready {
                    Ok(Some(true)) => {
                        let reply = service.keyboard(&device, "travel", json!({ "row": row, "col": col })).await;
                        let keep = view.update(cx, |v: &mut Self, cx| {
                            if v.keyboard.round != round || v.keyboard.live_session != session { return false; }
                            let sample = reply.map_err(|_| "Device runtime stopped".to_string())
                                .and_then(|r| r)
                                .and_then(|value| serde_json::from_value::<TravelSample>(value).map_err(|e| e.to_string()));
                            match sample {
                                Ok(s) if (s.row, s.col) == (row, col) => {
                                    v.keyboard.live_peak = v.keyboard.live_peak.max(s.mm);
                                    v.keyboard.live_sample = Some(s);
                                }
                                other => {
                                    v.keyboard.stop_live();
                                    v.keyboard.live_error = Some(other.err().unwrap_or_else(|| "The keyboard reported a different switch.".into()));
                                }
                            }
                            cx.notify();
                            v.keyboard.live_key.is_some()
                        });
                        if !matches!(keep, Ok(true)) { break; }
                    }
                    Ok(Some(false)) => {}
                    _ => break,
                }
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            }
        }).detach();
    }

    fn key_travel_meter(&self, board: &Board, row: u8, col: u8, cx: &mut Context<Self>) -> Div {
        let active = self.keyboard.live_key == Some((row, col));
        let key = board.keys.iter().find(|k| (k.row, k.col) == (row, col));
        let name = key.map(|k| k.standard_label.as_str()).unwrap_or("");
        let sample = self.keyboard.live_sample.as_ref();
        let mut meter = div().flex().flex_col().gap_2().child(
            h_flex().justify_between().items_center()
                .child(div().text_sm().child(crate::ui_format!("Live travel · {name}", "Текущий ход · {name}")))
                .child(Button::new("mad60-live-travel").compact().ghost()
                    .label(ui_text(if active { "Stop" } else { "Measure" }))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if active { v.keyboard.stop_live(); cx.notify(); }
                        else { v.start_key_travel(row, col, cx); }
                    }))),
        );
        if let Some(s) = sample {
            meter = meter.child(div().h(px(6.)).w_full().rounded_sm().bg(cx.theme().muted)
                .child(div().h_full().w(relative((s.mm / 3.5).clamp(0.0, 1.0))).bg(cx.theme().primary)))
                .child(div().text_xs().text_color(cx.theme().muted_foreground)
                    .child(crate::ui_format!("{:.2} mm · Peak {:.2} mm · Sensor {}", "{:.2} мм · Макс. {:.2} мм · Датчик {}", s.mm, self.keyboard.live_peak, s.adc)));
        }
        if let Some(err) = &self.keyboard.live_error {
            meter = meter.child(div().text_xs().text_color(cx.theme().muted_foreground).child(ui_text(err.clone())));
        }
        meter
    }

    fn render_key_assignments(&self, board: &Board, cx: &mut Context<Self>) -> Vec<Div> {
        let muted = cx.theme().muted_foreground;
        let mut layers = segmented(cx).flex_wrap();
        for layer in 0..board.layers {
            layers = layers.child(self.chip(
                format!("kb-layer-{layer}"),
                board.layer_names.get(layer as usize).cloned().unwrap_or_else(|| crate::ui_format!("Layer {}", "Слой {}", layer + 1)),
                board.layer == layer,
                cx,
                move |this, cx| this.load_layer(layer, cx),
            ));
        }
        let grid = self.key_grid(
            board,
            |_| None,
            |key| key.code != key.standard,
            cx,
            |this, row, col, _, cx| {
                this.keyboard.via.clear_assignment();
                this.keyboard.selected = BTreeSet::from([(row, col)]);
                cx.notify();
            },
        );
        let keys = panel(cx)
            .child(
                h_flex()
                    .flex_wrap().gap_2()
                    .justify_between()
                    .items_center()
                    .child(super::device_overview::card_title("Key assignments", cx))
                    .child(layers),
            )
            .child(grid)
            .child(div().text_xs().text_color(muted).child(crate::i18n::text("Click a key to change it. Changed keys are in the accent colour.")));

        // The picker needs exactly one key.
        let picked = (self.keyboard.selected.len() == 1)
            .then(|| board.keys.iter().find(|k| self.keyboard.selected.contains(&(k.row, k.col))))
            .flatten();
        let save = |this: &Self, cx: &mut Context<Self>| (!board.stored).then(|| this.save_button("layout", cx));
        let Some(key) = picked else { return std::iter::once(keys).chain(save(self, cx)).collect() };
        let (row, col, standard, now) = (key.row, key.col, key.standard, key.code);
        let mut groups = segmented(cx).flex_wrap();
        for (i, category) in board.categories.iter().enumerate() {
            groups = groups.child(self.chip(
                format!("kb-category-{i}"),
                category.name.clone(),
                self.keyboard.category == i,
                cx,
                move |this, cx| {
                    this.keyboard.category = i;
                    cx.notify();
                },
            ));
        }
        let mut choices = h_flex().flex_wrap().gap_1();
        let query = self.keyboard.assignment_search.as_ref()
            .map(|(input, _)| input.read(cx).value().trim().to_lowercase()).unwrap_or_default();
        let mut seen = BTreeSet::new();
        for choice in board.categories.iter().enumerate()
            .filter(|(i, _)| !query.is_empty() || *i == self.keyboard.category)
            .flat_map(|(_, category)| &category.keys)
            .filter(|choice| query.is_empty() || choice.label.to_lowercase().contains(&query)
                || crate::i18n::tr(&choice.label).to_lowercase().contains(&query))
            .filter(|choice| seen.insert(choice.code))
        {
            let code = choice.code;
            choices = choices.child(
                self.chip(format!("kb-code-{code}"), choice.label.clone(), code == now, cx, move |this, cx| {
                    this.assign_choice(row, col, code, cx)
                })
                .bg(Hsla { a: if code == now { 0.22 } else { 0.06 }, ..if code == now { cx.theme().primary } else { cx.theme().foreground } }),
            );
        }
        let picker = panel(cx)
            .child(
                h_flex()
                    .flex_wrap().gap_2()
                    .justify_between()
                    .items_center()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(ui_text(if key.standard_label.is_empty() {
                        crate::ui_format!("Types {}", "Вводит {}", key.label)
                    } else {
                        crate::ui_format!("{} key · types {}", "Клавиша {} · вводит {}", key.standard_label, key.label)
                    })))
                    .when(!key.standard_label.is_empty(), |header| header.child(
                        Button::new("kb-default")
                            .compact()
                            .ghost()
                            .label(crate::i18n::text("Use default"))
                            .disabled(now == standard || self.keyboard.busy)
                            .on_click(cx.listener(move |this, _, _, cx| this.assign_key(row, col, standard, cx))),
                    )),
            )
            .when(board.compose, |picker| picker.child(self.via_assignment(board, cx)))
            .children(self.keyboard.assignment_search.as_ref().map(|(input, _)| Input::new(input)
                .cleanable(true).prefix(Icon::new(IconName::Search).size(px(15.)).text_color(muted))))
            .when(query.is_empty(), |row| row.child(groups))
            .when(!query.is_empty() && seen.is_empty(), |row| row.child(
                div().text_sm().text_color(muted).child(crate::i18n::text("No matching assignments"))))
            .child(choices);
        [keys, picker].into_iter().chain(save(self, cx)).collect()
    }

    /// − value + for one of the backlight's numbers.
    fn light_stepper(&self, id: &'static str, now: u32, step: u32, bounds: (u32, u32), set: fn(&mut Lights, u32), cx: &mut Context<Self>) -> Div {
        let fg = cx.theme().foreground;
        let nudge = |label: &'static str, to: u32, cx: &mut Context<Self>| {
            self.chip(format!("kb-{id}-{label}"), label.to_string(), false, cx, move |this, cx| {
                if to != now {
                    this.set_lights(|l| set(l, to), cx)
                }
            })
        };
        segmented(cx)
            .items_center()
            .child(nudge("−", now.saturating_sub(step).max(bounds.0), cx))
            .child(div().min_w(px(56.)).text_center().text_sm().text_color(fg).child(ui_text(now.to_string())))
            .child(nudge("+", now.saturating_add(step).min(bounds.1), cx))
    }

    /// Makes the colour picker of a keyboard that takes any colour. It needs
    /// the window, so this runs before drawing.
    pub(super) fn ensure_keyboard_colour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rgb = match &self.keyboard.lights {
            Some(Lights { rgb: Some(rgb), .. }) if self.devices.tab == DeviceTab::Lighting => *rgb,
            _ => {
                self.keyboard.colour = None;
                return;
            }
        };
        if self.keyboard.colour.is_some() {
            return;
        }
        let start = rgb_hsla(rgb);
        let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(start));
        let changed = cx.subscribe(&state, |this: &mut Self, _, event: &ColorPickerEvent, cx| {
            let ColorPickerEvent::Change(Some(colour)) = event else { return };
            let rgb = hsla_rgb(*colour);
            if this.keyboard.busy {
                this.keyboard.pending_rgb = Some(rgb);
                cx.notify();
            } else if this.keyboard.lights.as_ref().and_then(|l| l.rgb) != Some(rgb) {
                this.set_lights(|l| l.rgb = Some(rgb), cx);
            }
        });
        self.keyboard.colour = Some((state, changed));
    }

    /// The picker for the colour put on single keys, made once per page.
    pub(super) fn ensure_key_paint_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.devices.tab == DeviceTab::Lighting && self.keyboard.colours.is_some();
        if !wanted {
            self.keyboard.paint_picker = None;
            return;
        }
        if self.keyboard.paint_picker.is_some() {
            return;
        }
        let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(rgb_hsla(self.keyboard.paint.unwrap_or(WHITE))));
        let changed = cx.subscribe(&state, |this: &mut Self, _, event: &ColorPickerEvent, cx| {
            if let ColorPickerEvent::Change(Some(colour)) = event {
                this.keyboard.paint = Some(hsla_rgb(*colour));
                cx.notify();
            }
        });
        self.keyboard.paint_picker = Some((state, changed));
    }

    /// The backlight of a keyboard that lists its effects and takes any colour.
    fn render_mchose_lights(&self, lights: &Lights, cx: &mut Context<Self>) -> Div {
        let fg = cx.theme().foreground;
        let row = |name: &'static str, control: Div| {
            h_flex().justify_between().items_center().gap_4().child(div().text_sm().text_color(fg).child(ui_text(name))).child(control)
        };
        let current = lights.effects.iter().find(|e| e.value == lights.effect);
        let power = Switch::new("kb-light-power").checked(lights.on).disabled(self.keyboard.busy)
            .on_change(cx.listener(|app, on: &bool, _, cx| {
                let on = *on;
                app.set_lights(|lights| lights.on = on, cx);
            }));
        let label = current.map(|effect| crate::i18n::tr(&effect.name))
            .unwrap_or_else(|| format!("{}", lights.effect));
        let effect_picker = Button::new("kb-effect-picker").compact().label(label)
            .icon(IconName::ChevronDown)
            .on_click(cx.listener(|app, _, _, cx| {
                app.keyboard.choosing_effect = !app.keyboard.choosing_effect;
                cx.notify();
            }));
        let mut effects = segmented(cx).flex_wrap();
        for effect in &lights.effects {
            let value = effect.value;
            effects = effects.child(self.chip(
                format!("kb-effect-{value}"),
                effect.name.clone(),
                lights.on && lights.effect == value,
                cx,
                // Picking an effect also switches the backlight on.
                move |this, cx| {
                    if !this.keyboard.busy {
                        this.keyboard.choosing_effect = false;
                        this.set_lights(|l| (l.effect, l.on) = (value, true), cx);
                    }
                },
            ));
        }
        let preview = self.mad60_lighting();
        let mut card = panel(cx)
            .child(h_flex().justify_between().child(super::device_overview::card_title("Lighting", cx)).child(power))
            .when(preview, |card| {
                let mut card = card;
                if let Some(board) = &self.keyboard.colours {
                    card = card.child(self.paint_grid(board, cx));
                    if lights.on && lighting_preview::reactive(lights.effect) {
                        card = card.child(div().text_xs().text_color(cx.theme().muted_foreground)
                            .child(ui_text(if self.keyboard.matrix_unavailable { "Waiting for the keyboard. You can still click a key on the layout." } else { "Press a key on your MAD60 HE or click it on the layout." })));
                    } else if lights.on && !lighting_preview::known(lights.effect) {
                        card = card.child(div().text_xs().text_color(cx.theme().muted_foreground)
                            .child(ui_text("Preview unavailable for this firmware effect.")));
                    }
                }
                card
            })
            .child(super::device_page::divider(cx))
            .child(row("Effect", div().child(effect_picker)))
            .when(self.keyboard.choosing_effect, |card| card.child(effects))
            .child(super::device_page::divider(cx))
            .child(row("Brightness", self.light_stepper("brightness", lights.brightness, lights.brightness_step, (lights.brightness_min, lights.brightness_max), |l, v| l.brightness = v, cx)));
        if current.is_some_and(|e| e.speed) {
            card = card
                .child(super::device_page::divider(cx))
                .child(row("Speed", self.light_stepper("speed", lights.speed, 1, (lights.speed_min, lights.speed_max), |l, v| l.speed = v, cx)));
        }
        if let Some(names) = current.and_then(|e| e.directions.as_ref()) {
            let mut directions = segmented(cx);
            for (value, name) in names.iter().enumerate() {
                directions = directions.child(self.chip(
                    format!("kb-direction-{value}"),
                    name.clone(),
                    lights.direction == value as u32,
                    cx,
                    move |this, cx| this.set_lights(|l| l.direction = value as u32, cx),
                ));
            }
            card = card.child(super::device_page::divider(cx)).child(row("Direction", directions));
        }
        if current.is_some_and(|e| e.colour) {
            let mut mode = segmented(cx);
            for (label, rainbow) in [("One colour", false), ("Many colours", true)] {
                mode = mode.child(self.chip(
                    format!("kb-colour-mode-{rainbow}"),
                    label.to_string(),
                    lights.rainbow == rainbow,
                    cx,
                    move |this, cx| this.set_lights(|l| l.rainbow = rainbow, cx),
                ));
            }
            if lights.multi_colour {
                card = card.child(super::device_page::divider(cx)).child(row("Colour", mode));
            }
            if let (false, Some((state, _))) = (lights.rainbow, &self.keyboard.colour) {
                card = card.child(row("Pick the colour", div().child(ColorPicker::new(state))));
            }
        }
        let note = div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(ui_text(if lights.save_colours { "Per-key colours take effect immediately. Save them to retain them after unplugging the keyboard." } else { "Changes work at once and stay on the keyboard." }));
        let mut page = div().flex().flex_col().gap_3().child(card).child(note);
        if let Some(board) = &self.keyboard.colours {
            page = page.child(self.render_key_paint(board, cx));
            if lights.save_colours {
                page = page.child(Button::new("kb-save-per-key-colours").compact().label(crate::i18n::text("Save per-key colours"))
                    .disabled(self.keyboard.busy).on_click(cx.listener(|this, _, _, cx| {
                        this.keyboard_run("saveColours", json!({}), cx, |v, _, cx| {
                            v.show_toast("Per-key colours saved.", false, cx);
                            Ok(())
                        });
                    })));
            }
        }
        page
    }

    fn paint_grid(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        self.key_grid(
            board,
            |_| None,
            |_| false,
            cx,
            |this, row, col, _, cx| {
                if this.mad60_lighting() {
                    this.keyboard.lighting_presses.insert((row, col), std::time::Instant::now());
                }
                if !this.keyboard.selected.remove(&(row, col)) {
                    this.keyboard.selected.insert((row, col));
                }
                cx.notify();
            },
        )
    }

    /// Per-key colour controls share the preview layout on the MAD60.
    fn render_key_paint(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let chosen = self.keyboard.selected.len();
        let pick = |id: &'static str, label: &'static str, all: bool, cx: &mut Context<Self>| {
            Button::new(id).compact().ghost().label(ui_text(label)).on_click(cx.listener(move |this, _, _, cx| {
                let Some(board) = &this.keyboard.colours else { return };
                this.keyboard.selected = if all { board.keys.iter().map(|k| (k.row, k.col)).collect() } else { BTreeSet::new() };
                cx.notify();
            }))
        };
        let mut paint = h_flex().gap_3().items_center().flex_wrap();
        if let Some((state, _)) = &self.keyboard.paint_picker {
            paint = paint.child(ColorPicker::new(state));
        }
        paint = paint
            .child(
                Button::new("kb-paint-selected")
                    .compact()
                    .label(crate::ui_format!("Colour {chosen} selected", "Окрасить выбранные: {chosen}"))
                    .disabled(chosen == 0 || self.keyboard.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.paint_keys(false, cx))),
            )
            .child(
                Button::new("kb-paint-all")
                    .compact()
                    .label(crate::i18n::text("Colour every key"))
                    .disabled(self.keyboard.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.paint_keys(true, cx))),
            );
        panel(cx)
            .child(super::device_overview::card_title("Per-key colours", cx))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(crate::i18n::text("Pick keys, choose a colour and colour them. The keyboard shows these with the Custom effect, which is switched on for you.")),
            )
            .child(h_flex().gap_1().child(pick("kb-colour-all", "All", true, cx)).child(pick("kb-colour-none", "Clear", false, cx)))
            .when(!self.mad60_lighting(), |panel| panel.child(self.paint_grid(board, cx)))
            .child(paint)
    }

    fn render_key_lights(&self, lights: &Lights, cx: &mut Context<Self>) -> Div {
        if !lights.effects.is_empty() {
            return self.render_mchose_lights(lights, cx);
        }
        let fg = cx.theme().foreground;
        let row = |name: &'static str, control: Div| {
            h_flex().justify_between().items_center().gap_4().child(div().text_sm().text_color(fg).child(ui_text(name))).child(control)
        };
        let mut power = segmented(cx);
        for (label, on) in [("Off", false), ("On", true)] {
            power = power.child(self.chip(format!("kb-light-{label}"), label.to_string(), lights.on == on, cx, move |this, cx| {
                this.set_lights(|l| l.on = on, cx)
            }));
        }
        let effect = self.light_stepper("effect", lights.effect, 1, (0, 255), |l, v| l.effect = v, cx);
        let brightness = self.light_stepper("brightness", lights.brightness, 10, (0, 100), |l, v| l.brightness = v, cx);
        let speed = self.light_stepper("speed", lights.speed, 10, (0, 100), |l, v| l.speed = v, cx);
        let mut colours = h_flex().max_w_full().flex_wrap().gap_2();
        for (i, [r, g, b]) in lights.palette.iter().copied().enumerate() {
            let chosen = lights.colour == i as u32;
            colours = colours.child(
                div()
                    .id(("kb-colour", i))
                    .size(px(24.))
                    .rounded_full()
                    .cursor_pointer()
                    .border_2()
                    .border_color(if chosen { fg } else { Hsla { a: 0.15, ..fg } })
                    .bg(rgb(u32::from_be_bytes([0, r, g, b])))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_lights(|l| l.colour = i as u32, cx))),
            );
        }
        let card = panel(cx)
            .child(super::device_overview::card_title("Lighting", cx))
            .child(row("Backlight", power))
            .child(super::device_page::divider(cx))
            .child(row("Effect (the keyboard's own numbering)", effect))
            .child(super::device_page::divider(cx))
            .child(row("Brightness", brightness))
            .child(super::device_page::divider(cx))
            .child(row("Speed", speed))
            .child(super::device_page::divider(cx))
            .child(row("Colour, for single-colour effects", colours));
        div().flex().flex_col().gap_3().child(card).child(self.save_button("lighting", cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{hsla_rgb, rgb_hsla, Board, Key, KeyboardPanel, Lights};
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn a_selection_shows_a_value_only_when_it_agrees() {
        let key = |col: u8, travel: f64| Key { col, actuation: Some(BTreeMap::from([("travel".to_string(), travel)])), ..Default::default() };
        let board = Board { layers: 4, width: 15.0, keys: vec![key(0, 1.5), key(1, 1.5), key(2, 0.4)], ..Default::default() };
        let mut panel = KeyboardPanel { board: Some(board), selected: BTreeSet::from([(0, 0), (0, 1)]), ..Default::default() };
        assert_eq!(panel.shared("travel"), Some(1.5));
        panel.selected.insert((0, 2));
        assert_eq!(panel.shared("travel"), None);
    }

    #[test]
    fn a_wuque_backlight_still_reads_without_the_mchose_fields() {
        let lights: Lights = serde_json::from_value(serde_json::json!({
            "on": true, "effect": 3, "brightness": 80, "speed": 40, "colour": 2, "palette": [[255, 0, 0], [0, 255, 0], [0, 0, 255]],
        }))
        .unwrap();
        assert!(lights.effects.is_empty() && lights.rgb.is_none());
        assert_eq!((lights.effect, lights.colour, lights.palette.len()), (3, 2, 3));
    }

    #[test]
    fn an_mchose_backlight_reads_its_effects_and_colour() {
        let lights: Lights = serde_json::from_value(serde_json::json!({
            "on": false, "effect": 6, "brightness": 100, "speed": 2, "speedMax": 4, "direction": 1, "rainbow": false,
            "rgb": [255, 0, 128],
            "effects": [
                { "value": 6, "name": "Horiz Wave", "speed": true, "direction": true, "colour": true, "directions": ["Left to right", "Right to left"] },
                { "value": 3, "name": "Constant On", "speed": false, "direction": false, "colour": true, "directions": null },
            ],
        }))
        .unwrap();
        assert_eq!((lights.on, lights.speed_max, lights.rgb), (false, 4, Some([255, 0, 128])));
        assert_eq!(lights.effects[0].directions.as_ref().map(|d| d[1].as_str()), Some("Right to left"));
        assert!(lights.effects[1].directions.is_none());
    }

    #[test]
    fn colours_survive_the_trip_through_the_picker() {
        for rgb in [[0, 0, 0], [255, 255, 255], [255, 0, 255], [1, 2, 3], [128, 64, 200]] {
            assert_eq!(hsla_rgb(rgb_hsla(rgb)), rgb);
        }
    }

    #[test]
    fn keys_carry_their_own_colour() {
        let board: Board = serde_json::from_value(serde_json::json!({
            "layer": 0, "layers": 1, "width": 17.7, "categories": [],
            "keys": [
                { "row": 0, "col": 26, "x": 0.3, "y": 0, "w": 1, "label": "Esc", "colour": [0, 255, 0] },
                { "row": 0, "col": 64, "x": 1.4, "y": 0, "w": 1, "label": "1" },
            ],
        }))
        .unwrap();
        assert_eq!(board.keys[0].colour, Some([0, 255, 0]));
        assert_eq!(board.keys[1].colour, None, "a Wuque key has none");
    }
}
