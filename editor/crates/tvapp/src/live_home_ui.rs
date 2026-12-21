use crate::{components::ButtonKind, *};
impl TvApp {
    /// The pinned Motif review slot; an MCP design review takes it while one is showing.
    pub fn live_home_review_panel(&self, state: &State) -> AnyElement {
        if self.agent_bridge.sound_pending.is_some() {return self.sound_review_panel(state);}
        if self.agent_bridge.design_review() {
            return self.design_review_panel(state).into_any_element();
        }
        let pending = self.agent_bridge.home_pending.as_ref();
        let plan = pending
            .map(|p| &p.plan)
            .or(self.agent_bridge.home_plan.as_ref());
        let valid = plan.is_some_and(|p| {
            state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .is_some_and(|tv| tv.id == p.target && tv.state == "device")
                && crate::agent_inbox::now().saturating_sub(p.created) <= tvadb::agent::TTL
        });
        div().w_full().flex_1().h_full().min_h_0().overflow_hidden().flex().flex_col().gap(px(10.))
            .child(ui::heading(if pending.is_some(){"Review live Home changes"}else{"Live Home preview"}))
            .child(ui::body(plan.map(|p|format!("{} · {}",self.private_text(&p.name),if p.undoing{"restore saved layout"}else{"customize installed launcher"})).unwrap_or_default()))
            .child(ui::meta("Review this launcher's dock, colors, clock and native cards. Applying wakes the TV and opens Remotif. The default Home and installed apps stay as they are."))
            .child(div().id("live-home-preview-scroll").debug_selector(|| "live-home-preview-scroll".into()).flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.review_scroll).flex().flex_col().gap(px(12.))
                .when_some(plan, |d,p| {
                    let layout=&p.layout;
                    let mut d=d;
                    if let Some(color)=layout["homeColor"].as_str() {
                        d=d.child(ui::row("home-color",Some(bezel::icons::glyph::Palette),"Home palette",color.to_string()));
                    }
                    if let Some(source)=layout["backdropSource"].as_str() {
                        let detail=if source=="solid" {format!("Solid color {}",layout["backdropColor"].as_str().unwrap_or(""))} else {source.to_string()};
                        d=d.child(ui::row("home-backdrop",Some(bezel::icons::glyph::Image),"Screensaver",detail));
                    }
                    if let Some(cards)=layout["cards"].as_array() {
                        d=d.child(ui::eyebrow(&format!("{} native {}",cards.len(),if cards.len()==1 {"card"} else {"cards"})));
                        let titles=cards.iter().filter_map(|card|card["title"].as_str()).filter(|title|!title.is_empty()).collect::<Vec<_>>().join(" · ");
                        if !titles.is_empty() { d=d.child(ui::body(self.private_text(titles))); }
                        let mut details=div().id("live-home-card-details").debug_selector(|| "live-home-card-details".into())
                            .flex().flex_col().gap(px(8.));
                        for card in cards {details=details.child(ui::card().p(px(12.)).flex().flex_col().gap(px(6.))
                            .child(ui::title(self.private_text(card["title"].as_str().unwrap_or("Card"))))
                            .child(ui::body(self.private_text(card["text"].as_str().unwrap_or("")))));}
                        d=d.child(ui::disclosure("live-home-cards","Card details",format!("{} cards",cards.len()),false,details));
                    }
                    if let Some(clock)=layout["showClock"].as_bool() {d=d.child(ui::body(if clock {"Clock shown"} else {"Clock hidden"}));}
                    if let Some(quote)=layout["showQuote"].as_bool() {d=d.child(ui::body(if quote {"Quote card shown"} else {"Quote card hidden"}));}
                    if let Some(weather)=layout["weather"].as_object() {
                        let place=self.private_text(weather.get("place").and_then(|v|v.as_str()).unwrap_or(""));
                        let latitude=weather.get("latitude").and_then(|v|v.as_f64()).map(|v|format!("{v}" )).unwrap_or_default();
                        let longitude=weather.get("longitude").and_then(|v|v.as_f64()).map(|v|format!("{v}" )).unwrap_or_default();
                        let units=weather.get("units").and_then(|v|v.as_str()).unwrap_or("");
                        let enabled=weather.get("enabled").and_then(|v|v.as_bool()).unwrap_or(false);
                        d=d.child(ui::row("weather",None,"Weather",format!("{} · {} · {}, {} · {}",if enabled {"shown"} else {"hidden"},place,latitude,longitude,units)));
                    }
                    if let Some(apps)=layout["dock"].as_array() {
                        let names=apps.iter().filter_map(|a|a.as_str()).map(|p|match p {"com.spotify.tv.android"=>"Spotify","com.netflix.ninja"=>"Netflix","tv.twitch.android.app"=>"Twitch","com.plexapp.android"=>"Plex","com.google.android.youtube.tv"=>"YouTube",other=>other}).collect::<Vec<_>>().join(" → ");
                        d=d.child(ui::meta("Dock order")).child(ui::body(names));
                    }
                    d.child(ui::meta("The exact previous layout and screensaver are saved before applying. You can review Restore custom Home without the AI."))
                }))
            .when(pending.is_some(),|d|d.child(div().flex_shrink_0().flex().flex_wrap().gap(px(8.))
                .child(components::action("home-agent-cancel","Cancel",ButtonKind::Secondary,!self.agent_bridge.busy,HomeCancel))
                .child(components::action("home-agent-confirm","Confirm Home changes",ButtonKind::Primary,valid && !state.busy && !state.demo && !self.agent_bridge.busy,HomeConfirm))))
            .when(pending.is_none(),|d|d.child(ui::meta("Preview only. Ask your agent to request Apply when you're ready to review.")))
            .into_any_element()
    }
}
