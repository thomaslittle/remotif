//! Shell building blocks shared by every page: type roles, rows, cards, badges
//! and states. Colors come from `theme`; no view hard-codes a hex value.
use crate::{chrome, theme::*};
use gpui::{prelude::*, *};

/// Lucide glyph at the shell's 16px icon size, muted by default.
pub fn icon(svg: &'static [u8]) -> Svg {
    bezel::icons::icon(svg)
        .size(px(16.))
        .flex_shrink_0()
        .text_color(rgb(pal().text_2))
}

/// Outfit Light display title, the one oversized type role (56–80px, −0.03em).
pub fn display(text: &str, size: f32) -> Div {
    tracked_text(text, size, 300., -0.03).text_color(rgb(pal().text_1))
}

/// Uppercase 11px/500 group header, +0.12em, faint ink. Only inspector group
/// headers and onboarding step counters; field labels use [`field_label`].
pub fn eyebrow(text: &str) -> Div {
    tracked_text(&text.to_uppercase(), 11., 500., 0.12).text_color(rgb(pal().text_3))
}

/// SemiBold 15/22 card heading. One step under the 20px page title, so a card
/// never competes with the page it sits on.
pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(pal().text_1))
        .child(text.into())
}

/// SemiBold 13px card or row title.
pub fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(pal().text_1))
        .truncate()
        .child(text.into())
}

pub fn body(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(rgb(pal().text_2))
        .child(text.into())
}

/// 12/16 provenance and timestamp line in faint ink.
pub fn meta(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(rgb(pal().text_3))
        .child(text.into())
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// SemiBold 15/22 group heading inside a page or inspector ("Your designs",
/// "Templates", "Typography"). Same metrics as [`heading`]; named for intent.
pub fn section(title_text: impl Into<SharedString>) -> Div {
    heading(title_text).flex_shrink_0()
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// A section heading with an optional trailing action (a link or one button),
/// then its content `SECTION_INNER_GAP` below.
pub fn section_block(
    title_text: impl Into<SharedString>,
    trailing: Option<AnyElement>,
    content: impl IntoElement,
) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(SECTION_INNER_GAP))
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(section(title_text).min_w_0().truncate())
                .children(trailing),
        )
        .child(content)
}

/// Sentence-case 12/16/500 label above every inspector and form control.
pub fn field_label(text: impl Into<SharedString>) -> Div {
    div()
        .flex_shrink_0()
        .min_w_0()
        .truncate()
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(pal().text_2))
        .child(text.into())
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Center workspace body: 24 horizontal, 20 top, 24 bottom, 24 between sections.
pub fn page_body() -> Div {
    div()
        .w_full()
        .min_w_0()
        .px(px(PAGE_PAD_X))
        .pt(px(PAGE_PAD_TOP))
        .pb(px(PAGE_PAD_BOTTOM))
        .flex()
        .flex_col()
        .gap(px(SECTION_GAP))
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// The only side-panel inset (inspector, Motif dock, popovers): 16 on every
/// side, 16 between children. Nothing renders edge to edge inside a side panel
/// except a full-bleed [`divider`].
pub fn panel_body() -> Div {
    div()
        .w_full()
        .min_w_0()
        .px(px(PANEL_PAD))
        .pt(px(PANEL_PAD))
        .pb(px(PANEL_PAD))
        .flex()
        .flex_col()
        .gap(px(PANEL_PAD))
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// An inspector group: a section heading, then its fields 12px apart.
pub fn inspector_group(
    title_text: impl Into<SharedString>,
    children: impl IntoIterator<Item = AnyElement>,
) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(SECTION_INNER_GAP))
        .child(section(title_text))
        .children(children)
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Fields laid out in `columns` equal columns with 12px gaps both ways
/// (Position & size is a 2x2 grid).
pub fn field_grid(columns: u16, children: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .grid()
        .grid_cols(columns.max(1))
        .gap(px(FIELD_GAP))
        .children(children)
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// A group that sits inside a card: `surface_2` fill, 8px radius, no border,
/// 12px padding. Use it instead of nesting another bordered card.
pub fn inner_group() -> Div {
    div()
        .w_full()
        .min_w_0()
        .p(px(12.))
        .rounded(px(RADIUS_GROUP))
        .bg(crate::window_effects::surface(pal().surface_2))
}

thread_local! {static GROUP: std::cell::Cell<Option<&'static str>> = const {std::cell::Cell::new(None)};}

/// The shell names the sidebar group of the page being rendered, so every
/// page header shows the same "Group › Title" breadcrumb (design.md).
pub fn set_group(label: Option<&'static str>) {
    GROUP.with(|group| group.set(label));
}

/// Compact page header: "Group › Title", one muted line, optional actions.
/// The display role is reserved for the Home overview; `_size` is ignored.
pub fn page_header(
    eyebrow_text: &str,
    title_text: &str,
    subtitle: impl Into<SharedString>,
    _size: f32,
    actions: Option<AnyElement>,
) -> Div {
    let group: SharedString = GROUP
        .with(|group| group.get())
        .map(SharedString::from)
        .unwrap_or_else(|| SharedString::from(eyebrow_text.to_owned()));
    div()
        .debug_selector(|| "page-header".into())
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(14.))
                                .line_height(px(28.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(pal().text_3))
                                .child(group),
                        )
                        .child(
                            bezel::icons::icon(bezel::icons::glyph::ChevronRight)
                                .size(px(14.))
                                .flex_shrink_0()
                                .text_color(rgb(pal().text_3)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(20.))
                                .line_height(px(28.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(pal().text_1))
                                .child(title_text.to_owned()),
                        ),
                )
                .child(body(subtitle).truncate()),
        )
        .when_some(actions, |d, actions| {
            d.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(actions),
            )
        })
}

/// A bounded pane for content that can grow: it never pushes the page taller,
/// it scrolls inside. Give it an id and `overflow_y_scroll` at the call site.
pub fn pane() -> Div {
    card().min_h_0().flex().flex_col().overflow_hidden()
}

/// Section label above a pane or group of controls.
pub fn label(text: &str) -> Div {
    eyebrow(text).flex_shrink_0()
}

/// A single-column form field for the narrow inspector pane. The label sits
/// above its full-width control so short labels do not consume most of the
/// available input width.
///
/// Adapted from GPUI Kit's `Field` vertical composition (Apache-2.0); this
/// keeps Remotif's Bezel control behavior and palette. See
/// `editor/THIRD_PARTY_NOTICES.md` for attribution and license.
pub fn form_field(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(LABEL_GAP))
        .child(field_label(label))
        .child(div().w_full().min_w_0().child(control))
}

/// Raised card: flat fill, 1px hairline, 10px radius.
pub fn card() -> Div {
    div()
        .bg(crate::window_effects::surface(pal().surface_1))
        .border(px(hairline()))
        .border_color(rgb(pal().border))
        .rounded(px(RADIUS))
}

/// A hairline between sections that bleeds to its container's edges.
pub fn divider() -> Div {
    div()
        .h(px(hairline()))
        .w_full()
        .flex_shrink_0()
        .bg(rgb(pal().border))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Neutral,
    Amber,
    Success,
}

/// Status chip: 20px, 6px radius, 11px/500.
pub fn badge(text: impl Into<SharedString>, tone: Tone) -> Div {
    let (ink, fill) = match tone {
        Tone::Neutral => (rgb(pal().text_2).into(), rgb(pal().surface_2).into()),
        Tone::Amber => (rgb(ACCENT).into(), alpha(ACCENT, 0.12)),
        Tone::Success => (rgb(GREEN).into(), alpha(GREEN, 0.12)),
    };
    let ink: Hsla = ink;
    let fill: Hsla = fill;
    div()
        .h(px(20.))
        .px(px(8.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .bg(fill)
        .text_color(ink)
        .text_size(px(11.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

pub fn dot(color: u32) -> Div {
    div()
        .size(px(6.))
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(color))
}

/// 56px list row: optional leading icon, title over description, trailing slot.
pub fn row(
    id: impl Into<ElementId>,
    lead: Option<&'static [u8]>,
    title_text: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(56.))
        .flex_shrink_0()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(RADIUS_CONTROL))
        .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
        .when_some(lead, |d, lead| {
            d.child(
                div()
                    .size(px(32.))
                    .flex_shrink_0()
                    .rounded(px(RADIUS_CONTROL))
                    .bg(crate::window_effects::surface(pal().surface_2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(lead)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(title(title_text).font_weight(FontWeight::MEDIUM))
                .child(meta(description).truncate()),
        )
}

/// Same row as [`row`], but the description wraps instead of being clipped.
pub fn row_wrap(
    id: impl Into<ElementId>,
    lead: Option<&'static [u8]>,
    title_text: impl Into<SharedString>,
    description: impl Into<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(56.))
        .flex_shrink_0()
        .px(px(12.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(RADIUS_CONTROL))
        .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
        .when_some(lead, |d, lead| {
            d.child(
                div()
                    .size(px(32.))
                    .flex_shrink_0()
                    .rounded(px(RADIUS_CONTROL))
                    .bg(crate::window_effects::surface(pal().surface_2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(lead)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(pal().text_1))
                        .child(title_text.into()),
                )
                .child(meta(description)),
        )
}

/// Segmented control: 28px track, 24px segments, the selected one visibly
/// selected (amber tint, focus-color border, `text_1`). Each segment is a radio
/// button and a tab stop; Left/Right move the selection.
pub fn segmented(
    id: &'static str,
    labels: &[&'static str],
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let count = labels.len();
    segment_track()
        .w_full()
        .debug_selector(move || id.into())
        .children(labels.iter().enumerate().map(|(index, label)| {
            let click = on_select.clone();
            let keys = on_select.clone();
            crate::components::segment(
                SharedString::from(format!("{id}-{index}")),
                *label,
                index == selected,
            )
            .debug_selector(move || format!("{id}-{index}"))
            .on_click(move |_, window, cx| click(index, window, cx))
            .on_key_down(move |event, window, cx| {
                let next = match event.keystroke.key.as_str() {
                    "left" if index > 0 => index - 1,
                    "right" if index + 1 < count => index + 1,
                    _ => return,
                };
                cx.stop_propagation();
                keys(next, window, cx);
                if next > index {
                    window.focus_next(cx);
                } else {
                    window.focus_prev(cx);
                }
            })
        }))
}

/// The recessed track behind [`crate::components::segment`]s: 28px tall, 2px
/// inset, canvas fill with a hairline so the raised segment reads at a glance.
pub fn segment_track() -> Div {
    div()
        .h(px(CONTROL_H_COMPACT))
        .flex_shrink_0()
        .p(px(2.))
        .flex()
        .items_center()
        .gap(px(2.))
        .rounded(px(RADIUS_CONTROL + 2.))
        .bg(crate::window_effects::surface(pal().canvas))
        .border(px(hairline()))
        .border_color(rgb(pal().border))
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Inline notice tone. `Info` is neutral ink: "demo", "no TV selected" and
/// "loading" are never red.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeTone {
    Info,
    Warning,
    Error,
    Success,
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// One-line inline notice: 8px radius, 12px padding, 16px icon, body copy and
/// an optional trailing action. Replaces red body text and toasts used for
/// persistent conditions.
pub fn notice(
    tone: NoticeTone,
    text: impl Into<SharedString>,
    action: Option<AnyElement>,
) -> Div {
    let (glyph, ink, fill): (&'static [u8], Hsla, Hsla) = match tone {
        NoticeTone::Info => (
            bezel::icons::glyph::Info,
            rgb(pal().text_2).into(),
            rgb(pal().surface_2).into(),
        ),
        NoticeTone::Warning => (
            bezel::icons::glyph::TriangleAlert,
            rgb(ACCENT).into(),
            alpha(ACCENT, 0.12),
        ),
        NoticeTone::Error => (
            bezel::icons::glyph::TriangleAlert,
            rgb(ERROR).into(),
            alpha(ERROR, 0.10),
        ),
        NoticeTone::Success => (
            bezel::icons::glyph::CircleCheck,
            rgb(GREEN).into(),
            alpha(GREEN, 0.10),
        ),
    };
    // Body copy stays readable ink on tinted fills; the icon carries the tone.
    let body_ink: Hsla = match tone {
        NoticeTone::Info => rgb(pal().text_2).into(),
        NoticeTone::Warning | NoticeTone::Error => ink,
        NoticeTone::Success => rgb(pal().text_1).into(),
    };
    div()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .p(px(12.))
        .rounded(px(RADIUS_GROUP))
        .bg(fill)
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(glyph).text_color(ink))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(20.))
                .text_color(body_ink)
                .child(text.into()),
        )
        .when_some(action, |d, action| d.child(div().flex_shrink_0().child(action)))
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Where an image of a TV or design came from. Every such image carries exactly
/// one [`provenance`] caption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provenance {
    LocalLayout,
    TvScreenshot,
    TvScreensaver,
    Template,
    Demo,
    DemoData,
}
#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
impl Provenance {
    /// The fixed caption; `detail` is the capture time for TV captures.
    pub fn caption(self, detail: Option<&str>) -> String {
        let detail = detail.map(str::trim).filter(|value| !value.is_empty());
        match (self, detail) {
            (Self::LocalLayout, _) => "Layout preview · rendered on this computer".into(),
            (Self::TvScreenshot, Some(time)) => format!("TV screenshot · {time}"),
            (Self::TvScreenshot, None) => "TV screenshot".into(),
            (Self::TvScreensaver, Some(time)) => {
                format!("TV is showing its screensaver · {time}")
            }
            (Self::TvScreensaver, None) => "TV is showing its screensaver".into(),
            (Self::Template, _) => "Template preview".into(),
            (Self::Demo, _) => "Demo image · not your TV".into(),
            (Self::DemoData, _) => "Demo data · not your TV".into(),
        }
    }
    fn glyph(self) -> &'static [u8] {
        use bezel::icons::glyph;
        match self {
            Self::LocalLayout | Self::Template => glyph::LayoutDashboard,
            Self::TvScreenshot => glyph::Camera,
            Self::TvScreensaver => glyph::Wallpaper,
            Self::Demo | Self::DemoData => glyph::Info,
        }
    }
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Single 12px faint caption with a 14px leading icon, under an image.
pub fn provenance(kind: Provenance, detail: Option<String>) -> Div {
    let caption = kind.caption(detail.as_deref());
    div()
        .min_w_0()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .debug_selector(|| "image-provenance".into())
        .child(icon(kind.glyph()).size(px(ICON_SM)).text_color(rgb(pal().text_3)))
        .child(meta(caption).min_w_0().truncate())
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Collapsed-by-default disclosure ("Technical details", "Advanced"): one row
/// with a chevron, the title and a one-line faint summary. `open` is the
/// initial state; the row remembers the user's choice by `id`.
pub fn disclosure(
    id: impl Into<SharedString>,
    title_text: impl Into<SharedString>,
    summary: impl Into<SharedString>,
    open: bool,
    body: impl IntoElement,
) -> Disclosure {
    Disclosure {
        id: id.into(),
        title: title_text.into(),
        summary: summary.into(),
        open,
        body: body.into_any_element(),
    }
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
#[derive(IntoElement)]
pub struct Disclosure {
    id: SharedString,
    title: SharedString,
    summary: SharedString,
    open: bool,
    body: AnyElement,
}
impl RenderOnce for Disclosure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(
            SharedString::from(format!("disclosure-{}", self.id)),
            cx,
            |_, _| self.open,
        );
        let open = *state.read(cx);
        let id = self.id.clone();
        let row_id: ElementId = SharedString::from(format!("{}-toggle", self.id)).into();
        let row_selector = format!("{}-toggle", self.id);
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .debug_selector(move || id.to_string())
            .child(
                gpui_base::Button::new(row_id.clone())
                    .debug_selector(move || row_selector.clone())
                    .role(Role::Button)
                    .accessibility_label(self.title.clone())
                    .aria_expanded(open)
                    .w_full()
                    .min_w_0()
                    .h(px(CONTROL_H))
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(RADIUS_CONTROL))
                    .cursor_pointer()
                    .tab_index(0)
                    .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
                    .focus_visible(focus_ring)
                    .when(keyboard_mode(), |d| d.focus(focus_ring))
                    .child(
                        icon(if open {
                            bezel::icons::glyph::ChevronDown
                        } else {
                            bezel::icons::glyph::ChevronRight
                        })
                        .size(px(ICON_SM)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal().text_1))
                            .child(self.title),
                    )
                    .when(!self.summary.is_empty(), |d| {
                        d.child(meta(self.summary).flex_1().min_w_0().truncate())
                    })
                    .on_click(move |_, _, cx| state.update(cx, |open, cx| {
                        *open = !*open;
                        cx.notify();
                    })),
            )
            .when(open, |d| {
                d.child(div().w_full().min_w_0().pl(px(26.)).child(self.body))
            })
    }
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// 28px colour swatch plus hex input; the swatch opens the shared HSV picker.
/// An empty value means "inherit" and shows a checker swatch.
pub fn swatch_field(
    id: impl Into<SharedString>,
    value: impl Into<String>,
    on_change: impl Fn(&str, &mut Window, &mut App) + 'static,
) -> crate::color_picker::SwatchField {
    crate::color_picker::SwatchField::new(id, value, on_change)
}

#[allow(dead_code)] // Visual-system API (WP1); pages adopt it next.
/// Tabular-figure numeric value: 13/20/500 primary ink (inspector values,
/// storage numbers).
pub fn numeric(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(pal().text_1))
        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
        .child(text.into())
}

/// Empty / disconnected / error state: icon, one line, one reason, one action.
pub fn empty_state(
    lead: &'static [u8],
    title_text: impl Into<SharedString>,
    reason: impl Into<SharedString>,
    action: Option<AnyElement>,
) -> Div {
    div()
        .py(px(48.))
        .px(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .size(px(40.))
                .rounded(px(RADIUS))
                .bg(crate::window_effects::surface(pal().surface_2))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(lead).size(px(ICON_LG))),
        )
        .child(title(title_text))
        .child(body(reason).text_center())
        .when_some(action, |d, action| d.child(div().pt(px(8.)).child(action)))
}

/// Thin progress meter.
pub fn meter(fraction: f32, color: u32) -> Div {
    div()
        .h(px(4.))
        .w_full()
        .rounded_full()
        .bg(crate::window_effects::surface(pal().surface_2))
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0., 1.)))
                .rounded_full()
                .bg(rgb(color)),
        )
}

/// Keyboard hint chip.
pub fn kbd(text: &'static str) -> Div {
    div()
        .h(px(20.))
        .px(px(6.))
        .flex()
        .items_center()
        .rounded(px(RADIUS_CONTROL))
        .border(px(hairline()))
        .border_color(rgb(pal().border_strong))
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(rgb(pal().text_2))
        .child(text)
}

/// Square ghost icon button with a tooltip.
pub fn icon_button(
    id: &'static str,
    svg: &'static [u8],
    label: &'static str,
    hint: Option<&'static str>,
) -> gpui_base::Button {
    crate::components::control(id, "", crate::components::ButtonKind::Ghost, true)
        .debug_selector(move || id.into())
        .w(px(28.))
        .h(px(28.))
        .min_h(px(28.))
        .p_0()
        .border_0()
        .child(icon(svg).text_color(control_ink(id.into(), pal().text_2, pal().text_1)))
        .tooltip_show_delay(std::time::Duration::from_millis(500))
        .tooltip(move |_, cx| chrome::Tooltip::view(label, hint.map(Into::into), cx))
}
