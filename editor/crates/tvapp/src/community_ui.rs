//! Remotif Community under Designs: browse shared designs, vote, comment and
//! share your own. Every shared design is only ever opened as a draft; the
//! normal preview → confirm → apply → Undo path is what reaches a TV.
use crate::{
    components, designer, kit_controls,
    shell::Frame,
    ui::{self, NoticeTone},
};
use bezel::ui::input::TextField;
use gpui::{prelude::*, *};
use remotif_kit::community::{self, Client, Comment, Design, Session, Sort};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const SESSION: &str = "community-session.json";
const REDIRECT: &str = "http://127.0.0.1:17342/callback";
const SIGN_IN_WAIT: Duration = Duration::from_secs(300);

/// One opened shared design and its comments.
pub struct Detail {
    pub design: Design,
    pub comments: Vec<Comment>,
    pub confirm_withdraw: bool,
}

pub struct CommunityState {
    pub show: bool,
    pub signed_in: Option<String>,
    pub loading: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub message: Option<String>,
    pub signing_in: bool,
    pub sort: Sort,
    pub tag: Option<String>,
    pub items: Vec<Design>,
    pub detail: Option<Detail>,
    pub share_open: bool,
    pub sheet: Option<String>,
    session_path: PathBuf,
    client: Arc<Mutex<Option<Client>>>,
    search: Entity<TextField>,
    comment: Entity<TextField>,
    title: Entity<TextField>,
    summary: Entity<TextField>,
    tags: Entity<TextField>,
}

enum Event {
    Url(String),
    Done(Result<Session, String>),
}

fn with_client<T>(
    client: &Arc<Mutex<Option<Client>>>,
    path: &Path,
    work: impl FnOnce(&mut Client) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = client
        .lock()
        .map_err(|_| "The community client is unavailable.".to_string())?;
    let client = guard
        .as_mut()
        .ok_or_else(|| "The community client could not start.".to_string())?;
    let result = work(client);
    // Refresh tokens rotate: keep the file in step with every call.
    if let Some(session) = client.session() {
        let _ = Client::save_session(path, session);
    }
    result
}

impl CommunityState {
    pub fn new(cx: &mut Context<crate::TvApp>) -> Self {
        let session_path = crate::native::data().join(SESSION);
        let session = Client::load_session(&session_path).ok().flatten();
        let signed_in = session.as_ref().map(Session::label);
        let client = Client::new(community::DEFAULT_HOST)
            .ok()
            .map(|client| match session {
                Some(session) => client.with_session(session),
                None => client,
            });
        let search = cx.new(|cx| TextField::new(cx).with_placeholder("Search shared designs"));
        let comment = cx.new(|cx| TextField::new(cx).with_placeholder("Add a comment"));
        let title = cx.new(|cx| TextField::new(cx).with_placeholder("Design title"));
        let summary = cx.new(|cx| TextField::new(cx).with_placeholder("One line about it"));
        let tags = cx.new(|cx| TextField::new(cx).with_placeholder("Tags, comma separated"));
        for field in [&search, &comment, &title, &summary, &tags] {
            cx.observe(field, |_, _, cx| cx.notify()).detach();
        }
        Self {
            show: false,
            signed_in,
            loading: false,
            busy: false,
            error: None,
            message: None,
            signing_in: false,
            sort: Sort::Top,
            tag: None,
            items: Vec::new(),
            detail: None,
            share_open: false,
            sheet: None,
            session_path,
            client: Arc::new(Mutex::new(client)),
            search,
            comment,
            title,
            summary,
            tags,
        }
    }

    fn load(&mut self, cx: &mut Context<crate::TvApp>) {
        if self.loading {
            return;
        }
        if self.signed_in.is_none() {
            return;
        }
        self.loading = true;
        let client = self.client.clone();
        let path = self.session_path.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(with_client(&client, &path, |client| {
                client.list(Sort::New, "", None)
            }));
        });
        designer::poll(cx, rx, |app, result, cx| {
            app.community.loading = false;
            match result {
                Ok(items) => {
                    app.community.items = items;
                    app.community.error = None;
                }
                Err(error) => app.community.error = Some(error),
            }
            cx.notify();
        });
    }

    fn refresh_detail(&mut self, slug: String, cx: &mut Context<crate::TvApp>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let client = self.client.clone();
        let path = self.session_path.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(with_client(&client, &path, |client| {
                let design = client.get(&slug)?;
                let comments = client.comments(&design.id)?;
                Ok((design, comments))
            }));
        });
        designer::poll(cx, rx, |app, result, cx| {
            app.community.busy = false;
            match result {
                Ok((design, comments)) => {
                    app.community.detail = Some(Detail {
                        design,
                        comments,
                        confirm_withdraw: false,
                    });
                    app.community.error = None;
                }
                Err(error) => app.community.error = Some(error),
            }
            cx.notify();
        });
    }
}

impl crate::TvApp {
    pub(crate) fn community_open(&mut self, cx: &mut Context<Self>) {
        self.community.show = true;
        self.community.detail = None;
        if self.community.signed_in.is_some() && self.community.items.is_empty() {
            self.community.load(cx);
        }
    }

    pub(crate) fn community_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.community.signing_in {
            return;
        }
        let start = (|| -> Result<(std::net::TcpListener, String, String), String> {
            let listener = std::net::TcpListener::bind("127.0.0.1:17342").map_err(|_| {
                "Could not listen for the GitHub sign-in callback on port 17342.".to_string()
            })?;
            let verifier = random_text(48)?;
            let challenge = {
                use base64::Engine;
                use sha2::{Digest, Sha256};
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(Sha256::digest(verifier.as_bytes()))
            };
            let url = Client::sign_in_url(community::DEFAULT_HOST, REDIRECT, &challenge)?;
            Ok((listener, verifier, url))
        })();
        let (listener, verifier, url) = match start {
            Ok(start) => start,
            Err(error) => {
                self.community.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.community.signing_in = true;
        self.community.error = None;
        self.community.message = Some(
            "Finish signing in with GitHub in your browser. Remotif picks it up automatically."
                .into(),
        );
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Event::Url(url));
        std::thread::spawn(move || {
            let result = accept_callback(listener, &verifier, &tx);
            let _ = tx.send(Event::Done(result));
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                match rx.try_recv() {
                    Ok(Event::Url(url)) => {
                        let _ = this.update(cx, |app, cx| {
                            app.community.sheet = Some(url.clone());
                            cx.open_url(&url);
                            cx.notify();
                        });
                    }
                    Ok(Event::Done(result)) => {
                        let _ = this.update(cx, |app, cx| {
                            app.community.signing_in = false;
                            app.community.sheet = None;
                            match result {
                                Ok(session) => {
                                    let label = session.label();
                                    if let Ok(mut guard) = app.community.client.lock() {
                                        if let Some(client) = guard.as_mut() {
                                            client.set_session(session.clone());
                                        }
                                    }
                                    let _ =
                                        Client::save_session(&app.community.session_path, &session);
                                    app.community.signed_in = Some(label);
                                    app.community.message =
                                        Some("Signed in. Shared designs are loading.".into());
                                    app.community.items.clear();
                                    app.community.load(cx);
                                }
                                Err(error) => app.community.error = Some(error),
                            }
                            cx.notify();
                        });
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => continue,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn community_sign_out(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut guard) = self.community.client.lock() {
            if let Some(client) = guard.as_mut() {
                client.sign_out();
            }
        }
        Client::clear_session(&self.community.session_path);
        self.community.signed_in = None;
        self.community.items.clear();
        self.community.detail = None;
        self.community.message =
            Some("Signed out. Shared designs are hidden until you sign in again.".into());
        self.community.show = true;
        cx.notify();
    }

    pub(crate) fn community_refresh(&mut self, cx: &mut Context<Self>) {
        self.community.load(cx);
    }

    pub(crate) fn community_open_design(&mut self, slug: String, cx: &mut Context<Self>) {
        self.community.message = None;
        self.community.error = None;
        self.community.detail = self
            .community
            .items
            .iter()
            .find(|design| design.slug == slug)
            .map(|design| Detail {
                design: design.clone(),
                comments: Vec::new(),
                confirm_withdraw: false,
            });
        self.community.refresh_detail(slug, cx);
    }

    pub(crate) fn community_vote(
        &mut self,
        design_id: String,
        slug: String,
        value: i8,
        cx: &mut Context<Self>,
    ) {
        if self.community.busy {
            return;
        }
        self.community.busy = true;
        let client = self.community.client.clone();
        let path = self.community.session_path.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(with_client(&client, &path, |client| {
                client.vote(&design_id, value)
            }));
        });
        designer::poll(cx, rx, move |app, result, cx| {
            app.community.busy = false;
            match result {
                Ok(()) => app.community.refresh_detail(slug.clone(), cx),
                Err(error) => app.community.error = Some(error),
            }
            cx.notify();
        });
    }

    pub(crate) fn community_comment(&mut self, slug: String, cx: &mut Context<Self>) {
        let body = self.community.comment.read(cx).content().to_string();
        if body.trim().is_empty() || self.community.busy {
            return;
        }
        self.community.busy = true;
        let client = self.community.client.clone();
        let path = self.community.session_path.clone();
        let (tx, rx) = mpsc::channel();
        let thread_slug = slug.clone();
        std::thread::spawn(move || {
            let _ = tx.send(with_client(&client, &path, |client| {
                let design = client.get(&thread_slug)?;
                client.comment(&design.id, &body)
            }));
        });
        designer::poll(cx, rx, move |app, result, cx| {
            app.community.busy = false;
            match result {
                Ok(()) => {
                    app.community
                        .comment
                        .update(cx, |field, cx| field.set_content(String::new(), cx));
                    app.community.refresh_detail(slug.clone(), cx);
                }
                Err(error) => app.community.error = Some(error),
            }
            cx.notify();
        });
    }

    /// Development seeding: publish the app's own built-in template so the
    /// community capture and a first-run demo have real content. Uses the same
    /// local validation and publish path as the Share panel.
    pub(crate) fn community_seed(
        &mut self,
        identity: String,
        name: String,
        document: Value,
        title: String,
        cx: &mut Context<Self>,
    ) {
        self.designs_select_inner(identity, name, document, false, cx);
        self.community
            .title
            .update(cx, |field, cx| field.set_content(title, cx));
        self.community.summary.update(cx, |field, cx| {
            field.set_content("A Remotif built-in template, shared for the community.", cx)
        });
        self.community
            .tags
            .update(cx, |field, cx| field.set_content("template, built-in", cx));
        self.community_publish(cx);
    }

    pub(crate) fn community_is_empty(&self) -> bool {
        self.community.items.is_empty()
    }

    /// Open a shared design as a fresh local draft. It becomes the same
    /// Editable selection as any other design, so Preview and Apply keep their
    /// native review; nothing reaches the TV from here.
    pub(crate) fn community_use(&mut self, design: &Design, cx: &mut Context<Self>) {
        if design.document["schemaVersion"] != 1 {
            self.community.error =
                Some("That shared design uses a document version this app cannot open.".into());
            cx.notify();
            return;
        }
        let fingerprint = crate::community_ui::fingerprint(&design.document);
        if fingerprint != design.document_sha256 {
            self.community.error = Some(
                "This shared design does not match its published fingerprint, so it was not opened."
                    .into(),
            );
            cx.notify();
            return;
        }
        let identity = format!("community:{}", design.slug);
        self.designs_select_inner(
            identity,
            design.title.clone(),
            design.document.clone(),
            false,
            cx,
        );
        if self.designs.selected.is_some() {
            self.designs.library = false;
            self.community.show = false;
            self.community.message = Some(format!(
                "Opened {} as a draft. Preview, then Apply to change your TV.",
                design.title
            ));
        }
        cx.notify();
    }

    pub(crate) fn community_withdraw(&mut self, design: &Design, cx: &mut Context<Self>) {
        if self.community.busy {
            return;
        }
        self.community.busy = true;
        let client = self.community.client.clone();
        let path = self.community.session_path.clone();
        let id = design.id.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(with_client(&client, &path, |client| client.delete(&id)));
        });
        designer::poll(cx, rx, |app, result, cx| {
            app.community.busy = false;
            match result {
                Ok(()) => {
                    app.community.detail = None;
                    app.community.message = Some(
                        "Withdrawn. It no longer appears in the community, and its comments and votes are gone."
                            .into(),
                    );
                    app.community.load(cx);
                }
                Err(error) => app.community.error = Some(error),
            }
            cx.notify();
        });
    }

    pub(crate) fn community_publish(&mut self, cx: &mut Context<Self>) {
        if self.community.busy {
            return;
        }
        let Some(selected) = self.designs.selected.clone() else {
            self.community.error = Some("Open a design first, then share it.".into());
            cx.notify();
            return;
        };
        let Some(document) = self.designs_document(cx) else {
            self.community.error =
                Some("The open design could not be read, so nothing was shared.".into());
            cx.notify();
            return;
        };
        if let Some(issue) = crate::designer_model::validate(&document)
            .into_iter()
            .find(|issue| issue.level == crate::designer_model::Level::Error)
        {
            self.community.error = Some(format!("Fix this before sharing: {}", issue.text));
            cx.notify();
            return;
        }
        let title = {
            let typed = self.community.title.read(cx).content().trim().to_string();
            if typed.is_empty() {
                selected.name.clone()
            } else {
                typed
            }
        };
        let summary = self.community.summary.read(cx).content().trim().to_string();
        let tags: Vec<String> = self
            .community
            .tags
            .read(cx)
            .content()
            .split(',')
            .map(|tag| tag.trim().to_lowercase())
            .filter(|tag| !tag.is_empty() && tag.chars().count() <= 24)
            .fold(Vec::new(), |mut tags, tag| {
                if !tags.contains(&tag) && tags.len() < 6 {
                    tags.push(tag);
                }
                tags
            });
        let request = community::PublishRequest {
            slug: community::slugify(&title),
            title,
            summary,
            kind: "design".into(),
            document_sha256: fingerprint(&document),
            document,
            tags,
        };
        self.community.busy = true;
        self.community.error = None;
        let client = self.community.client.clone();
        let path = self.community.session_path.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(with_client(&client, &path, |client| {
                client.publish(&request)
            }));
        });
        designer::poll(cx, rx, |app, result, cx| {
            app.community.busy = false;
            match result {
                Ok(published) => {
                    app.community.share_open = false;
                    app.community.message = Some(format!(
                        "Shared “{}” with the community. It is listed for everyone who signs in.",
                        published.title
                    ));
                    app.community.load(cx);
                }
                Err(error) => app.community.error = Some(error),
            }
            cx.notify();
        });
    }

    // --- community page ---------------------------------------------------

    pub(crate) fn community_page(
        &mut self,
        frame: Frame,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs = components::tab_bar([
            components::tab("community-tab-my", "Designs", !self.community.show).on_click(
                cx.listener(|this, _, _, cx| {
                    this.community.show = false;
                    this.community.detail = None;
                    cx.notify();
                }),
            ),
            components::tab("community-tab-shared", "Community", self.community.show)
                .on_click(cx.listener(|this, _, _, cx| this.community_open(cx))),
        ]);
        let header = ui::page_header(
            "Customize",
            "Community",
            "Shared designs from other Remotif homes. Opening one only creates a draft here.",
            frame.display,
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(tabs)
                    .when_some(self.community.signed_in.clone(), |d, email| {
                        d.child(ui::meta(email)).child(
                            components::control(
                                "community-sign-out",
                                "Sign out",
                                components::ButtonKind::Ghost,
                                true,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.community_sign_out(cx))),
                        )
                    })
                    .into_any_element(),
            ),
        );
        let body = match self.community.detail.as_ref().map(|detail| {
            (
                detail.design.clone(),
                detail.comments.clone(),
                detail.confirm_withdraw,
            )
        }) {
            Some((design, comments, confirm)) => {
                let slug = design.slug.clone();
                self.community_detail(design, comments, confirm, slug, cx)
            }
            None => self.community_gallery(frame, cx),
        };
        div()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .debug_selector(|| "community-page".into())
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn community_gallery(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let avail = (frame.work - 48.).max(200.);
        let columns = (((avail + 12.) / 272.).floor() as usize).clamp(1, 4);
        let card_w = ((avail - (columns - 1) as f32 * 12.) / columns as f32).min(340.);
        let thumb_w = (card_w - 26.).max(120.);
        let tick = (self.designer.sample(), self.designer.sky_hour());
        let me = self.session_user();
        let search = self.community.search.read(cx).content().to_lowercase();
        let mut visible: Vec<Design> = self
            .community
            .items
            .iter()
            .filter(|design| {
                self.community
                    .tag
                    .as_ref()
                    .is_none_or(|tag| design.tags.contains(tag))
                    && (search.trim().is_empty()
                        || design.title.to_lowercase().contains(&search)
                        || design.summary.to_lowercase().contains(&search))
            })
            .cloned()
            .collect();
        match self.community.sort {
            Sort::Top => {
                visible.sort_by(|a, b| b.score.cmp(&a.score).then(b.created_at.cmp(&a.created_at)))
            }
            Sort::New => visible.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
        }
        let mut tags: Vec<String> = self
            .community
            .items
            .iter()
            .flat_map(|design| design.tags.clone())
            .fold(Vec::new(), |mut all, tag| {
                if !all.contains(&tag) {
                    all.push(tag);
                }
                all
            });
        tags.sort();
        tags.truncate(12);

        let cards: Vec<AnyElement> = visible
            .iter()
            .map(|design| {
                let author = author_label(&design.author_id, me.clone());
                let mine = design.author_id == me.as_deref().unwrap_or("");
                ui::card()
                    .p(px(13.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(self.design_thumb(
                        tick,
                        format!("community-{}", design.id),
                        &design.title,
                        &design.document,
                        thumb_w,
                        cx,
                    ))
                    .child(ui::title(design.title.clone()))
                    .when(!design.summary.is_empty(), |d| {
                        d.child(
                            ui::meta(design.summary.clone())
                                .line_height(px(15.))
                                .max_h(px(30.))
                                .overflow_hidden(),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(components::chip(format!("{} votes", design.score), false))
                            .child(ui::meta(format!("{author} · {}", ago(&design.created_at))))
                            .when(mine, |d| d.child(components::chip("yours", true))),
                    )
                    .child(
                        div().flex().items_center().gap(px(6.)).child(
                            components::control(
                                format!("community-open-{}", design.slug),
                                "View",
                                components::ButtonKind::Secondary,
                                true,
                            )
                            .on_click(cx.listener({
                                let slug = design.slug.clone();
                                move |this, _, _, cx| this.community_open_design(slug.clone(), cx)
                            })),
                        ),
                    )
                    .into_any_element()
            })
            .collect();

        let signed_in = self.community.signed_in.is_some();
        let empty = signed_in && !self.community.loading && visible.is_empty();
        let mut content = div().flex().flex_col().gap(px(12.)).w_full();
        content = content
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(280.)).child(kit_controls::text_field(
                        &self.community.search,
                        "Search shared designs",
                    )))
                    .child(components::tab_bar([
                        components::tab(
                            "community-sort-top",
                            "Top",
                            self.community.sort == Sort::Top,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.community.sort = Sort::Top;
                            cx.notify();
                        })),
                        components::tab(
                            "community-sort-new",
                            "New",
                            self.community.sort == Sort::New,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.community.sort = Sort::New;
                            cx.notify();
                        })),
                    ]))
                    .child(
                        components::control(
                            "community-refresh",
                            "Refresh",
                            components::ButtonKind::Ghost,
                            signed_in && !self.community.loading,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.community_refresh(cx))),
                    )
                    .when(signed_in, |d| {
                        d.child(
                            components::control(
                                "community-share-open",
                                if self.community.share_open {
                                    "Hide sharing"
                                } else {
                                    "Share a design"
                                },
                                components::ButtonKind::Secondary,
                                !self.community.busy,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.community.share_open = !this.community.share_open;
                                cx.notify();
                            })),
                        )
                    }),
            )
            .when(!tags.is_empty() && signed_in, |d| {
                let mut row = div().flex().flex_wrap().items_center().gap(px(6.)).child(
                    components::control(
                        "community-tag-all",
                        "All",
                        components::ButtonKind::Ghost,
                        true,
                    )
                    .px(px(8.))
                    .h(px(24.))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.community.tag = None;
                        cx.notify();
                    })),
                );
                for tag in tags {
                    let active = self.community.tag.as_deref() == Some(tag.as_str());
                    let label = tag.clone();
                    let value = tag.clone();
                    row = row.child(
                        components::control(
                            format!("community-tag-{tag}"),
                            label,
                            if active {
                                components::ButtonKind::Secondary
                            } else {
                                components::ButtonKind::Ghost
                            },
                            true,
                        )
                        .px(px(8.))
                        .h(px(24.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.community.tag = if active { None } else { Some(value.clone()) };
                            cx.notify();
                        })),
                    );
                }
                d.child(row)
            })
            .when_some(self.community.error.clone(), |d, error| {
                d.child(ui::notice(NoticeTone::Error, error, None))
            })
            .when_some(self.community.message.clone(), |d, message| {
                d.child(ui::notice(NoticeTone::Success, message, None))
            });

        if !signed_in {
            content = content.child(
                ui::card()
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .max_w(px(560.))
                    .child(ui::heading("Sign in to see the community"))
                    .child(ui::body(
                        "Remotif Community uses your GitHub account for votes, comments and sharing. Remotif stores no password: the session stays on this computer.",
                    ))
                    .child(
                        components::control(
                            "community-sign-in",
                            if self.community.signing_in { "Waiting for GitHub…" } else { "Sign in with GitHub" },
                            components::ButtonKind::Primary,
                            !self.community.signing_in,
                        )
                        .debug_selector(|| "community-sign-in".into())
                        .on_click(cx.listener(|this, _, _, cx| this.community_sign_in(cx))),
                    )
                    .when_some(self.community.sheet.clone(), |d, _| {
                        d.child(ui::meta("If your browser did not open, use the sign-in link from the Settings window."))
                    }),
            );
        } else {
            if self.community.share_open {
                content = content.child(self.community_share_card(cx));
            }
            if self.community.loading && self.community.items.is_empty() {
                content = content.child(ui::meta("Loading shared designs…"));
            }
            if empty {
                content = content.child(ui::card().p(px(20.)).child(ui::body(
                    "No shared designs yet. Be the first: open a design and share it here.",
                )));
            }
            content = content.child(
                div()
                    .grid()
                    .grid_cols(columns as u16)
                    .gap(px(12.))
                    .children(cards),
            );
        }
        div()
            .id("community-scroll")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .child(content)
            .into_any_element()
    }

    fn community_share_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.designs.selected.as_ref().map(|s| s.name.clone());
        let can = selected.is_some() && !self.community.busy;
        let mut card = ui::card()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .max_w(px(640.));
        card =
            card.child(ui::heading("Share a design"))
                .child(ui::meta(match selected.as_ref() {
                    Some(name) => format!("Sharing the open draft: {name}"),
                    None => "Open a design first; the community shares the design you are editing."
                        .into(),
                }));
        if selected.is_some() {
            card = card
                .child(div().flex().gap(px(8.)).child(div().flex_1().child(
                    kit_controls::text_field(&self.community.title, "Design title"),
                )))
                .child(div().flex().gap(px(8.)).child(div().flex_1().child(
                    kit_controls::text_field(&self.community.summary, "One line about it"),
                )))
                .child(div().flex().gap(px(8.)).child(div().flex_1().child(
                    kit_controls::text_field(&self.community.tags, "Tags, comma separated"),
                )))
                .child(
                    div().flex().items_center().gap(px(8.)).child(
                        components::control(
                            "community-publish",
                            "Share with everyone",
                            components::ButtonKind::Primary,
                            can,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.community_publish(cx))),
                    ),
                );
        }
        card.into_any_element()
    }

    fn community_detail(
        &mut self,
        design: Design,
        comments: Vec<Comment>,
        confirm_withdraw: bool,
        slug: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let me = self.session_user();
        let tick = (self.designer.sample(), self.designer.sky_hour());
        let mine = design.author_id == me.as_deref().unwrap_or("");
        let preview = self.design_thumb(
            tick,
            format!("community-detail-{}", design.id),
            &design.title,
            &design.document,
            420.,
            cx,
        );
        let vote_row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                components::control(
                    "community-up",
                    "Upvote",
                    components::ButtonKind::Secondary,
                    !self.community.busy,
                )
                .on_click(cx.listener({
                    let id = design.id.clone();
                    let slug = slug.clone();
                    move |this, _, _, cx| this.community_vote(id.clone(), slug.clone(), 1, cx)
                })),
            )
            .child(ui::title(format!("{}", design.score)))
            .child(
                components::control(
                    "community-down",
                    "Downvote",
                    components::ButtonKind::Secondary,
                    !self.community.busy,
                )
                .on_click(cx.listener({
                    let id = design.id.clone();
                    let slug = slug.clone();
                    move |this, _, _, cx| this.community_vote(id.clone(), slug.clone(), -1, cx)
                })),
            )
            .when(design.my_vote != 0, |d| {
                d.child(
                    components::control(
                        "community-clear-vote",
                        "Clear my vote",
                        components::ButtonKind::Ghost,
                        !self.community.busy,
                    )
                    .on_click(cx.listener({
                        let id = design.id.clone();
                        let slug = slug.clone();
                        move |this, _, _, cx| this.community_vote(id.clone(), slug.clone(), 0, cx)
                    })),
                )
            })
            .child(ui::meta(match design.my_vote {
                1 => "you voted up",
                -1 => "you voted down",
                _ => "you have not voted",
            }));

        let comments_row = div().flex().flex_col().gap(px(8.)).children(
            comments
                .iter()
                .map(|comment| {
                    let author = author_label(&comment.author_id, me.clone());
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(ui::meta(format!("{author} · {}", ago(&comment.created_at))))
                        .child(ui::body(comment.body.clone()))
                })
                .collect::<Vec<_>>(),
        );

        let mut actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                components::control(
                    "community-back",
                    "All community designs",
                    components::ButtonKind::Ghost,
                    true,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.community.detail = None;
                    cx.notify();
                })),
            )
            .child(
                components::control(
                    "community-use",
                    "Open as a draft",
                    components::ButtonKind::Primary,
                    !self.community.busy,
                )
                .debug_selector(|| "community-use".into())
                .on_click(cx.listener({
                    let design = design.clone();
                    move |this, _, _, cx| this.community_use(&design, cx)
                })),
            );
        if mine {
            actions = actions.child(if confirm_withdraw {
                components::control(
                    "community-withdraw-confirm",
                    "Withdraw for everyone",
                    components::ButtonKind::Primary,
                    !self.community.busy,
                )
                .on_click(cx.listener({
                    let design = design.clone();
                    move |this, _, _, cx| this.community_withdraw(&design, cx)
                }))
            } else {
                components::control(
                    "community-withdraw",
                    "Withdraw",
                    components::ButtonKind::Secondary,
                    !self.community.busy,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(detail) = this.community.detail.as_mut() {
                        detail.confirm_withdraw = true;
                    }
                    cx.notify();
                }))
            });
            if confirm_withdraw {
                actions = actions.child(ui::meta(
                    "Withdrawing removes the design, its votes and its comments.",
                ));
            }
        }

        div()
            .id("community-detail-scroll")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                ui::card().p(px(20.)).flex().flex_col().gap(px(12.)).child(
                    div().flex().gap(px(20.)).child(preview).child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::heading(design.title.clone()))
                            .when(!design.summary.is_empty(), |d| {
                                d.child(ui::body(design.summary.clone()))
                            })
                            .child(ui::meta(format!(
                                "{} · {} · fingerprint {}",
                                author_label(&design.author_id, me.clone()),
                                ago(&design.created_at),
                                &design.document_sha256[..8]
                            )))
                            .when(!design.tags.is_empty(), |d| {
                                d.child(
                                    div().flex().flex_wrap().gap(px(6.)).children(
                                        design
                                            .tags
                                            .iter()
                                            .map(|tag| components::chip(tag.clone(), false)),
                                    ),
                                )
                            })
                            .child(vote_row)
                            .child(actions)
                            .when_some(self.community.error.clone(), |d, error| {
                                d.child(ui::notice(NoticeTone::Error, error, None))
                            })
                            .when_some(self.community.message.clone(), |d, message| {
                                d.child(ui::notice(NoticeTone::Success, message, None))
                            }),
                    ),
                ),
            )
            .child(ui::section_block(
                format!("Comments ({})", comments.len()),
                None,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .when(comments.is_empty(), |d| {
                        d.child(ui::meta("No comments yet."))
                    })
                    .child(comments_row)
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(8.))
                            .child(div().flex_1().child(kit_controls::text_field(
                                &self.community.comment,
                                "Add a comment",
                            )))
                            .child(
                                components::control(
                                    "community-comment-post",
                                    "Post",
                                    components::ButtonKind::Secondary,
                                    !self.community.busy,
                                )
                                .on_click(cx.listener({
                                    let slug = slug.clone();
                                    move |this, _, _, cx| this.community_comment(slug.clone(), cx)
                                })),
                            ),
                    ),
            ))
            .into_any_element()
    }

    fn session_user(&self) -> Option<String> {
        let guard = self.community.client.lock().ok()?;
        let client = guard.as_ref()?;
        client.session().map(|session| session.user_id.clone())
    }
}

fn random_text(bytes: usize) -> Result<String, String> {
    use base64::Engine;
    let mut value = vec![0u8; bytes];
    getrandom::fill(&mut value)
        .map_err(|_| "Could not create a secure sign-in request.".to_string())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value))
}

fn accept_callback(
    listener: std::net::TcpListener,
    verifier: &str,
    _tx: &mpsc::Sender<Event>,
) -> Result<Session, String> {
    use std::io::Read;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not wait for the GitHub sign-in.".to_string())?;
    let deadline = Instant::now() + SIGN_IN_WAIT;
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err("GitHub sign-in was not completed. Nothing changed.".into());
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(_) => return Err("Could not wait for the GitHub sign-in.".into()),
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request = [0u8; 8192];
    let read = stream.read(&mut request).unwrap_or(0);
    let text = String::from_utf8_lossy(&request[..read]);
    let target = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");
    let url = url::Url::parse(&format!("http://127.0.0.1{target}"))
        .map_err(|_| "The GitHub sign-in response was invalid.".to_string())?;
    let params: std::collections::HashMap<String, String> =
        url.query_pairs().into_owned().collect();
    if url.path() != "/callback" {
        respond(&mut stream, "Remotif did not expect this callback.");
        return Err("The GitHub sign-in response did not match this request.".into());
    }
    if let Some(error) = params.get("error") {
        respond(
            &mut stream,
            "GitHub sign-in was cancelled. Return to Remotif.",
        );
        return Err(format!("GitHub sign-in was cancelled ({error})."));
    }
    let code = params
        .get("insforge_code")
        .ok_or_else(|| "GitHub did not return a sign-in code.".to_string())?;
    let session = Client::exchange_code(community::DEFAULT_HOST, code, verifier)?;
    respond(
        &mut stream,
        "Remotif Community is signed in. You can close this tab and return to Remotif.",
    );
    Ok(session)
}

fn respond(stream: &mut std::net::TcpStream, message: &str) {
    use std::io::Write;
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Remotif</title><p style=\"font:16px system-ui;max-width:40rem;margin:4rem auto\">{}</p>",
        message
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// SHA-256 of a canonical document encoding: keys sorted, whitespace removed
/// and numbers compared by value (JSONB preserves numeric scale, so `1` and
/// `1.0` must fingerprint the same). Both sides can recompute it from the
/// stored JSON.
pub fn fingerprint(document: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut canonical = String::new();
    write_canonical(document, &mut canonical);
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => {
            let normalized = number
                .as_f64()
                .map(|value| {
                    if value.fract() == 0.0 && value.abs() < 1e15 {
                        format!("{}", value as i64)
                    } else {
                        format!("{value}")
                    }
                })
                .unwrap_or_else(|| number.to_string());
            out.push_str(&normalized);
        }
        Value::String(text) => {
            out.push_str(&serde_json::to_string(text).unwrap_or_default());
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            // `serde_json` in this workspace preserves insertion order, and a
            // JSONB round-trip reorders keys. Sort so both sides agree.
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                if let Some(item) = map.get(key) {
                    write_canonical(item, out);
                }
            }
            out.push('}');
        }
    }
}

fn author_label(id: &str, me: Option<String>) -> String {
    if me.as_deref() == Some(id) {
        "you".into()
    } else {
        format!("member {}", &id[..id.len().min(8)])
    }
}

fn ago(stamp: &str) -> String {
    let Ok(time) = chrono::DateTime::parse_from_rfc3339(stamp) else {
        return String::new();
    };
    let seconds = (chrono::Utc::now() - time.with_timezone(&chrono::Utc))
        .num_seconds()
        .max(0);
    match seconds {
        0..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", seconds / 60),
        3600..=86_399 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::fingerprint;
    use serde_json::Value;

    #[test]
    fn fingerprint_ignores_key_order_and_number_scale() {
        let a: Value = serde_json::from_str(r#"{"a":1,"b":[1.0,2]}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"b":[1,2],"a":1.0}"#).unwrap();
        assert_eq!(fingerprint(&a), fingerprint(&b));
        let c: Value = serde_json::from_str(r#"{"a":2,"b":[1,2]}"#).unwrap();
        assert_ne!(fingerprint(&a), fingerprint(&c));
    }
}
