//! Hardware detected by the desktop driver and the protocol catalogs bundled with this build.

use crate::app::widgets::ui_text;
use super::*;
use gpui_kit::component::collapsible::Collapsible;
use std::sync::LazyLock;

struct Protocol {
    version: String,
    families: Vec<&'static str>,
}

impl Protocol {
    fn from_package(manifest: &str, readme: &'static str) -> Self {
        #[derive(serde::Deserialize)]
        struct Manifest {
            version: String,
        }
        let version = serde_json::from_str::<Manifest>(manifest)
            .expect("bundled driver package must have a version")
            .version;
        let mut families: Vec<_> = readme
            .split_once("## Protocol entry points")
            .map(|(_, section)| section)
            .unwrap_or_default()
            .lines()
            .skip_while(|line| !line.starts_with('|'))
            .take_while(|line| line.starts_with('|'))
            .filter(|line| line.contains("`@openmouse/"))
            .filter_map(|line| line.split('|').nth(1))
            .map(str::trim)
            .collect();
        families.sort_unstable();
        families.dedup();
        Self { version, families }
    }
}

static MICE: LazyLock<Protocol> = LazyLock::new(|| {
    Protocol::from_package(
        include_str!("../../../node_modules/@openmouse/protocol/package.json"),
        include_str!("../../../node_modules/@openmouse/protocol/README.md"),
    )
});
static KEYBOARDS: LazyLock<Protocol> = LazyLock::new(|| {
    Protocol::from_package(
        include_str!("../../../node_modules/@openmouse/keyboard-protocol/package.json"),
        include_str!("../../../node_modules/@openmouse/keyboard-protocol/README.md"),
    )
});

#[derive(IntoElement)]
struct ProtocolCard {
    id: &'static str,
    title: &'static str,
    protocol: &'static Protocol,
}

impl RenderOnce for ProtocolCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let expanded = window.use_keyed_state(self.id, cx, |_, _| false);
        let open = *expanded.read(cx);
        let families = &self.protocol.families;
        let muted = cx.theme().muted_foreground;
        let title = h_flex()
            .justify_between()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(ui_text(self.title)),
                    )
                    .child(div().text_xs().text_color(muted).child(crate::ui_format!(
                        "Version {} · {} documented protocol families", "Версия {} · Описано семейств протоколов: {}",
                        self.protocol.version,
                        families.len()
                    ))),
            )
            .child(
                Button::new((ElementId::from(self.id), "browse"))
                    .compact()
                    .label(ui_text(if open { "Hide list" } else { "Browse list" }))
                    .disabled(families.is_empty())
                    .on_click(move |_, _, cx| {
                        expanded.update(cx, |value, cx| {
                            *value = !*value;
                            cx.notify();
                        })
                    }),
            );
        // Keep the read-only labels measurable while closing. The spring can
        // reverse from the exact displayed height, including after a resize.
        let list = h_flex().flex_wrap().gap_2().pt_3().children(families.iter().map(|&family| {
            div().min_w(px(196.)).flex_1().px_2().py_1().text_sm().child(family)
        }));
        panel(cx).child(
            Collapsible::new()
                .motion_id((ElementId::from(self.id), "protocol-list"))
                .open(open)
                .child(title)
                .content(list),
        )
    }
}

impl AppView {
    pub(super) fn render_support(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let open_devices = Button::new("support-open-overview")
            .compact()
            .label(crate::i18n::text("Open devices"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.devices.open = None;
                this.set_page(Page::Overview, cx);
            }));
        let mut detected = panel(cx).child(
            h_flex()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(crate::i18n::text("Detected on this computer")),
                )
                .child(open_devices),
        );
        if self.devices.tiles.is_empty() {
            let hint = if self.devices.scanning {
                "Scanning for mice, keyboards and receivers…".to_string()
            } else if let Some(error) = &self.devices.error {
                crate::ui_format!("Device scan failed. {error}", "Ошибка поиска устройств. {error}", error = crate::i18n::tr(&error.to_string()))
            } else {
                "No matching devices detected. Connect a mouse, keyboard or receiver and scan in Devices.".to_string()
            };
            detected = detected.child(div().text_sm().text_color(muted).child(ui_text(hint)));
        }
        for tile in &self.devices.tiles {
            let key = tile.key.clone();
            let kind = crate::i18n::text(if tile.keyboard { "Keyboard" } else { "Mouse" });
            let name = if tile.name.trim().is_empty() {
                kind.to_owned()
            } else {
                tile.name.clone()
            };
            let state = match &tile.status {
                TileStatus::Connected(_) => "Connected",
                TileStatus::Connecting => "Connecting…",
                TileStatus::Failed(_) => "Connection failed",
                TileStatus::Idle => "Available",
            };
            let details = [kind, tile.display_brand.as_str(), crate::i18n::text(state)]
                .into_iter()
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            detected = detected.child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .pt_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .flex_1()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name))
                            .child(div().text_xs().text_color(muted).child(details)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("support-device-{key}")))
                            .compact()
                            .ghost()
                            .label(crate::i18n::text("View device"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_page(Page::Overview, cx);
                                this.open_device(&key, cx);
                            })),
                    ),
            );
        }
        let catalog = div().flex().flex_col().gap_3()
            .child(self.motion.row(div().text_base().font_weight(FontWeight::SEMIBOLD).child(crate::i18n::text("Bundled protocols"))))
            .child(self.motion.row(div().text_sm().text_color(muted).child(crate::i18n::text("These families come from the installed drivers. Available controls depend on the model and firmware."))))
            .child(self.motion.row(ProtocolCard { id: "support-mice", title: "Mouse protocol", protocol: &MICE }))
            .child(self.motion.row(ProtocolCard { id: "support-keyboards", title: "Keyboard protocol", protocol: &KEYBOARDS }));
        div()
            .id("support-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .child(
                div()
                    .w_full()
                    .max_w(px(920.))
                    .p(px(PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(self.motion.row(super::settings_page::page_heading(
                        "Hardware support",
                        "Check detected devices and browse driver coverage.",
                        cx,
                    )))
                    .child(self.motion.row(Button::new("support-catalog").compact().label(crate::i18n::text("Device catalog")).on_click(cx.listener(|this, _, _, cx| { this.support_catalog_open = true; cx.notify(); }))))
                    .child(self.motion.row(detected))
                    .child(catalog),
            )
            .into_any_element()
    }
}
