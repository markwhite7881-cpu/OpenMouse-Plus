//! Animate the existing layout box. An extra flex/grid container here would
//! change card widths and scroll geometry during the transition.
use super::route_motion::{Pose, Turn};
use gpui_kit::*;
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(super) struct Rows {
    pub(super) turn: Turn,
    pub(super) direction: f32,
    pub(super) elapsed: f32,
    visible: Rc<Cell<usize>>,
}

impl Rows {
    pub(super) fn new(turn: Turn, direction: f32, elapsed: f32) -> Self {
        Self {
            turn,
            direction,
            elapsed,
            visible: Rc::default(),
        }
    }

    pub(super) fn wrap(&self, child: impl IntoElement) -> AnyElement {
        MotionRow {
            child: child.into_any_element(),
            rows: Some(self.clone()),
            decoration: false,
        }
        .into_any_element()
    }

    pub(super) fn decoration(&self, child: impl IntoElement) -> AnyElement {
        MotionRow {
            child: child.into_any_element(),
            rows: Some(self.clone()),
            decoration: true,
        }
        .into_any_element()
    }
}

pub(super) fn hidden(child: impl IntoElement) -> AnyElement {
    MotionRow {
        child: child.into_any_element(),
        rows: None,
        decoration: false,
    }
    .into_any_element()
}

struct MotionRow {
    child: AnyElement,
    rows: Option<Rows>,
    decoration: bool,
}

impl IntoElement for MotionRow {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for MotionRow {
    type RequestLayoutState = ();
    type PrepaintState = Option<Pose>;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Pose> {
        let rows = self.rows.as_ref()?;
        if !bounds.intersects(&window.content_mask().bounds) {
            return None;
        }
        let order = rows.visible.get();
        if !self.decoration {
            rows.visible.set(order + 1);
        }
        let pose = rows.turn.row(rows.elapsed, order, rows.direction);
        window.with_element_offset(point(px(pose.x), px(pose.y)), |window| {
            self.child.prepaint(window, cx)
        });
        Some(pose)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        pose: &mut Option<Pose>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(pose) = pose {
            div().opacity(pose.opacity).interactivity().paint(
                None,
                None,
                bounds,
                None,
                window,
                cx,
                |_, window, cx| self.child.paint(window, cx),
            );
        }
    }
}
