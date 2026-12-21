use super::*;
use crate::{
    design_workspace::WorkspaceTab,
    designs_current::{design_display_name, Foreground, Unavailable},
    ui::{NoticeTone, Provenance},
};
use serde_json::Value;
use std::path::PathBuf;

impl TvApp {
    pub(super) fn designs_page(
        &mut self,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.community.show {
            return self.community_page(frame, window, cx);
        }
        let device = self
            .selected_tv(&self.runtime.state())
            .map(|tv| tv.id.clone());
        // Demo, no TV, busy and unauthorized are states, not failures.
        let unavailable = crate::designs_current::availability(&self.runtime);
        if self.designs.error.as_deref().is_some_and(Unavailable::is_message) {
            self.designs.error = None;
        }
        if device != self.designs.device {
            self.designs.current = None;
            self.designs.previewed = None;
            if !self.designs.loading && unavailable.is_none() {
                self.designs_refresh_current(cx);
            }
        }
        // A TV without Remotif Home cannot show a current design; the card's
        // install notice is the answer, not a failed read.
        if self.runtime.state().home.missing() {
            self.designs.error = None;
            self.designs.current = None;
        }
        let library = self.designs.library || self.designs.selected.is_none();
        if library {
            // One compact header row; the editor's tab bar is not shown here.
            let content = self.designs_library(frame, window, cx);
            return div()
                .debug_selector(|| "designs-workspace".into())
                .h_full()
                .min_h_0()
                .child(content)
                .into_any_element();
        }
        let tab_items = [
            (WorkspaceTab::Design, "Design"),
            (WorkspaceTab::Cards, "Cards & dock"),
            (WorkspaceTab::Settings, "Settings & recovery"),
        ];
        // Header: back, design name, tabs.
        let v1_name = self.designer.editor.as_ref().map(|e| e.name().to_string()).unwrap_or_default();
        let v1_dirty = self.designer.dirty();
        let tabs = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(
                components::control("designs-library", "", components::ButtonKind::Ghost, !self.designs.drafting)
                    .h(px(CONTROL_H_COMPACT))
                    .min_h(px(CONTROL_H_COMPACT))
                    .accessibility_label("All designs")
                    .px(px(8.))
                    .gap(px(4.))
                    .child(ui::icon(glyph::ChevronLeft).size(px(ICON_SM)).text_color(rgb(pal().text_2)))
                    .child(div().text_color(rgb(pal().text_2)).child("All designs"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.designs.library = true;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .mr(px(8.))
                    .child(ui::title(v1_name).min_w_0().truncate())
                    .when(v1_dirty, |d| d.child(ui::dot(ACCENT))),
            )
            .child(components::tab_bar(tab_items.into_iter().enumerate().map(
                |(i, (tab, label))| {
                    components::tab(("designs-tab", i), label, self.designs.tab == tab).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.designs.tab = tab;
                            this.designer.tab = crate::designer::Tab::Widget;
                            if tab == WorkspaceTab::Cards {
                                if let Some(editor) = this.designer.editor.as_mut() {
                                    editor.set_surface("home");
                                }
                            }
                            cx.notify();
                        }),
                    )
                },
            )));
        let body = if self.designs.tab == WorkspaceTab::Settings {
            self.designs_settings(cx)
        } else {
            let mut editor_frame = frame;
            editor_frame.body = (frame.body - 48.).max(160.);
            if self.designs.tab == WorkspaceTab::Cards {
                editor_frame.body = (editor_frame.body - 70.).max(160.);
                let widgets = self
                    .designer
                    .editor
                    .as_ref()
                    .map(|e| {
                        e.widgets()
                            .iter()
                            .filter(|w| {
                                matches!(
                                    w["type"].as_str(),
                                    Some(
                                        "dock"
                                            | "appList"
                                            | "text"
                                            | "weather"
                                            | "clock"
                                            | "date"
                                            | "stats"
                                    )
                                )
                            })
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let choices = div().flex().flex_wrap().gap(px(6.)).children(
                    widgets.into_iter().enumerate().map(|(i, w)| {
                        let id = w["id"].as_str().unwrap_or_default().to_owned();
                        let label = format!("{} · {}", w["type"].as_str().unwrap_or("Widget"), id);
                        components::control(
                            ("designs-card-widget", i),
                            label,
                            components::ButtonKind::Secondary,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(e) = this.designer.editor.as_mut() {
                                e.select(Some(id.clone()));
                            }
                            this.reveal_inspector();
                            this.designer.tab = crate::designer::Tab::Widget;
                            cx.notify();
                        }))
                    }),
                );
                let editor = self.designer_page(editor_frame, window, cx);
                div().h_full().min_h_0().flex().flex_col().gap(px(8.)).child(ui::meta("Select a card or dock in this design. Changes stay in its draft until Preview and Apply."))
                    .child(choices).child(div().flex_1().min_h_0().child(editor)).into_any_element()
            } else {
                self.designer_page(editor_frame, window, cx)
            }
        };
        div()
            .debug_selector(|| "designs-workspace".into())
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(tabs)
            .when(
                !library
                    && self.designs.previewed.is_some()
                    && self.designs.previewed == self.designs_document(cx),
                |d| d.child(ui::badge("Draft preview validated", ui::Tone::Success)),
            )
            .when_some(self.designs.error.clone(), |d, e| {
                d.child(ui::notice(NoticeTone::Error, e, None))
            })
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
    /// A 16:9 local render of a design document, or a plain tile with an accent
    /// band and the name when its layout cannot render. Never an empty slot.
    pub(crate) fn design_thumb(&self, tick: (crate::designer_model::Sample, f32), key: String, name: &str, doc: &Value, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let height = width * 9. / 16.;
        let content = doc["surfaces"]["home"].is_object().then(|| {
            let scene = crate::designer_canvas::Scene {
                doc,
                surface: "home",
                width,
                t: tick.0,
                sky_hour: tick.1,
                labels: false,
            };
            self.designer.previews.stage(key, &scene, cx)
        });
        div()
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(crate::window_effects::surface(pal().surface_2))
            .child(content.unwrap_or_else(|| {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(div().h(px(4.)).w_full().flex_shrink_0().bg(rgb(ACCENT)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal().text_1))
                            .child(name.to_owned()),
                    )
                    .into_any_element()
            }))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn library_card(
        &self,
        tick: (crate::designer_model::Sample, f32),
        card: &LibraryCard,
        index: usize,
        thumb_w: f32,
        can_select: bool,
        menu: &Entity<Option<String>>,
        menu_open: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let newest = card.versions.last().expect("a card has a version").clone();
        let prefix = if card.template { "designs-template" } else { "designs-saved" };
        let menu_key = format!("{prefix}-{index}");
        // Built-in templates show their capture from a real TV; everything else is drawn here.
        let render = card.template.then(|| newest.doc["meta"]["id"].as_str().and_then(crate::template_renders::image)).flatten();
        let thumb = match render {
            Some(image) => div()
                .w(px(thumb_w))
                .h(px(thumb_w * 9. / 16.))
                .flex_shrink_0()
                .rounded(px(6.))
                .overflow_hidden()
                .bg(rgb(0x000000))
                .child(img(image).w_full().h_full().object_fit(ObjectFit::Cover))
                .into_any_element(),
            None => self.design_thumb(tick, format!("library-{menu_key}-{}", newest.identity), &card.name, &newest.doc, thumb_w, cx),
        };
        let tooltip: SharedString = if card.template {
            Provenance::Template.caption(None).into()
        } else {
            Provenance::LocalLayout.caption(None).into()
        };
        let thumb = div()
            .id((prefix, index + 10_000))
            .relative()
            .flex_shrink_0()
            .self_center()
            .child(thumb)
            .tooltip(move |_, cx| crate::chrome::Tooltip::view(tooltip.clone(), None, cx));
        let chip = if card.template {
            "Template"
        } else if matches!(&newest.source, Source::Draft(_)) {
            "Draft · edited"
        } else {
            "Your design"
        };
        let count = card.versions.len();
        let (identity, name, doc) = (newest.identity.clone(), card.name.clone(), newest.doc.clone());
        let button = gpui_base::Button::new((prefix, index))
            .role(Role::Button)
            .accessibility_label(card.name.clone())
            .debug_selector({
                let id = format!("{prefix}-{index}");
                move || id.clone()
            })
            .w_full()
            .min_w_0()
            .p(px(12.))
            .flex()
            .flex_col()
            .items_stretch()
            .gap(px(8.))
            .rounded(px(RADIUS))
            .border(px(hairline()))
            .border_color(rgb(pal().border))
            .bg(crate::window_effects::surface(pal().surface_1))
            .cursor_pointer()
            .tab_index(0)
            .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
            .focus_visible(focus_ring)
            .when(keyboard_mode(), |d| d.focus(focus_ring))
            .when(!can_select, |d| d.opacity(0.6))
            .child(thumb)
            .child(ui::title(card.name.clone()))
            .child(
                div()
                    .h(px(32.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_2))
                    .line_clamp(2)
                    .child(card.description.clone()),
            )
            .child(
                div()
                    .h(px(28.))
                    .pr(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(components::chip(chip, false))
                    .when(count > 1, |d| d.child(components::chip(format!("{count} versions"), false))),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if can_select {
                    this.designs_select(identity.clone(), name.clone(), doc.clone(), cx);
                }
            }));
        let open = menu_open == Some(menu_key.as_str());
        let toggle_menu = menu.clone();
        let toggle_key = menu_key.clone();
        let panel = open.then(|| {
            let close = menu.clone();
            let mut rows: Vec<AnyElement> = Vec::new();
            let row = |label: String, id: usize, version: Version, cx: &mut Context<Self>| {
                let close = menu.clone();
                let name = card.name.clone();
                div()
                    .id((prefix, 20_000 + index * 100 + id))
                    .h(px(32.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(rgb(pal().text_1))
                    .hover(|s| s.bg(crate::window_effects::surface(pal().surface_3)))
                    .child(div().min_w_0().truncate().child(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        close.update(cx, |state, cx| {
                            *state = None;
                            cx.notify();
                        });
                        if can_select {
                            this.designs_select(version.identity.clone(), name.clone(), version.doc.clone(), cx);
                        }
                    }))
                    .into_any_element()
            };
            rows.push(row("Open".into(), 0, newest.clone(), cx));
            if count > 1 {
                rows.push(div().px(px(12.)).pt(px(6.)).child(ui::meta("Versions")).into_any_element());
                for (i, version) in card.versions.iter().rev().enumerate() {
                    rows.push(row(version_label(version), i + 1, version.clone(), cx));
                }
            }
            div()
                .w(px(260.))
                .py(px(4.))
                .rounded(px(8.))
                .bg(crate::window_effects::surface(pal().surface_2))
                .border(px(hairline()))
                .border_color(rgb(pal().border_strong))
                .occlude()
                .on_mouse_down_out(move |_, _, cx| {
                    close.update(cx, |state, cx| {
                        *state = None;
                        cx.notify();
                    })
                })
                .children(rows)
        });
        div()
            .relative()
            .w_full()
            .max_w(px(340.))
            .min_w_0()
            .child(button)
            .child(
                div()
                    .absolute()
                    .right(px(10.))
                    .bottom(px(12.))
                    .child(
                        components::icon_button((prefix, 30_000 + index), MORE, "More", "Open or choose a version")
                            .on_click(move |_, _, cx| {
                                toggle_menu.update(cx, |state, cx| {
                                    *state = if state.as_deref() == Some(toggle_key.as_str()) {
                                        None
                                    } else {
                                        Some(toggle_key.clone())
                                    };
                                    cx.notify();
                                })
                            }),
                    )
                    .when_some(panel, |d, panel| {
                        d.child(bezel::ui::popover::anchored_menu("designs-card-menu-layer", panel.into_any_element(), None))
                    }),
            )
            .into_any_element()
    }

    fn designs_library(&mut self, frame: Frame, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Auto-fill: 260-340 px cards beside Motif or full width.
        let avail = (frame.work - 48.).max(200.);
        let min_cols = (((avail + 12.) / 352.).ceil() as usize).max(1);
        let max_cols = (((avail + 12.) / 272.).floor() as usize).max(1);
        let columns = min_cols.min(max_cols);
        let card_w = ((avail - (columns - 1) as f32 * 12.) / columns as f32).min(340.);
        let thumb_w = (card_w - 26.).max(120.);
        let tick = (self.designer.sample(), self.designer.sky_hour());
        let menu = window.use_keyed_state("designs-card-menu", cx, |_, _| None::<String>);
        let menu_open = menu.read(cx).clone();
        let show_shot = window.use_keyed_state("designs-show-screensaver-shot", cx, |_, _| false);
        let show_saver_shot = *show_shot.read(cx);

        let can_select = !self.designs.drafting;

        // --- Current design card -------------------------------------------
        let current = self.designs.current.as_ref();
        let unavailable = crate::designs_current::availability(&self.runtime);
        let wide = frame.work >= 760.;
        let image_w = if wide { 360. } else { (frame.work - 48. - 40.).clamp(160., 360.) };
        let image_h = image_w * 9. / 16.;
        let picture = current.map(|c| {
            let shot = c.screenshot.clone();
            let shown = match (&c.foreground, shot) {
                (Foreground::Home, Some(shot)) => Some((shot, Provenance::TvScreenshot)),
                (Foreground::Screensaver, Some(shot)) if show_saver_shot => Some((shot, Provenance::TvScreensaver)),
                _ => None,
            };
            let (element, caption) = if let Some((shot, kind)) = shown {
                (
                    div()
                        .w(px(image_w))
                        .h(px(image_h))
                        .rounded(px(6.))
                        .overflow_hidden()
                        .bg(rgb(0x000000))
                        .child(img(shot).w_full().h_full().object_fit(ObjectFit::Contain))
                        .into_any_element(),
                    ui::provenance(kind, c.captured.clone()),
                )
            } else {
                (
                    self.design_thumb(tick, format!("current-{}", c.identity), &c.name, &c.document, image_w, cx),
                    ui::provenance(Provenance::LocalLayout, None),
                )
            };
            div()
                .w(px(image_w))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(6.))
                .debug_selector(|| "designs-current-image".into())
                .child(element)
                .child(caption)
        });
        let status = current.map(|c| match c.foreground {
            Foreground::Home => "Showing on your TV".to_owned(),
            _ => "Stored on your TV · not visible right now".to_owned(),
        });
        let on_screensaver = current.is_some_and(|c| c.foreground == Foreground::Screensaver);
        let has_shot = current.is_some_and(|c| c.screenshot.is_some());
        let can_edit = can_select && current.is_some() && !self.designs.loading;
        let demo_tv = unavailable == Some(crate::designs_current::Unavailable::Demo);
        let can_read = !self.designs.loading && unavailable.is_none();
        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(ui::heading(match current {
                Some(c) => c.name.clone(),
                None if demo_tv => "Demo TV".into(),
                None => "Not read yet".into(),
            }))
            .when(!(demo_tv && current.is_none()), |d| d.child(ui::body(match (&status, current) {
                (Some(text), _) => text.clone(),
                (None, _) if self.designs.loading => "Reading your TV…".into(),
                _ => "Read your TV to see what it is using.".into(),
            })))
            .when(current.is_none(), |d| {
                d.when_some(unavailable, |d, kind| d.child(ui::notice(NoticeTone::Info, kind.message(), None)))
            })
            .when_some(self.designs.error.clone(), |d, error| d.child(ui::notice(NoticeTone::Error, error, None)))
            .when(self.runtime.state().home.missing(), |d| {
                d.child(ui::notice(
                    NoticeTone::Warning,
                    "Remotif Home isn't installed on this TV. Designs, cards and the screensaver need it.",
                    Some(
                        components::control(
                            "designs-set-up-remotif",
                            "Set up Remotif Home",
                            components::ButtonKind::Primary,
                            true,
                        )
                        .debug_selector(|| "designs-set-up-remotif".into())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.studio.page = crate::studio::Page::Launcher;
                            cx.notify();
                        }))
                        .into_any_element(),
                    ),
                ))
            })
            .when(on_screensaver, |d| {
                let toggle = show_shot.clone();
                d.child(ui::notice(
                    NoticeTone::Info,
                    "Your TV is showing its screensaver. Wake it to see this design.",
                    has_shot.then(|| {
                        components::control(
                            "designs-show-shot",
                            if show_saver_shot { "Hide TV screenshot" } else { "Show TV screenshot" },
                            components::ButtonKind::Secondary,
                            true,
                        )
                        .on_click(move |_, _, cx| {
                            toggle.update(cx, |on, cx| {
                                *on = !*on;
                                cx.notify();
                            })
                        })
                        .into_any_element()
                    }),
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .when(current.is_some(), |d| {
                        d.child(
                            components::control("designs-edit-current", "Edit this design", components::ButtonKind::Primary, can_edit)
                                .debug_selector(|| "designs-edit-current".into())
                                .on_click(cx.listener(|this, _, _, cx| this.designs_open_current(cx))),
                        )
                    })
                    .when(!demo_tv, |d| d.child(
                        components::control(
                            "designs-refresh",
                            if current.is_some() { "Refresh" } else { "Read from TV" },
                            if current.is_some() { components::ButtonKind::Secondary } else { components::ButtonKind::Primary },
                            can_read,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.designs_refresh_current(cx))),
                    )),
            );
        let current_card = ui::card()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .debug_selector(|| "designs-current".into())
            .child(
                div()
                    .flex()
                    .when(!wide, |d| d.flex_col())
                    .gap(px(20.))
                    .children(picture)
                    .child(right),
            );

        // --- Library --------------------------------------------------------
        // Only design v1 documents are listed. Retired native scene drafts stay
        // untouched in the draft file but are not offered for editing.
        let mut versions: Vec<Version> = self
            .designer
            .saved
            .iter()
            .enumerate()
            .filter(|(_, s)| is_design_v1(&s.doc))
            .map(|(i, s)| Version { identity: format!("saved:{i}"), doc: s.doc.clone(), source: Source::Saved(s.path.clone()), modified: None })
            .collect();
        // Drafts keep a stable order: oldest edit first, then key.
        let mut keys: Vec<&String> = self
            .designs
            .drafts
            .iter()
            .filter(|(k, doc)| !k.starts_with("saved:") && is_design_v1(doc))
            .map(|(k, _)| k)
            .collect();
        keys.sort_by_key(|k| (self.designs.modified(k).unwrap_or(0), (*k).clone()));
        versions.extend(keys.into_iter().map(|k| Version {
            identity: k.clone(),
            doc: self.designs.drafts[k].clone(),
            source: Source::Draft(k.clone()),
            modified: self.designs.modified(k),
        }));
        let yours = group_versions(versions);
        let templates: Vec<LibraryCard> = crate::designer_canvas::built_in_documents()
            .iter()
            .map(|(id, doc)| LibraryCard {
                name: design_display_name(doc),
                description: design_library_description(doc),
                template: true,
                versions: vec![Version { identity: id.clone(), doc: doc.clone(), source: Source::Template, modified: None }],
            })
            .collect();
        let grid = |cards: &[LibraryCard], offset: usize, cx: &mut Context<Self>| {
            div().grid().grid_cols(columns as u16).gap(px(12.)).children(
                cards
                    .iter()
                    .enumerate()
                    .map(|(i, card)| self.library_card(tick, card, offset + i, thumb_w, can_select, &menu, menu_open.as_deref(), cx))
                    .collect::<Vec<_>>(),
            )
        };
        let your_grid = grid(&yours, 0, cx);
        let template_grid = grid(&templates, 0, cx);

        // "Continue editing" strip while a design is open behind the library.
        let strip = self.designs.selected.as_ref().map(|selected| {
            let doc = self.designs_document(cx).unwrap_or_else(|| selected.baseline.clone());
            ui::card()
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .debug_selector(|| "designs-continue".into())
                .child(self.design_thumb(tick, format!("continue-{}", selected.identity), &selected.name, &doc, 64., cx))
                .child(
                    div().flex_1().min_w_0().flex().flex_col().gap(px(2.))
                        .child(ui::title(format!("Continue editing {}", selected.name)))
                        .child(ui::meta("Your open draft · nothing is applied to your TV")),
                )
                .child(
                    components::control("designs-continue-button", "Continue", components::ButtonKind::Secondary, true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.designs.library = false;
                            cx.notify();
                        })),
                )
        });

        div().h_full().min_h_0().flex().flex_col().gap(px(12.))
            .child(ui::page_header(
                "Customize",
                "Designs",
                "Pick a design to edit. Nothing changes on your TV until you apply.",
                frame.display,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(components::tab_bar([
                            components::tab("designs-tab-my", "My designs", !self.community.show)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.community.show = false;
                                    cx.notify();
                                })),
                            components::tab("designs-tab-community", "Community", self.community.show)
                                .debug_selector(|| "designs-tab-community".into())
                                .on_click(cx.listener(|this, _, _, cx| this.community_open(cx))),
                        ]))
                        .child(
                            components::control("designs-import", "Import design…", components::ButtonKind::Secondary, !self.designs.drafting)
                                .on_click(cx.listener(|this, _, _, cx| this.designs_import(cx))),
                        )
                        .into_any_element(),
                ),
            ))
            .children(strip)
            .child(
                div().id("designs-library-scroll").overflow_y_scroll().flex_1().min_h_0().flex().flex_col().gap(px(SECTION_GAP))
                    .child(ui::section_block("Current TV design", None, current_card))
                    .child(ui::section_block(
                        "Your designs",
                        None,
                        div().flex().flex_col().gap(px(8.))
                            .when(yours.is_empty(), |d| d.child(ui::meta("Saved designs appear here. Your existing files are kept unchanged.")))
                            .child(your_grid),
                    ))
                    .child(ui::section_block(
                        "Templates",
                        None,
                        div().flex().flex_col().gap(px(8.))
                            .child(ui::meta("Template previews are captures from a TV running each template. Choosing a template creates an editable draft; nothing is applied."))
                            .child(template_grid),
                    )),
            )
            .into_any_element()
    }
}

const MORE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/></svg>"#;

#[derive(Clone)]
enum Source {
    Saved(PathBuf),
    Draft(String),
    Template,
}
#[derive(Clone)]
struct Version {
    identity: String,
    doc: Value,
    source: Source,
    modified: Option<u64>,
}
/// One design, however many saved files or drafts share its identity.
/// `versions` runs oldest to newest; the card opens the last.
struct LibraryCard {
    name: String,
    description: String,
    template: bool,
    versions: Vec<Version>,
}

fn is_design_v1(doc: &Value) -> bool {
    doc["schemaVersion"] == 1
}

/// Dedupe by meta.id. Documents without one stay separate.
fn group_versions(items: Vec<Version>) -> Vec<LibraryCard> {
    let mut keyed: Vec<(String, Vec<Version>)> = Vec::new();
    for version in items {
        let key = version.doc["meta"]["id"]
            .as_str()
            .map(|id| format!("DesignV1:{id}"))
            .unwrap_or_else(|| format!("identity:{}", version.identity));
        match keyed.iter_mut().find(|(k, _)| *k == key) {
            Some((_, versions)) => versions.push(version),
            None => keyed.push((key, vec![version])),
        }
    }
    keyed
        .into_iter()
        .map(|(_, versions)| {
            let newest = versions.last().expect("group has a version");
            LibraryCard {
                name: design_display_name(&newest.doc),
                description: design_library_description(&newest.doc),
                template: false,
                versions,
            }
        })
        .collect()
}

/// "Edited 24 Oct 19:40" or "Imported file". Never a number suffix.
fn version_label(version: &Version) -> String {
    match &version.source {
        Source::Saved(path) => std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| format!("Edited {}", format_local(d.as_secs())))
            .unwrap_or_else(|| "Saved design".into()),
        Source::Draft(_) if version.modified.is_some() => {
            format!("Edited {}", format_local(version.modified.unwrap_or_default()))
        }
        Source::Draft(key) => {
            if key.starts_with("imported:") {
                "Imported file".into()
            } else {
                "Draft".into()
            }
        }
        Source::Template => "Template".into(),
    }
}

/// "24 Oct 19:40" in the computer's local time.
fn format_local(epoch: u64) -> String {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    let offset = *OFFSET.get_or_init(|| {
        let (_, hour, minute) = crate::tv_controls::local_day_hour_minute();
        let local = hour as i64 * 60 + minute as i64;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let utc = (now / 60).rem_euclid(1440);
        let mut delta = (local - utc).rem_euclid(1440);
        if delta > 14 * 60 + 30 {
            delta -= 1440;
        }
        (delta + 7) / 15 * 15 * 60
    });
    let t = epoch as i64 + offset;
    let days = t.div_euclid(86_400);
    let secs = t.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let _ = era;
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {} {:02}:{:02}", MONTHS[(month - 1) as usize], secs / 3600, secs % 3600 / 60)
}

// Visual card copy is presentation only; the complete saved/template document
// and its original metadata remain unchanged in the selected adapter.
fn design_library_description(document: &Value) -> String {
    let visual = match document["meta"]["id"].as_str().unwrap_or_default() {
        "remotif-signature" => Some("A real city outside your window: Düsseldorf by day, Shanghai by night, under the live weather."),
        "almanac" => Some("Every useful thing about today over a live sky that rains and snows with the real weather."),
        "night-drive" => Some("Shanghai's neon skyline at night, bold geometric time and apps lit like signs."),
        "window-seat" => Some("A real city beyond a rainy window and a quiet serif clock."),
        "northern" => Some("An open sky that follows the real day and moon, with the month and week ahead."),
        "hyperlane" => Some("Real 3D hyperspace: an endless winding hexagonal gate with light packets and a camera you steer."),
        "midnight-run" => Some("A ray-marched neon drive past wireframe mountains toward a slatted sunset."),
        "mercury" => Some("Seven drops of liquid chrome that orbit, fuse and split beside a quiet serif clock."),
        "orrery" => Some("A polished-brass armillary sphere: gimballed rings, engraved ticks and glowing beads around a burning core."),
        "overview" => Some("A planet from orbit: turning continents, clouds, a sweeping night side with city lights and a passing moon."),
        "shakedown" => Some("A rally-game career menu: slanted event cards gliding on a mirror floor, a shattering launch, graffiti trophy, stage timer and telemetry."),
        "helios" => Some("A game-lobby menu over a baked 3D reactor hall: loadout list, operator card, live telemetry and a reactive HUD."),
        "canvas-lab" => Some("Six widget types that do not exist as built-ins, defined entirely in JSON: gauge, seismograph, radar, binary clock, ISS telemetry, orrery."),
        "neon-glass" => Some("Smoked glass, midnight colors and a luminous aurora."),
        "broadsheet" => Some("Cream paper, bold headlines and an editorial layout."),
        "departures" => Some("A crisp departure board with orderly rows and bright accents."),
        "bauhaus" => Some("Playful geometry, primary colors and bold modern type."),
        "ma" => Some("Quiet typography, open space and a restrained palette."),
        "terminal" => Some("A dark console look with precise monospaced type."),
        "sunroom" => Some("Warm daylight, soft colors and an airy arrangement."),
        "marquee" => Some("A cinematic display with dramatic titles and rich contrast."),
        _ => None,
    };
    if let Some(text) = visual {
        return text.into();
    }
    let inspiration = document["meta"]["inspiration"].as_str().unwrap_or_default();
    let technical = [
        "opengl", "schema", "renderer", "protocol", "shader", "gles", "json",
    ];
    if !inspiration.trim().is_empty()
        && !technical
            .iter()
            .any(|word| inspiration.to_lowercase().contains(word))
    {
        return inspiration.chars().take(160).collect();
    }
    "Your saved layout, colors, typography and artwork.".into()
}
