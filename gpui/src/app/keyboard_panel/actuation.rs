use super::*;
use std::time::Instant;

impl Field {
    fn step(&self) -> f64 {
        self.step.filter(|step| step.is_finite() && *step > 0.).unwrap_or(0.01)
    }

    // A slider moves in integer ticks. Only convert to the driver's units at
    // its boundary, including the last tick of a range with a fractional step.
    fn tick(&self, value: f64) -> f32 {
        (value / self.step()).round() as f32
    }

    fn value_at(&self, tick: f32) -> f64 {
        let value = f64::from(tick.round()) * self.step();
        ((value * 1e6).round() / 1e6).clamp(self.min, self.max)
    }

    fn number(&self, value: f64) -> String {
        let digits = if self.step() >= 1. { 0 } else {
            (2..=6).find(|&p| {
                let n = self.step() * 10_f64.powi(p);
                (n - n.round()).abs() < 1e-7
            }).unwrap_or(6) as usize
        };
        let text = format!("{value:.digits$}");
        if crate::i18n::russian() { text.replace('.', ",") } else { text }
    }

    fn display(&self, value: f64) -> String {
        let number = self.number(value);
        match self.unit.as_deref().unwrap_or("mm") {
            "" => number,
            "mm" => crate::ui_format!("{number} mm", "{number} мм"),
            unit => format!("{number} {unit}"),
        }
    }
}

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
        if self.busy || self.selected.is_empty() || self.board.as_ref().is_some_and(|b| b.actuation_read_only.is_some()) {
            return;
        }
        self.draft.remove(&format!("{field}Reset"));
        if self
            .shared(field)
            .is_some_and(|stored| (stored - value).abs() < 0.0005)
        {
            self.draft.remove(field);
        } else {
            self.draft.insert(field.into(), value);
        }
    }

    fn reset_depth(&mut self, field: &str) {
        if self.busy || self.selected.is_empty() {
            return;
        }
        self.draft.remove(field);
        self.draft.insert(format!("{field}Reset"), 1.);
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
        self.prepare_via_editor(window, cx);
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
            let value = field.tick(self.keyboard.field_values(board, &field).1);
            let min = field.tick(field.min);
            let max = field.tick(field.max);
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
                        .get(&field.id)
                        .is_some_and(|(active, _)| *active == sender)
                    {
                        this.keyboard
                            .set_depth(&field.id, field.value_at(value.end()));
                        cx.notify();
                    }
                }
            });
            self.keyboard.sliders.insert(field_id, (slider, sub));
        }
    }

    fn depth_control(&self, board: &Board, field: &Field, cx: &mut Context<Self>) -> Div {
        let (shown, from) = self.keyboard.field_values(board, field);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let resetting = self.keyboard.draft.contains_key(&format!("{}Reset", field.id));
        let value = if resetting {
            crate::i18n::text("Profile default").to_string()
        } else {
            shown.map(|n| field.display(n)).unwrap_or_else(|| crate::i18n::text("Mixed").to_owned())
        };
        let primary = field.id == "travel";
        let read_only = board.actuation_read_only.is_some();
        let nudge = |label: &'static str, by: f32, cx: &mut Context<Self>| {
            let next = field.value_at(field.tick(from) + by);
            let id = field.id.clone();
            Button::new(SharedString::from(format!("depth-{id}-{label}")))
                .compact()
                .ghost()
                .label(label)
                .disabled(self.keyboard.busy || read_only || (shown.is_some() && (next - from).abs() < 0.0005))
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
                    .flex_wrap()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(if primary && !resetting { 27. } else { 18. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if resetting || self.keyboard.draft.contains_key(&field.id) {
                                cx.theme().primary
                            } else {
                                fg
                            })
                            .child(value),
                    )
                    .child(nudge("−", -1., cx))
                    .child(nudge("+", 1., cx))
                    .when_some(field.reset.as_ref(), |row, label| {
                        let id = field.id.clone();
                        row.child(Button::new(SharedString::from(format!("kb-{id}-reset")))
                            .compact().ghost().label(ui_text(label.clone()))
                            .disabled(self.keyboard.busy || read_only || resetting)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.keyboard.reset_depth(&id);
                                cx.notify();
                            })))
                    }),
            )
            .children(self.keyboard.sliders.get(&field.id).map(|(slider, _)| {
                Slider::new(slider)
                    .bg(cx.theme().primary)
                    .text_color(fg)
                    .disabled(self.keyboard.busy || read_only)
            }))
            .child(
                h_flex()
                    .justify_between()
                    .text_xs()
                    .text_color(muted)
                    .child(field.display(field.min))
                    .child(field.display(field.max)),
            )
    }

    pub(super) fn render_actuation(&self, board: &Board, cx: &mut Context<Self>) -> Vec<Div> {
        let muted = cx.theme().muted_foreground;
        let count = self.keyboard.selected.len();
        let fields = board.fields();
        let travel = fields.iter().find(|f| f.id == "travel");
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
                        .filter(|key| key.actuation.is_some())
                        .filter(|key| {
                            names.is_some_and(|group| {
                                group.is_empty() || group.iter().any(|name| key.standard_label.eq_ignore_ascii_case(name))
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
                let field = travel?;
                if self.keyboard.selected.contains(&(key.row, key.col)) && self.keyboard.draft.contains_key("travelReset") {
                    return Some(crate::i18n::text("Default").into());
                }
                let draft = self
                    .keyboard
                    .selected
                    .contains(&(key.row, key.col))
                    .then(|| self.keyboard.draft.get("travel"))
                    .flatten();
                let value = draft.or_else(|| key.actuation.as_ref()?.get("travel"))?;
                Some(field.number(*value))
            },
            |key| {
                (self.keyboard.draft.contains_key("travel") || self.keyboard.draft.contains_key("travelReset"))
                    && self.keyboard.selected.contains(&(key.row, key.col))
            },
            cx,
            |app, row, col, extend, cx| {
                if !app.keyboard.board.as_ref().is_some_and(|b| {
                    b.keys.iter().any(|k| (k.row, k.col) == (row, col) && k.actuation.is_some())
                }) { return; }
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
            .children(board.actuation_read_only.as_ref().map(|reason| {
                div().text_sm().text_color(cx.theme().foreground).child(ui_text(reason.clone()))
            }))
            .child(div().text_xs().text_color(muted).child(crate::i18n::text(if travel.is_some() {
                "Select a key. Hold Ctrl to select several. Values are in millimetres."
            } else {
                "Select a key. Hold Ctrl to select several."
            })));
        let mut cards = vec![keys];
        if let Some(first) = first {
            let title = if count == 1 {
                let label = if first.standard_label.is_empty() { &first.label } else { &first.standard_label };
                crate::ui_format!("Key {}", "Клавиша {}", label)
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
                    .when(board.actuation_read_only.is_none(), |row| row.child(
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
                    )),
            );
            if let Some(field) = travel {
                let (shown, _) = self.keyboard.field_values(board, field);
                let live = self.keyboard.live_key.is_some();
                let sample = self.keyboard.live_sample.as_ref().map(|s| s.mm);
                let preview = SwitchPreview {
                    threshold: shown.filter(|_| !self.keyboard.draft.contains_key("travelReset")).map(|v| v as f32),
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
                let mut modes = segmented(cx).flex_wrap();
                for mode in &board.modes {
                    let value = mode.value;
                    if board.actuation_read_only.is_some() {
                        if shown == Some(f64::from(value)) {
                            modes = modes.child(div().text_sm().px_2().child(ui_text(mode.label.clone())));
                        }
                        continue;
                    }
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
                            div().flex().flex_col().min_w_0().flex_1()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(ui_text(board.mode_title.clone().unwrap_or_else(|| "Trigger".into())))
                                .children(board.mode_hint.as_ref().map(|hint| {
                                    div().text_xs().text_color(muted).font_weight(FontWeight::NORMAL).child(ui_text(hint.clone()))
                                })),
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
    fn steps_follow_the_driver_and_preserve_mad60_hundredths() {
        let mut field = Board::default().fields().remove(0);
        assert_eq!(field.value_at(field.tick(0.1 + 0.2) + 10.), 0.4);
        assert_eq!(field.value_at(field.tick(0.1) - 10.), 0.1);
        assert_eq!(field.value_at(field.tick(3.99) + 10.), 4.0);
        field.step = Some(0.001);
        assert_eq!(field.value_at(field.tick(1.) + 1.), 1.001);
        assert_eq!(field.number(1.001).replace(',', "."), "1.001");
        field.step = Some(0.1);
        assert_eq!(field.value_at(field.tick(1.23)), 1.2);
        field.step = Some(1.);
        field.unit = Some(String::new());
        field.max = 255.;
        assert_eq!(field.display(field.value_at(255.)), "255");
    }

    #[::core::prelude::v1::test]
    fn wooting_can_offer_modes_without_distance_fields_and_reset_a_single_override() {
        let board: Board = serde_json::from_value(json!({
            "layer":0, "layers":1, "width":1, "keys":[], "categories":[], "fields":[],
            "modes":[{"value":0, "label":"Follow profile"}]
        })).unwrap();
        assert!(board.fields().is_empty());
        let mut panel = KeyboardPanel { board: Some(board), ..Default::default() };
        panel.set_selection(BTreeSet::from([(1, 1)]));
        panel.set_depth("travel", 0.2);
        panel.reset_depth("travel");
        assert_eq!(panel.draft, BTreeMap::from([("travelReset".into(), 1.)]));
        panel.set_depth("travel", 1.1);
        assert_eq!(panel.draft, BTreeMap::from([("travel".into(), 1.1)]));
    }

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
