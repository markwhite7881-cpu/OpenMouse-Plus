use super::*;
use std::time::Instant;

impl KeyboardPanel {
    pub(super) fn initial_key(board: &Board) -> Option<(u8, u8)> {
        let mut keys = board.keys.iter().filter(|key| key.actuation.is_some());
        let key = keys
            .clone()
            .find(|key| key.standard_label == "W")
            .or_else(|| keys.next())?;
        Some((key.row, key.col))
    }

    fn set_selection(&mut self, keys: BTreeSet<(u8, u8)>) {
        if self.selected != keys {
            self.stop_live();
            self.draft.clear();
            self.sliders.clear();
            self.selected = keys;
        }
    }

    fn field_values(&self, board: &Board, field: &Field) -> (Option<f64>, f64) {
        let value = self
            .draft
            .get(&field.id)
            .copied()
            .or_else(|| self.shared(&field.id));
        let first = value.or_else(|| {
            board
                .keys
                .iter()
                .find(|key| self.selected.contains(&(key.row, key.col)))?
                .actuation
                .as_ref()?
                .get(&field.id)
                .copied()
        });
        (
            value,
            first.unwrap_or(field.min).clamp(field.min, field.max),
        )
    }

    fn set_depth(&mut self, field: &str, value: f64) {
        if self.busy || self.selected.is_empty() {
            return;
        }
        if self
            .shared(field)
            .is_some_and(|stored| (stored - value).abs() < 0.0005)
        {
            self.draft.remove(field);
        } else {
            self.draft.insert(field.into(), value);
        }
    }
}

fn mm(value: f64) -> String {
    if crate::i18n::russian() {
        format!("{value:.2} мм").replace('.', ",")
    } else {
        format!("{value:.2} mm")
    }
}

impl AppView {
    pub(in crate::app) fn preview_switch_press(&mut self, cx: &mut Context<Self>) {
        self.keyboard.preview_started = Some(Instant::now());
        cx.notify();
    }

    pub(in crate::app) fn prepare_keyboard_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.page == Page::Overview && self.devices.open.is_some();
        if open && self.devices.tab == DeviceTab::Keys && self.keyboard.board.is_some() {
            if self.keyboard.assignment_search.is_none() {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(crate::i18n::text("Search key or action"))
                });
                let sub = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                });
                self.keyboard.assignment_search = Some((input, sub));
            }
        } else {
            self.keyboard.assignment_search = None;
        }
        let Some(board) = self.keyboard.board.as_ref().filter(|_| {
            open && self.devices.tab == DeviceTab::Actuation && !self.keyboard.selected.is_empty()
        }) else {
            self.keyboard.sliders.clear();
            return;
        };
        for field in board.fields() {
            let value = (self.keyboard.field_values(board, &field).1 * 100.).round() as f32;
            let min = (field.min * 100.).round() as f32;
            let max = (field.max * 100.).round() as f32;
            if max <= min {
                continue;
            }
            if let Some((slider, _)) = self.keyboard.sliders.get(&field.id) {
                let state = slider.read(cx);
                if state.min_value() == min && state.max_value() == max {
                    if state.value().end() != value {
                        slider.update(cx, |s, cx| s.set_value(value, window, cx));
                    }
                    continue;
                }
            }
            let slider = cx.new(|_| {
                SliderState::new()
                    .max(max)
                    .min(min)
                    .step(1.)
                    .default_value(value)
            });
            let field_id = field.id.clone();
            let sub = cx.subscribe(&slider, move |this, sender, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    if this
                        .keyboard
                        .sliders
                        .get(&field_id)
                        .is_some_and(|(active, _)| *active == sender)
                    {
                        this.keyboard
                            .set_depth(&field_id, f64::from(value.end().round()) / 100.);
                        cx.notify();
                    }
                }
            });
            self.keyboard.sliders.insert(field.id, (slider, sub));
        }
    }

    fn depth_control(&self, board: &Board, field: &Field, cx: &mut Context<Self>) -> Div {
        let (shown, from) = self.keyboard.field_values(board, field);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let value = shown
            .map(mm)
            .unwrap_or_else(|| crate::i18n::text("Mixed").to_string());
        let primary = field.id == "travel";
        let nudge = |label: &'static str, by: f64, cx: &mut Context<Self>| {
            let next = nudged(from, by, field.min, field.max);
            let id = field.id.clone();
            Button::new(SharedString::from(format!("depth-{id}-{label}")))
                .compact()
                .ghost()
                .label(label)
                .disabled(self.keyboard.busy || (shown.is_some() && (next - from).abs() < 0.0005))
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.keyboard.set_depth(&id, next);
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(ui_text(field.name.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(ui_text(field.hint.clone())),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(if primary { 27. } else { 18. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if self.keyboard.draft.contains_key(&field.id) {
                                cx.theme().primary
                            } else {
                                fg
                            })
                            .child(value),
                    )
                    .child(nudge("−", -0.01, cx))
                    .child(nudge("+", 0.01, cx)),
            )
            .children(self.keyboard.sliders.get(&field.id).map(|(slider, _)| {
                Slider::new(slider)
                    .bg(cx.theme().primary)
                    .text_color(fg)
                    .disabled(self.keyboard.busy)
            }))
            .child(
                h_flex()
                    .justify_between()
                    .text_xs()
                    .text_color(muted)
                    .child(mm(field.min))
                    .child(mm(field.max)),
            )
    }

    pub(super) fn render_actuation(&self, board: &Board, cx: &mut Context<Self>) -> Vec<Div> {
        let muted = cx.theme().muted_foreground;
        let count = self.keyboard.selected.len();
        let first = board
            .keys
            .iter()
            .find(|key| self.keyboard.selected.contains(&(key.row, key.col)));
        let pick = |id: &'static str,
                    label: &'static str,
                    names: Option<&'static [&'static str]>,
                    cx: &mut Context<Self>| {
            Button::new(id)
                .compact()
                .ghost()
                .label(ui_text(label))
                .disabled(self.keyboard.busy)
                .on_click(cx.listener(move |app, _, _, cx| {
                    let Some(board) = &app.keyboard.board else {
                        return;
                    };
                    let keys = board
                        .keys
                        .iter()
                        .filter(|key| {
                            names.is_some_and(|group| {
                                group.is_empty() || group.contains(&key.standard_label.as_str())
                            })
                        })
                        .map(|key| (key.row, key.col))
                        .collect();
                    app.keyboard.set_selection(keys);
                    cx.notify();
                }))
        };
        let grid = self.key_grid(
            board,
            |key| {
                let draft = self
                    .keyboard
                    .selected
                    .contains(&(key.row, key.col))
                    .then(|| self.keyboard.draft.get("travel"))
                    .flatten();
                let value = draft.or_else(|| key.actuation.as_ref()?.get("travel"))?;
                let text = format!("{value:.2}");
                Some(if crate::i18n::russian() {
                    text.replace('.', ",")
                } else {
                    text
                })
            },
            |key| {
                self.keyboard.draft.contains_key("travel")
                    && self.keyboard.selected.contains(&(key.row, key.col))
            },
            cx,
            |app, row, col, extend, cx| {
                let mut keys = if extend {
                    app.keyboard.selected.clone()
                } else {
                    BTreeSet::new()
                };
                if !keys.remove(&(row, col)) {
                    keys.insert((row, col));
                }
                app.keyboard.set_selection(keys);
                cx.notify();
            },
        );
        let keys = panel(cx)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_between()
                    .child(super::device_overview::card_title(
                        "Actuation and rapid trigger",
                        cx,
                    ))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(pick("kb-wasd", "WASD", Some(&["W", "A", "S", "D"]), cx))
                            .child(pick("kb-all", "All", Some(&[]), cx))
                            .child(pick("kb-none", "Clear", None, cx)),
                    ),
            )
            .child(grid)
            .child(div().text_xs().text_color(muted).child(crate::i18n::text(
                "Select a key. Hold Ctrl to select several. Values are in millimetres.",
            )));
        let mut cards = vec![keys];
        if let Some(first) = first {
            let title = if count == 1 {
                crate::ui_format!("Key {}", "Клавиша {}", first.standard_label)
            } else {
                crate::ui_format!("Selected keys: {count}", "Выбрано клавиш: {count}")
            };
            let changed = !self.keyboard.draft.is_empty();
            let mut editor = panel(cx).child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("kb-discard")
                                    .compact()
                                    .ghost()
                                    .label(crate::i18n::text("Discard"))
                                    .disabled(!changed || self.keyboard.busy)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.keyboard.draft.clear();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("kb-apply")
                                    .compact()
                                    .primary()
                                    .label(crate::i18n::text("Apply"))
                                    .disabled(!changed || self.keyboard.busy)
                                    .on_click(cx.listener(|app, _, _, cx| app.apply_actuation(cx))),
                            ),
                    ),
            );
            let fields = board.fields();
            if let Some(field) = fields.iter().find(|field| field.id == "travel") {
                let (shown, _) = self.keyboard.field_values(board, field);
                let live = self.keyboard.live_key.is_some();
                let sample = self.keyboard.live_sample.as_ref().map(|s| s.mm);
                let preview = SwitchPreview {
                    threshold: shown.map(|v| v as f32),
                    full: field.max as f32,
                    live,
                    sample,
                    started: self.keyboard.preview_started,
                };
                let demo = Button::new("kb-demo")
                    .ghost()
                    .compact()
                    .label(crate::i18n::text("Preview press"))
                    .disabled(live)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.preview_switch_press(cx);
                    }));
                editor = editor.child(
                    h_flex()
                        .flex_wrap()
                        .gap_4()
                        .items_center()
                        .child(
                            div()
                                .flex_grow(1.)
                                .flex_basis(rems(16.))
                                .min_w_0()
                                .child(self.depth_control(board, field, cx)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .rounded_lg()
                                .bg(cx.theme().sidebar)
                                .p_2()
                                .flex_grow(1.)
                                .flex_basis(rems(10.))
                                .min_w_0()
                                .child(preview)
                                .when(!cx.reduce_motion(), |col| col.child(demo)),
                        ),
                );
            }
            if board.live_travel && count == 1 {
                editor = editor.child(self.key_travel_meter(board, first.row, first.col, cx));
            }
            if !board.modes.is_empty() {
                let shown = self
                    .keyboard
                    .draft
                    .get("mode")
                    .copied()
                    .or_else(|| self.keyboard.shared("mode"));
                let mut modes = segmented(cx);
                for mode in &board.modes {
                    let value = mode.value;
                    modes = modes.child(self.chip(
                        format!("kb-mode-{value}"),
                        mode.label.clone(),
                        shown == Some(f64::from(value)),
                        cx,
                        move |app, cx| {
                            app.keyboard.set_depth("mode", f64::from(value));
                            cx.notify();
                        },
                    ));
                }
                editor = editor.child(super::device_page::divider(cx)).child(
                    h_flex()
                        .flex_wrap()
                        .gap_3()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(crate::i18n::text("Trigger")),
                        )
                        .child(modes),
                );
            }
            let mut extra = h_flex().flex_wrap().gap_4();
            for field in fields.iter().filter(|f| f.id != "travel") {
                extra = extra.child(
                    div()
                        .flex_grow(1.)
                        .flex_basis(rems(15.))
                        .min_w_0()
                        .child(self.depth_control(board, field, cx)),
                );
            }
            cards.push(editor.child(extra));
        }
        if !board.stored {
            cards.push(self.save_button("performance", cx));
        }
        cards
    }
}

#[derive(IntoElement)]
struct SwitchPreview {
    full: f32,
    threshold: Option<f32>,
    live: bool,
    sample: Option<f32>,
    started: Option<Instant>,
}

impl RenderOnce for SwitchPreview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let travel = |mm: f32| (mm / self.full.max(0.01)).clamp(0., 1.);
        let threshold = self.threshold.map(travel);
        let reduced = cx.reduce_motion();
        let demo = self
            .started
            .map(|t| t.elapsed().as_secs_f32())
            .filter(|t| *t < 1.);
        let target = if self.live {
            self.sample.map(travel).unwrap_or(0.)
        } else if let Some(t) = demo.filter(|_| !reduced) {
            // Ease down, hold briefly at the bottom, and release.
            let phase = (t / 0.39).min(1.).min(((1. - t) / 0.39).min(1.));
            phase * phase * (3. - 2. * phase)
        } else {
            threshold.unwrap_or(0.)
        };
        let depth = if reduced || demo.is_some() {
            target
        } else {
            gpui_kit::base::spring(
                "keyboard-switch-depth",
                target,
                gpui_kit::base::Spring::new(Duration::from_millis(170)),
                window,
                cx,
            )
            .clamp(0., 1.)
        };
        if !self.live && demo.is_some() && !reduced && window.is_window_active() {
            window.request_animation_frame();
        }
        let accent = cx.theme().primary;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let shell = cx.theme().group_box;
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let at = |x: f32, y: f32| point(bounds.center().x + px(x), bounds.top() + px(y));
                let block = |window: &mut Window, x, y, w, h, radius, colour: Hsla| {
                    window.paint_quad(
                        fill(Bounds::new(at(x, y), size(px(w), px(h))), colour)
                            .corner_radii(px(radius)),
                    );
                };
                let line = |window: &mut Window, points: &[(f32, f32)], width, colour: Hsla| {
                    let mut path = PathBuilder::stroke(px(width));
                    for (i, &(x, y)) in points.iter().enumerate() {
                        if i == 0 {
                            path.move_to(at(x, y));
                        } else {
                            path.line_to(at(x, y));
                        }
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, colour);
                    }
                };
                let y = 8. + 33. * depth;
                let active = threshold.is_some_and(|t| depth + 0.001 >= t)
                    && (!self.live || self.sample.is_some());
                let stem = if active { accent } else { muted };
                // Housing in section; the bottom remains fixed as the stem compresses the spring.
                block(window, -51., 47., 76., 51., 9., Hsla { a: 0.16, ..fg });
                block(window, -44., 48., 62., 43., 5., shell);
                let spring_top = y + 38.;
                let mut coil = vec![(-12., spring_top)];
                for i in 1..=8 {
                    coil.push((
                        if i % 2 == 0 { -22. } else { -4. },
                        spring_top + (89. - spring_top) * i as f32 / 9.,
                    ));
                }
                coil.push((-13., 89.));
                line(window, &coil, 2., stem);
                block(window, -24., y + 14., 22., 25., 3., stem);
                block(window, -55., y, 84., 19., 5., muted);
                block(window, -52., y, 78., 13., 4., fg);
                for i in 0..=4 {
                    let mark_y = 25. + 33. * i as f32 / 4.;
                    line(
                        window,
                        &[(42., mark_y), (if i % 2 == 0 { 53. } else { 48. }, mark_y)],
                        1.,
                        muted,
                    );
                }
                if let Some(mark) = threshold {
                    let mark_y = 25. + mark * 33.;
                    line(window, &[(29., mark_y), (54., mark_y)], 2., accent);
                    block(window, 52., mark_y - 2.5, 5., 5., 2.5, accent);
                }
            },
        )
        .w_full()
        .h(px(106.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn actuation_drafts_belong_to_the_selected_keys() {
        let board: Board = serde_json::from_value(json!({
            "layer":0, "layers":1, "width":2, "categories":[],
            "keys":[{"row":0,"col":0,"standardLabel":"Q","actuation":{"travel":1.44}},
                    {"row":0,"col":1,"standardLabel":"W","actuation":{"travel":0.40}}]
        }))
        .unwrap();
        assert_eq!(KeyboardPanel::initial_key(&board), Some((0, 1)));
        let mut panel = KeyboardPanel {
            board: Some(board),
            ..Default::default()
        };
        panel.set_selection(BTreeSet::from([(0, 1)]));
        panel.set_depth("travel", 0.41);
        assert_eq!(panel.shared("travel"), Some(0.40));
        assert_eq!(panel.draft.get("travel"), Some(&0.41));
        panel.set_depth("travel", 0.40);
        assert!(panel.draft.is_empty());
        panel.set_depth("travel", 0.42);
        panel.set_selection(BTreeSet::from([(0, 0), (0, 1)]));
        assert!(panel.draft.is_empty());
        assert_eq!(panel.shared("travel"), None);
        panel.set_depth("travel", 1.44);
        assert_eq!(panel.draft.get("travel"), Some(&1.44));
        panel.busy = true;
        panel.set_depth("travel", 2.0);
        assert_eq!(panel.draft.get("travel"), Some(&1.44));
    }
}
