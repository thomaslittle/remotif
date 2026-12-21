//! Validation of `canvas` widgets (docs/designs.md "Canvas widgets"), mirroring the launcher's
//! `Expr` and `CanvasProgram` (Java, `launcher/core/.../canvas`). The desktop and MCP run it in
//! `preview_design`, so a widget with a typo, an unknown function or a wrong field is reported before the
//! person is asked to confirm, with the path of the offending field. The function table is
//! `schema/canvas/functions.json`; `schema/fixtures/canvas/expressions.json` is run by both languages.
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde_json::Value;

pub const FUNCTIONS_JSON: &str = include_str!("../../../../schema/canvas/functions.json");
/// Names every expression can read besides `vars` and loop variables; sources are `data.<id>`.
pub const GLOBALS: [&str; 25] = [
    "w", "h", "t", "dt", "frame", "pi", "tau", "now", "hour", "minute", "second", "ms", "day", "month",
    "year", "weekday", "doy", "dayProgress", "yearProgress", "data", "dataMeta", "audio", "true", "false", "clockFormat",
];
const MAX_OPS: usize = 600;
const MAX_DEPTH: usize = 8;
const MAX_DATA: usize = 6;
const MAX_LENGTH: usize = 2000;
const MAX_EXPR_DEPTH: usize = 48;

fn functions() -> &'static HashMap<String, (usize, usize)> {
    static TABLE: OnceLock<HashMap<String, (usize, usize)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let v: Value = serde_json::from_str(FUNCTIONS_JSON).expect("schema/canvas/functions.json");
        v["functions"]
            .as_array()
            .expect("functions array")
            .iter()
            .map(|f| {
                (
                    f["name"].as_str().unwrap().to_owned(),
                    (f["min"].as_u64().unwrap() as usize, f["max"].as_u64().unwrap() as usize),
                )
            })
            .collect()
    })
}

/// The functions with their signature and one-line doc, for the agent reference.
pub fn function_reference() -> Value {
    let v: Value = serde_json::from_str(FUNCTIONS_JSON).expect("schema/canvas/functions.json");
    Value::Array(
        v["functions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| serde_json::json!(format!("{}: {}", f["signature"].as_str().unwrap(), f["doc"].as_str().unwrap())))
            .collect(),
    )
}

// ---- expressions ----------------------------------------------------------------------------------

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    names: Vec<String>,
}

type R<T> = Result<T, (String, usize)>;

/// Parses `source` and returns the identifiers it reads, or the error and its offset.
pub fn parse_expr(source: &str) -> R<Vec<String>> {
    if source.len() > MAX_LENGTH {
        return Err((format!("expression longer than {MAX_LENGTH} characters"), 0));
    }
    let mut p = Parser { src: source.as_bytes(), pos: 0, names: Vec::new() };
    p.expression(0)?;
    p.skip();
    if p.pos < p.src.len() {
        return Err((format!("unexpected '{}'", p.src[p.pos] as char), p.pos));
    }
    Ok(p.names)
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }
    fn eat(&mut self, token: &str) -> bool {
        self.skip();
        if self.src[self.pos..].starts_with(token.as_bytes()) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }
    fn expression(&mut self, depth: usize) -> R<()> {
        if depth > MAX_EXPR_DEPTH {
            return Err(("expression nested too deeply".into(), self.pos));
        }
        self.or(depth)?;
        if self.eat("?") {
            self.expression(depth + 1)?;
            if !self.eat(":") {
                return Err(("expected ':' in conditional".into(), self.pos));
            }
            self.expression(depth + 1)?;
        }
        Ok(())
    }
    fn or(&mut self, d: usize) -> R<()> {
        self.and(d)?;
        while self.eat("||") {
            self.and(d)?;
        }
        Ok(())
    }
    fn and(&mut self, d: usize) -> R<()> {
        self.comparison(d)?;
        while self.eat("&&") {
            self.comparison(d)?;
        }
        Ok(())
    }
    fn comparison(&mut self, d: usize) -> R<()> {
        self.additive(d)?;
        self.skip();
        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if self.src[self.pos..].starts_with(op.as_bytes()) {
                self.pos += op.len();
                return self.additive(d);
            }
        }
        Ok(())
    }
    fn additive(&mut self, d: usize) -> R<()> {
        self.multiplicative(d)?;
        loop {
            self.skip();
            if self.pos < self.src.len() && (self.src[self.pos] == b'+' || self.src[self.pos] == b'-') {
                self.pos += 1;
                self.multiplicative(d)?;
            } else {
                return Ok(());
            }
        }
    }
    fn multiplicative(&mut self, d: usize) -> R<()> {
        self.unary(d)?;
        loop {
            self.skip();
            if self.pos < self.src.len() && b"*/%".contains(&self.src[self.pos]) {
                self.pos += 1;
                self.unary(d)?;
            } else {
                return Ok(());
            }
        }
    }
    fn unary(&mut self, d: usize) -> R<()> {
        if d > MAX_EXPR_DEPTH {
            return Err(("expression nested too deeply".into(), self.pos));
        }
        self.skip();
        if self.pos < self.src.len() && (self.src[self.pos] == b'-' || self.src[self.pos] == b'!') {
            self.pos += 1;
            return self.unary(d + 1);
        }
        self.postfix(d)
    }
    fn postfix(&mut self, d: usize) -> R<()> {
        self.primary(d)?;
        loop {
            self.skip();
            if self.pos >= self.src.len() {
                return Ok(());
            }
            let c = self.src[self.pos];
            if c == b'.' && self.pos + 1 < self.src.len() && is_start(self.src[self.pos + 1]) {
                self.pos += 1;
                self.ident();
            } else if c == b'[' {
                self.pos += 1;
                self.expression(d + 1)?;
                if !self.eat("]") {
                    return Err(("expected ']'".into(), self.pos));
                }
            } else {
                return Ok(());
            }
        }
    }
    fn primary(&mut self, d: usize) -> R<()> {
        self.skip();
        if self.pos >= self.src.len() {
            return Err(("expression ends early".into(), self.pos));
        }
        let c = self.src[self.pos];
        if c == b'(' {
            self.pos += 1;
            self.expression(d + 1)?;
            if !self.eat(")") {
                return Err(("expected ')'".into(), self.pos));
            }
            return Ok(());
        }
        if c.is_ascii_digit() || (c == b'.' && self.pos + 1 < self.src.len() && self.src[self.pos + 1].is_ascii_digit()) {
            return self.number();
        }
        if c == b'\'' || c == b'"' {
            return self.string(c);
        }
        if is_start(c) {
            let start = self.pos;
            let name = self.ident();
            if matches!(name.as_str(), "true" | "false" | "null") {
                return Ok(());
            }
            self.skip();
            if self.pos < self.src.len() && self.src[self.pos] == b'(' {
                self.pos += 1;
                let mut count = 0;
                self.skip();
                if !self.eat(")") {
                    loop {
                        self.expression(d + 1)?;
                        count += 1;
                        if !self.eat(",") {
                            break;
                        }
                    }
                    if !self.eat(")") {
                        return Err(("expected ')' after arguments".into(), self.pos));
                    }
                }
                let Some(&(min, max)) = functions().get(&name) else {
                    return Err((format!("unknown function {name}"), start));
                };
                if count < min || count > max {
                    let takes = if min == max { min.to_string() } else { format!("{min} to {max}") };
                    return Err((format!("{name} takes {takes} arguments, got {count}"), start));
                }
                return Ok(());
            }
            if !self.names.contains(&name) {
                self.names.push(name);
            }
            return Ok(());
        }
        Err((format!("unexpected '{}'", c as char), self.pos))
    }
    fn number(&mut self) -> R<()> {
        let start = self.pos;
        while self.pos < self.src.len() && (self.src[self.pos].is_ascii_digit() || self.src[self.pos] == b'.') {
            self.pos += 1;
        }
        if self.pos < self.src.len() && (self.src[self.pos] == b'e' || self.src[self.pos] == b'E') {
            let save = self.pos;
            self.pos += 1;
            if self.pos < self.src.len() && (self.src[self.pos] == b'+' || self.src[self.pos] == b'-') {
                self.pos += 1;
            }
            if self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
                while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
                    self.pos += 1;
                }
            } else {
                self.pos = save;
            }
        }
        std::str::from_utf8(&self.src[start..self.pos])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .map(|_| ())
            .ok_or(("bad number".into(), start))
    }
    fn string(&mut self, quote: u8) -> R<()> {
        let start = self.pos;
        self.pos += 1;
        while self.pos < self.src.len() && self.src[self.pos] != quote {
            if self.src[self.pos] == b'\\' {
                self.pos += 1;
            }
            self.pos += 1;
        }
        if self.pos >= self.src.len() {
            return Err(("unterminated string".into(), start));
        }
        self.pos += 1;
        Ok(())
    }
    fn ident(&mut self) -> String {
        let start = self.pos;
        while self.pos < self.src.len() && (self.src[self.pos].is_ascii_alphanumeric() || self.src[self.pos] == b'_') {
            self.pos += 1;
        }
        String::from_utf8_lossy(&self.src[start..self.pos]).into_owned()
    }
}

fn is_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

// ---- programs -------------------------------------------------------------------------------------

const NUMERIC: [&str; 22] = [
    "x", "y", "w", "h", "r", "cx", "cy", "x1", "y1", "x2", "y2", "from", "to", "sw", "alpha", "blur", "size",
    "maxw", "tx", "ty", "rot", "n",
];
const NUMERIC_MORE: [&str; 4] = ["sx", "sy", "px", "py"];
const LITERAL: [&str; 9] = ["font", "align", "baseline", "cap", "text", "as", "src", "fit", "clipKind"];
const PATH_SEGMENTS: [&str; 8] = ["M", "L", "Q", "C", "Z", "repeat", "if", "let"];

fn allowed(kind: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match kind {
        "rect" => (&["x", "y", "w", "h", "r", "sw", "alpha", "blur", "fill", "stroke"], &["x", "y", "w", "h"]),
        "oval" => (&["x", "y", "w", "h", "sw", "alpha", "blur", "fill", "stroke"], &["x", "y", "w", "h"]),
        "circle" => (&["cx", "cy", "r", "sw", "alpha", "blur", "fill", "stroke"], &["cx", "cy", "r"]),
        "arc" => (&["cx", "cy", "r", "from", "to", "sw", "cap", "alpha", "blur", "fill", "stroke"], &["cx", "cy", "r", "from", "to"]),
        "line" => (&["x1", "y1", "x2", "y2", "sw", "cap", "alpha", "blur", "stroke"], &["x1", "y1", "x2", "y2"]),
        "path" => (&["sw", "alpha", "blur", "fill", "stroke", "do"], &[]),
        "text" => (&["text", "x", "y", "size", "font", "align", "baseline", "maxw", "alpha", "blur", "fill"], &["text", "x", "y"]),
        "image" => (&["src", "x", "y", "w", "h", "alpha", "fit"], &["src", "x", "y", "w", "h"]),
        "group" => (&["tx", "ty", "rot", "sx", "sy", "px", "py", "alpha", "clip", "clipKind", "do"], &["do"]),
        "repeat" => (&["n", "as", "do"], &["n", "do"]),
        "if" => (&["when", "do", "else"], &["when", "do"]),
        "let" => (&["name", "value"], &["name", "value"]),
        "M" | "L" => (&["x", "y"], &["x", "y"]),
        "Q" => (&["x1", "y1", "x", "y"], &["x1", "y1", "x", "y"]),
        "C" => (&["x1", "y1", "x2", "y2", "x", "y"], &["x1", "y1", "x2", "y2", "x", "y"]),
        "Z" => (&[], &[]),
        _ => return None,
    })
}

const KINDS: [&str; 18] = [
    "rect", "oval", "circle", "arc", "line", "path", "text", "image", "group", "repeat", "if", "let", "M", "L", "Q", "C", "Z", "",
];

fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_alphabetic() || c == '_' => {}
        _ => return false,
    }
    s.chars().skip(1).all(|c| c.is_alphanumeric() || c == '_') && !GLOBALS.contains(&s) && s != "null"
}

struct Ctx {
    errors: Vec<String>,
    ops: usize,
    clock_format: bool,
    feed_metadata: bool,
    artwork_sources: HashSet<String>,
}

/// Every problem in a canvas widget's `props`, as `path: message`; empty when it is valid.
fn inspect(props: &Value) -> Ctx {
    let mut c = Ctx { errors: Vec::new(), ops: 0, clock_format: false, feed_metadata: false, artwork_sources: HashSet::new() };
    let mut scope: HashSet<String> = GLOBALS.iter().map(|s| (*s).to_owned()).collect();
    match props.get("data") {
        Some(Value::Object(map)) => {
            for (id, spec) in map {
                // A source is read as `data.<id>`, never as a bare name.
                c.data(id, spec, map.len());
            }
        }
        Some(_) => c.errors.push("data: must be an object of id -> {url, every} or {value}".into()),
        None => {}
    }
    match props.get("vars") {
        Some(Value::Object(map)) => {
            for (name, v) in map {
                let path = format!("vars.{name}");
                if !valid_name(name) {
                    c.errors.push(format!("{path}: not a valid name"));
                }
                c.value(v, &path, true, false, &scope);
                scope.insert(name.clone());
            }
        }
        Some(_) => c.errors.push("vars: must be an object of name -> value".into()),
        None => {}
    }
    match props.get("draw") {
        Some(Value::Array(ops)) => c.ops(ops, "draw", &scope, 0, false),
        _ => c.errors.push("draw: an array of ops is required".into()),
    }
    c
}

pub fn validate(props:&Value)->Vec<String> { inspect(props).errors }
pub const CLOCK_FORMAT_VERSION:u64=16;
/// Parsed expression feature detection, excluding literal text and inline data.
pub fn uses_clock_format(document:&Value)->bool {
    ["home","screensaver"].iter().any(|surface|document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().any(|widget|
        widget["type"]=="canvas" && inspect(&widget["props"]).clock_format))
}

/// Shared live feed metadata and configurable daylight line gradients were added together in v17.
pub const SHARED_FEED_VERSION:u64=17;
pub fn uses_feed_metadata(document:&Value)->bool {
    ["home","screensaver"].iter().any(|surface|document["surfaces"][surface]["widgets"].as_array().into_iter().flatten().any(|widget|
        widget["type"]=="canvas" && inspect(&widget["props"]).feed_metadata))
}

impl Ctx {
    fn data(&mut self, id: &str, spec: &Value, total: usize) {
        let path = format!("data.{id}");
        if !valid_name(id) {
            self.errors.push(format!("{path}: not a valid name"));
        }
        if total > MAX_DATA {
            self.errors.push(format!("{path}: at most {MAX_DATA} data sources per widget"));
            return;
        }
        let Some(o) = spec.as_object() else {
            self.errors.push(format!("{path}: must be an object"));
            return;
        };
        if let Some(source) = o.get("source") {
            if source != "local_ai_usage" || o.len() != 1 {
                self.errors.push(format!("{path}.source: use only {{source:local_ai_usage}}; no URL, inline value or credentials"));
            }
            return;
        }
        if o.contains_key("value") {
            return;
        }
        let url = o.get("url").and_then(Value::as_str).unwrap_or("");
        if !url.starts_with("https://") || url.len() > 2000 {
            self.errors.push(format!("{path}.url: an https:// URL is required (public hosts only, no credentials)"));
            return;
        }
        if let Some(every) = o.get("every").and_then(Value::as_f64)
            && !(5.0..=86_400.0).contains(&every)
        {
            self.errors.push(format!("{path}.every: 5 to 86400 seconds"));
        }
    }

    fn ops(&mut self, array: &[Value], path: &str, scope: &HashSet<String>, depth: usize, in_path: bool) {
        if depth > MAX_DEPTH {
            self.errors.push(format!("{path}: nested deeper than {MAX_DEPTH}"));
            return;
        }
        let mut local = scope.clone();
        for (i, el) in array.iter().enumerate() {
            let here = format!("{path}[{i}]");
            let Some(o) = el.as_object() else {
                self.errors.push(format!("{here}: must be an object"));
                continue;
            };
            let kind = o.get("op").and_then(Value::as_str).unwrap_or("");
            let Some((allow, require)) = allowed(kind) else {
                self.errors.push(format!("{here}.op: \"{kind}\" is not an op ({})", KINDS[..17].join(", ")));
                continue;
            };
            if in_path && !PATH_SEGMENTS.contains(&kind) {
                self.errors.push(format!("{here}: {kind} cannot appear inside a path (use M L Q C Z, repeat, if, let)"));
                continue;
            }
            self.ops += 1;
            if self.ops > MAX_OPS {
                if self.ops == MAX_OPS + 1 {
                    self.errors.push(format!("{here}: more than {MAX_OPS} ops in one widget"));
                }
                continue;
            }
            let id = format!("{here}.{kind}");
            if kind == "image" {
                let src = o.get("src").and_then(Value::as_str).unwrap_or("");
                let safe = src == "artwork:lunar-nearside" || (!src.is_empty() && src.len() <= 64 && src.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
                if !safe { self.errors.push(format!("{id}.src: use a declared source id or artwork:lunar-nearside")); }
                if safe && self.artwork_sources.insert(src.to_owned()) && self.artwork_sources.len() > 6 { self.errors.push(format!("{id}.src: at most 6 artwork sources per canvas")); }
                if o.get("fit").is_some_and(|v| !matches!(v.as_str(), Some("cover" | "contain" | "stretch"))) { self.errors.push(format!("{id}.fit: cover, contain or stretch")); }
            }
            if kind == "group" && o.get("clipKind").is_some_and(|v| !matches!(v.as_str(), Some("rect" | "oval"))) { self.errors.push(format!("{id}.clipKind: rect or oval")); }

            for key in o.keys() {
                if key != "op" && !allow.contains(&key.as_str()) {
                    self.errors.push(format!("{id}.{key}: unknown field for {kind}"));
                }
            }
            for req in require {
                if !o.contains_key(*req) {
                    self.errors.push(format!("{id}: missing \"{req}\""));
                }
            }
            for (key, v) in o {
                if key == "op" || !allow.contains(&key.as_str()) {
                    continue;
                }
                match key.as_str() {
                    "fill" | "stroke" => self.paint(v, &format!("{id}.{key}"), &local),
                    "clip" => self.clip(v, &format!("{id}.clip"), &local),
                    "do" | "else" | "name" | "as" => {}
                    "value" | "when" => self.value(v, &format!("{id}.{key}"), true, false, &local),
                    _ => {
                        let numeric = NUMERIC.contains(&key.as_str()) || NUMERIC_MORE.contains(&key.as_str());
                        let literal = !numeric && LITERAL.contains(&key.as_str());
                        self.value(v, &format!("{id}.{key}"), numeric, literal, &local);
                    }
                }
            }
            match kind {
                "repeat" => {
                    let var = o.get("as").and_then(Value::as_str).unwrap_or("i");
                    if !valid_name(var) {
                        self.errors.push(format!("{id}.as: not a valid name"));
                    }
                    let mut inner = local.clone();
                    inner.insert(var.to_owned());
                    self.body(o, "do", &id, &inner, depth, in_path);
                }
                "let" => {
                    let name = o.get("name").and_then(Value::as_str);
                    match name {
                        Some(n) if valid_name(n) => {
                            local.insert(n.to_owned());
                        }
                        _ => self.errors.push(format!("{id}.name: not a valid name")),
                    }
                }
                "if" => {
                    self.body(o, "do", &id, &local, depth, in_path);
                    self.body(o, "else", &id, &local, depth, in_path);
                }
                "group" => self.body(o, "do", &id, &local, depth, in_path),
                "path" => self.body(o, "do", &id, &local, depth, true),
                _ => {}
            }
        }
    }

    fn body(&mut self, o: &serde_json::Map<String, Value>, key: &str, id: &str, scope: &HashSet<String>, depth: usize, in_path: bool) {
        match o.get(key) {
            None => {}
            Some(Value::Array(a)) => self.ops(a, &format!("{id}.{key}"), scope, depth + 1, in_path),
            Some(_) => self.errors.push(format!("{id}.{key}: must be an array of ops")),
        }
    }

    fn clip(&mut self, v: &Value, path: &str, scope: &HashSet<String>) {
        match v.as_array() {
            Some(a) if a.len() == 4 => {
                for (i, x) in a.iter().enumerate() {
                    self.value(x, &format!("{path}[{i}]"), true, false, scope);
                }
            }
            _ => self.errors.push(format!("{path}: [x, y, w, h]")),
        }
    }

    fn paint(&mut self, v: &Value, path: &str, scope: &HashSet<String>) {
        if v.is_string() || v.is_number() || v.is_boolean() {
            return self.value(v, path, false, true, scope);
        }
        let Some(o) = v.as_object() else {
            self.errors.push(format!("{path}: a colour or a {{linear|radial, stops}} gradient"));
            return;
        };
        let radial = o.contains_key("radial");
        let want = if radial { 3 } else { 4 };
        match o.get(if radial { "radial" } else { "linear" }).and_then(Value::as_array) {
            Some(g) if g.len() == want => {
                for (i, x) in g.iter().enumerate() {
                    self.value(x, &format!("{path}.geometry[{i}]"), true, false, scope);
                }
            }
            _ => {
                self.errors.push(format!("{path}: linear is [x1, y1, x2, y2], radial is [cx, cy, r]"));
                return;
            }
        }
        match o.get("stops").and_then(Value::as_array) {
            Some(stops) if (2..=8).contains(&stops.len()) => {
                for (i, s) in stops.iter().enumerate() {
                    match s.as_array() {
                        Some(pair) if pair.len() == 2 => {
                            self.value(&pair[0], &format!("{path}.stops[{i}][0]"), true, false, scope);
                            self.value(&pair[1], &format!("{path}.stops[{i}][1]"), false, true, scope);
                        }
                        _ => self.errors.push(format!("{path}.stops[{i}]: [position, colour]")),
                    }
                }
            }
            _ => self.errors.push(format!("{path}.stops: 2 to 8 entries of [position, colour]")),
        }
    }

    fn value(&mut self, v: &Value, path: &str, numeric: bool, literal: bool, scope: &HashSet<String>) {
        let _ = numeric;
        match v {
            Value::Null | Value::Number(_) | Value::Bool(_) => {}
            Value::String(s) => {
                let explicit = s.starts_with('=');
                if literal && !explicit {
                    return;
                }
                let source = if explicit { &s[1..] } else { s.as_str() };
                match parse_expr(source) {
                    Ok(names) => {
                        for n in names {
                            if n=="clockFormat" {self.clock_format=true;}
                            if n=="dataMeta" {self.feed_metadata=true;}
                            if !scope.contains(&n) {
                                self.errors.push(format!("{path}: unknown name \"{n}\""));
                            }
                        }
                    }
                    Err((message, at)) => self.errors.push(format!("{path}: {message} (at {at})")),
                }
            }
            _ => self.errors.push(format!("{path}: must be a number, string or boolean")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn image_and_oval_clip_are_supported_without_arbitrary_urls() {
        let draw = json!({"draw":[{"op":"group","clip":[0,0,100,100],"clipKind":"oval","do":[{"op":"image","src":"artwork:lunar-nearside","x":0,"y":0,"w":100,"h":100,"fit":"cover"}]}]});
        assert!(validate(&draw).is_empty(), "{:?}", validate(&draw));
        let invalid = json!({"draw":[{"op":"image","src":"https://example.com/image.jpg","x":0,"y":0,"w":100,"h":100}]});
        assert!(!validate(&invalid).is_empty());
    }
    #[test]
    fn shared_expression_cases_agree_on_validity() {
        let text = include_str!("../../../../schema/fixtures/canvas/expressions.json");
        let root: Value = serde_json::from_str(text).unwrap();
        let cases = root["cases"].as_array().unwrap();
        assert!(cases.len() > 80);
        for c in cases {
            let expr = c["expr"].as_str().unwrap();
            let result = parse_expr(expr);
            if c.get("error").is_some() {
                assert!(result.is_err(), "should be invalid: {expr}");
            } else {
                assert!(result.is_ok(), "should parse: {expr}: {result:?}");
            }
        }
    }

    #[test]
    fn native_usage_source_is_allowlisted_and_unambiguous() {
        assert!(validate(&json!({"data":{"usage":{"source":"local_ai_usage"}},"draw":[]})).is_empty());
        for spec in [json!({"source":"other"}), json!({"source":"local_ai_usage","url":"https://example.com"}), json!({"source":"local_ai_usage","value":{}})] {
            assert!(!validate(&json!({"data":{"usage":spec},"draw":[]})).is_empty());
        }
    }

    #[test]
    fn clock_format_feature_is_detected_only_in_canvas_expressions() {
        let doc=|text|serde_json::json!({"surfaces":{"screensaver":{"widgets":[{"type":"canvas","props":{"draw":[{"op":"text","text":text,"x":0,"y":0}]}}]}}});
        assert!(uses_clock_format(&doc("=clockFormat=='12h'?'AM':'24H'")));
        assert!(!uses_clock_format(&doc("clockFormat")));
        assert!(!uses_clock_format(&serde_json::json!({"data":{"clockFormat":"12h"}})));
    }
    #[test]
    fn function_table_is_complete() {
        assert_eq!(functions().len(), 48);
        assert_eq!(functions()["clamp"], (3, 3));
    }

    #[test]
    fn a_valid_widget_has_no_errors_and_a_bad_one_names_each_field() {
        let ok = json!({"vars": {"pad": 4}, "data": {"d": {"url": "https://x.example/p.json"}},
            "draw": [{"op": "circle", "cx": "w/2", "cy": "h/2", "r": "min(w,h)/2-pad", "stroke": "#FFF"},
                     {"op": "text", "text": "='$'+fmt(data.d.price,0)", "x": 0, "y": 20}]});
        assert!(validate(&ok).is_empty(), "{:?}", validate(&ok));
        let bad = json!({"draw": [{"op": "rect", "x": 0, "y": 0, "w": "nope(1)", "h": "hh"},
                                   {"op": "cirle"}, {"op": "path", "do": [{"op": "rect"}]}]});
        let all = validate(&bad).join("\n");
        assert!(all.contains("draw[0].rect.w: unknown function nope"), "{all}");
        assert!(all.contains("unknown name \"hh\""), "{all}");
        assert!(all.contains("draw[1].op: \"cirle\" is not an op"), "{all}");
        assert!(all.contains("cannot appear inside a path"), "{all}");
    }
}
