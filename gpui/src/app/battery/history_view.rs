//! Battery history uses the same surface, range controls and heading as
//! device settings. One column represents an hour, six hours or a local day.

use super::*;
use crate::app::{device_overview::card_title, device_page::divider, widgets::{panel, segmented}};

const HEIGHT: f32 = 100.0;

fn metric(title: &'static str, value: String, cx: &App) -> Div {
    div().flex().flex_col().flex_1().min_w(px(124.)).gap_1()
        .child(div().text_xs().text_color(cx.theme().muted_foreground).child(title))
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(cx.theme().foreground).child(value))
}

fn bucket_reading(b: &BatteryBucket, range: BatteryRange, now: u64) -> String {
    let time = format_bucket_label(b, range, now);
    if b.count == 0 {
        return crate::ui_format!("{time} · No readings", "{time} · Нет замеров");
    }
    let level = if b.min.round() == b.max.round() {
        format!("{:.0}%", b.last)
    } else {
        format!("{:.0}–{:.0}%", b.min, b.max)
    };
    let charging = if b.charging { label(" · charging", " · зарядка") } else { "" };
    format!("{time} · {level}{charging}")
}

impl AppView {
    pub(in crate::app) fn render_battery_graph(&self, key: &str, r: &DeviceReadout, cx: &mut Context<Self>) -> Div {
        let id = history_key(key, r);
        let now = now_unix();
        let range = self.battery.range;
        let samples: Vec<_> = self.battery.samples.get(&id).into_iter().flatten().copied().collect();
        let (edges, buckets) = build_buckets(&samples, range, now);
        let count: usize = buckets.iter().map(|b| b.count).sum();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().primary;
        let danger = cx.theme().danger;
        let green: Hsla = rgb(if cx.theme().background.l < 0.5 { 0x4ade80 } else { 0x15803d }).into();
        let range_control = segmented(cx).children(BatteryRange::ALL.into_iter().enumerate().map(|(i, choice)| {
            self.named_chip(
                format!("battery-range-{i}"), choice.label().into(), choice == range, cx,
                move |v, cx| {
                    v.battery.range = choice;
                    v.battery.hover = None;
                    cx.notify();
                },
            )
        }));
        let mut card = panel(cx).min_w_0().child(
            h_flex().justify_between().gap_2().flex_wrap()
                .child(h_flex().gap_2()
                    .child(Icon::new(IconName::BatteryMedium).size(px(16.)).text_color(muted))
                    .child(card_title(label("Battery history", "История заряда"), cx)))
                .child(range_control),
        );
        if let Some(saved) = self.battery.saved.get(&polling_key(key, r)) {
            let hz = saved.original;
            let title = if self.settings.battery_autopilot_enabled {
                crate::ui_format!("Battery saver · previous rate {hz} Hz", "Экономия заряда · прежняя частота {hz} Гц")
            } else {
                crate::ui_format!("Restoring {hz} Hz", "Восстанавливаем {hz} Гц")
            };
            card = card.child(h_flex().flex_wrap().justify_between().gap_2()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(fg).child(title))
                .child(Button::new("battery-restore").compact()
                    .label(label("Turn off and restore", "Отключить и вернуть"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.settings.battery_autopilot_enabled = false;
                        v.settings.save();
                        v.reconcile_battery_autopilot(cx);
                        cx.notify();
                    }))));
        }
        if count == 0 {
            return card.child(div().text_sm().text_color(muted).child(if samples.is_empty() {
                label("Readings are taken every five minutes while OpenMouse+ is running.",
                      "OpenMouse+ измеряет заряд каждые пять минут, пока приложение запущено.")
            } else {
                label("No readings in this period.", "За этот период нет замеров.")
            }));
        }
        let hovered = self.battery.hover.as_ref().filter(|(device, _)| *device == id).map(|(_, i)| *i);
        let detail = hovered.and_then(|i| buckets.get(i)).map_or_else(|| {
            let level = r.battery.unwrap_or_default();
            if r.full {
                label("Fully charged", "Зарядка завершена").to_owned()
            } else if r.charging {
                crate::ui_format!("{level:.0}% · Charging", "{level:.0}% · Зарядка")
            } else {
                crate::ui_format!("{level:.0}% · On battery", "{level:.0}% · От батареи")
            }
        }, |b| bucket_reading(b, range, now));
        card = card.child(
            h_flex().justify_between().gap_2().flex_wrap().text_xs()
                .child(div().font_weight(FontWeight::MEDIUM).text_color(fg).child(detail))
                .child(div().text_color(muted).child(crate::ui_format!("Readings · {count}", "Замеров · {count}"))),
        );

        // All columns, including gaps, have the same hit area. A missing
        // reading is a faint dash along the baseline rather than a zero.
        let mut plot = h_flex().relative().flex_1().min_w_0().h(px(HEIGHT));
        let mut marks = div().relative().w(px(26.)).flex_none().h(px(HEIGHT));
        for percent in [100, 50, 0] {
            let y = HEIGHT * (100 - percent) as f32 / 100.0;
            marks = marks.child(div().absolute().right_0().top(px(y - 8.)).text_xs().text_color(muted).child(percent.to_string()));
            plot = plot.child(div().absolute().top(px(y)).w_full().h(px(1.)).bg(Hsla { a: 0.1, ..fg }));
        }
        let threshold = self.settings.low_battery_threshold;
        if self.settings.low_battery_alert {
            plot = plot.child(div().absolute().w_full().h(px(1.)).top(px(HEIGHT * (1.0 - f32::from(threshold) / 100.0)))
                .bg(Hsla { a: 0.36, ..danger }));
        }
        for bucket in &buckets {
            let index = bucket.index;
            let device = id.clone();
            let active = hovered == Some(index);
            let color = if bucket.count == 0 { muted }
                else if bucket.charging { green }
                else if bucket.last <= f64::from(threshold) { danger } else { accent };
            let alpha = if bucket.count == 0 { 0.22 } else if active { 1.0 } else { 0.76 };
            let height = if bucket.count == 0 { 1.5 } else { (HEIGHT * bucket.last as f32 / 100.0).clamp(3., HEIGHT) };
            plot = plot.child(div()
                .id(SharedString::from(format!("battery-{key}-{index}")))
                .flex().flex_col().flex_1().min_w_0().h_full().justify_end().items_center()
                .when(active, |col| col.bg(Hsla { a: 0.065, ..fg }).rounded(px(3.)))
                .child(div().w(relative(0.70)).max_w(px(21.)).h(px(height)).rounded(px(3.)).bg(Hsla { a: alpha, ..color }))
                .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                    let which = Some((device.clone(), index));
                    if *over {
                        v.battery.hover = which;
                    } else if v.battery.hover == which {
                        v.battery.hover = None;
                    }
                    cx.notify();
                })));
        }
        let axis = h_flex().pl(px(38.)).justify_between().text_xs().text_color(muted)
            .children([0, 1, 2, 3, 4].map(|i| {
                let tick = edges[i * buckets.len() / 4];
                div().child(format_axis_tick(tick, range, i == 4))
            }));
        card = card
            .child(h_flex().gap_3().pt_1().child(marks).child(plot))
            .child(axis);
        let info = compute_battery_insights(&samples, now, r.battery, r.charging);
        let mut stats = h_flex().flex_wrap().gap_3();
        if r.full || (r.charging && r.battery.is_some_and(|p| p >= 99.5)) {
            stats = stats.child(metric(label("Charge", "Заряд"), "100%".to_owned(), cx));
        } else if r.charging {
            let time = info.est_to_full_secs.map(format_duration_short)
                .unwrap_or_else(|| label("Gathering data", "Сбор данных").to_owned());
            stats = stats.child(metric(label("Until full", "До полной зарядки"), time, cx));
            if let Some(rate) = info.charge_per_hour {
                stats = stats.child(metric(label("Charge rate", "Скорость зарядки"),
                    crate::ui_format!("{rate:.1}% per hour", "{rate:.1}% в час"), cx));
            }
        } else {
            let time = info.est_remaining_secs.map(|secs| format_use_hours(secs, USE_SHORT))
                .unwrap_or_else(|| label("Gathering data", "Сбор данных").to_owned());
            stats = stats.child(metric(label("Estimated use left", "Осталось работы"), time, cx));
            if let Some(rate) = info.drain_per_hour {
                stats = stats.child(metric(label("Average drain", "Средний расход"),
                    crate::ui_format!("{rate:.1}% per hour", "{rate:.1}% в час"), cx));
            }
            if let Some(last) = info.last_charged {
                stats = stats.child(metric(label("Last charged", "Последняя зарядка"), format_sample_time(last, now), cx));
            }
        }
        card = card.child(divider(cx)).child(stats);
        if count == 1 {
            card = card.child(div().text_xs().text_color(muted).child(label(
                "The forecast uses charge changes and active time. Readings are taken every five minutes.",
                "Прогноз учитывает изменение заряда и время работы. Замеры выполняются каждые пять минут.",
            )));
        }
        let visible = samples.partition_point(|s| s.at < edges[0]);
        let rates = drain_by_polling_rate(&samples[visible..]);
        if !rates.is_empty() {
            card = card.child(divider(cx))
                .child(div().text_xs().text_color(muted).child(label("Drain by polling rate", "Расход при разных частотах опроса")))
                .child(h_flex().flex_wrap().gap_3().children(rates.into_iter().map(|(hz, rate)| {
                    h_flex().gap_2().text_xs()
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(fg).child(crate::ui_format!("{hz} Hz", "{hz} Гц")))
                        .child(div().text_color(muted).child(crate::ui_format!("{rate:.1}%/h", "{rate:.1}%/ч")))
                })));
        }
        card
    }
}
