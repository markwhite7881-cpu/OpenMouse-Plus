//! VIA layouts and tap/hold assignments. A definition is stored per USB VID/PID.

use super::*;

const MODIFIERS: [(u8, &str); 4] = [(1, "Ctrl"), (2, "Shift"), (4, "Alt"), (8, "Win")];
const RIGHT: u8 = 0x10;

#[derive(Default)]
pub(super) struct Editor {
    pub(super) saved: bool,
    layer: Option<u8>,
    mods: u8,
    code: Option<(Entity<InputState>, Subscription)>,
}

impl Editor {
    pub(super) fn clear_assignment(&mut self) {
        self.layer = None;
        self.mods = 0;
        self.code = None;
    }

    fn hold(&self) -> Option<Value> {
        match self.layer {
            Some(layer) => Some(json!({ "layer": layer })),
            None if self.mods & 0x0f != 0 => Some(json!({ "mods": self.mods })),
            None => None,
        }
    }
}

impl AppView {
    pub(super) fn is_via_keyboard(&self) -> bool {
        self.devices.tiles.get(self.devices.selected).is_some_and(|t| {
            t.keyboard && t.brand == "VIA" && self.devices.open.as_deref() == Some(t.key.as_str())
        })
    }

    fn pick_via_layout(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.devices.open.clone() else { return };
        let round = self.keyboard.round;
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::text("Load VIA JSON").into()),
        });
        cx.spawn(async move |view, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let text = cx.background_executor().spawn(async move { crate::hid::read_via_definition_file(&path) }).await;
            let _ = view.update(cx, |v: &mut Self, cx| {
                if v.devices.open.as_deref() != Some(key.as_str()) || v.keyboard.round != round || v.devices.tab != DeviceTab::Keys {
                    return;
                }
                match text {
                    Ok(text) => v.set_via_layout(Some(text), cx),
                    Err(error) => {
                        v.keyboard.error = Some(error);
                        cx.notify();
                    }
                }
            });
        }).detach();
    }

    fn set_via_layout(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        let saved = text.is_some();
        self.keyboard_run("useDefinition", json!({ "text": text }), cx, move |v, _, cx| {
            v.keyboard.clear_selection();
            v.keyboard.drop_board();
            v.keyboard.via.saved = saved;
            // Menu controls and per-key positions must be read from the same layout.
            let refresh = v.devices.open.clone().and_then(|key| v.connect_task(&key, true, cx));
            v.keyboard.busy = true;
            let round = v.keyboard.round;
            cx.spawn(async move |view, cx| {
                if let Some(refresh) = refresh {
                    refresh.await;
                }
                let _ = view.update(cx, |v: &mut Self, cx| {
                    if v.keyboard.round == round {
                        v.keyboard.busy = false;
                        if v.devices.tab == DeviceTab::Keys && v.is_via_keyboard() {
                            v.load_layer(0, cx);
                        }
                        cx.notify();
                    }
                });
            }).detach();
            Ok(())
        });
    }

    pub(super) fn via_layout_panel(&self, cx: &mut Context<Self>) -> Div {
        let saved = self.keyboard.via.saved;
        let busy = self.keyboard.busy || self.devices.writing.is_some();
        panel(cx)
            .child(
                h_flex().flex_wrap().gap_2().items_center().justify_between()
                    .child(super::device_overview::card_title("VIA layout", cx))
                    .child(
                        h_flex().flex_wrap().gap_2()
                            .when(saved, |row| row.child(
                                Button::new("kb-via-reset").compact().ghost()
                                    .label(crate::i18n::text("Use VIA layout"))
                                    .disabled(busy)
                                    .on_click(cx.listener(|app, _, _, cx| app.set_via_layout(None, cx))),
                            ))
                            .child(
                                Button::new("kb-via-load").compact()
                                    .label(crate::i18n::text("Load VIA JSON"))
                                    .disabled(busy)
                                    .on_click(cx.listener(|app, _, _, cx| app.pick_via_layout(cx))),
                            ),
                    ),
            )
            .child(div().text_xs().text_color(cx.theme().muted_foreground).child(ui_text(if saved {
                "Using a local layout for this keyboard. Switch back to VIA to remove the saved copy."
            } else {
                "If VIA has no layout for this keyboard, load the JSON definition from its manufacturer."
            })))
    }

    pub(super) fn prepare_via_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.page == Page::Overview && self.devices.tab == DeviceTab::Keys
            && self.keyboard.board.as_ref().is_some_and(|b| b.compose)
            && self.keyboard.selected.len() == 1;
        if !visible {
            self.keyboard.via.clear_assignment();
        } else if self.keyboard.via.code.is_none() {
            let state = cx.new(|cx| InputState::new(window, cx).placeholder("LT(1,KC_A)"));
            let changed = cx.subscribe(&state, |app: &mut Self, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => app.assign_via_code(cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            });
            self.keyboard.via.code = Some((state, changed));
        }
    }

    pub(super) fn assign_choice(&mut self, row: u8, col: u8, code: u32, cx: &mut Context<Self>) {
        let hold = self.keyboard.board.as_ref().filter(|b| b.compose).and_then(|_| self.keyboard.via.hold());
        if let Some(hold) = hold {
            self.send_key(row, col, json!({ "code": code, "hold": hold }), cx);
        } else {
            self.assign_key(row, col, code, cx);
        }
    }

    fn assign_via_code(&mut self, cx: &mut Context<Self>) {
        let Some((state, _)) = &self.keyboard.via.code else { return };
        let text = state.read(cx).value().trim().to_owned();
        let mut selected = self.keyboard.selected.iter().copied();
        let (Some((row, col)), None) = (selected.next(), selected.next()) else { return };
        if !text.is_empty() && self.devices.tab == DeviceTab::Keys && self.is_via_keyboard() {
            self.send_key(row, col, json!({ "text": text }), cx);
        }
    }

    pub(super) fn via_assignment(&self, board: &Board, cx: &mut Context<Self>) -> Div {
        let editor = &self.keyboard.via;
        let (mods, layer) = (editor.mods, editor.layer);
        let mut holds = h_flex().flex_wrap().gap_1().items_center()
            .child(div().text_sm().mr_1().child(crate::i18n::text("When held")));
        let mut options = vec![("none".to_owned(), "Nothing".to_owned(), editor.hold().is_none(), None, 0)];
        options.extend((0..board.layers.min(16)).map(|n| (
            format!("layer-{n}"), crate::ui_format!("Layer {}", "Слой {}", n + 1), layer == Some(n), Some(n), 0,
        )));
        options.extend(MODIFIERS.map(|(bit, name)| (name.to_owned(), name.to_owned(), mods & bit != 0, None, mods ^ bit)));
        if mods & 0x0f != 0 {
            options.push(("right".into(), "Right side".into(), mods & RIGHT != 0, None, mods ^ RIGHT));
        }
        for (id, label, selected, layer, mods) in options {
            holds = holds.child(self.chip(format!("kb-hold-{id}"), label, selected, cx, move |app, cx| {
                app.keyboard.via.layer = layer;
                app.keyboard.via.mods = if mods & 0x0f == 0 { 0 } else { mods };
                cx.notify();
            }));
        }
        let muted = cx.theme().muted_foreground;
        div().flex().flex_col().gap_2().min_w_0()
            .child(holds)
            .child(div().text_xs().text_color(muted).child(crate::i18n::text(
                "Choose a hold action, then pick a normal key below for a tap.",
            )))
            .when_some(editor.code.as_ref(), |col, (state, _)| {
                col.child(
                    h_flex().flex_wrap().gap_2().items_center()
                        .child(div().text_sm().child(crate::i18n::text("VIA keycode")))
                        .child(div().flex_1().min_w(px(160.)).child(Input::new(state).cleanable(true)))
                        .child(
                            Button::new("kb-via-assign").compact().label(crate::i18n::text("Assign"))
                                .disabled(self.keyboard.busy || state.read(cx).value().trim().is_empty())
                                .on_click(cx.listener(|app, _, _, cx| app.assign_via_code(cx))),
                        ),
                )
                .child(div().text_xs().text_color(muted).child(crate::i18n::text(
                    "Keycodes count layers from 0. LT(1,KC_A) types A on tap and activates Layer 2 on hold.",
                )))
            })
            .child(super::device_page::divider(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Editor, RIGHT};
    use serde_json::json;

    #[test]
    fn hold_is_either_a_layer_or_modifiers_and_never_the_side_alone() {
        let mut editor = Editor::default();
        assert_eq!(editor.hold(), None);
        editor.mods = RIGHT;
        assert_eq!(editor.hold(), None);
        editor.mods |= 2;
        assert_eq!(editor.hold(), Some(json!({ "mods": 0x12 })));
        editor.layer = Some(1);
        assert_eq!(editor.hold(), Some(json!({ "layer": 1 })));
        editor.clear_assignment();
        assert_eq!(editor.hold(), None);
    }
}
