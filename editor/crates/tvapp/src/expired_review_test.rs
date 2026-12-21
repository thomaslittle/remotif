use crate::{TvApp, runtime::Phase, theme};
use gpui::{
    TestAppContext, VisualTestContext, px, size,
};

#[gpui::test]
fn expired_review_stays_visible_with_refresh(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(|w, cx| {
        TvApp::with_access(w, cx, crate::runtime::DeviceAccess::Offline)
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.runtime.demo_stage(Phase::Found);
            v.onboarded = true;
            v.onboarding_forced = false;
            let state = v.runtime.state();
            let tv = &state.devices[state.selected_device.unwrap()];
            let plan = crate::design_home::Plan {
                id: "expired".into(),
                created: 1,
                target: tv.id.clone(),
                name: tv.name.clone(),
                action: crate::design_home::Action::Apply,
                owner: serde_json::json!({}),
                before: crate::design_home::Settings { design: None, dream: None },
                after: crate::design_home::Settings { design: None, dream: None },
                meta: None,
                summary: serde_json::json!({}),
                recovery: None,
                rebase: false,
                stage_media: None,
            };
            v.agent_bridge.expired_design = Some(crate::agent_bridge::ExpiredDesign {
                request_id: "expired".into(),
                plan,
                reason: "Expired before confirmation.".into(),
            });
            v.settings = false;
            v.agent_docked = false;
            v.agent.open = false;
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("expired-review-banner").is_some(),
        "expired review needs a global entry point"
    );
    let open = cx
        .debug_bounds("open-expired-review")
        .expect("expired banner action");
    cx.simulate_click(open.center(), Default::default());
    cx.run_until_parked();
    assert!(
        cx.update(|_, cx| view.read(cx).agent_docked && view.read(cx).agent.open),
        "Open expired review must open the Motif dock"
    );

    assert!(
        cx.debug_bounds("design-review-refresh").is_some(),
        "expired review needs an explicit Refresh review action"
    );
    assert!(
        cx.debug_bounds("design-review-dismiss").is_some(),
        "expired review must be dismissible"
    );
    assert!(
        cx.debug_bounds("design-agent-confirm").is_none(),
        "expired review must not show a confirm control"
    );
    cx.update(|_, cx| {
        view.update(cx, |v, cx| {
            v.agent_bridge.message = "Review refresh failed: the TV did not answer. Nothing was applied.".into();
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("review-refresh-error").is_some(),
        "a failed refresh must stay visible instead of failing silently"
    );
}

/// A review requested over MCP is not a chat turn: it shows the plan's real
/// changes, without the previous conversation, a chat-model warning or an
/// invented "Meridian" preview image.
#[gpui::test]
fn standalone_review_shows_changes_without_chat_or_placeholder(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(|w, cx| {
        TvApp::with_access(w, cx, crate::runtime::DeviceAccess::Offline)
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.runtime.demo_stage(Phase::Found);
            v.onboarded = true;
            v.onboarding_forced = false;
            let state = v.runtime.state();
            let tv = &state.devices[state.selected_device.unwrap()];
            let document = crate::design_home::built_in("almanac").expect("built-in design");
            let encoded = crate::design_home::encode(document).expect("valid design").hex;
            let mut summary = crate::design_home::summary(&serde_json::from_str(document).unwrap());
            summary["edits"] = serde_json::json!([
                {"target": "home.today.detail.kind", "before": null, "after": "calendar"},
                {"target": "home.apps.props.spacing", "before": 18, "after": 24},
            ]);
            let plan = crate::design_home::Plan {
                id: "standalone".into(),
                created: crate::agent_inbox::now(),
                target: tv.id.clone(),
                name: tv.name.clone(),
                action: crate::design_home::Action::Apply,
                owner: serde_json::json!({}),
                before: crate::design_home::Settings { design: None, dream: None },
                after: crate::design_home::Settings { design: Some(encoded), dream: Some("screensaver".into()) },
                meta: Some(serde_json::json!({"name": "Meridian", "description": "A quiet editorial Home."})),
                summary,
                recovery: None,
                rebase: false,
                stage_media: None,
            };
            let text = crate::design_review_ui::review_change_lines(&plan)
                .iter()
                .map(|line| format!("{} {}", line.label, line.value))
                .collect::<Vec<_>>()
                .join(" · ");
            assert!(text.contains("Today opens the calendar"), "the requested edit must be readable: {text}");
            assert!(text.contains("Today · props.spacing" ) || text.contains("props.spacing"), "the second edit must stay listed: {text}");
            v.agent_bridge.design_pending = Some(crate::design_home::Pending {
                request_id: "standalone".into(),
                plan,
            });
            // An old chat turn and its model warning must not appear inside the review.
            v.agent.composer_prompt = "testing, reply with test".into();
            v.agent.composer_reply = "test".into();
            v.agent.discovery_checked = true;
            v.agent.selection_notice = Some("Your selected model is unavailable after refresh. Choose another model.".into());
            v.present_pending_review(window, cx);
        });
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("agent-review-card").is_some(),
        "the standalone review must render"
    );
    assert!(
        cx.debug_bounds("design-review-summary").is_some(),
        "the review must show the plan's change summary"
    );
    assert!(
        cx.debug_bounds("design-agent-confirm").is_some()
            && cx.debug_bounds("design-agent-cancel").is_some(),
        "native Confirm and Cancel stay available"
    );
    assert!(
        cx.debug_bounds("composer-conversation").is_none()
            && cx.debug_bounds("composer-reply").is_none(),
        "an old Motif chat must not render inside a standalone review"
    );
    assert!(
        cx.debug_bounds("composer-model").is_none(),
        "a standalone review must not depend on a selected chat model"
    );
    let scroll = cx.debug_bounds("design-review-scroll").expect("review scroll");
    let summary = cx.debug_bounds("design-review-summary").expect("summary");
    assert!(
        summary.origin.y - scroll.origin.y < px(8.),
        "the change summary is the first content in the review; no invented preview block sits above it"
    );
}

/// A long design review must keep its approve/cancel footer inside the window.
/// The change list is bounded and the full list is a collapsed disclosure.
#[gpui::test]
fn long_design_review_keeps_footer_visible(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(|w, cx| {
        TvApp::with_access(w, cx, crate::runtime::DeviceAccess::Offline)
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(900.), px(600.)));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            cx.set_reduce_motion(true);
            v.runtime.demo_stage(Phase::Found);
            v.onboarded = true;
            v.onboarding_forced = false;
            let state = v.runtime.state();
            let tv = &state.devices[state.selected_device.unwrap()];
            let edits = (0..40).map(|i| serde_json::json!({
                "target": format!("home.card{i}.props.title"),
                "before": format!("Old {i}"),
                "after": format!("New {i}"),
            })).collect::<Vec<_>>();
            let plan = crate::design_home::Plan {
                id: "long-review".into(),
                created: crate::agent_inbox::now(),
                target: tv.id.clone(),
                name: tv.name.clone(),
                action: crate::design_home::Action::Apply,
                owner: serde_json::json!({}),
                before: crate::design_home::Settings { design: None, dream: None },
                after: crate::design_home::Settings { design: None, dream: None },
                meta: Some(serde_json::json!({"name": "Long review", "description": "A deliberately long review."})),
                summary: serde_json::json!({"edits": edits}),
                recovery: None,
                rebase: false,
                stage_media: None,
            };
            v.agent_bridge.design_pending = Some(crate::design_home::Pending {
                request_id: "long-review".into(),
                plan,
            });
            v.present_pending_review(window, cx);
        });
    });
    cx.run_until_parked();
    let confirm = cx.debug_bounds("design-agent-confirm").expect("confirm footer");
    let cancel = cx.debug_bounds("design-agent-cancel").expect("cancel footer");
    let scroll = cx.debug_bounds("design-review-scroll").expect("review scroll");
    assert!(confirm.origin.y > scroll.origin.y, "footer must be below the scroll region");
    assert!(confirm.bottom() <= px(600.), "confirm must stay inside a 600px window: {confirm:?}");
    assert!(cancel.bottom() <= px(600.), "cancel must stay inside a 600px window: {cancel:?}");
    assert!(scroll.size.height >= px(40.), "the content region must remain usable");
    assert!(cx.debug_bounds("design-review-more").is_some(), "long change lists collapse behind a disclosure");
    assert!(cx.debug_bounds("design-review-more-scroll").is_none(), "details start collapsed");
}

/// A long live-Home review lists card titles compactly and keeps its footer visible.
#[gpui::test]
fn long_home_review_keeps_footer_visible_and_cards_collapsed(cx: &mut TestAppContext) {
    cx.update(theme::install);
    let window = cx.add_window(|w, cx| {
        TvApp::with_access(w, cx, crate::runtime::DeviceAccess::Offline)
    });
    let view = window.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(900.), px(600.)));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            cx.set_reduce_motion(true);
            v.runtime.demo_stage(Phase::Found);
            v.onboarded = true;
            v.onboarding_forced = false;
            let state = v.runtime.state();
            let tv = &state.devices[state.selected_device.unwrap()];
            let cards = (0..20).map(|i| serde_json::json!({
                "title": format!("News {i}"),
                "text": format!("A long story summary number {i} that must not expand the review by default."),
            })).collect::<Vec<_>>();
            let layout = serde_json::json!({
                "homeColor": "#101820",
                "backdropSource": "solid",
                "backdropColor": "#101820",
                "cards": cards,
                "showClock": true,
                "showQuote": false,
                "weather": {"enabled": true, "place": "Test", "latitude": 40.0, "longitude": -74.0, "units": "fahrenheit"},
                "dock": ["com.spotify.tv.android", "com.netflix.ninja"],
            });
            let before = crate::live_home::Settings {
                layout: Some(serde_json::json!({"cards": []}).to_string()),
                dream: None,
            };
            let after = crate::live_home::Settings {
                layout: Some(layout.to_string()),
                dream: None,
            };
            let plan = crate::live_home::Plan {
                id: "long-home-review".into(),
                created: crate::agent_inbox::now(),
                target: tv.id.clone(),
                name: tv.name.clone(),
                owner: serde_json::json!({}),
                before,
                after,
                undoing: false,
                layout,
                recovery: None,
            };
            v.agent_bridge.home_pending = Some(crate::live_home::Pending {
                request_id: "long-home-review".into(),
                plan,
            });
            v.present_pending_review(window, cx);
        });
    });
    cx.run_until_parked();
    let confirm = cx.debug_bounds("home-agent-confirm").expect("Home confirm footer");
    let scroll = cx.debug_bounds("live-home-preview-scroll").expect("Home review scroll");
    assert!(confirm.origin.y > scroll.origin.y, "footer must be below the Home review scroll");
    assert!(confirm.bottom() <= px(600.), "Home confirm must stay inside a 600px window: {confirm:?}");
    assert!(scroll.size.height >= px(40.), "the Home review region must remain usable");
    assert!(cx.debug_bounds("live-home-cards").is_some(), "card details are a disclosure");
    assert!(cx.debug_bounds("live-home-card-details").is_none(), "card details start collapsed");
}
