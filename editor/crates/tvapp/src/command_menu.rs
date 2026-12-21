//! App-owned command menu, sharing the toolkit's input and keyboard actions.
use crate::{theme::*, ui};
use bezel::ui::{
    input::TextField,
    palette::{self, PaletteEvent},
};
use gpui::{prelude::*, *};

/// One palette row. An empty query lists only `typed_only == false` rows under
/// their group; mutating actions appear once the user types, with an "Opens
/// review" suffix when they lead into a review.
#[derive(Clone)]
pub struct Entry {
    pub label: SharedString,
    pub group: &'static str,
    pub typed_only: bool,
    pub review: bool,
}
pub struct CommandPalette {
    items: Vec<Entry>,
    query: Entity<TextField>,
    active: usize,
    last_query: SharedString,
    focus: FocusHandle,
    scroll:ScrollHandle,
}
impl EventEmitter<PaletteEvent> for CommandPalette {}
impl CommandPalette {
    pub fn new(items: Vec<Entry>, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| TextField::new(cx).with_placeholder("Find a page or action…"));
        cx.observe(&query, |this, _, cx| {
            let query = this.query.read(cx).content().clone();
            if query != this.last_query {
                this.last_query = query;
                this.active = 0;
                this.scroll.set_offset(point(px(0.),px(0.)));
            }
            cx.notify();
        })
        .detach();
        Self {
            items,
            query,
            active: 0,
            last_query: "".into(),
            focus: cx.focus_handle(),
            scroll:ScrollHandle::new(),
        }
    }
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.query.read(cx).focus_handle(cx).focus(window, cx);
    }
    pub fn query_text(&self, cx: &App) -> SharedString {
        self.query.read(cx).content().clone()
    }
    #[cfg(feature = "headless")]
    pub fn active_item(&self) -> usize { self.active }
    pub fn set_query(&mut self, value: &str, cx: &mut Context<Self>) {
        self.active = 0;
        self.query.update(cx, |field, cx| field.set_content(value, cx));
        cx.notify();
    }
    fn matches(&self, cx: &App) -> Vec<usize> {
        let query = self.query_text(cx).to_lowercase();
        let query = query.trim();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if query.is_empty() {
                    !item.typed_only
                } else {
                    item.label.to_lowercase().contains(query)
                }
            })
            .map(|(i, _)| i)
            .collect()
    }

}
impl Focusable for CommandPalette {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Render for CommandPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let matches = self.matches(cx);
        let count = matches.len();
        let grouped = self.query_text(cx).trim().is_empty();
        let mut last_group = "";
        self.active = self.active.min(count.saturating_sub(1));
        let active = self.active;
        div()
            .key_context(palette::KEY_CONTEXT)
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .on_action(cx.listener(|this, _: &palette::SelectNext, _, cx| {
                let len = this.matches(cx).len();
                if len > 0 {
                    this.active = (this.active + 1) % len;
                    this.scroll.scroll_to_item(this.active);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &palette::SelectPrevious, _, cx| {
                let len = this.matches(cx).len();
                if len > 0 {
                    this.active = (this.active + len - 1) % len;
                    this.scroll.scroll_to_item(this.active);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &palette::Confirm, _, cx| {
                if let Some(index) = this.matches(cx).get(this.active) {
                    cx.emit(PaletteEvent::Selected(*index));
                }
            }))
            .on_action(
                cx.listener(|_, _: &palette::Dismiss, _, cx| cx.emit(PaletteEvent::Dismissed)),
            )
            .child(self.query.clone())
            .child(
                div()
                    .id("command-results")
                    .track_scroll(&self.scroll)
                    .max_h(px(380.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .when(count == 0, |d| {
                        d.child(ui::meta("No matching page or action").p(px(16.)))
                    })
                    .children(matches.into_iter().enumerate().map(|(position, index)| {
                        let selected = active == position;
                        let entry = self.items[index].clone();
                        let heading = (grouped && entry.group != last_group).then(|| {
                            last_group = entry.group;
                            ui::eyebrow(entry.group).px(px(12.)).pt(px(if position == 0 { 0. } else { 8. })).pb(px(4.))
                        });
                        div().flex().flex_col().flex_shrink_0().children(heading).child(
                        div()
                            .id(("command-result", index))
                            .debug_selector(move || format!("command-result-{index}"))
                            .h(px(36.))
                            .flex_shrink_0()
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(6.))
                            .bg(rgb(if selected { pal().surface_3 } else { pal().surface_1 }))
                            .cursor_pointer()
                            .hover(|d| d.bg(crate::window_effects::surface(pal().surface_2)))
                            .child(
                                ui::icon(bezel::icons::glyph::ChevronRight)
                                    .text_color(rgb(if selected { ACCENT } else { pal().text_3 })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(13.))
                                    .text_color(rgb(pal().text_1))
                                    .child(entry.label.clone()),
                            )
                            .when(entry.review, |d| d.child(ui::meta("Opens review")))
                            .when(selected && !entry.review, |d| d.child(ui::meta("Enter")))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(PaletteEvent::Selected(index))
                            })))
                    })),
            )
    }
}
