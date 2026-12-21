use serde_json::{Value, json};
use tvadb::visual_policy::assess;
fn doc() -> Value {
    json!({"schemaVersion":1,"meta":{"id":"current"},"theme":{"colors":{"accent":"#7FE8C8"}},"sources":[],"surfaces":{"home":{"widgets":[{"id":"clock","type":"clock","rect":{"x":0,"y":0,"w":200,"h":100},"props":{"format":"12"}}]},"screensaver":{"widgets":[{"id":"feed","type":"canvas","props":{"data":{"gh":{"url":"https://api.github.com/users/example/events"}},"draw":[]}}]}}})
}
#[test]
fn allows_geometry_palette_and_pure_decorative_canvas() {
    let b = doc();
    let mut a = b.clone();
    a["theme"]["colors"]["accent"] = json!("#E3C690");
    a["surfaces"]["home"]["widgets"][0]["rect"]["y"] = json!(12);
    a["surfaces"]["screensaver"]["widgets"].as_array_mut().unwrap().push(json!({"id":"decoration","type":"canvas","props":{"vars":{"phase":"=sin(now)"},"draw":[{"op":"circle","r":4}]}}));
    assert!(assess(&b, &a).is_ok());
}
#[test]
fn refuses_sources_accounts_actions_and_destruction() {
    let b = doc();
    for path in [
        "/sources",
        "/surfaces/screensaver/widgets/0/props/data",
        "/surfaces/home/widgets/0/detail",
        "/shader",
        "/sounds",
    ] {
        let mut a = b.clone();
        if let Some(v) = a.pointer_mut(path) {
            *v = json!({"url":"https://private.example/account"});
        } else {
            a[path.trim_start_matches('/')] = json!({"action":"launch"});
        }
        assert!(assess(&b, &a).is_err(), "must require review for {path}");
    }
    let mut a = b.clone();
    a["surfaces"]["home"]["widgets"] = json!([]);
    assert!(assess(&b, &a).is_err());
}
#[test]
fn new_data_image_and_unknown_widgets_require_review() {
    for w in [
        json!({"id":"new","type":"canvas","props":{"data":{"usage":{"source":"local_ai_usage"}},"draw":[]}}),
        json!({"id":"new","type":"canvas","props":{"draw":[{"op":"image","src":"https://example.com/private.png"}]}}),
        json!({"id":"new","type":"weather","props":{"latitude":10}}),
        json!({"id":"new","type":"future-permission","props":{}}),
    ] {
        let b = doc();
        let mut a = b.clone();
        a["surfaces"]["home"]["widgets"]
            .as_array_mut()
            .unwrap()
            .push(w);
        assert!(assess(&b, &a).is_err());
    }
}
#[test]
fn existing_data_is_retained_but_cannot_be_rebound() {
    let b = doc();
    let mut a = b.clone();
    a["surfaces"]["screensaver"]["widgets"][0]["props"]["draw"] =
        json!([{"op":"text","text":"=data.gh.type"}]);
    assert!(assess(&b, &a).is_ok());
    a["surfaces"]["screensaver"]["widgets"][0]["props"]["data"]["gh"]["url"] =
        json!("https://api.github.com/users/another/events");
    assert!(assess(&b, &a).is_err());
}

#[test]
fn mcp_arguments_cannot_grant_or_expand_visual_authority() {
    assert!(
        tvadb::agent::operation(
            "apply_design",
            json!({"plan_id":"123-456","owner_enabled":true})
        )
        .is_err()
    );
    assert!(tvadb::agent::operation("enable_visual_mode", json!({"enabled":true})).is_err());
}

#[test]
fn existing_app_grid_layout_is_visual_but_app_bindings_are_not() {
    let mut b = doc();
    b["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(json!({"id":"apps","type":"applist","props":{"spacing":18,"pinned":["com.example.app"]}}));
    let mut a = b.clone();
    a["surfaces"]["home"]["widgets"][1]["props"]["spacing"] = json!(24);
    assert!(assess(&b, &a).is_ok());
    a["surfaces"]["home"]["widgets"][1]["props"]["pinned"] = json!(["com.other.app"]);
    assert!(assess(&b, &a).is_err());
    let mut a = b.clone();
    a["surfaces"]["home"]["widgets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"extra-apps","type":"applist","props":{"spacing":24}}));
    assert!(assess(&b, &a).is_err());
}

#[test]
fn app_card_decorations_are_pure_visual_for_applist_and_dock() {
    let mut before = doc();
    before["surfaces"]["home"]["widgets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"apps","type":"applist","props":{"pinned":["com.example.app"],"showIndexBadge":true}}));
    before["surfaces"]["home"]["widgets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"dock","type":"dock","props":{"apps":["com.example.app"],"showIndexBadge":true}}));
    let mut after = before.clone();
    for (index, decorations) in [
        (1, json!({"showIcon":false,"showTitle":false,"titleSize":28,"titleOffsetY":-4,"footerRuleInset":24,"footerRuleThickness":2.5,"footerRuleColor":"accent","footerRuleOpacity":0.5,"sideShade":false,"sideShadeOpacity":0.4,"sideShadeExtent":0.7,"reflection":false,"rimOpacity":0.5,"watermarkAngle":-8,"hexSize":0.1,"artHeight":0.4,"titleShadowOpacity":0.2})),
        (2, json!({"showIndexBadge":false,"footerRuleInset":-1,"sideShade":true,"sideShadeOpacity":1.0,"sideShadeExtent":1.0,"art":false,"watermark":false,"hexOrnament":false})),
    ] {
        for (name, value) in decorations.as_object().unwrap() {
            after["surfaces"]["home"]["widgets"][index]["props"][name] = value.clone();
        }
    }
    assert!(assess(&before, &after).is_ok(), "{:?}", assess(&before, &after));
    after["surfaces"]["home"]["widgets"][1]["props"]["pinned"] = json!(["com.other.app"]);
    assert!(assess(&before, &after).is_err());
}

#[test] fn explicit_noninteractive_canvas_is_allowed_but_actions_are_not() {
 let b=doc(); let mut a=b.clone();
 let widgets=a["surfaces"]["home"]["widgets"].as_array_mut().unwrap();
 widgets.push(json!({"id":"decoration","type":"canvas","focusable":false,"visible":true,"rect":{"x":0,"y":0,"w":40,"h":40},"props":{"fps":0,"draw":[{"op":"circle","r":4}]}}));
 assert!(assess(&b,&a).is_ok());
 a["surfaces"]["home"]["widgets"][1]["focusable"]=json!(true);assert!(assess(&b,&a).unwrap_err().contains("focusable"));
 a["surfaces"]["home"]["widgets"][1]["focusable"]=json!(false);a["surfaces"]["home"]["widgets"][1]["action"]=json!("launch");assert!(assess(&b,&a).unwrap_err().contains("action"));
}

#[test]
fn bundled_moon_and_decorative_visibility_are_visual_but_unknown_art_is_not() {
    let mut before = doc();
    before["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(json!({"id":"moon","type":"moon","props":{"style":"disc"}}));
    before["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(json!({"id":"moon-craters","type":"canvas","focusable":false,"visible":true,"props":{"draw":[{"op":"circle","cx":2,"cy":2,"r":1}]}}));
    let mut after=before.clone();
    after["surfaces"]["home"]["widgets"][1]["props"]["artwork"]=json!("nasa_nearside");
    after["surfaces"]["home"]["widgets"][2]["visible"]=json!(false);
    assert!(assess(&before,&after).is_ok(), "{:?}", assess(&before,&after));
    after["surfaces"]["home"]["widgets"][1]["props"]["artwork"]=json!("nasa_hourly");
    assert!(assess(&before,&after).is_ok(), "bounded NASA artwork should use the owner-enabled scope");
    after["surfaces"]["home"]["widgets"][1]["props"]["artwork"]=json!("future_untrusted");
    assert!(assess(&before,&after).is_err());
    after["surfaces"]["home"]["widgets"][1]["props"]["artwork"]=json!("https://example.com/moon.png");
    assert!(assess(&before,&after).is_err());
    after["surfaces"]["home"]["widgets"][1]["props"]["artwork"]=json!("nasa_nearside");
    after["surfaces"]["home"]["widgets"][2]["action"]=json!("launch");
    assert!(assess(&before,&after).is_err());
}

#[test]
fn nasa_hourly_is_valid_and_requires_launcher_22() {
    let mut d = doc();
    d["surfaces"]["screensaver"]["widgets"].as_array_mut().unwrap().push(json!({"id":"moon","type":"moon","props":{"artwork":"nasa_hourly"}}));
    assert!(tvadb::design::validate_lunar_artwork(&d).is_ok());
    assert!(tvadb::design::uses_nasa_hourly(&d));
    assert_eq!(tvadb::design::NASA_HOURLY_VERSION, 22);
}

#[test]
fn existing_hardware_chart_options_are_visual_but_the_source_stays_opted_in() {
    let mut before = doc();
    before["surfaces"]["screensaver"]["widgets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"stats","type":"hardware","rect":{"x":0,"y":0,"w":450,"h":104},"props":{"metrics":["cpu_temp","gpu_temp","cpu_util","gpu_util","ram_usage"],"chartStyle":"filled","refreshSeconds":1}}));
    let mut after = before.clone();
    {
        let props = after["surfaces"]["screensaver"]["widgets"][1]["props"].as_object_mut().unwrap();
        props.insert("chartStyle".into(), json!("bars"));
        props.insert("grouping".into(), json!("metrics"));
        props.insert("temperatureScale".into(), json!("narrow"));
        props.insert("showGrid".into(), json!(false));
        props.insert("animationMs".into(), json!(0));
        props.insert("refreshSeconds".into(), json!(2));
        props.insert("historySeconds".into(), json!(120));
        props.insert("metrics".into(), json!(["cpu_util", "ram_usage"]));
    }
    assert!(assess(&before, &after).is_ok(), "{:?}", assess(&before, &after));
    after["surfaces"]["screensaver"]["widgets"][1]["props"]["unexpected"] = json!(true);
    assert!(assess(&before, &after).is_err());
}

#[test]
fn network_radar_needs_review_and_launcher_23() {
    let before = doc();
    let mut after = before.clone();
    after["surfaces"]["home"]["widgets"].as_array_mut().unwrap().push(json!({"id":"radar","type":"radar","rect":{"x":0,"y":0,"w":400,"h":300},"props":{"mode":"reflectivity"}}));
    assert!(tvadb::design::uses_radar(&after));
    assert_eq!(tvadb::design::RADAR_VERSION, 23);
    assert!(assess(&before, &after).is_err());
}
