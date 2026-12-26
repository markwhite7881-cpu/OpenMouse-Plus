//! The macro editor on a mouse's Buttons tab: record key presses, then store
//! them on the mouse. `js/macros.ts` says what each mouse allows.

use crate::app::widgets::ui_text;
use super::*;
use super::widgets::panel;
use crate::hid::MacroPanel;
use gpui_kit::component::input::Input;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Instant;

const DELAYS: [u32; 5] = [10, 20, 50, 100, 250];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Step {
    key: String,
    down: bool,
    delay: u32,
}

#[derive(Default)]
pub(super) struct EventMacros {
    slot: i64,
    button: Option<i64>,
    steps: Vec<Step>,
    /// The delay given to steps as they are recorded; the second of `DELAYS`
    /// until chosen.
    delay: Option<u32>,
    pub(super) recorder: Option<FocusHandle>,
    busy: bool,
    /// Waiting for a second press, for a save that erases other macros.
    confirming: bool,
    error: Option<String>,
    round: u64,
    fixed_timing: bool,
    held: Vec<String>,
    last_event: Option<Instant>,
    editing: Option<(usize, Entity<InputState>, Entity<InputState>, bool)>,
    loaded_slot: Option<i64>,
}

impl EventMacros {
    pub(super) fn reset(&mut self) {
        *self = EventMacros { round: self.round + 1, recorder: self.recorder.take(), ..Default::default() };
    }

    fn delay(&self) -> u32 {
        self.delay.unwrap_or(DELAYS[1])
    }

    fn capture(&mut self, key: &str, down: bool, most: usize, now: Instant) {
        let was_down = self.held.iter().any(|name| name == key);
        if down == was_down { return; }
        // Reserve room for each pending release, including this press.
        if down && self.steps.len() + self.held.len() + 2 > most {
            self.error = Some(crate::ui_format!("This macro holds {most} steps.", "Этот макрос вмещает до {most} шагов."));
            return;
        }
        if let (Some(last), Some(previous)) = (self.last_event, self.steps.last_mut()) {
            if !self.fixed_timing { previous.delay = now.saturating_duration_since(last).as_millis().min(65535) as u32; }
        }
        if down { self.held.push(key.to_string()); } else { self.held.retain(|name| name != key); }
        self.last_event = Some(now);
        self.steps.push(Step { key: key.to_string(), down, delay: if self.fixed_timing { self.delay() } else { 0 } });
        self.confirming = false;
        self.error = None;
    }

    fn end_capture(&mut self, most: usize) {
        for key in self.held.clone().into_iter().rev() { self.capture(&key, false, most, Instant::now()); }
        self.last_event = None;
    }

    fn edit_event(&mut self, index: usize, window: &mut Window, cx: &mut Context<AppView>) {
        let step = self.steps.get(index).cloned().unwrap_or(Step { key: "A".into(), down: true, delay: 0 });
        let name = cx.new(|cx| InputState::new(window, cx).default_value(step.key));
        let delay = cx.new(|cx| InputState::new(window, cx).default_value(step.delay.to_string()));
        self.editing = Some((index, name, delay, step.down));
        cx.notify();
    }

    /// One press and release of `key`, with the held modifiers around it.
    fn record(&mut self, key: &str, modifiers: &[&str], most: usize) {
        let delay = self.delay();
        let step = |key: &str, down: bool| Step { key: key.to_string(), down, delay };
        let mut new: Vec<Step> = modifiers.iter().map(|m| step(m, true)).collect();
        new.push(step(key, true));
        new.push(step(key, false));
        new.extend(modifiers.iter().rev().map(|m| step(m, false)));
        if self.steps.len() + new.len() > most {
            self.error = Some(crate::ui_format!("This macro is full: it holds {most} steps.", "Макрос заполнен. Максимальное число шагов: {most}."));
            return;
        }
        self.error = None;
        self.confirming = false;
        self.steps.extend(new);
    }
}

impl AppView {
    pub(super) fn event_ensure_macro_recorder(&mut self, cx: &mut Context<Self>) {
        if self.event_macros.recorder.is_none() {
            self.event_macros.recorder = Some(cx.focus_handle());
        }
        if self.devices.open.is_some() && self.devices.tab == DeviceTab::Buttons && !self.event_macros.busy && self.event_macros.loaded_slot != Some(self.event_macros.slot) {
            let timed = self.devices.tiles.get(self.devices.selected).is_some_and(|tile| {
                matches!(&tile.status, TileStatus::Connected(readout) if readout.tabs.macros.as_ref().is_some_and(|panel| panel.event_editor))
            });
            if timed {
                let slot = self.event_macros.slot;
                self.event_macros.loaded_slot = Some(slot);
                self.event_macro_run("read", json!({ "slot": slot, "button": 0 }), cx);
            }
        }
    }

    fn event_macro_run(&mut self, op: &'static str, args: Value, cx: &mut Context<Self>) {
        let Some(key) = self.devices.open.clone() else { return };
        if self.event_macros.busy {
            return;
        }
        self.event_macros.busy = true;
        self.event_macros.confirming = false;
        self.event_macros.error = None;
        let round = self.event_macros.round;
        let service = self.hid_service();
        cx.notify();
        cx.spawn(async move |view, cx| {
            let answer = service.macros(&key, op, args).await;
            let _ = view.update(cx, |v: &mut Self, cx| {
                if v.event_macros.round != round {
                    return;
                }
                v.event_macros.busy = false;
                match answer {
                    Ok(Ok(value)) if op == "read" => match serde_json::from_value(value) {
                        Ok(steps) => v.event_macros.steps = steps,
                        Err(error) => v.event_macros.error = Some(error.to_string()),
                    },
                    Ok(Ok(_)) => v.show_toast("Macro saved.", false, cx),
                    Ok(Err(error)) => v.event_macros.error = Some(crate::write_safety::problem(&error)),
                    Err(_) => v.event_macros.error = Some("device runtime stopped".to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn event_render_macros(&self, spec: &MacroPanel, cx: &mut Context<Self>) -> Div {
        let (fg, muted, accent) = (cx.theme().foreground, cx.theme().muted_foreground, cx.theme().primary);
        let slot = self.event_macros.slot;
        let event_editor = spec.event_editor;
        let device = if self.devices.tiles.get(self.devices.selected).is_some_and(|t| t.keyboard) { "keyboard" } else { "mouse" };
        let button = self.event_macros.button.or_else(|| spec.buttons.first().map(|b| b.value)).unwrap_or(0);
        let note = |text: String| div().text_xs().text_color(muted).child(ui_text(text));
        let label = |text: &'static str| div().text_xs().text_color(muted).child(ui_text(text));
        let mut card = panel(cx)
            .child(super::device_overview::card_title("Macros", cx))
            .child(note(spec.note.clone()));

        if !spec.slots.is_empty() {
            let mut slots = segmented(cx);
            for choice in &spec.slots {
                let value = choice.value;
                // Just the number where there are many.
                let text = if spec.slots.len() > 6 { (value + 1).to_string() } else { choice.label.clone() };
                slots = slots.child(self.chip(format!("macro-slot-{value}"), text, slot == value, cx, move |this, cx| {
                    if this.event_macros.busy || (event_editor && this.event_macros.slot == value) { return; }
                    this.event_macros.slot = value;
                    this.event_macros.steps.clear();
                    this.event_macros.held.clear();
                    this.event_macros.editing = None;
                    this.event_macros.last_event = None;
                    this.event_macros.confirming = false;
                    this.event_macros.error = None;
                    cx.notify();
                }));
            }
            card = card.child(label("Macro")).child(h_flex().child(slots));
        }
        if !spec.buttons.is_empty() {
            let mut buttons = segmented(cx);
            for choice in &spec.buttons {
                let value = choice.value;
                buttons = buttons.child(self.chip(
                    format!("macro-button-{value}"),
                    choice.label.clone(),
                    button == value,
                    cx,
                    move |this, cx| {
                        this.event_macros.button = Some(value);
                        cx.notify();
                    },
                ));
            }
            card = card.child(label("Button")).child(h_flex().child(buttons));
        }

        let mut delays = segmented(cx);
        if event_editor {
            delays = delays.child(self.chip("macro-delay-real".into(), "Recorded timing".into(), !self.event_macros.fixed_timing, cx, |this, cx| {
                this.event_macros.fixed_timing = false;
                this.event_macros.last_event = None;
                cx.notify();
            }));
        }
        for ms in DELAYS {
            delays = delays.child(self.chip(format!("macro-delay-{ms}"), crate::ui_format!("{ms} ms", "{ms} мс"), (!event_editor || self.event_macros.fixed_timing) && self.event_macros.delay() == ms, cx, move |this, cx| {
                this.event_macros.delay = Some(ms);
                this.event_macros.fixed_timing = true;
                cx.notify();
            }));
        }
        card = card.child(label("Delay for new steps")).child(h_flex().child(delays));

        let (most, modifiers) = (spec.max_steps, spec.modifiers);
        if let Some(handle) = self.event_macros.recorder.clone() {
            let focus = handle.clone();
            let modifier_focus = handle.clone();
            card = card.child(
                div()
                    .id("macro-recorder")
                    .track_focus(&handle)
                    .px_3()
                    .py_3()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .focus(move |style| style.border_color(accent))
                    .cursor_pointer()
                    .text_sm()
                    .text_color(muted)
                    .child(ui_text(if event_editor { "Click here to record. Hold and release keys in the order you want." } else { "Click here, then type. Each key is added as a press and a release." }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.event_macros.end_capture(most);
                        window.focus(&focus, cx)
                    }))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                        cx.stop_propagation();
                        let Some(text) = super::receiver_panel::combination(&event.keystroke) else { return };
                        let mut parts: Vec<&str> = text.trim_start_matches("Keyboard: ").split('+').collect();
                        let Some(key) = parts.pop() else { return };
                        if event_editor {
                            if !event.is_held { this.event_macros.capture(key, true, most, Instant::now()); }
                        } else if !modifiers && !parts.is_empty() {
                            this.event_macros.error = Some("This mouse's macros can't hold Ctrl, Shift, Alt or Win.".to_string());
                        } else {
                            this.event_macros.record(key, &parts, most);
                        }
                        cx.notify();
                    }))
                    .when(event_editor, |row| row.on_key_up(cx.listener(move |this, event: &KeyUpEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(text) = super::receiver_panel::combination(&event.keystroke) {
                            if let Some(key) = text.trim_start_matches("Keyboard: ").split('+').next_back() {
                                this.event_macros.capture(key, false, most, Instant::now());
                            }
                        }
                        cx.notify();
                    })).on_modifiers_changed(cx.listener(move |this, event: &ModifiersChangedEvent, window, cx| {
                        if !modifier_focus.is_focused(window) { return; }
                        let mods = event.modifiers;
                        for (name, down) in [("Ctrl",mods.control),("Shift",mods.shift),("Alt",mods.alt),("Win",mods.platform)] {
                            this.event_macros.capture(name, down, most, Instant::now());
                        }
                        cx.notify();
                    }))),
            );
        }
        if spec.mouse {
            let mut clicks = h_flex().gap_1().flex_wrap();
            for (name, russian_label) in [("Left", "ЛКМ"), ("Right", "ПКМ"), ("Middle", "СКМ"), ("Back", "Назад"), ("Forward", "Вперёд")] {
                clicks = clicks.child(self.chip(format!("macro-click-{name}"), if crate::i18n::russian() { format!("+ {russian_label}") } else { format!("+ {name} click") }, false, cx, move |this, cx| {
                    let key = format!("Mouse {name}");
                    if event_editor {
                        this.event_macros.end_capture(most);
                        let now = Instant::now();
                        this.event_macros.capture(&key, true, most, now);
                        this.event_macros.capture(&key, false, most, now);
                        this.event_macros.last_event = None;
                    } else { this.event_macros.record(&key, &[], most); }
                    cx.notify();
                }));
            }
            card = card.child(clicks);
        }

        let mut steps = h_flex().gap_1().flex_wrap();
        for (index, step) in self.event_macros.steps.iter().enumerate() {
            let arrow = if step.down { "↓" } else { "↑" };
            steps = steps.child(
                div().id(("macro-step", index))
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .bg(Hsla { a: 0.08, ..fg })
                    .text_xs()
                    .child(crate::ui_format!("{arrow} {} · {} ms", "{arrow} {} · {} мс", if step.key.starts_with("Mouse ") { crate::i18n::tr(&step.key) } else { step.key.clone() }, step.delay))
                    .when(event_editor, |row| row.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                        this.event_macros.end_capture(most);
                        this.event_macros.edit_event(index, window, cx);
                    }))),
            );
        }
        card = card.child(note(crate::ui_format!("{} of {most} steps", "Шагов: {} из {most}", self.event_macros.steps.len()))).child(steps);

        let empty = self.event_macros.steps.is_empty();
        let busy = self.event_macros.busy;
        let small = |id: &'static str, text: &'static str, enabled: bool| {
            Button::new(id).compact().ghost().label(ui_text(text)).disabled(!enabled)
        };
        if event_editor {
            card = card.child(small("macro-add-step", "Add event", !busy && self.event_macros.steps.len() < most)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.event_macros.end_capture(most);
                    this.event_macros.edit_event(this.event_macros.steps.len(), window, cx);
                })));
            if let Some((index, key, delay, down)) = &self.event_macros.editing {
                let (index, down) = (*index, *down);
                let existing = index < self.event_macros.steps.len();
                let mut row = h_flex().gap_2().flex_wrap().items_center()
                    .child(label("Key")).child(div().w(px(160.)).child(Input::new(key).small()))
                    .child(small("macro-edge", if down { "Press" } else { "Release" }, true).on_click(cx.listener(|this, _, _, cx| {
                        if let Some((_, _, _, down)) = &mut this.event_macros.editing { *down = !*down; }
                        cx.notify();
                    })))
                    .child(label("Delay (ms)")).child(div().w(px(88.)).child(Input::new(delay).small()));
                row = row.child(small("macro-apply-step", "Apply event", !busy).on_click(cx.listener(move |this, _, _, cx| {
                    let Some((index, name, delay, down)) = &this.event_macros.editing else { return };
                    let key = name.read(cx).value().to_string();
                    let ms = delay.read(cx).value().trim().parse::<u16>();
                    if key.trim().is_empty() || ms.is_err() {
                        this.event_macros.error = Some("Enter a key name and a delay from 0 to 65535 ms.".into());
                    } else {
                        let step = Step { key, delay: ms.unwrap() as u32, down: *down };
                        if let Some(original) = this.event_macros.steps.get_mut(*index) { *original = step; }
                        else if this.event_macros.steps.len() < most { this.event_macros.steps.push(step); }
                        this.event_macros.editing = None;
                        this.event_macros.error = None;
                    }
                    cx.notify();
                })));
                if existing {
                    for (id, text, target) in [("macro-earlier", "Move earlier", index.checked_sub(1)), ("macro-later", "Move later", (index+1 < self.event_macros.steps.len()).then_some(index+1))] {
                        row = row.child(small(id, text, target.is_some()).on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(target) = target {
                                this.event_macros.steps.swap(index, target);
                                this.event_macros.edit_event(target, window, cx);
                            }
                        })));
                    }
                    row = row.child(small("macro-delete-step", "Delete event", true).on_click(cx.listener(move |this, _, _, cx| {
                        this.event_macros.steps.remove(index);
                        this.event_macros.editing = None;
                        cx.notify();
                    })));
                }
                card = card.child(row.child(small("macro-cancel-step", "Cancel", true).on_click(cx.listener(|this, _, _, cx| {
                    this.event_macros.editing = None;
                    cx.notify();
                })))).child(note("Examples: A, Right Ctrl, Mouse Left, 0x0059 (keypad 1).".into()));
            }
        }
        let mut actions = h_flex()
            .gap_2()
            .justify_end()
            .child(small("macro-undo", "Remove last", !empty).on_click(cx.listener(move |this, _, _, cx| {
                this.event_macros.end_capture(most);
                this.event_macros.steps.pop();
                this.event_macros.editing = None;
                cx.notify();
            })))
            .child(small("macro-clear", "Clear", !empty).on_click(cx.listener(|this, _, _, cx| {
                this.event_macros.steps.clear();
                this.event_macros.held.clear();
                this.event_macros.last_event = None;
                this.event_macros.editing = None;
                cx.notify();
            })));
        if spec.readable {
            actions = actions.child(small("macro-read", if device == "keyboard" { "Read from keyboard" } else { "Read from mouse" }, !busy).on_click(cx.listener(move |this, _, _, cx| {
                this.event_macros.end_capture(most);
                this.event_macros.editing = None;
                this.event_macro_run("read", json!({ "slot": slot, "button": button }), cx)
            })));
        }
        let warns = spec.warning.is_some();
        let confirming = self.event_macros.confirming;
        actions = actions.child(
            Button::new("macro-save")
                .compact()
                .label(ui_text(if confirming { "Erase the others and save" } else if device == "keyboard" { "Save to keyboard" } else { "Save to mouse" }))
                .disabled(busy || (event_editor && self.event_macros.editing.is_some()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if warns && !this.event_macros.confirming {
                        this.event_macros.confirming = true;
                        cx.notify();
                    } else {
                        this.event_macros.end_capture(most);
                        let args = json!({ "slot": slot, "button": button, "steps": this.event_macros.steps });
                        this.event_macro_run("save", args, cx);
                    }
                })),
        );
        if confirming {
            card = card.children(spec.warning.clone().map(|w| div().text_sm().text_color(cx.theme().danger).child(w)));
        }
        card = card.child(actions);
        if busy {
            card = card.child(note("Working…".to_string()));
        }
        card.children(self.event_macros.error.clone().map(|e| div().text_sm().text_color(cx.theme().danger).child(e)))
    }
}

#[cfg(test)]
mod tests {
    use super::EventMacros;
    use std::time::{Duration, Instant};

    #[test]
    fn timed_capture_keeps_overlapping_keys_and_ignores_repeat_messages() {
        let mut editor = EventMacros::default();
        let t = Instant::now();
        for (key, down, ms) in [("A", true, 0), ("A", true, 3), ("D", true, 17), ("A", false, 42), ("D", false, 100)] {
            editor.capture(key, down, 10, t + Duration::from_millis(ms));
        }
        let result: Vec<_> = editor.steps.iter().map(|s| (s.key.as_str(), s.down, s.delay)).collect();
        assert_eq!(result, [("A", true, 17), ("D", true, 25), ("A", false, 58), ("D", false, 0)]);
    }

    #[test]
    fn recorder_reserves_space_for_releases_and_finishes_held_keys() {
        let mut editor = EventMacros::default();
        editor.capture("Ctrl", true, 3, Instant::now());
        editor.capture("B", true, 3, Instant::now());
        editor.end_capture(3);
        assert_eq!(editor.steps.len(), 2);
        assert_eq!(editor.steps[0].key, "Ctrl");
        assert!(!editor.steps[1].down);
        assert!(editor.held.is_empty());
    }

    #[test]
    fn a_recorded_combination_wraps_the_key_in_its_modifiers() {
        let mut editor = EventMacros::default();
        editor.record("C", &["Ctrl", "Shift"], 30);
        let shape: Vec<(String, bool)> = editor.steps.iter().map(|s| (s.key.clone(), s.down)).collect();
        let want = [("Ctrl", true), ("Shift", true), ("C", true), ("C", false), ("Shift", false), ("Ctrl", false)];
        assert_eq!(shape, want.map(|(k, d)| (k.to_string(), d)));
        assert!(editor.steps.iter().all(|s| s.delay == 20));
    }

    #[test]
    fn a_full_macro_refuses_more_rather_than_cutting_a_key_in_half() {
        let mut editor = EventMacros::default();
        editor.record("A", &[], 3);
        editor.record("B", &[], 3);
        assert_eq!(editor.steps.len(), 2);
        assert!(editor.error.is_some());
    }
}
