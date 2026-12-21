//! Remotif community: shared launcher designs and widgets.
//!
//! The backend is an InsForge cloud project (Postgres + PostgREST + RLS).
//! Reads and writes carry a signed-in identity JWT; there is no anonymous key,
//! so browsing starts after sign-in. Nothing here applies a design — a
//! downloaded document is only ever a draft until the user previews and
//! confirms it through the normal TV path.
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// The live community backend.
pub const DEFAULT_HOST: &str = "https://p483gfyp.us-east.insforge.app";
const CALL: Duration = Duration::from_secs(20);
const PAGE: usize = 100;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Session {
    pub host: String,
    #[serde(rename = "userId")]
    pub user_id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(rename = "accessToken")]
    pub access_token: String,
    #[serde(rename = "refreshToken")]
    pub refresh_token: String,
}

impl Session {
    /// The profile line under the sign-in state: email when the provider gave
    /// one, otherwise a short stable id.
    pub fn label(&self) -> String {
        self.email
            .clone()
            .filter(|email| !email.trim().is_empty())
            .unwrap_or_else(|| format!("id {}", &self.user_id[..self.user_id.len().min(8)]))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Top,
    New,
}

#[derive(Clone, Debug, Default)]
pub struct Design {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub kind: String,
    pub author_id: String,
    pub document: Value,
    pub document_sha256: String,
    pub tags: Vec<String>,
    pub created_at: String,
    pub score: i64,
    pub upvotes: i64,
    /// This identity's vote: 1, -1, or 0 for none.
    pub my_vote: i8,
}

#[derive(Clone, Debug)]
pub struct Comment {
    pub id: String,
    pub author_id: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Clone, Debug)]
pub struct PublishRequest {
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub kind: String,
    pub document: Value,
    pub document_sha256: String,
    pub tags: Vec<String>,
}

pub struct Client {
    host: String,
    http: reqwest::blocking::Client,
    session: Option<Session>,
}

impl Client {
    pub fn new(host: &str) -> Result<Self, String> {
        let http = reqwest::blocking::Client::builder()
            .timeout(CALL)
            .build()
            .map_err(|_| "The community client could not start.".to_string())?;
        Ok(Self {
            host: host.trim_end_matches('/').to_owned(),
            http,
            session: None,
        })
    }

    pub fn load_session(path: &Path) -> Result<Option<Session>, String> {
        match std::fs::read(path) {
            Ok(bytes) => {
                if bytes.len() > 1024 * 1024 {
                    return Err("The community session file is not a Remotif session.".into());
                }
                serde_json::from_slice::<Session>(&bytes)
                    .map(Some)
                    .map_err(|_| {
                        "The community session file could not be read. Sign in again.".into()
                    })
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err("The community session file could not be read. Sign in again.".into()),
        }
    }

    pub fn save_session(path: &Path, session: &Session) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|_| {
                "The community session could not be stored. Sign in again.".to_string()
            })?;
        }
        let bytes = serde_json::to_vec_pretty(session)
            .map_err(|_| "The community session could not be stored.".to_string())?;
        write_private(path, &bytes)
    }

    pub fn clear_session(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    pub fn with_session(mut self, session: Session) -> Self {
        self.host = session.host.trim_end_matches('/').to_owned();
        self.session = Some(session);
        self
    }

    pub fn set_session(&mut self, session: Session) {
        self.host = session.host.trim_end_matches('/').to_owned();
        self.session = Some(session);
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn signed_in(&self) -> Option<String> {
        self.session.as_ref().map(Session::label)
    }

    pub fn sign_out(&mut self) {
        self.session = None;
    }

    /// Exchange a GitHub authorization code (PKCE) for a desktop session.
    pub fn exchange_code(host: &str, code: &str, verifier: &str) -> Result<Session, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(CALL)
            .build()
            .map_err(|_| "The community client could not start.".to_string())?;
        let host = host.trim_end_matches('/');
        let response = client
            .post(format!(
                "{host}/api/auth/oauth/exchange?client_type=desktop"
            ))
            .json(&json!({ "code": code, "code_verifier": verifier }))
            .send()
            .map_err(|_| {
                "The community backend could not be reached to finish sign-in.".to_string()
            })?;
        let status = response.status();
        let value: Value = response.json().map_err(|_| {
            "The community backend returned an unexpected sign-in response.".to_string()
        })?;
        if !status.is_success() {
            return Err(format!(
                "Sign-in did not complete ({}). Try again.",
                error_message(&value).unwrap_or_else(|| format!("HTTP {}", status.as_u16()))
            ));
        }
        let access_token = value["accessToken"]
            .as_str()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| "Sign-in did not return a session. Try again.".to_string())?;
        let refresh_token = value["refreshToken"]
            .as_str()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| "Sign-in did not return a session. Try again.".to_string())?;
        let user_id = value["user"]["id"]
            .as_str()
            .ok_or_else(|| "Sign-in did not return an account.".to_string())?;
        Ok(Session {
            host: host.to_owned(),
            user_id: user_id.to_owned(),
            email: value["user"]["email"].as_str().map(str::to_owned),
            access_token: access_token.to_owned(),
            refresh_token: refresh_token.to_owned(),
        })
    }

    /// The backend-issued GitHub authorize URL. `redirect_uri` must be a loopback
    /// address registered on the project.
    pub fn sign_in_url(host: &str, redirect_uri: &str, challenge: &str) -> Result<String, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(CALL)
            .build()
            .map_err(|_| "The community client could not start.".to_string())?;
        let response = client
            .get(format!(
                "{}/api/auth/oauth/github",
                host.trim_end_matches('/')
            ))
            .query(&[
                ("redirect_uri", redirect_uri),
                ("code_challenge", challenge),
            ])
            .send()
            .map_err(|_| "The community backend could not be reached for sign-in.".to_string())?;
        let status = response.status();
        let value: Value = response.json().map_err(|_| {
            "The community backend returned an unexpected sign-in response.".to_string()
        })?;
        if !status.is_success() {
            return Err(format!(
                "The community backend refused sign-in: {}",
                error_message(&value).unwrap_or_else(|| format!("HTTP {}", status.as_u16()))
            ));
        }
        value["authUrl"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "The community backend did not return a sign-in address.".to_string())
    }

    /// Replace the access token. Refresh tokens rotate, so callers must persist
    /// the returned session.
    pub fn refresh(&mut self) -> Result<Session, String> {
        let Some(current) = self.session.clone() else {
            return Err("Sign in to Remotif Community first.".into());
        };
        let response = self
            .http
            .post(format!(
                "{}/api/auth/refresh?client_type=desktop",
                self.host
            ))
            .json(&json!({ "refreshToken": current.refresh_token }))
            .send()
            .map_err(|_| "The community backend could not be reached. Try again.".to_string())?;
        let status = response.status();
        let value: Value = response
            .json()
            .map_err(|_| "The community backend returned an unexpected response.".to_string())?;
        if !status.is_success() {
            self.session = None;
            return Err("Your community session expired. Sign in again.".into());
        }
        let session = Session {
            host: self.host.clone(),
            user_id: value["user"]["id"]
                .as_str()
                .unwrap_or(&current.user_id)
                .to_owned(),
            email: value["user"]["email"]
                .as_str()
                .map(str::to_owned)
                .or(current.email),
            access_token: value["accessToken"]
                .as_str()
                .ok_or_else(|| "The community backend returned no session.".to_string())?
                .to_owned(),
            refresh_token: value["refreshToken"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or(current.refresh_token),
        };
        self.session = Some(session.clone());
        Ok(session)
    }

    fn send(
        &mut self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<Value>,
        prefer: Option<&str>,
    ) -> Result<Option<Value>, String> {
        for attempt in 0..2 {
            let mut request = self
                .http
                .request(method.clone(), format!("{}{}", self.host, path))
                .query(query);
            if let Some(session) = &self.session {
                request = request.bearer_auth(&session.access_token);
            }
            if let Some(prefer) = prefer {
                request = request.header("Prefer", prefer);
            }
            if let Some(body) = &body {
                request = request.json(body);
            }
            let response = request
                .send()
                .map_err(|_| "The community backend could not be reached.".to_string())?;
            let status = response.status();
            if status == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 && self.session.is_some()
            {
                self.refresh()?;
                continue;
            }
            let text = response.text().unwrap_or_default();
            let value: Value = if text.trim().is_empty() {
                Value::Null
            } else {
                serde_json::from_str(&text).unwrap_or(Value::Null)
            };
            if !status.is_success() {
                return Err(error_message(&value).unwrap_or_else(|| {
                    format!(
                        "The community backend refused the request (HTTP {}).",
                        status.as_u16()
                    )
                }));
            }
            return Ok((!value.is_null()).then_some(value));
        }
        unreachable!("the retry loop returns on both attempts")
    }

    pub fn list(
        &mut self,
        sort: Sort,
        query: &str,
        tag: Option<&str>,
    ) -> Result<Vec<Design>, String> {
        let rows = self
            .send(
                reqwest::Method::GET,
                "/api/database/records/community_designs",
                &[
                    ("status", "eq.published".into()),
                    ("order", "created_at.desc".into()),
                    ("limit", PAGE.to_string()),
                ],
                None,
                None,
            )?
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        let scores = self
            .send(
                reqwest::Method::GET,
                "/api/database/records/community_design_scores",
                &[("limit", PAGE.to_string())],
                None,
                None,
            )?
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        let mine = match self.session.as_ref() {
            Some(session) => self
                .send(
                    reqwest::Method::GET,
                    "/api/database/records/community_votes",
                    &[("voter_id", format!("eq.{}", session.user_id))],
                    None,
                    None,
                )?
                .and_then(|value| value.as_array().cloned())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let needle = query.trim().to_lowercase();
        let mut designs: Vec<Design> = rows
            .iter()
            .map(|row| {
                let mut design = parse_design(row);
                design.score = score_of(&scores, &design.id).0;
                design.upvotes = score_of(&scores, &design.id).1;
                design.my_vote = mine
                    .iter()
                    .find(|vote| vote["design_id"].as_str() == Some(&design.id))
                    .and_then(|vote| vote["value"].as_i64())
                    .unwrap_or(0) as i8;
                design
            })
            .filter(|design| {
                tag.is_none_or(|tag| design.tags.iter().any(|value| value == tag))
                    && (needle.is_empty()
                        || design.title.to_lowercase().contains(&needle)
                        || design.summary.to_lowercase().contains(&needle))
            })
            .collect();
        designs.sort_by(|a, b| match sort {
            Sort::Top => b
                .score
                .cmp(&a.score)
                .then_with(|| b.created_at.cmp(&a.created_at)),
            Sort::New => b.created_at.cmp(&a.created_at),
        });
        Ok(designs)
    }

    /// A design is public by slug; the full document travels with it.
    pub fn get(&mut self, slug: &str) -> Result<Design, String> {
        let rows = self
            .send(
                reqwest::Method::GET,
                "/api/database/records/community_designs",
                &[
                    ("slug", format!("eq.{slug}")),
                    ("status", "eq.published".into()),
                    ("limit", "1".into()),
                ],
                None,
                None,
            )?
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        let row = rows
            .first()
            .ok_or_else(|| "That community design is no longer available.".to_string())?;
        let mut design = parse_design(row);
        if let Some(session) = self.session.as_ref() {
            let votes = self
                .send(
                    reqwest::Method::GET,
                    "/api/database/records/community_votes",
                    &[
                        ("design_id", format!("eq.{}", design.id)),
                        ("voter_id", format!("eq.{}", session.user_id)),
                    ],
                    None,
                    None,
                )?
                .and_then(|value| value.as_array().cloned())
                .unwrap_or_default();
            design.my_vote = votes
                .first()
                .and_then(|vote| vote["value"].as_i64())
                .unwrap_or(0) as i8;
        }
        let scores = self
            .send(
                reqwest::Method::GET,
                "/api/database/records/community_design_scores",
                &[("design_id", format!("eq.{}", design.id))],
                None,
                None,
            )?
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        (design.score, design.upvotes) = score_of(&scores, &design.id);
        Ok(design)
    }

    pub fn comments(&mut self, design_id: &str) -> Result<Vec<Comment>, String> {
        let rows = self
            .send(
                reqwest::Method::GET,
                "/api/database/records/community_comments",
                &[
                    ("design_id", format!("eq.{design_id}")),
                    ("order", "created_at.asc".into()),
                    ("limit", "200".into()),
                ],
                None,
                None,
            )?
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        Ok(rows
            .iter()
            .filter_map(|row| {
                Some(Comment {
                    id: row["id"].as_str()?.to_owned(),
                    author_id: row["author_id"].as_str()?.to_owned(),
                    body: row["body"].as_str()?.to_owned(),
                    created_at: row["created_at"].as_str().unwrap_or("").to_owned(),
                })
            })
            .collect())
    }

    pub fn comment(&mut self, design_id: &str, body: &str) -> Result<(), String> {
        let author = self
            .session
            .as_ref()
            .map(|session| session.user_id.clone())
            .ok_or_else(|| "Sign in to comment.".to_string())?;
        let body = body.trim();
        if body.is_empty() || body.chars().count() > 2000 {
            return Err("A comment must be between 1 and 2000 characters.".into());
        }
        self.send(
            reqwest::Method::POST,
            "/api/database/records/community_comments",
            &[],
            Some(json!([{ "design_id": design_id, "author_id": author, "body": body }])),
            Some("return=representation"),
        )?;
        Ok(())
    }

    /// Set, change or clear this identity's vote. `0` removes it.
    pub fn vote(&mut self, design_id: &str, value: i8) -> Result<(), String> {
        let voter = self
            .session
            .as_ref()
            .map(|session| session.user_id.clone())
            .ok_or_else(|| "Sign in to vote.".to_string())?;
        if value == 0 {
            self.send(
                reqwest::Method::DELETE,
                "/api/database/records/community_votes",
                &[
                    ("design_id", format!("eq.{design_id}")),
                    ("voter_id", format!("eq.{voter}")),
                ],
                None,
                None,
            )?;
            return Ok(());
        }
        if !matches!(value, -1 | 1) {
            return Err("A vote is up, down, or none.".into());
        }
        self.send(
            reqwest::Method::POST,
            "/api/database/records/community_votes",
            &[],
            Some(json!([{ "design_id": design_id, "voter_id": voter, "value": value }])),
            Some("resolution=merge-duplicates,return=representation"),
        )?;
        Ok(())
    }

    /// Withdraw a shared design. The author is the only one who can do this.
    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.send(
            reqwest::Method::DELETE,
            "/api/database/records/community_designs",
            &[("id", format!("eq.{id}"))],
            None,
            None,
        )?;
        Ok(())
    }

    pub fn publish(&mut self, draft: &PublishRequest) -> Result<Design, String> {
        let author = self
            .session
            .as_ref()
            .map(|session| session.user_id.clone())
            .ok_or_else(|| "Sign in to share a design.".to_string())?;
        validate(draft)?;
        let row = json!([{
            "slug": draft.slug,
            "title": draft.title,
            "summary": draft.summary,
            "kind": draft.kind,
            "author_id": author,
            "document": draft.document,
            "document_sha256": draft.document_sha256,
            "tags": draft.tags,
            "status": "published",
        }]);
        let created = self
            .send(
                reqwest::Method::POST,
                "/api/database/records/community_designs",
                &[],
                Some(row),
                Some("return=representation"),
            )?
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        let design = created
            .first()
            .map(parse_design)
            .ok_or_else(|| "The community backend did not return the shared design.".to_string())?;
        // Append-only history so any published version can be restored exactly.
        let version = json!([{
            "design_id": design.id,
            "version": 1,
            "document": draft.document,
            "document_sha256": draft.document_sha256,
        }]);
        self.send(
            reqwest::Method::POST,
            "/api/database/records/community_design_versions",
            &[],
            Some(version),
            Some("return=representation"),
        )?;
        Ok(design)
    }
}

fn parse_design(row: &Value) -> Design {
    Design {
        id: row["id"].as_str().unwrap_or_default().to_owned(),
        slug: row["slug"].as_str().unwrap_or_default().to_owned(),
        title: row["title"].as_str().unwrap_or_default().to_owned(),
        summary: row["summary"].as_str().unwrap_or_default().to_owned(),
        kind: row["kind"].as_str().unwrap_or("design").to_owned(),
        author_id: row["author_id"].as_str().unwrap_or_default().to_owned(),
        document: row["document"].clone(),
        document_sha256: row["document_sha256"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        tags: row["tags"]
            .as_array()
            .map(|tags| {
                tags.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        created_at: row["created_at"].as_str().unwrap_or_default().to_owned(),
        score: 0,
        upvotes: 0,
        my_vote: 0,
    }
}

fn score_of(scores: &[Value], id: &str) -> (i64, i64) {
    scores
        .iter()
        .find(|row| row["design_id"].as_str() == Some(id))
        .map(|row| {
            (
                row["score"].as_i64().unwrap_or(0),
                row["upvotes"].as_i64().unwrap_or(0),
            )
        })
        .unwrap_or((0, 0))
}

fn error_message(value: &Value) -> Option<String> {
    let message = value["message"]
        .as_str()
        .or_else(|| value["error"].as_str())?
        .trim();
    (!message.is_empty()).then(|| message.chars().take(240).collect())
}

fn validate(draft: &PublishRequest) -> Result<(), String> {
    if !(3..=80).contains(&draft.title.trim().chars().count()) {
        return Err("A shared design needs a title between 3 and 80 characters.".into());
    }
    if draft.summary.chars().count() > 280 {
        return Err("The description is limited to 280 characters.".into());
    }
    let valid_slug = (3..=64).contains(&draft.slug.chars().count())
        && draft
            .slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !draft.slug.starts_with('-')
        && !draft.slug.ends_with('-')
        && !draft.slug.contains("--");
    if !valid_slug {
        return Err(
            "The design's address must use lowercase letters, digits and single hyphens.".into(),
        );
    }
    if draft.tags.len() > 6 {
        return Err("Up to six tags can describe a shared design.".into());
    }
    if draft.document_sha256.len() != 64
        || !draft
            .document_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err("The design fingerprint is invalid; nothing was shared.".into());
    }
    if !matches!(draft.kind.as_str(), "design" | "widget") {
        return Err("A shared item is a design or a widget.".into());
    }
    Ok(())
}

/// Lowercase, hyphenated address derived from a title.
pub fn slugify(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    let slug: String = slug.chars().take(64).collect();
    if slug.len() < 3 {
        "shared-design".to_owned()
    } else {
        slug.trim_end_matches('-').to_owned()
    }
}

#[cfg(windows)]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .share_mode(0)
        .open(path)
        .map_err(|_| "The community session could not be stored.".to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "The community session could not be stored.".to_string())
}

#[cfg(not(windows))]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| "The community session could not be stored.".to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "The community session could not be stored.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_stable_lowercase_address() {
        assert_eq!(slugify("Meridian — Dusk"), "meridian-dusk");
        assert_eq!(slugify("  A  "), "shared-design");
        assert_eq!(slugify("Warm kitchen at night"), "warm-kitchen-at-night");
    }

    #[test]
    fn a_publish_request_is_validated_before_any_network_call() {
        let request = PublishRequest {
            slug: "shared-design".into(),
            title: "x".into(),
            summary: String::new(),
            kind: "design".into(),
            document: json!({"schemaVersion":1}),
            document_sha256: "a".repeat(64),
            tags: Vec::new(),
        };
        assert!(validate(&request).is_err());
        assert!(
            validate(&PublishRequest {
                title: "A shared design".into(),
                ..request
            })
            .is_ok()
        );
    }

    #[test]
    fn a_session_round_trips_through_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("community-session.json");
        assert!(Client::load_session(&path).unwrap().is_none());
        let session = Session {
            host: DEFAULT_HOST.into(),
            user_id: "u".into(),
            email: Some("a@b.c".into()),
            access_token: "a".into(),
            refresh_token: "r".into(),
        };
        Client::save_session(&path, &session).unwrap();
        let loaded = Client::load_session(&path).unwrap().unwrap();
        assert_eq!(loaded.label(), "a@b.c");
        Client::clear_session(&path);
        assert!(Client::load_session(&path).unwrap().is_none());
    }
}
