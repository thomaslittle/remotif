//! Live check for the community client.
//!
//! Run: cargo run -p remotif-kit --example community
//!
//! Uses the repository's development session file (`.community-session.json`)
//! or `REMOTIF_COMMUNITY_SESSION`. It exercises exactly the calls the app makes:
//! refresh, list, publish, vote, comment, read back, then withdraws the test row.
use remotif_kit::community::{self, Client, PublishRequest, Sort};
use serde_json::json;

fn main() {
    if let Err(error) = run() {
        eprintln!("community: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let path = std::env::var_os("REMOTIF_COMMUNITY_SESSION")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(".community-session.json"));
    let mut session = Client::load_session(&path)?
        .ok_or("No community session. Run `node scripts/community-auth.mjs` first.")?;
    println!("session: {}", session.label());

    let mut client = Client::new(&session.host)?.with_session(session.clone());
    session = client.refresh()?;
    Client::save_session(&path, &session)?;
    client = Client::new(&session.host)?.with_session(session.clone());
    println!("refreshed: {}", session.label());

    let current = client.list(Sort::New, "", None)?;
    println!("feed: {} published designs", current.len());

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let title = format!("Client check {stamp}");
    let document =
        json!({"schemaVersion":1,"meta":{"id":format!("client-check-{stamp}"),"name":title}});
    let request = PublishRequest {
        slug: community::slugify(&format!("client-check-{stamp}")),
        title: title.clone(),
        summary: "Temporary row written by the client check.".into(),
        kind: "design".into(),
        document: document.clone(),
        document_sha256: {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(serde_json::to_vec(&document).unwrap_or_default());
            format!("{:x}", hasher.finalize())
        },
        tags: vec!["check".into()],
    };
    let published = client.publish(&request)?;
    println!("published: {} ({})", published.title, published.slug);

    client.vote(&published.id, 1)?;
    client.comment(&published.id, "Written by the client check.")?;
    let found = client.get(&published.slug)?;
    let comments = client.comments(&published.id)?;
    println!(
        "readback: score {} · upvotes {} · my vote {} · {} comment(s)",
        found.score,
        found.upvotes,
        found.my_vote,
        comments.len()
    );
    if found.score != 1 || found.my_vote != 1 || comments.len() != 1 {
        return Err("The community backend did not return the written state.".into());
    }

    client.delete(&published.id)?;
    let after = client.get(&published.slug);
    println!(
        "withdrawn: {}",
        if after.is_err() {
            "gone"
        } else {
            "STILL LISTED"
        }
    );
    if after.is_ok() {
        return Err("The withdrawn design is still listed.".into());
    }
    let top = client.list(Sort::Top, "", Some("check"))?;
    println!("feed after: {} designs tagged check", top.len());
    Ok(())
}
