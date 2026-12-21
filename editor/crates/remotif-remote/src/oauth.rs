//! Single-owner, predefined public-client OAuth authorization-code/PKCE adapter.
//! oxide-auth owns one-use codes and opaque token grants. No signup, DCR, refresh,
//! password database, foreign token passthrough, client-credentials or JWT grants.
//! This module is inert unless an approved owner config is explicitly mounted.
use crate::{
    contract::{self as c, Result},
    http::{Request, Response},
};
use chrono::{Duration, Utc};
use oxide_auth::{
    code_grant::extensions::Pkce,
    primitives::{
        authorizer::{AuthMap, Authorizer},
        generator::RandomGenerator,
        grant::{Extensions, Grant, Value as ExtensionValue},
        issuer::{Issuer, TokenMap},
    },
};
use serde::Deserialize;
use serde_json::json;
use std::{borrow::Cow, collections::BTreeMap, path::Path};

pub const RESOURCE: &str = "https://livestreaming.tools/remotif/mcp";
pub const ISSUER: &str = "https://livestreaming.tools/remotif";
pub const SCOPE: &str = "scene:read scene:edit scene:apply";
pub const METADATA: &str =
    "https://livestreaming.tools/.well-known/oauth-protected-resource/remotif/mcp";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub client_id: String,
    pub redirect_uri: String,
    pub owner_key_sha256: String,
}
struct Pending {
    params: BTreeMap<String, String>,
    expires: i64,
}
pub struct OAuth {
    config: Config,
    pending: BTreeMap<String, Pending>,
    codes: AuthMap<RandomGenerator>,
    tokens: TokenMap<RandomGenerator>,
    pkce: Pkce,
    issued: Vec<(String, i64)>,
    code_index: Vec<(String, i64)>,
    failures: (i64, u8),
}
fn now() -> i64 {
    Utc::now().timestamp()
}
fn invalid() -> String {
    "Invalid OAuth request".into()
}
fn form(raw: &[u8]) -> Result<BTreeMap<String, String>> {
    if raw.len() > 8192 {
        return Err(invalid());
    }
    let mut values = BTreeMap::new();
    for (k, v) in url::form_urlencoded::parse(raw) {
        if values.insert(k.into_owned(), v.into_owned()).is_some() {
            return Err("Duplicate OAuth parameter".into());
        }
    }
    Ok(values)
}
fn exact(fields: &BTreeMap<String, String>, names: &[&str]) -> bool {
    fields.len() == names.len() && names.iter().all(|n| fields.contains_key(*n))
}
fn equal(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0
}
impl OAuth {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read(path).map_err(|_| "Approved OAuth config unavailable")?;
        if raw.len() > 4096 {
            return Err(invalid());
        }
        Self::new(serde_json::from_slice(&raw).map_err(|_| "Invalid approved OAuth config")?)
    }
    pub fn new(config: Config) -> Result<Self> {
        let redirect = url::Url::parse(&config.redirect_uri).map_err(|_| invalid())?;
        // Exact callback is copied from the real management page during approved setup.
        if redirect.scheme() != "https"
            || redirect.host_str() != Some("chatgpt.com")
            || !redirect.username().is_empty()
            || redirect.password().is_some()
            || redirect.fragment().is_some()
            || redirect.query().is_some()
            || redirect.port().is_some()
            || !(redirect.path() == "/connector_platform_oauth_redirect"
                || redirect.path().starts_with("/connector/oauth/"))
            || config.client_id.is_empty()
            || config.client_id.len() > 128
            || config.owner_key_sha256.len() != 64
            || !config
                .owner_key_sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid approved OAuth client/owner binding".into());
        }
        Ok(Self {
            config,
            pending: BTreeMap::new(),
            codes: AuthMap::new(RandomGenerator::new(32)),
            tokens: TokenMap::new(RandomGenerator::new(32)),
            pkce: Pkce::required(),
            issued: Vec::new(),
            code_index: Vec::new(),
            failures: (now(), 0),
        })
    }
    fn prune(&mut self) {
        let n = now();
        self.pending.retain(|_, p| p.expires > n);
        for (token, expiry) in &self.issued {
            if *expiry <= n {
                self.tokens.revoke(token)
            }
        }
        self.issued.retain(|(_, e)| *e > n);
        for (code, expiry) in &self.code_index {
            if *expiry <= n {
                let _ = self.codes.extract(code);
            }
        }
        self.code_index.retain(|(_, e)| *e > n);
        if n - self.failures.0 >= 60 {
            self.failures = (n, 0)
        }
    }
    pub fn challenge() -> Response {
        Response::error(401, "OAuth authorization required").header(
            "WWW-Authenticate",
            &format!("Bearer resource_metadata=\"{METADATA}\", scope=\"{SCOPE}\""),
        )
    }
    pub fn authorized(&mut self, header: Option<&String>) -> bool {
        self.prune();
        let Some(token) = header.and_then(|v| v.strip_prefix("Bearer ")) else {
            return false;
        };
        let Ok(Some(grant)) = self.tokens.recover_token(token) else {
            return false;
        };
        grant.until > Utc::now()
            && grant.client_id == self.config.client_id
            && grant.owner_id == "pinned-sony-owner"
            && grant
                .scope
                .to_string()
                .split_whitespace()
                .collect::<std::collections::BTreeSet<_>>()
                == SCOPE.split_whitespace().collect()
            && grant
                .extensions
                .private()
                .any(|(key, value)| key == "resource" && value == Some(RESOURCE))
    }
    fn begin(&mut self, raw: &str) -> Result<(String, String)> {
        self.prune();
        let p = form(raw.as_bytes())?;
        if !exact(
            &p,
            &[
                "client_id",
                "redirect_uri",
                "response_type",
                "scope",
                "resource",
                "state",
                "code_challenge",
                "code_challenge_method",
            ],
        ) || p["client_id"] != self.config.client_id
            || p["redirect_uri"] != self.config.redirect_uri
            || p["response_type"] != "code"
            || p["resource"] != RESOURCE
            || p["scope"]
                .split_whitespace()
                .collect::<std::collections::BTreeSet<_>>()
                != SCOPE.split_whitespace().collect()
            || p["state"].is_empty()
            || p["state"].len() > 1024
            || p["code_challenge_method"] != "S256"
            || p["code_challenge"].len() != 43
            || !p["code_challenge"]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || self.pending.len() >= 16
            || self.failures.1 >= 8
        {
            return Err(invalid());
        }
        self.pkce
            .challenge(
                Some(Cow::Borrowed("S256")),
                Some(Cow::Borrowed(&p["code_challenge"])),
            )
            .map_err(|_| invalid())?;
        let nonce = c::random_id()?;
        self.pending.insert(
            nonce.clone(),
            Pending {
                params: p,
                expires: now() + 300,
            },
        );
        // No dynamic client/callback values are interpolated into HTML.
        let html = format!(
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Connect Remotif</title><main><h1>Connect ChatGPT to your Sony TV</h1><p>Allow this connection to read the pinned TV scene, prepare guarded edits, request native review, inspect receipts and prepare exact Undo. TV confirmation is still required for changes.</p><form method=post action='/remotif/oauth/consent'><input type=hidden name=nonce value='{nonce}'><label>Dedicated owner approval key <input type=password name=owner_key autocomplete=off required></label><button name=decision value=approve>Approve connection</button><button name=decision value=deny formnovalidate>Cancel</button></form></main>"
        );
        Ok((nonce, html))
    }
    fn redirect(&self, p: &BTreeMap<String, String>, field: &str, value: &str) -> Response {
        let mut url = url::Url::parse(&self.config.redirect_uri).expect("validated callback");
        url.query_pairs_mut()
            .append_pair(field, value)
            .append_pair("state", &p["state"])
            .append_pair("iss", ISSUER);
        Response::empty(303)
            .header("Location", url.as_str())
            .header(
                "Set-Cookie",
                "__Host-remotif-consent=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0",
            )
    }
    fn consent(&mut self, r: &Request) -> Result<Response> {
        self.prune();
        let p = form(&r.body)?;
        if !exact(&p, &["nonce", "owner_key", "decision"])
            || r.headers.get("origin").map(String::as_str) != Some("https://livestreaming.tools")
        {
            return Err(invalid());
        }
        let cookies = r.headers.get("cookie").ok_or_else(invalid)?;
        let values = cookies
            .split(';')
            .filter_map(|s| s.trim().strip_prefix("__Host-remotif-consent="))
            .collect::<Vec<_>>();
        if values.len() != 1 || !equal(values[0], &p["nonce"]) {
            return Err(invalid());
        }
        let pending = self.pending.remove(&p["nonce"]).ok_or_else(invalid)?;
        if pending.expires <= now() {
            return Err(invalid());
        }
        if p["decision"] == "deny" {
            return Ok(self.redirect(&pending.params, "error", "access_denied"));
        }
        if p["decision"] != "approve"
            || self.failures.1 >= 8
            || !equal(&c::key_id(&p["owner_key"]), &self.config.owner_key_sha256)
        {
            self.failures.1 = self.failures.1.saturating_add(1);
            return Ok(self.redirect(&pending.params, "error", "access_denied"));
        }
        if self.code_index.len() >= 32 {
            return Err("OAuth capacity reached".into());
        }
        let mut extensions = Extensions::new();
        extensions.set_raw(
            "resource".into(),
            ExtensionValue::private(Some(RESOURCE.into())),
        );
        let pkce = self
            .pkce
            .challenge(
                Some(Cow::Borrowed("S256")),
                Some(Cow::Borrowed(&pending.params["code_challenge"])),
            )
            .map_err(|_| invalid())?
            .ok_or_else(invalid)?;
        extensions.set(&self.pkce, pkce);
        let code = self
            .codes
            .authorize(Grant {
                owner_id: "pinned-sony-owner".into(),
                client_id: self.config.client_id.clone(),
                scope: SCOPE.parse().map_err(|_| invalid())?,
                redirect_uri: url::Url::parse(&self.config.redirect_uri).map_err(|_| invalid())?,
                until: Utc::now() + Duration::seconds(60),
                extensions,
            })
            .map_err(|_| invalid())?;
        self.code_index.push((code.clone(), now() + 60));
        Ok(self.redirect(&pending.params, "code", &code))
    }
    fn token(&mut self, raw: &[u8]) -> Result<Response> {
        self.prune();
        let p = form(raw)?;
        if !exact(
            &p,
            &[
                "grant_type",
                "client_id",
                "redirect_uri",
                "code",
                "code_verifier",
                "resource",
            ],
        ) || p["grant_type"] != "authorization_code"
            || p["client_id"] != self.config.client_id
            || p["redirect_uri"] != self.config.redirect_uri
            || p["resource"] != RESOURCE
            || !(43..=128).contains(&p["code_verifier"].len())
            || !p["code_verifier"]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
        {
            return Err(invalid());
        }
        let mut grant = self
            .codes
            .extract(&p["code"])
            .map_err(|_| invalid())?
            .ok_or_else(invalid)?;
        self.code_index.retain(|(code, _)| code != &p["code"]);
        if grant.until <= Utc::now()
            || grant.client_id != p["client_id"]
            || grant.redirect_uri.as_str() != p["redirect_uri"]
        {
            return Err(invalid());
        }
        self.pkce
            .verify(
                grant.extensions.remove(&self.pkce),
                Some(Cow::Borrowed(&p["code_verifier"])),
            )
            .map_err(|_| invalid())?;
        if self.issued.len() >= 128 {
            return Err("OAuth capacity reached".into());
        }
        grant.until = Utc::now() + Duration::seconds(900);
        let issued = self.tokens.issue(grant).map_err(|_| invalid())?;
        if let Some(refresh) = issued.refresh {
            self.tokens.revoke(&refresh)
        }
        self.issued.push((issued.token.clone(), now() + 900));
        Ok(Response::json(200,json!({"access_token":issued.token,"token_type":"Bearer","expires_in":900,"scope":SCOPE})).header("Pragma","no-cache"))
    }
    pub fn route(&mut self, r: &Request) -> Option<Response> {
        let (path, query) = r.path.split_once('?').unwrap_or((&r.path, ""));
        let response=match(path,r.method.as_str()){
   ("/.well-known/oauth-protected-resource/remotif/mcp","GET")=>Ok(Response::json(200,json!({"resource":RESOURCE,"authorization_servers":[ISSUER],"scopes_supported":SCOPE.split_whitespace().collect::<Vec<_>>(),"bearer_methods_supported":["header"]}))),
   ("/.well-known/oauth-authorization-server/remotif","GET")=>Ok(Response::json(200,json!({"issuer":ISSUER,"authorization_endpoint":format!("{ISSUER}/oauth/authorize"),"token_endpoint":format!("{ISSUER}/oauth/token"),"response_types_supported":["code"],"grant_types_supported":["authorization_code"],"token_endpoint_auth_methods_supported":["none"],"code_challenge_methods_supported":["S256"],"authorization_response_iss_parameter_supported":true,"scopes_supported":SCOPE.split_whitespace().collect::<Vec<_>>()}))),
   ("/oauth/authorize","GET")=>self.begin(query).map(|(nonce,html)|Response::html(200,html).header("Set-Cookie",&format!("__Host-remotif-consent={nonce}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=300"))),
   ("/oauth/consent","POST") if r.headers.get("content-type").is_some_and(|v|v.split(';').next()==Some("application/x-www-form-urlencoded"))=>self.consent(r),
   ("/oauth/token","POST") if !r.headers.contains_key("authorization")&&r.headers.get("content-type").is_some_and(|v|v.split(';').next()==Some("application/x-www-form-urlencoded"))=>self.token(&r.body),
   _ if path.starts_with("/oauth/")=>Err(invalid()),
   _=>return None,
  };
        Some(response.unwrap_or_else(|_|Response::json(400,json!({"error":"invalid_request"}))).header("Content-Security-Policy","default-src 'none'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'").header("X-Frame-Options","DENY").header("Referrer-Policy","no-referrer").header("X-Content-Type-Options","nosniff"))
    }
}
