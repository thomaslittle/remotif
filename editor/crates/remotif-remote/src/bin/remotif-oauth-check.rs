//! One inert HTTP authorization-code/PKCE connection check. No live relay or TV.
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use remotif_remote::{
    contract as c,
    oauth::{Config, OAuth, RESOURCE, SCOPE},
    relay,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::Duration,
};
fn form(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs.iter().copied())
        .finish()
}
fn main() -> c::Result<()> {
    let root = std::env::temp_dir().join(format!("remotif-oauth-inert-{}", c::random_id()?));
    std::fs::create_dir(&root).map_err(|_| "Inert state unavailable")?;
    let owner = "f".repeat(64);
    let callback = "https://chatgpt.com/connector_platform_oauth_redirect";
    let oauth = OAuth::new(Config {
        client_id: "inert-public-client".into(),
        redirect_uri: callback.into(),
        owner_key_sha256: c::key_id(&owner),
    })?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "Inert listener unavailable")?;
    let address = listener.local_addr().unwrap();
    let store = relay::open(&root.join("fixture.journal"))?;
    std::thread::spawn(move || {
        let _ = relay::serve_listener_mode(
            store,
            "inert-old-api-key".into(),
            "inert-connector".into(),
            listener,
            Some(Arc::new(Mutex::new(oauth))),
        );
    });
    let request = |path: &str,
                   method: &str,
                   body: &str,
                   headers: &[(&str, &str)]|
     -> (u16, BTreeMap<String, String>, String) {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: livestreaming.tools\r\nContent-Length: {}\r\n",
            body.len()
        )
        .unwrap();
        for (k, v) in headers {
            write!(stream, "{k}: {v}\r\n").unwrap()
        }
        write!(stream, "\r\n{body}").unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        let mut lines = head.lines();
        let status = lines
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let headers = lines
            .map(|l| {
                let (k, v) = l.split_once(':').unwrap();
                (k.to_ascii_lowercase(), v.trim().to_owned())
            })
            .collect();
        (status, headers, body.into())
    };
    let challenge = request(
        "/mcp",
        "POST",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
        &[("Content-Type", "application/json")],
    );
    assert_eq!(challenge.0, 401);
    assert!(challenge.1["www-authenticate"].contains("resource_metadata="));
    assert_eq!(
        request(
            "/mcp",
            "POST",
            "{}",
            &[("Authorization", "Bearer inert-old-api-key")]
        )
        .0,
        401
    );
    let metadata = request(
        "/.well-known/oauth-protected-resource/remotif/mcp",
        "GET",
        "",
        &[],
    );
    assert_eq!(metadata.0, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&metadata.2).unwrap()["resource"],
        RESOURCE
    );
    let discovery = request(
        "/.well-known/oauth-authorization-server/remotif",
        "GET",
        "",
        &[],
    );
    assert!(discovery.2.contains("S256"));
    let verifier = "v".repeat(64);
    let pkce = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let base = [
        ("client_id", "inert-public-client"),
        ("redirect_uri", callback),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("resource", RESOURCE),
        ("state", "inert-state"),
        ("code_challenge", pkce.as_str()),
        ("code_challenge_method", "S256"),
    ];
    let mut downgrade = base;
    downgrade[7] = ("code_challenge_method", "plain");
    assert_eq!(
        request(
            &format!("/oauth/authorize?{}", form(&downgrade)),
            "GET",
            "",
            &[]
        )
        .0,
        400
    );
    let mut wrong_callback = base;
    wrong_callback[1] = ("redirect_uri", "https://attacker.invalid/callback");
    assert_eq!(
        request(
            &format!("/oauth/authorize?{}", form(&wrong_callback)),
            "GET",
            "",
            &[]
        )
        .0,
        400
    );
    let page = request(&format!("/oauth/authorize?{}", form(&base)), "GET", "", &[]);
    assert_eq!(page.0, 200);
    let cookie = page.1["set-cookie"].split(';').next().unwrap();
    let nonce = cookie.split_once('=').unwrap().1;
    let consent = form(&[
        ("nonce", nonce),
        ("owner_key", &owner),
        ("decision", "approve"),
    ]);
    assert_eq!(
        request(
            "/oauth/consent",
            "POST",
            &consent,
            &[
                ("Content-Type", "application/x-www-form-urlencoded"),
                ("Origin", "https://attacker.invalid"),
                ("Cookie", cookie)
            ]
        )
        .0,
        400
    );
    let approved = request(
        "/oauth/consent",
        "POST",
        &consent,
        &[
            ("Content-Type", "application/x-www-form-urlencoded"),
            ("Origin", "https://livestreaming.tools"),
            ("Cookie", cookie),
        ],
    );
    assert_eq!(approved.0, 303);
    let redirect = url::Url::parse(&approved.1["location"]).unwrap();
    let fields = redirect
        .query_pairs()
        .into_owned()
        .collect::<BTreeMap<_, _>>();
    assert_eq!(fields["state"], "inert-state");
    assert_eq!(fields["iss"], "https://livestreaming.tools/remotif");
    let token_fields = [
        ("grant_type", "authorization_code"),
        ("client_id", "inert-public-client"),
        ("redirect_uri", callback),
        ("code", fields["code"].as_str()),
        ("code_verifier", verifier.as_str()),
        ("resource", RESOURCE),
    ];
    let mut wrong_resource = token_fields;
    wrong_resource[5] = ("resource", "https://attacker.invalid/mcp");
    assert_eq!(
        request(
            "/oauth/token",
            "POST",
            &form(&wrong_resource),
            &[("Content-Type", "application/x-www-form-urlencoded")]
        )
        .0,
        400
    );
    let granted = request(
        "/oauth/token",
        "POST",
        &form(&token_fields),
        &[("Content-Type", "application/x-www-form-urlencoded")],
    );
    assert_eq!(granted.0, 200);
    assert_eq!(
        request(
            "/oauth/token",
            "POST",
            &form(&token_fields),
            &[("Content-Type", "application/x-www-form-urlencoded")]
        )
        .0,
        400
    );
    let token: Value = serde_json::from_str(&granted.2).unwrap();
    assert!(token.get("refresh_token").is_none());
    let bearer = format!("Bearer {}", token["access_token"].as_str().unwrap());
    let discovery = request(
        "/mcp",
        "POST",
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        &[
            ("Content-Type", "application/json"),
            ("Authorization", &bearer),
        ],
    );
    assert_eq!(discovery.0, 200);
    assert!(discovery.2.contains("prepare_field_patch"));
    println!(
        "PASS inert native HTTP OAuth metadata/challenge, legacy-key rejection, S256/callback/Origin/resource guards, owner consent, issuer/state callback, one-use code and scoped authenticated tool discovery. No production credentials, deployed auth, client registration, TV or model action."
    );
    Ok(())
}
