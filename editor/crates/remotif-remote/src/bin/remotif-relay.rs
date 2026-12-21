use std::{fs, path::Path};
fn run() -> Result<(), String> {
    let client =
        fs::read_to_string("/run/secrets/client").map_err(|_| "Client credential unavailable")?;
    let connector = fs::read_to_string("/run/secrets/connector")
        .map_err(|_| "Connector credential unavailable")?;
    let (client, connector) = (client.trim().to_owned(), connector.trim().to_owned());
    if client.len() != 64
        || connector.len() != 64
        || client == connector
        || !client
            .bytes()
            .chain(connector.bytes())
            .all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid dedicated credentials".into());
    }
    // Explicit approved mount enables OAuth. No production config is generated here.
    let path = Path::new("/run/secrets/oauth-owner-config.json");
    if std::env::var("REMOTIF_REQUIRE_OAUTH").as_deref() == Ok("1") && !path.exists() {
        return Err("Required approved OAuth configuration unavailable".into());
    }
    let oauth = if path.exists() {
        Some(remotif_remote::oauth::OAuth::load(path)?)
    } else {
        None
    };
    remotif_remote::relay::serve_with_oauth(
        remotif_remote::relay::open(Path::new("/state/relay.journal"))?,
        client,
        connector,
        "0.0.0.0:8080",
        oauth,
    )
}
fn main() {
    if run().is_err() {
        eprintln!(
            "Native relay unavailable; inspect owned service state (no request/secret logged)."
        );
        std::process::exit(1)
    }
}
