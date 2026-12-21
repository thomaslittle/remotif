//! In-place edits of a design document for `preview_edit_design`: set a value, or scale or shift a
//! number relative to its current value (`multiply: 2` doubles a tile gap, `add: -6` tightens it),
//! addressed by widget id + field or by a JSON pointer. The result goes through the same
//! validation, preview and native confirmation as a full `preview_design` document.
use serde_json::{Value, json};

pub const MAX_EDITS: usize = 32;

/// Widget members that are not props; any other first segment of `field` is under `props`.
const MEMBERS: [&str; 11] = ["id", "type", "rect", "z", "visible", "style", "motion", "transform", "detail", "card", "props"];

fn pointer_of(segments: &[&str]) -> String {
    segments
        .iter()
        .map(|s| format!("/{}", s.replace('~', "~0").replace('/', "~1")))
        .collect()
}

/// Spec default for a widget prop (so `multiply` works on a prop the document leaves implicit).
fn spec_default(kind: &str, prop: &str) -> Option<(Value, bool)> {
    let specs = crate::design::widget_specs_raw();
    let spec = specs.iter().find(|(name, _)| *name == kind)?;
    let spec: Value = serde_json::from_str(spec.1).ok()?;
    let prop = spec["properties"].as_array()?.iter().find(|p| p["name"] == prop)?;
    Some((prop["default"].clone(), prop["kind"] == "int"))
}

/// Keep small changes exact, but never echo whole widget arrays/programs twice into a 64KiB reply.
fn reported_value(value: Value) -> Value {
    let bytes=serde_json::to_vec(&value).map(|v|v.len()).unwrap_or(usize::MAX);
    if bytes<=256 {return value;}
    let kind=match &value {Value::Array(_)=>"array",Value::Object(_)=>"object",Value::String(_)=>"string",_=>"value"};
    let mut out=json!({"summary_only":true,"type":kind,"json_bytes":bytes});
    match &value {
        Value::Array(items)=>out["items"]=json!(items.len()),
        Value::Object(items)=>out["members"]=json!(items.len()),
        Value::String(text)=>out["characters"]=json!(text.chars().count()),
        _=>{}
    }
    out
}

/// Apply edits exactly; the returned report summarizes large before/after values only.

pub fn apply(document: &mut Value, edits: &[Value]) -> Result<Vec<Value>, String> {
    if edits.is_empty() || edits.len() > MAX_EDITS {
        return Err(format!("Pass 1 to {MAX_EDITS} edits."));
    }
    let mut out = Vec::new();
    for (i, edit) in edits.iter().enumerate() {
        let e = edit.as_object().ok_or(format!("edits[{i}] must be an object."))?;
        for key in e.keys() {
            if !["widget", "surface", "field", "path", "set", "multiply", "add"].contains(&key.as_str()) {
                return Err(format!("edits[{i}]: unknown key {key}."));
            }
        }
        let ops = ["set", "multiply", "add"].iter().filter(|k| e.contains_key(**k)).count();
        if ops != 1 {
            return Err(format!("edits[{i}]: pass exactly one of set, multiply or add."));
        }
        let (pointer, label, int_default) = match (e.get("widget"), e.get("path")) {
            (Some(Value::String(id)), None) => {
                let field = e.get("field").and_then(Value::as_str).filter(|f| !f.is_empty())
                    .ok_or(format!("edits[{i}]: a widget edit needs field, e.g. \"spacing\" or \"rect.x\"."))?;
                let surface = e.get("surface").and_then(Value::as_str).unwrap_or("home");
                let widgets = document["surfaces"][surface]["widgets"].as_array()
                    .ok_or(format!("edits[{i}]: the design has no surfaces.{surface}.widgets."))?;
                let index = widgets.iter().position(|w| w["id"] == id.as_str())
                    .ok_or(format!("edits[{i}]: no widget \"{id}\" on {surface}."))?;
                let kind = widgets[index]["type"].as_str().unwrap_or("").to_owned();
                let mut segments: Vec<&str> = field.split('.').collect();
                if !MEMBERS.contains(&segments[0]) {
                    segments.insert(0, "props");
                }
                let default = (segments.len() == 2 && segments[0] == "props")
                    .then(|| spec_default(&kind, segments[1]))
                    .flatten();
                let mut full = vec!["surfaces", surface, "widgets"];
                let index_text = index.to_string();
                full.push(&index_text);
                full.extend(segments.iter().copied());
                (pointer_of(&full), format!("{surface}.{id}.{}", segments.join(".")), default)
            }
            (None, Some(Value::String(path))) if path.starts_with('/') => (path.clone(), path.clone(), None),
            _ => return Err(format!("edits[{i}]: address it with widget (an id) + field, or path (a JSON pointer such as /focus/rest).")),
        };
        let before = document.pointer(&pointer).cloned()
            .or_else(|| int_default.as_ref().map(|(v, _)| v.clone()));
        let int = int_default.as_ref().is_some_and(|(_, int)| *int)
            || before.as_ref().is_some_and(|v| v.is_i64() || v.is_u64());
        let after = if let Some(value) = e.get("set") {
            value.clone()
        } else {
            let current = before.as_ref().and_then(Value::as_f64)
                .ok_or(format!("edits[{i}]: {label} is not a number, so it cannot be scaled; use set."))?;
            let next = match (e.get("multiply"), e.get("add")) {
                (Some(m), None) => current * m.as_f64().filter(|m| m.is_finite()).ok_or(format!("edits[{i}]: multiply needs a number."))?,
                (None, Some(a)) => current + a.as_f64().filter(|a| a.is_finite()).ok_or(format!("edits[{i}]: add needs a number."))?,
                _ => unreachable!(),
            };
            if int { json!(next.round() as i64) } else { json!((next * 1000.0).round() / 1000.0) }
        };
        set_pointer(document, &pointer, after.clone())
            .map_err(|err| format!("edits[{i}]: {label}: {err}"))?;
        out.push(json!({"target": label, "before": before.map(reported_value), "after": reported_value(after)}));
    }
    Ok(out)
}

/// Set a JSON pointer, creating missing object members along the way.
fn set_pointer(document: &mut Value, pointer: &str, value: Value) -> Result<(), String> {
    let mut node = document;
    let parts: Vec<String> = pointer[1..].split('/').map(|s| s.replace("~1", "/").replace("~0", "~")).collect();
    for (n, part) in parts.iter().enumerate() {
        let last = n + 1 == parts.len();
        node = match node {
            Value::Object(map) => {
                if last {
                    map.insert(part.clone(), value);
                    return Ok(());
                }
                map.entry(part.clone()).or_insert_with(|| json!({}))
            }
            Value::Array(list) => {
                if last && part == "-" {list.push(value);return Ok(());}
                let index: usize = part.parse().map_err(|_| format!("{part} is not an array index"))?;
                let slot = list.get_mut(index).ok_or(format!("index {index} is out of range"))?;
                if last {
                    *slot = value;
                    return Ok(());
                }
                slot
            }
            _ => return Err(format!("{part} is inside a value that is not an object")),
        };
    }
    Err("empty path".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Value {
        json!({"schemaVersion":1,"focus":{"initial":"apps"},"surfaces":{"home":{"widgets":[
            {"id":"apps","type":"applist","props":{"spacing":18}},
            {"id":"hi","type":"greeting","props":{}}]}}})
    }

    #[test]
    fn large_widget_replacement_reports_counts_without_echoing_both_documents() {
        let widgets = (0..25).map(|i|json!({"id":format!("w{i}"),"type":"text","props":{"text":"x".repeat(1500)}})).collect::<Vec<_>>();
        let mut d=json!({"surfaces":{"home":{"widgets":widgets}}});
        let edits=vec![json!({"path":"/surfaces/home/widgets","set":d["surfaces"]["home"]["widgets"].clone()})];
        let report=apply(&mut d,&edits).unwrap();
        assert!(serde_json::to_vec(&report).unwrap().len()<2048,"large before+after arrays must not poison the bounded MCP result");
        assert_eq!(report[0]["before"]["summary_only"],true);
        assert_eq!(report[0]["after"]["items"],25);
        assert_eq!(d["surfaces"]["home"]["widgets"].as_array().unwrap().len(),25);
    }

    #[test]
    fn standard_append_sets_one_widget_without_replacing_its_siblings() {
        let mut d=doc();let before=d["surfaces"]["home"]["widgets"].clone();
        let report=apply(&mut d,&[json!({"path":"/surfaces/home/widgets/-","set":{"id":"extra","type":"text","props":{"text":"QA"}}})]).unwrap();
        assert_eq!(d["surfaces"]["home"]["widgets"].as_array().unwrap().len(),3);
        assert_eq!(d["surfaces"]["home"]["widgets"][0],before[0]);
        assert_eq!(d["surfaces"]["home"]["widgets"][1],before[1]);
        assert_eq!(d["surfaces"]["home"]["widgets"][2]["id"],"extra");
        assert!(report[0]["before"].is_null());
        assert!(apply(&mut d,&[json!({"path":"/surfaces/home/widgets/9","set":{}})]).is_err());
    }

    #[test]
    fn scales_sets_and_reports() {
        let mut d = doc();
        let r = apply(&mut d, &[json!({"widget":"apps","field":"spacing","multiply":2})]).unwrap();
        assert_eq!(r[0], json!({"target":"home.apps.props.spacing","before":18,"after":36}));
        apply(&mut d, &[json!({"widget":"apps","field":"spacing","multiply":0.5}), json!({"widget":"apps","field":"spacing","add":-3})]).unwrap();
        assert_eq!(d["surfaces"]["home"]["widgets"][0]["props"]["spacing"], 15);
        apply(&mut d, &[json!({"widget":"apps","field":"endPadding","add":40})]).unwrap();
        assert_eq!(d["surfaces"]["home"]["widgets"][0]["props"]["endPadding"], 40);
        apply(&mut d, &[json!({"widget":"hi","field":"name","set":"Thomas"}), json!({"path":"/focus/rest","set":true}),
            json!({"path":"/theme/motion/focus/glowSize","set":1.5})]).unwrap();
        assert_eq!(d["surfaces"]["home"]["widgets"][1]["props"]["name"], "Thomas");
        assert_eq!(d["focus"]["rest"], true);
        assert_eq!(d["theme"]["motion"]["focus"]["glowSize"], 1.5);
    }

    #[test]
    fn edits_detail_windows_and_card_members() {
        let mut d = doc();
        apply(&mut d, &[json!({"path":"/detail/transition/camera/dolly","set":0.14}),
            json!({"widget":"hi","field":"card.outline","set":[[0,0],[10,0],[10,10]]}),
            json!({"widget":"hi","field":"detail.sections","set":["now"]})]).unwrap();
        assert_eq!(d["detail"]["transition"]["camera"]["dolly"], 0.14);
        assert_eq!(d["surfaces"]["home"]["widgets"][1]["card"]["outline"][1], json!([10, 0]));
        assert_eq!(d["surfaces"]["home"]["widgets"][1]["detail"]["sections"], json!(["now"]));
    }

    #[test]
    fn refuses_bad_edits() {
        let mut d = doc();
        assert!(apply(&mut d, &[json!({"widget":"nope","field":"spacing","set":1})]).is_err());
        assert!(apply(&mut d, &[json!({"widget":"hi","field":"morning","multiply":2})]).is_err());
        assert!(apply(&mut d, &[json!({"widget":"apps","field":"spacing","set":1,"add":2})]).is_err());
        assert!(apply(&mut d, &[json!({"path":"focus","set":1})]).is_err());
        assert!(apply(&mut d, &[]).is_err());
    }
}
