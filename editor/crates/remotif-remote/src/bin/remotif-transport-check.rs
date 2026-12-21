//! One inert native transport/action fixture. Not a TV control or acceptance command.
use remotif_remote::{
    connector::{Backend, Home},
    contract as c, relay,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
struct Fixture(Arc<AtomicBool>);
impl Backend for Fixture {
    fn call(&mut self, name: &str, args: Value) -> c::Result<Value> {
        Ok(match name {
            "read_capabilities" => {
                json!({"revision":21,"document":{"texts":[{"id":"title","text":"Hello"}]}})
            }
            "propose_scene" => {
                assert_eq!(args["document"]["texts"][0]["text"], "Hi");
                json!({"proposal_id":"fixture-proposal"})
            }
            "validate_scene" => json!({"valid":true}),
            "preview_scene" => json!({"preview_hash":"a".repeat(64)}),
            "request_native_review" => {
                while !self.0.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                json!({"transaction_id":"fixture-tx","state":"needs_reconciliation"})
            }
            "native_review_status" => {
                json!({"transaction_id":"fixture-tx","state":"verified","revision":22,"current_matches":true})
            }
            "propose_undo" => json!({"proposal_id":"fixture-undo"}),
            _ => return Err("Unexpected fixture action".into()),
        })
    }
}
fn main() -> c::Result<()> {
    let root = std::env::temp_dir().join(format!("remotif-inert-{}", c::random_id()?));
    std::fs::create_dir(&root).map_err(|_| "Fixture directory unavailable")?;
    let release = Arc::new(AtomicBool::new(false));
    let home = Home::open(
        Fixture(release.clone()),
        "fixture-tv".into(),
        &root.join("home.journal"),
        "fixture-binding",
    )?;
    home.invoke("prepare_field_patch",&json!({"base_revision":21,"changes":[{"path":"/texts/0/text","expected":"Hello","value":"Hi"}]}))?;
    let args = json!({"proposal_id":"fixture-proposal","preview_hash":"a".repeat(64),"idempotency_key":"fixture-key"});
    let start = Instant::now();
    let op = home.invoke("request_scene_apply", &args)?;
    assert!(start.elapsed() < Duration::from_millis(100));
    assert_eq!(home.invoke("request_scene_apply", &args)?, op);
    let mut conflict = args.clone();
    conflict["preview_hash"] = json!("b".repeat(64));
    assert!(home.invoke("request_scene_apply", &conflict).is_err());
    let status = home.invoke(
        "operation_status",
        &json!({"operation_id":op["operation_id"]}),
    )?;
    assert_eq!(status["delivery_state"], "delivering");
    release.store(true, Ordering::Release);
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "Inert listener unavailable")?;
    let address = listener.local_addr().unwrap();
    let state = relay::open(&root.join("relay.journal"))?;
    std::thread::spawn(move || {
        let _ = relay::serve_listener(
            state,
            "fixture-client".into(),
            "fixture-connector".into(),
            listener,
        );
    });
    let request = |token: &str, method: &str| -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":{}}).to_string();
        write!(stream,"POST /mcp HTTP/1.1\r\nHost: livestreaming.tools\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    };
    assert!(request("wrong", "initialize").starts_with("HTTP/1.1 401"));
    assert!(request("fixture-client", "initialize").contains("2025-06-18"));
    let listing = request("fixture-client", "tools/list");
    assert!(listing.contains("prepare_field_patch"));
    assert!(!listing.contains("request_native_review"));
    println!(
        "PASS native bounded HTTP/auth/discovery, exact scalar patch, immediate pending identity and duplicate identity. No actual TV, credential, model or public connection used."
    );
    Ok(())
}
