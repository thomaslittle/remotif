//! Conservative host prerequisites for replacing stock Home, not firmware qualification.
use serde::Serialize;
use std::collections::BTreeSet;

const UNREADABLE: &str = "The TV's exact Home activities could not be verified.";

fn identifier(value: &str, class: bool) -> bool {
    value.split('.').all(|part| {
        let mut bytes = part.bytes();
        bytes
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_' || (class && b == b'$'))
            && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || (class && b == b'$'))
    })
}

fn component(value: &str) -> Result<String, String> {
    let (package, class) = value.split_once('/').ok_or(UNREADABLE)?;
    if !identifier(package, false) || class.is_empty() || class.contains('/') {
        return Err(UNREADABLE.into());
    }
    let class = if class.starts_with('.') {
        format!("{package}{class}")
    } else {
        class.to_owned()
    };
    if !identifier(&class, true) || !class.contains('.') {
        return Err(UNREADABLE.into());
    }
    Ok(format!("{package}/{class}"))
}

fn components(output: &str) -> Result<BTreeSet<String>, String> {
    if output.len() > 65_536 {
        return Err(UNREADABLE.into());
    }
    let mut values = BTreeSet::new();
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if !values.insert(component(line)?) || values.len() > 128 {
            return Err(UNREADABLE.into());
        }
    }
    if values.is_empty() {
        return Err(UNREADABLE.into());
    }
    Ok(values)
}

fn recovery(component: &str) -> bool {
    let value = component.to_ascii_lowercase();
    [
        "setupwraith",
        "setupwizard",
        "fallbackhome",
        "resolveractivity",
        "chooseractivity",
        "factory",
    ]
    .iter()
    .any(|name| value.contains(name))
}

/// Parse a component-only response, never a diagnostic's final token.
/// Preserve the original spelling for exact backups and restore commands.
/// Recovery screens remain valid syntax for older Undo records.
pub fn resolved(output: &str) -> Result<String, String> {
    let values = components(output)?;
    if values.len() != 1 {
        return Err("The TV reported more than one default Home.".into());
    }
    Ok(output.trim().to_owned())
}

/// New setup requires a usable original Home, separately from Undo syntax.
pub(crate) fn genuine(output: &str) -> Result<String, String> {
    let value = resolved(output)?;
    if recovery(&value) {
        return Err("The TV resolved Home to setup, a chooser or a recovery screen. Keep its original Home; setup changes are unavailable.".into());
    }
    Ok(value)
}

pub(crate) fn same_home(left: &str, right: &str) -> bool {
    resolved(left)
        .ok()
        .and_then(|value| component(&value).ok())
        .zip(
            resolved(right)
                .ok()
                .and_then(|value| component(&value).ok()),
        )
        .is_some_and(|(left, right)| left == right)
}

#[derive(Debug, Serialize)]
pub struct Assessment {
    pub allowed: bool,
    pub keep_reason: Option<String>,
}
impl Assessment {
    pub(crate) fn keep(reason: impl Into<String>) -> Self {
        Self {
            allowed: false,
            keep_reason: Some(reason.into()),
        }
    }
}

/// Shared by CLI preview and setup execution. This never grants install eligibility.
pub fn assess(candidates: &str, default_home: &str) -> Assessment {
    let expected = crate::activity();
    if !same_home(default_home, &expected) {
        return Assessment::keep(
            "Remotif is not the verified default Home. Keep stock Home and optional Home services enabled.",
        );
    }
    let values = match components(candidates) {
        Ok(values) => values,
        Err(reason) => return Assessment::keep(reason),
    };
    if !values.contains(&expected) {
        return Assessment::keep(
            "The installed Remotif Home activity is not an exact Home candidate.",
        );
    }
    if values.iter().any(|value| recovery(value)) {
        return Assessment::keep(
            "The TV advertises a setup or recovery Home. Keep stock Home and optional Home services enabled.",
        );
    }
    Assessment {
        allowed: true,
        keep_reason: None,
    }
}

/// Read only the selected, always-preferred MAIN/HOME record for user 0.
/// Candidate activities and other users are never treated as the saved choice.
pub fn preferred_home(output: &str) -> Result<Option<String>, String> {
    if output.len() > 1_048_576 {
        return Err("Home preference output too large".into());
    }
    let mut user_zero = false;
    let mut seen = false;
    let mut record = String::new();
    let mut selected = None;
    let mut choices = Vec::new();
    fn finish(record: &str, selected: &Option<String>, choices: &mut Vec<String>) {
        if record.contains("mAlways=true")
            && record.contains("Action: \"android.intent.action.MAIN\"")
            && record.contains("Category: \"android.intent.category.HOME\"")
        {
            if let Some(value) = selected {
                choices.push(value.clone());
            }
        }
    }
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Preferred Activities User ")
            || (!line.starts_with(' ') && trimmed.ends_with(':'))
        {
            if user_zero {
                finish(&record, &selected, &mut choices);
            }
            record.clear();
            selected = None;
            user_zero = trimmed == "Preferred Activities User 0:";
            seen |= user_zero;
            continue;
        }
        if !user_zero {
            continue;
        }
        let parts: Vec<_> = trimmed.split_whitespace().collect();
        if parts.len() == 2
            && parts[0].chars().all(|c| c.is_ascii_hexdigit())
            && parts[1].contains('/')
        {
            finish(&record, &selected, &mut choices);
            record.clear();
            selected = Some(component(parts[1])?);
        }
        record.push_str(trimmed);
        record.push('\n');
    }
    if user_zero {
        finish(&record, &selected, &mut choices);
    }
    if !seen || choices.len() > 1 {
        return Err("Saved Home preference unavailable or ambiguous".into());
    }
    Ok(choices.pop())
}
