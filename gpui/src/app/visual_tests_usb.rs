use super::*;
use crate::usb_topology::{
    analyze, HostController, RoutingSource, UsbDevice, UsbHub, UsbPort, UsbSpeed, UsbTopology,
};
use std::{cell::RefCell, collections::BTreeMap};

#[::core::prelude::v1::test]
#[ignore = "captures the native Russian USB port guide at compact and wide widths"]
fn native_usb_layout_review() {
    run_windows_review(Review::Usb);
}

thread_local! {
    pub(in crate::app) static CARD_BOUNDS: RefCell<Vec<Bounds<Pixels>>> = const { RefCell::new(Vec::new()) };
    static CARD_CONTENT: RefCell<BTreeMap<String, Vec<Bounds<Pixels>>>> = const { RefCell::new(BTreeMap::new()) };
}

pub(in crate::app) fn track_card(card: Div, heading: String) -> Div {
    card.on_children_prepainted(move |children, _, _| {
        CARD_CONTENT.with_borrow_mut(|content| content.insert(heading.clone(), children));
    })
}

fn verify_guide(columns: usize, viewport: Size<Pixels>) -> Result<()> {
    let cards = CARD_BOUNDS.with_borrow(Clone::clone);
    let content = CARD_CONTENT.with_borrow(Clone::clone);
    ensure!(
        cards.len() == 4 && content.len() == 4,
        "port guide incomplete"
    );
    let row = cards
        .iter()
        .take_while(|card| card.top() == cards[0].top())
        .count();
    ensure!(
        row == columns,
        "expected {columns} port guide columns, got {row}"
    );
    ensure!(
        cards[0].top() >= px(0.) && cards[3].bottom() <= viewport.height,
        "guide is only partly visible in the capture"
    );
    for (card, (title, elements)) in cards.iter().zip(content) {
        let [heading, badge, summary] = elements.as_slice() else {
            anyhow::bail!("missing guide content for {title}")
        };
        ensure!(
            card.left() >= px(0.) && card.right() <= viewport.width,
            "{title} extends outside the window"
        );
        for inner in [heading, badge, summary] {
            ensure!(
                inner.is_contained_within(card),
                "{title} content lies outside its card"
            );
        }
        ensure!(
            heading.bottom() <= badge.top() && badge.bottom() <= summary.top(),
            "{title} overlaps its badge or summary"
        );
    }
    Ok(())
}

fn topology() -> UsbTopology {
    let mouse = UsbDevice {
        name: "Wireless Gaming Mouse Receiver".into(),
        vendor_id: 0x046d,
        product_id: 0xc547,
        manufacturer: None,
        instance_id: None,
        is_hub: false,
        is_mouse: true,
        is_primary_mouse: true,
        is_keyboard: false,
        is_openmouse_supported: false,
        openmouse_brand: None,
        usb_version: None,
        max_power_ma: Some(100),
        polling_rate_hz: Some(8000),
        polling_interval_us: Some(125),
        has_isochronous: false,
        open_pipes: 1,
        hub: None,
    };
    let port = |number, device: Option<UsbDevice>| UsbPort {
        port_number: number,
        is_connected: device.is_some(),
        speed: device.as_ref().map(|_| UsbSpeed::High),
        user_connectable: Some(true),
        physical_location: None,
        companion_port: None,
        supported_usb3: Some(true),
        device,
    };
    let controller = HostController {
        id: "fixture-cpu".into(),
        name: "AMD xHCI Controller".into(),
        vendor_id: Some(0x1022),
        device_id: Some(0x15b6),
        pci_bus: None,
        pci_device: None,
        pci_function: None,
        pci_location: None,
        pcie_ancestors: vec![],
        routing: RoutingSource::Cpu,
        routing_reason: String::new(),
        root_hub: Some(UsbHub {
            name: "Root hub".into(),
            is_root: true,
            port_count: 2,
            ports: vec![port(1, Some(mouse)), port(2, None)],
        }),
        stats: crate::usb_topology::ControllerStats {
            connected_device_count: 1,
            open_user_ports: 1,
            total_power_ma: 100,
            ..Default::default()
        },
    };
    UsbTopology {
        platform: "Windows".into(),
        cpu_name: Some("AMD Ryzen 9".into()),
        usb_selective_suspend: Some(true),
        controllers: vec![controller],
    }
}

pub(super) async fn review(
    hwnd: usize,
    handle: AnyWindowHandle,
    view: Entity<AppView>,
    out: PathBuf,
    cx: &mut AsyncApp,
) -> Result<()> {
    std::fs::create_dir_all(&out)?;
    let topology = topology();
    view.update(cx, |app, cx| {
        app.usb_map.advice = Some(analyze(&topology));
        app.usb_map.topology = Some(topology);
        app.set_page(Page::UsbMap, cx);
    });
    for (label, width) in [("compact", 980.), ("wide", 1440.)] {
        cx.update_window(handle, |_, window, cx| {
            window.resize(size(px(width), px(790.)));
            crate::theme::apply_choice(ThemeChoice::Dark, None, 100., 1., None, Some(window), cx);
        })?;
        for (section, wheel) in [("map", 5000.), ("guide", -5000.)] {
            for _ in 0..4 {
                futures_timer::Delay::new(Duration::from_millis(180)).await;
                cx.update_window(handle, |_, window, cx| {
                    let viewport = window.viewport_size();
                    window.dispatch_event(
                        PlatformInput::ScrollWheel(ScrollWheelEvent {
                            position: point(viewport.width * 0.7, viewport.height * 0.7),
                            delta: ScrollDelta::Pixels(point(px(0.), px(wheel))),
                            ..Default::default()
                        }),
                        cx,
                    );
                })?;
            }
            still(hwnd, out.join(format!("usb-{label}-{section}.png")), cx).await?;
            if section == "guide" {
                let (viewport, scale) = cx.update_window(handle, |_, window, _| {
                    (window.viewport_size(), window.scale_factor())
                })?;
                eprintln!("USB {label}: {viewport:?}, OS scale {scale}");
                verify_guide(if label == "compact" { 1 } else { 2 }, viewport)?;
            }
        }
    }
    Ok(())
}
