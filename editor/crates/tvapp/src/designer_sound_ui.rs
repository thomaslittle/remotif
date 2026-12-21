//! Widget/action sound controls. Draft changes use Editor Undo; audition is explicit.
use super::*;
use crate::render_tools::sound_authoring as audio;

impl TvApp {
    pub(super) fn designer_sound_section(
        &mut self,
        widget: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(editor) = self.designer.editor.as_ref() else {
            return div().into_any_element();
        };
        if editor.surface != "home" {
            return div().into_any_element();
        }
        let bindings = editor.doc()["sounds"]["widgets"][widget].clone();
        let mut col=section("Sounds").child(div().text_size(px(11.)).text_color(rgb(pal().text_3))
            .child("Choose a sound for each action on this widget. Changes stay in the draft until Apply; Undo restores them. TV volume and mute still apply."));
        for event in ["focus", "select", "open", "close", "launch"] {
            let value = &bindings[event];
            let current = if value.is_null() {
                if bindings.get(event).is_some() {
                    "none"
                } else {
                    "inherit"
                }
            } else if let Some(s) = value.as_str() {
                s
            } else {
                "custom"
            };
            let mut options = vec![
                ("inherit".into(), "Use design sound".into()),
                ("none".into(), "Silent".into()),
            ];
            options.extend(
                tvadb::design::SOUND_PRESETS
                    .iter()
                    .map(|s| (s.to_string(), s.to_string())),
            );
            options.push(("thunder".into(), "Thunder rumble (Remotif)".into()));
            if current == "custom" {
                options.push((
                    "custom".into(),
                    value["file"]
                        .as_str()
                        .unwrap_or("Custom recipe")
                        .to_string(),
                ));
            }
            let id = widget.to_string();
            let choice = self.designer_choice(
                &format!("sound:{widget}:{event}"),
                current,
                options,
                cx,
                pick(move |this, selected, cx| {
                    if selected == "custom" {
                        return;
                    }
                    let sound = match selected {
                        "inherit" => None,
                        "thunder" => Some(serde_json::from_str(audio::THUNDER).unwrap()),
                        _ => Some(json!(selected)),
                    };
                    this.designer_sound_assign(&id, event, sound, cx);
                }),
            );
            let id = widget.to_string();
            let hear = widget.to_string();
            col = col.child(label_row(event, choice)).child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        c::control(
                            SharedString::from(format!("sound-import-{widget}-{event}")),
                            "Import sound…",
                            Kind::Secondary,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.designer_sound_import(&id, event, cx)
                        })),
                    )
                    .child(
                        c::control(
                            SharedString::from(format!("sound-preview-{widget}-{event}")),
                            "Preview on TV",
                            Kind::Secondary,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.designer_sound_preview(&hear, event, cx)
                        })),
                    ),
            );
        }
        let id = widget.to_string();
        col = col.child(
            c::control(
                SharedString::from(format!("sound-engine-{widget}")),
                "Configure Earshot…",
                Kind::Secondary,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| this.designer_sound_configure(cx))),
        );
        col.child(c::control(SharedString::from(format!("sound-earshot-{widget}")),"Create thunder with Earshot",Kind::Secondary,true)
            .on_click(cx.listener(move|this,_,_,cx|this.designer_sound_generate(&id,"open",cx))))
            .child(div().text_size(px(11.)).text_color(rgb(pal().text_3)).child("Earshot is an optional offline authoring engine. Imports and generated sounds stay local until you preview/upload them. Applying and live Undo use the normal design controls."))
            .into_any_element()
    }

    fn designer_sound_configure(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                "Choose Python from an installed Earshot 0.4.0 procedural environment".into(),
            ),
        });
        cx.spawn(async move|view,cx|{if let Ok(Ok(Some(paths)))=receiver.await && let Some(path)=paths.first(){let path=path.clone();let _=view.update(cx,|app,cx|match audio::configure_python(&path){Ok(())=>app.notice("Offline sound environment selected. Create a cue to verify it; no packages or models were installed.".into(),cx),Err(e)=>app.notice(e,cx)});}}).detach();
    }

    fn designer_sound_assign(
        &mut self,
        widget: &str,
        event: &str,
        sound: Option<Value>,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.designer.editor.as_ref() else {
            return;
        };
        let mut next = editor.doc().clone();
        if let Err(error) = audio::assign(&mut next, widget, event, sound) {
            self.notice(error, cx);
            return;
        }
        self.designer_edit(cx, move |e| {
            e.edit(None, |doc| *doc = next);
        });
    }

    fn designer_sound_import(&mut self, widget: &str, event: &'static str, cx: &mut Context<Self>) {
        let Some(before) = self.designer.editor.as_ref().map(|e| e.doc().clone()) else {
            return;
        };
        let widget = widget.to_owned();
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import a sound (WAV, OGG or MP3; up to 3 seconds and 512 KiB)".into()),
        });
        cx.spawn(async move|view,cx|{
            if let Ok(Ok(Some(paths)))=receiver.await && let Some(path)=paths.first() {
                let path=path.clone();let (tx,rx)=std::sync::mpsc::channel();
                std::thread::spawn(move||{let _=tx.send(audio::import_selected(&path));});
                let _=view.update(cx,move|_,cx|crate::designer::poll(cx,rx,move|app,result,cx|{
                    if app.designer.editor.as_ref().is_none_or(|e|e.doc()!=&before) {app.notice("The draft changed while importing. The imported file is local; no assignment was changed.".into(),cx);return;}
                    match result {Ok(result)=>{app.designer_sound_assign(&widget,event,Some(result["recipe"].clone()),cx);app.notice("Sound imported into this draft. Preview on TV uploads it for audition; Apply assigns it.".into(),cx);},Err(error)=>app.notice(error,cx)}
                }));
            }
        }).detach();
    }

    fn designer_sound_generate(
        &mut self,
        widget: &str,
        event: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(before) = self.designer.editor.as_ref().map(|e| e.doc().clone()) else {
            return;
        };
        let widget = widget.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(audio::generate(
                &json!({"engine":"earshot","sound":"thunder","duration_ms":1644,"seed":94}),
            ));
        });
        crate::designer::poll(cx, rx, move |app, result, cx| {
            if app
                .designer
                .editor
                .as_ref()
                .is_none_or(|e| e.doc() != &before)
            {
                app.notice(
                    "The draft changed during generation. No assignment was changed.".into(),
                    cx,
                );
                return;
            }
            match result {
                Ok(result) => {
                    app.designer_sound_assign(&widget, event, Some(result["recipe"].clone()), cx);
                    app.notice("Thunder created locally and assigned to this widget's Open action in the draft. Preview before Apply.".into(),cx);
                }
                Err(error) => app.notice(error, cx),
            }
        });
    }

    fn designer_sound_preview(
        &mut self,
        widget: &str,
        event: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.designer.editor.as_ref() else {
            return;
        };
        let doc = editor.doc();
        if doc["sounds"]["set"] == "inherit"
            && doc["sounds"]["widgets"][widget].get(event).is_none()
            && doc["sounds"]["events"].get(event).is_none()
        {
            self.notice("This action inherits the TV's implicit sound policy. Choose an explicit cue to audition a draft sound.".into(),cx);
            return;
        }
        let sound = doc["sounds"]["widgets"][widget]
            .get(event)
            .cloned()
            .or_else(|| doc["sounds"]["events"].get(event).cloned())
            .unwrap_or_else(|| {
                json!(if doc["sounds"]["set"] == "none" {
                    "none"
                } else {
                    match event {
                        "focus" => "tick",
                        "select" => "click",
                        "open" => "shatter",
                        "close" => "whooshdown",
                        "launch" => "whoosh",
                        _ => "none",
                    }
                })
            });
        if sound.is_null() || sound == "none" {
            self.notice("This action is silent.".into(), cx);
            return;
        }
        let (device, guard) = match crate::tv_controls::begin_mutation(&self.runtime) {
            Ok(v) => v,
            Err(e) => {
                self.notice(e, cx);
                return;
            }
        };
        let expected = device.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                if let Some(file) = sound["file"].as_str()
                    && crate::render_tools::staging_dir().join(file).is_file()
                {
                    crate::render_tools::stage(&device, file)?;
                }
                crate::render_tools::preview_sound(&device, Some(event), Some(&sound))
            })();
            let _ = tx.send(result);
        });
        crate::designer::poll(cx, rx, move |app, result, cx| {
            if crate::designer::live_device(app).as_deref() != Some(expected.as_str()) {
                app.notice(
                    "The selected TV changed. No sound assignment was applied.".into(),
                    cx,
                );
                return;
            }
            match result {Ok(result)=>app.notice(if result["played"]==true {"Preview sent to the selected TV. Its mute and volume determine audibility; the design was not applied."}else{"The TV did not confirm the preview. The design was not applied."}.into(),cx),Err(error)=>app.notice(error,cx)}
        });
    }
}
