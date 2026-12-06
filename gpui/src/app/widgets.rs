//! Small elements shared between pages.

use super::*;

/// Translates captions at presentation time, keeping raw device settings and saved IDs intact.
pub(crate) fn ui_text(value: impl Into<SharedString>) -> SharedString {
    let value = value.into();
    if crate::i18n::russian() { crate::i18n::tr(value.as_ref()).into() } else { value }
}

/// A small status badge: a faint accent-tinted pill with an accent dot and the
/// theme's own text colour. (The toolkit's `Tag::success()` is a fixed green
/// that ignores the palette and reads poorly on the Dynamic theme; coloured
/// text on a tint of itself falls under 4.5:1 on some wallpapers.)
pub(super) fn accent_badge(text: impl Into<SharedString>, accent: Hsla, ink: Hsla) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .bg(Hsla { a: 0.12, ..accent })
        .text_color(ink)
        .child(div().size(px(6.)).flex_none().rounded_full().bg(accent))
        .child(ui_text(text))
}

/// The track a row of chips sits in, so they read as one control.
pub(super) fn segmented(cx: &App) -> Div {
    h_flex()
        .flex_wrap()
        .max_w_full()
        .self_start()
        .gap_0p5()
        .p(px(3.))
        .rounded(px(8.))
        .bg(Hsla { a: 0.07, ..cx.theme().foreground })
}

/// The surface a group of settings sits on: solid enough that the backdrop art
/// does not run through the text.
pub(super) fn panel(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded(px(12.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(panel_surface(cx.theme().group_box, cx.theme().background.a, 0.82))
}

/// Reveal the backdrop as the window tint drops, while respecting a theme's own alpha.
pub(super) fn panel_surface(color: Hsla, window_opacity: f32, minimum_alpha: f32) -> Hsla {
    let minimum_window_opacity = MIN_OPACITY / 100.0;
    let transparency = ((1.0 - window_opacity) / (1.0 - minimum_window_opacity)).clamp(0.0, 1.0);
    let alpha = 1.0 - transparency * (1.0 - minimum_alpha);
    Hsla { a: color.a.min(alpha), ..color }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn translucent_windows_reveal_the_backdrop_through_cards() {
        let color = hsla(0.13, 0.2, 0.3, 1.0);
        for minimum_alpha in [0.45, 0.82] {
            assert_eq!(panel_surface(color, 1.0, minimum_alpha), color);
            let lowest = panel_surface(color, 0.4, minimum_alpha);
            assert!((lowest.a - minimum_alpha).abs() < 0.0001, "{lowest:?}");
            let middle = panel_surface(color, 0.7, minimum_alpha);
            assert!(lowest.a < middle.a && middle.a < color.a);
            let custom = Hsla { a: 0.25, ..color };
            assert_eq!(panel_surface(custom, 0.4, minimum_alpha), custom);
        }
    }
}

impl AppView {
    /// Mouse artwork in a `side` x `side` box. Placement is in fractions of
    /// the box (the Tauri app's `deviceArtStyle` normalisation, so every
    /// model's subject comes out a comparable size); `zoom` scales that up
    /// where the art should dominate.
    pub(super) fn device_art(&self, tile: &Tile, side: f32, zoom: f32) -> Div {
        let frame = div().relative().flex_none().w(px(side)).h(px(side)).overflow_hidden();
        if tile.keyboard && tile.key.eq_ignore_ascii_case("373b:105d") && tile.art.is_none() {
            // An offline outline of the actual 61-key ANSI layout.
            let unit = side / 16.0;
            let (case, cap) = (0x32353b, 0xe0e2e5);
            let mut board = div().absolute().top(px((side - unit * 5.4) / 2.0))
                .left(px(unit * 0.3)).w(px(unit * 15.4)).h(px(unit * 5.4))
                .rounded(px(unit * 0.22)).bg(rgb(case));
            for (row, widths) in [
                &[1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,2.][..],
                &[1.5,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.5],
                &[1.75,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,2.25],
                &[2.25,1.,1.,1.,1.,1.,1.,1.,1.,1.,1.,2.75],
                &[1.25,1.25,1.25,6.25,1.25,1.25,1.25,1.25],
            ].iter().enumerate() {
                let mut x = 0.24;
                for width in *widths {
                    board = board.child(div().absolute().left(px(x * unit)).top(px((row as f32 + 0.24) * unit))
                        .w(px((width - 0.08) * unit)).h(px(unit * 0.9)).rounded(px(unit * 0.12)).bg(rgb(cap)));
                    x += width;
                }
            }
            return frame.child(board);
        }
        if tile.keyboard && tile.art.is_none() {
            static PICTURE: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
                let bytes = include_bytes!("../../assets/unknown-keyboard.png");
                std::sync::Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
            });
            return frame.child(img(PICTURE.clone()).absolute().top_0().left_0().size(px(side)).object_fit(ObjectFit::Contain));
        }
        let Some(art) = &tile.art else { return frame };
        let image = img(art.path.clone());
        match &art.placement {
            Some(p) => {
                let h = p.height / 100.0 * zoom;
                let w = h * p.aspect;
                let left = 0.5 - w / 2.0 + p.offset_x / 100.0 * w;
                let top = 0.5 - h / 2.0 + p.offset_y / 100.0 * h;
                frame.child(
                    image
                        .absolute()
                        .left(relative(left))
                        .top(relative(top))
                        .w(relative(w))
                        .h(relative(h))
                        .object_fit(ObjectFit::Fill),
                )
            }
            None => frame.child(image.absolute().top_0().left_0().size(px(side)).object_fit(ObjectFit::Contain)),
        }
    }

    /// Selectable pill used for the page's option lists.
    pub(super) fn chip(
        &self,
        id: String,
        label: String,
        selected: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        self.named_chip(id, crate::i18n::tr(&label), selected, cx, on_click)
    }

    /// Renders a device or user-supplied display name without interpreting it as UI copy.
    pub(super) fn named_chip(
        &self,
        id: String,
        label: String,
        selected: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let fg = cx.theme().foreground;
        div()
            .id(SharedString::from(id))
            .cursor_pointer()
            .flex_none()
            .max_w_full()
            .px_3()
            .py_1()
            .rounded_md()
            .text_sm()
            .when(selected, |chip| chip.bg(fg).font_weight(FontWeight::SEMIBOLD).text_color(Hsla { a: 1.0, ..cx.theme().background }))
            .when(!selected, |chip| {
                chip.text_color(cx.theme().muted_foreground)
                    .hover(move |chip| chip.bg(Hsla { a: 0.07, ..fg }).text_color(fg))
            })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
    }

    /// A slider for a Buttons/Advanced/Performance control: accent-filled track
    /// and thumb, with its value in a fixed-width pill so rows line up.
    pub(super) fn control_slider_row(slider: Option<Entity<SliderState>>, value: String, cx: &mut Context<Self>) -> AnyElement {
        let accent = cx.theme().primary;
        let fg = cx.theme().foreground;
        h_flex()
            .gap_3()
            .items_center()
            .max_w_full()
            .children(slider.map(|s| div().w(px(200.)).max_w_full().child(Slider::new(&s).bg(accent).text_color(fg))))
            .child(
                div()
                    .min_w(px(64.))
                    .flex_none()
                    .text_sm()
                    .text_right()
                    .text_color(fg)
                    .child(value),
            )
            .into_any_element()
    }
}
