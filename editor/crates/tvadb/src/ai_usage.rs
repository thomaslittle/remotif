use serde_json::{Value, json};
pub const SOURCE: &str = "local_ai_usage";
pub const SETTING: &str = "remotif_ai_usage";
pub const MIN_VERSION: u64 = 15;
pub fn enabled(document: &Value) -> bool {
    ["home", "screensaver"].iter().any(|surface| {
        document["surfaces"][surface]["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|widget| {
                widget["type"] == "canvas"
                    && widget["props"]["data"].as_object().is_some_and(|data| {
                        data.values().any(|spec| {
                            spec.as_object().is_some_and(|o| {
                                o.len() == 1 && o.get("source").is_some_and(|s| s == SOURCE)
                            })
                        })
                    })
            })
    })
}

/// Meridian's allowance panels: the same slant, title tabs, fonts and colour tokens as its cards.
/// The data source stays reusable; authors can adapt this suggested node to another design.
pub fn widget() -> Value {
    let mut vars = serde_json::Map::new();
    let mut draw = Vec::new();
    for (base, height, name, mark) in [
        (
            0.0,
            140.0,
            "CODEX",
            include_str!("../../../../schema/brand-marks/openai-canvas.json"),
        ),
        (
            164.0,
            222.0,
            "CLAUDE",
            include_str!("../../../../schema/brand-marks/claude-canvas.json"),
        ),
    ] {
        let shift = height * 0.16;
        draw.push(json!({"op":"path","fill":{"linear":[0,base,0,base+height],"stops":[[0,"#111A24E6"],[1,"#070B10F2"]]},"do":[
            {"op":"M","x":0,"y":base+2.0},{"op":"L","x":620,"y":base+2.0},{"op":"L","x":620.0+shift,"y":base+height-2.0},{"op":"L","x":shift,"y":base+height-2.0},{"op":"Z"}]}));
        draw.push(json!({"op":"line","x1":1,"y1":base+3.0,"x2":620,"y2":base+3.0,"stroke":"mint","sw":2,"alpha":0.6}));
        draw.push(json!({"op":"path","fill":"ivory","do":[{"op":"M","x":20,"y":base+12.0},{"op":"L","x":180,"y":base+12.0},{"op":"L","x":186,"y":base+38.0},{"op":"L","x":26,"y":base+38.0},{"op":"Z"}]}));
        let segments: Value =
            serde_json::from_str(mark).expect("bundled provider mark is valid canvas segments");
        draw.push(json!({"op":"group","tx":33,"ty":base+14.5,"sx":0.875,"sy":0.875,"do":[{"op":"path","fill":"ink","do":segments}]}));
        draw.push(json!({"op":"text","text":name,"x":64,"y":base+32.0,"size":19,"font":"cap","fill":"ink"}));
    }
    // This setup reports Codex weekly only. Unsupported periods are not advertised as rows.
    for (i, (provider, key, label, y)) in [
        ("codex", "weekly", "WEEKLY", 76),
        ("claude_code", "session", "5 HOURS", 240),
        ("claude_code", "weekly", "WEEKLY", 320),
    ]
    .iter()
    .enumerate()
    {
        let v = format!("u{i}");
        let known = format!("k{i}");
        let stale = format!("s{i}");
        vars.insert(v.clone(), json!(format!("=data.usage.{provider}.{key}")));
        vars.insert(
            known.clone(),
            json!(format!("=has({v}.usedPercent) && has({v}.observedAt)")),
        );
        vars.insert(stale.clone(),json!(format!("={v}.state!='fresh' || now-{v}.observedAt>600 || now-data.usage.fetchedAt>600 || (has({v}.resetsAt) && now>={v}.resetsAt) || (has({v}.expiresAt) && now>={v}.expiresAt)")));
        draw.push(
            json!({"op":"text","text":label,"x":35,"y":y,"size":20,"font":"cap","fill":"muted"}),
        );
        draw.push(json!({"op":"text","text":format!("={known}?(fmt({v}.usedPercent,1)+'% USED / '+fmt({v}.remainingPercent,1)+'% LEFT'):'UNAVAILABLE'"),"x":597,"y":y,"size":26,"font":"hud","align":"end","fill":"text","maxw":425}));
        draw.push(json!({"op":"path","fill":"ivory","alpha":0.08,"do":[{"op":"M","x":35,"y":y+12},{"op":"L","x":595,"y":y+12},{"op":"L","x":596,"y":y+18},{"op":"L","x":36,"y":y+18},{"op":"Z"}]}));
        draw.push(json!({"op":"if","when":known,"do":[{"op":"path","fill":{"linear":[35,0,595,0],"stops":[[0,format!("={stale}?'muted':'#7FE8C8'")],[1,format!("={stale}?'muted':'#E3C690'")]]},"do":[{"op":"M","x":35,"y":y+12},{"op":"L","x":format!("=35+560*clamp({v}.usedPercent/100,0,1)"),"y":y+12},{"op":"L","x":format!("=36+560*clamp({v}.usedPercent/100,0,1)"),"y":y+18},{"op":"L","x":36,"y":y+18},{"op":"Z"}]}]}));
        draw.push(json!({"op":"text","text":format!("={known}?(has({v}.resetsAt)?('RESETS '+upper(clock(clockFormat=='12h'?'EEE h:mm a':'EEE HH:mm',{v}.resetsAt))):'RESET UNAVAILABLE'):''"),"x":40,"y":y+40,"size":18,"font":"cap","fill":"muted","maxw":440}));
        draw.push(json!({"op":"text","text":format!("={known} && {stale}?'STALE':''"),"x":600,"y":y+40,"size":18,"font":"cap","fill":"muted","align":"end"}));
    }
    json!({"id":"ai-usage","type":"canvas","rect":{"x":1120,"y":136,"w":680,"h":390},"z":15,
        "props":{"fps":0,"data":{"usage":{"source":SOURCE}},"vars":vars,"draw":draw}})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_meter_matches_the_shared_java_render_fixture() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../schema/fixtures/canvas/ai-usage-widget.json"
        ))
        .unwrap();
        assert_eq!(serde_json::from_str::<Value>(&widget().to_string()).unwrap(),fixture);
    }
    #[test]
    fn meridian_view_is_weekly_only_for_codex_without_footer_clutter() {
        let value = widget();
        let text = value.to_string();
        assert!(
            !text.contains("codex.session"),
            "Codex has only weekly allowance in this setup"
        );
        assert!(!text.contains("PRIMARY CONNECTIONS"));
        assert!(!text.contains("Observed "));
        assert!(!text.contains("AI ALLOWANCE"));
        assert!(text.contains("data.usage.claude_code.session"));
        assert!(text.contains("data.usage.claude_code.weekly"));
    }
    #[test]
    fn suggested_meter_is_a_valid_canvas() {
        assert!(
            crate::canvas::validate(&widget()["props"]).is_empty(),
            "{:?}",
            crate::canvas::validate(&widget()["props"])
        );
    }
    #[test]
    fn only_a_native_canvas_source_in_a_surface_opts_in() {
        assert!(enabled(
            &json!({"surfaces":{"screensaver":{"widgets":[{"type":"canvas","props":{"data":{"u":{"source":SOURCE}}}}]}}})
        ));
        assert!(!enabled(&json!({"note":{"source":SOURCE}})));
        assert!(!enabled(
            &json!({"surfaces":{"home":{"widgets":[{"type":"text","props":{"data":{"u":{"source":SOURCE}}}}]}}})
        ));
        assert!(!enabled(
            &json!({"surfaces":{"home":{"widgets":[{"type":"canvas","props":{"data":{"u":{"source":SOURCE,"url":"https://example.com"}}}}]}}})
        ));
    }
}
