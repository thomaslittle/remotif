//! Single-layout-node equivalent of the Designer's independently shaped,
//! positively tracked characters. Avoid hundreds of flex and text elements in
//! small preview labels while keeping their original advances and pixel snapping.
use gpui::{prelude::*, *};

pub(super) struct TrackedText {
    pub text: String,
    pub gap: Pixels,
}

pub(super) struct Layout {
    glyphs: Vec<(Pixels, ShapedLine)>,
    line_height: Pixels,
}

impl IntoElement for TrackedText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for TrackedText {
    type RequestLayoutState = Layout;
    type PrepaintState = ();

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
    ) -> (LayoutId, Layout) {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.pixel_snap(
            style
                .line_height
                .to_pixels(font_size.into(), window.rem_size()),
        );
        let gap = window.pixel_snap(self.gap);
        let space = window.pixel_snap(font_size * 0.26 + self.gap);
        let scale = window.scale_factor();
        let mut width = px(0.);
        let mut glyphs = Vec::with_capacity(self.text.chars().count());
        for (i, ch) in self.text.chars().enumerate() {
            if ch == ' ' {
                width += space;
                continue;
            }
            if i > 0 {
                width += gap;
            }
            let text: SharedString = ch.to_string().into();
            let line = window.text_system().shape_line(
                text.clone(),
                font_size,
                &[style.to_run(text.len())],
                None,
            );
            // TextLayout rounds each independently measured character up, then
            // GPUI rounds a measured leaf up to the device pixel grid.
            let advance = px((f32::from(line.width().ceil()) * scale).ceil() / scale);
            glyphs.push((width, line));
            width += advance;
        }
        let mut style = Style::default();
        style.flex_shrink = 0.;
        let size = size(width, line_height);
        let id = window.request_measured_layout(style, move |_, _, _, _| size);
        let _ = cx;
        (
            id,
            Layout {
                glyphs,
                line_height,
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Layout,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Layout,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for (x, line) in &layout.glyphs {
            let origin = window.pixel_snap_point(bounds.origin + point(*x, px(0.)));
            if let Err(error) = line.paint(
                origin,
                layout.line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            ) {
                eprintln!("Designer text paint: {error}");
            }
        }
    }
}
