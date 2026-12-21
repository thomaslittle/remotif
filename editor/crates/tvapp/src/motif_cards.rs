//! Editing the static cards Motif wrote into the TV's live Home (`remotif_home.cards`).
//!
//! These are timestamped snapshots, not live feeds: this editor changes the displayed text,
//! colors and order. It never refreshes a source or invents content. Every save goes through the
//! shared live-Home planner, which stores the exact previous settings before writing.
use super::*;
use crate::{
    components::{self as c, ButtonKind as Kind},
    designer, live_home, tv_controls,
};
use serde_json::Value;
use std::sync::mpsc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardDraft {
    pub id: String,
    pub title: String,
    pub text: String,
    pub background: String,
    pub color: String,
}

#[derive(Default)]
pub struct MotifCards {
    pub draft: Option<Vec<CardDraft>>,
    pub busy: bool,
    pub message: Option<(String, bool)>,
    /// Demo/preview cards; never written to a TV.
    pub sample: bool,
    /// Bumped when the draft is replaced so keyed inputs rebuild with the new text.
    pub revision: u64,
}

/// Cards stored in a live layout, preserving their order and ids.
pub fn parse(layout: &Value) -> Vec<CardDraft> {
    layout["cards"]
        .as_array()
        .map(|cards| {
            cards
                .iter()
                .map(|card| CardDraft {
                    id: card["id"].as_str().unwrap_or("").to_string(),
                    title: card["title"].as_str().unwrap_or("").to_string(),
                    text: card["text"].as_str().unwrap_or("").to_string(),
                    background: card["background"].as_str().unwrap_or("").to_string(),
                    color: card["color"].as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn sample() -> Vec<CardDraft> {
    vec![
        CardDraft {
            id: "news-top".into(),
            title: "Hacker News · 09:41".into(),
            text: "A snapshot title and story Motif wrote. Edit the text here; the source does not refresh."
                .into(),
            background: "#E9DDC7".into(),
            color: "#18392E".into(),
        },
        CardDraft {
            id: "movie-night".into(),
            title: "Movie night".into(),
            text: "Friday 20:00 · the living room TV is yours.".into(),
            background: String::new(),
            color: String::new(),
        },
    ]
}

fn text(value: &str, limit: usize) -> bool {
    value.encode_utf16().count() <= limit && !value.chars().any(char::is_control)
}

fn color(value: &str) -> bool {
    value.is_empty()
        || (value.len() == 7
            && value.starts_with('#')
            && value.bytes().skip(1).all(|b| b.is_ascii_hexdigit()))
}

/// The first problem that would make the launcher reject these cards.
pub fn problem(cards: &[CardDraft]) -> Option<String> {
    if cards.len() > 3 {
        return Some("Home supports at most three cards.".into());
    }
    for (index, card) in cards.iter().enumerate() {
        if card.id.is_empty() {
            return Some(format!("Card {} has no id.", index + 1));
        }
        if !text(&card.title, 40) {
            return Some(format!(
                "Card {} title is {} characters; the TV allows 40.",
                index + 1,
                card.title.encode_utf16().count()
            ));
        }
        if !text(&card.text, 160) {
            return Some(format!(
                "Card {} body is {} characters; the TV allows 160.",
                index + 1,
                card.text.encode_utf16().count()
            ));
        }
        if !color(&card.background) || !color(&card.color) {
            return Some(format!(
                "Card {} colors use #RRGGBB, or stay blank for the launcher default.",
                index + 1
            ));
        }
    }
    None
}

fn into_cards(cards: &[CardDraft]) -> Vec<tvadb::home::Card> {
    cards
        .iter()
        .map(|card| tvadb::home::Card {
            id: card.id.clone(),
            title: card.title.clone(),
            text: card.text.clone(),
            background: (!card.background.is_empty()).then(|| card.background.clone()),
            color: (!card.color.is_empty()).then(|| card.color.clone()),
        })
        .collect()
}

/// Read the live Home layout fresh from the selected TV.
fn read_cards(device: &str) -> Result<Vec<CardDraft>, String> {
    let value = live_home::read(device)?;
    Ok(parse(&value["layout"]))
}

fn field_row(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(28.))
        .child(
            div()
                .w(px(70.))
                .flex_shrink_0()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(rgb(pal().text_2))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(control))
}

fn input(
    id: String,
    value: String,
    placeholder: &'static str,
    cx: &mut Context<TvApp>,
    apply: impl Fn(&mut TvApp, &str, &mut Context<TvApp>) + 'static,
) -> AnyElement {
    let app = cx.entity().downgrade();
    crate::kit_controls::ValueInput::new(id, value, placeholder, move |value, _, cx| {
        let _ = app.update(cx, |this, cx| {
            apply(this, value, cx);
            cx.notify();
        });
    })
    .into_any_element()
}

impl TvApp {
    /// Runs each frame on the Home screen: fill the draft once from the live Home read.
    pub(crate) fn motif_cards_sync(&mut self) {
        if self.motif_cards.sample {
            return;
        }
        if self.runtime.state().demo {
            if self.motif_cards.draft.is_none() {
                self.motif_cards.draft = Some(sample());
                self.motif_cards.sample = true;
                self.motif_cards.revision += 1;
            }
            return;
        }
        if self.motif_cards.draft.is_some() {
            return;
        }
        let home = self.connected_data.home.lock().unwrap();
        match home.as_ref() {
            Some(Ok(value)) => self.motif_cards.draft = Some(parse(&value["layout"])),
            Some(Err(error)) => {
                self.motif_cards.message = Some((error.clone(), true));
            }
            None => {}
        }
    }

    /// Re-read the cards from the selected TV, bypassing the connection-time snapshot.
    pub(crate) fn motif_cards_reload(&mut self, cx: &mut Context<Self>) {
        if self.motif_cards.busy {
            return;
        }
        let Some(device) = designer::live_device(self) else {
            self.motif_cards.message = Some(("Connect your TV first. Nothing was changed.".into(), true));
            return;
        };
        self.motif_cards.busy = true;
        self.motif_cards.sample = false;
        self.motif_cards.message = None;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| read_cards(&device))
                .unwrap_or_else(|_| Err("Could not read this TV's cards.".into()));
            let _ = tx.send(result);
        });
        designer::poll(cx, rx, |app, result, _| {
            app.motif_cards.busy = false;
            match result {
                Ok(cards) => {
                    app.motif_cards.draft = Some(cards);
                    app.motif_cards.revision += 1;
                    app.motif_cards.message = Some(("Read the cards from this TV.".into(), false));
                }
                Err(error) => app.motif_cards.message = Some((error, true)),
            }
        });
    }

    /// Save the edited cards to the live Home through the reviewed, device-bound planner.
    pub(crate) fn motif_cards_save(&mut self, cx: &mut Context<Self>) {
        if self.motif_cards.busy {
            return;
        }
        let Some(draft) = self.motif_cards.draft.clone() else {
            self.motif_cards.message = Some(("No cards to save.".into(), true));
            return;
        };
        if let Some(problem) = problem(&draft) {
            self.motif_cards.message = Some((problem, true));
            return;
        }
        if self.motif_cards.sample {
            self.motif_cards.message = Some((
                "These are sample cards. Connect a TV to save real cards.".into(),
                true,
            ));
            return;
        }
        let (device, guard) = match tv_controls::begin_mutation(&self.runtime) {
            Ok(target) => target,
            Err(error) => {
                self.motif_cards.message = Some((error, true));
                return;
            }
        };
        self.motif_cards.busy = true;
        self.motif_cards.message = None;
        let cards = into_cards(&draft);
        let runtime = self.runtime.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let layout = tvadb::home::Layout {
                    cards: Some(cards),
                    ..Default::default()
                };
                let plan = live_home::preview(device.clone(), "Motif cards".into(), Some(layout))?;
                live_home::execute(&runtime, &plan, &device)?;
                Ok::<String, String>(
                    "Cards saved and verified on this TV. The exact previous Home is saved for Undo."
                        .into(),
                )
            }))
            .unwrap_or_else(|_| {
                Err("Something went wrong talking to the TV. Nothing else was changed.".into())
            });
            let _ = tx.send(result);
        });
        designer::poll(cx, rx, |app, result, _| {
            app.motif_cards.busy = false;
            match result {
                Ok(message) => {
                    app.motif_cards.message = Some((message, false));
                    app.connected_data.refresh_home();
                }
                Err(error) => app.motif_cards.message = Some((error, true)),
            }
        });
    }

    /// The live card editor: title, body, colors, order and removal, with explicit Save.
    pub(crate) fn motif_cards_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let demo = self.motif_cards.sample || self.runtime.state().demo;
        let Some(draft) = self.motif_cards.draft.clone() else {
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(ui::meta("Reading this TV's cards…"))
                .child(
                    c::control("motif-cards-reload", "Read cards from TV", Kind::Secondary, !self.motif_cards.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.motif_cards_reload(cx))),
                )
                .into_any_element();
        };
        let problem = problem(&draft);
        let revision = self.motif_cards.revision;
        let mut col = div()
            .flex()
            .flex_1()
            .min_h_0()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(ui::label(if demo {
                        "Sample cards"
                    } else {
                        "Cards Motif wrote"
                    }))
                    .child(ui::badge(
                        format!("{} of 3", draft.len()),
                        ui::Tone::Neutral,
                    )),
            )
            .child(ui::meta(if demo {
                "Preview only. Connect a TV to edit and save its live cards."
            } else {
                "Snapshots Motif wrote into this TV's live Home. Edits change the displayed text only; they never refresh the source or invent data. A timestamp in a title is the fetch time. An active launcher design stays on top of these cards."
            }));
        if draft.is_empty() {
            col = col.child(ui::empty_state(
                bezel::icons::glyph::LayoutGrid,
                "No Motif cards on this Home",
                "Ask Motif for a card, then review it here. A design's own text widgets are edited in the Designer instead.",
                None,
            ));
        }
        let mut list = div()
            .id("motif-card-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(8.));
        for (index, card) in draft.iter().enumerate() {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(8.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(pal().border))
                .bg(crate::window_effects::surface(pal().surface_2));
            let header = div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(ui::meta(format!("Card {}", index + 1)))
                        .child(ui::badge(card.id.clone(), ui::Tone::Neutral)),
                );
            let mut tools = div().flex().items_center().gap(px(2.));
            for (up, enabled) in [
                (true, index > 0),
                (false, index + 1 < draft.len()),
            ] {
                tools = tools.child(
                    div()
                        .id(SharedString::from(format!(
                            "motif-card-{}-{}",
                            if up { "up" } else { "down" },
                            card.id
                        )))
                        .p(px(4.))
                        .rounded(px(4.))
                        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(crate::window_effects::surface(pal().surface_3))))
                        .when(!enabled, |d| d.opacity(0.25))
                        .child(ui::icon(if up {
                            bezel::icons::glyph::ArrowUp
                        } else {
                            bezel::icons::glyph::ArrowDown
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !enabled {
                                return;
                            }
                            if let Some(cards) = this.motif_cards.draft.as_mut() {
                                let to = if up {
                                    index.saturating_sub(1)
                                } else {
                                    (index + 1).min(cards.len().saturating_sub(1))
                                };
                                cards.swap(index, to);
                            }
                            cx.notify();
                        })),
                );
            }
            tools = tools.child(
                div()
                    .id(SharedString::from(format!("motif-card-remove-{}", card.id)))
                    .p(px(4.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)))
                    .child(ui::icon(bezel::icons::glyph::X).text_color(rgb(ERROR)))
                    .tooltip(|_, cx| crate::chrome::Tooltip::view("Remove this card", None, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(cards) = this.motif_cards.draft.as_mut() {
                            cards.remove(index);
                        }
                        cx.notify();
                    })),
            );
            block = block.child(header.child(tools));
            let card_id = card.id.clone();
            block = block.child(field_row(
                "Title",
                input(
                    format!("motif-card-title-{revision}-{card_id}"),
                    card.title.clone(),
                    "Card title",
                    cx,
                    move |this, text, _| {
                        if let Some(card) = this
                            .motif_cards
                            .draft
                            .as_mut()
                            .and_then(|cards| cards.get_mut(index))
                        {
                            card.title = text.to_string();
                        }
                    },
                ),
            ));
            let card_id = card.id.clone();
            block = block.child(field_row(
                "Body",
                input(
                    format!("motif-card-body-{revision}-{card_id}"),
                    card.text.clone(),
                    "Card body",
                    cx,
                    move |this, text, _| {
                        if let Some(card) = this
                            .motif_cards
                            .draft
                            .as_mut()
                            .and_then(|cards| cards.get_mut(index))
                        {
                            card.text = text.to_string();
                        }
                    },
                ),
            ));
            let card_id = card.id.clone();
            block = block.child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(ui::meta("BG"))
                            .child(div().flex_1().min_w_0().child(input(
                                format!("motif-card-bg-{revision}-{card_id}"),
                                card.background.clone(),
                                "#RRGGBB",
                                cx,
                                move |this, text, _| {
                                    if let Some(card) = this
                                        .motif_cards
                                        .draft
                                        .as_mut()
                                        .and_then(|cards| cards.get_mut(index))
                                    {
                                        card.background = text.trim().to_string();
                                    }
                                },
                            ))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(ui::meta("Ink"))
                            .child(div().flex_1().min_w_0().child(input(
                                format!("motif-card-ink-{revision}-{card_id}"),
                                card.color.clone(),
                                "#RRGGBB",
                                cx,
                                move |this, text, _| {
                                    if let Some(card) = this
                                        .motif_cards
                                        .draft
                                        .as_mut()
                                        .and_then(|cards| cards.get_mut(index))
                                    {
                                        card.color = text.trim().to_string();
                                    }
                                },
                            ))),
                    ),
            );
            list = list.child(block);
        }
        col = col.child(list);
        if let Some(problem) = &problem {
            col = col.child(ui::meta(problem.clone()).text_color(rgb(ERROR)));
        }
        if let Some((message, error)) = &self.motif_cards.message {
            col = col.child(
                ui::meta(message.clone()).text_color(rgb(if *error { ERROR } else { GREEN })),
            );
        }
        let busy = self.motif_cards.busy;
        col.child(
            div()
                .flex()
                .flex_shrink_0()
                .gap(px(6.))
                .child(
                    c::control(
                        "motif-cards-save",
                        if busy { "Saving…" } else { "Save cards to TV" },
                        Kind::Primary,
                        !busy && !demo && problem.is_none(),
                    )
                    .debug_selector(|| "motif-cards-save".into())
                    .flex_1()
                    .on_click(cx.listener(|this, _, _, cx| this.motif_cards_save(cx))),
                )
                .child(
                    c::control("motif-cards-reload", "Read from TV", Kind::Secondary, !busy && !demo)
                        .debug_selector(|| "motif-cards-reload".into())
                        .on_click(cx.listener(|this, _, _, cx| this.motif_cards_reload(cx))),
                ),
        )
        .child(ui::meta(if demo {
            "Nothing here is written while the app is in preview mode."
        } else {
            "Saving stores this TV's exact previous Home first. Restore custom Home stays available."
        }))
        .into_any_element()
    }
}
