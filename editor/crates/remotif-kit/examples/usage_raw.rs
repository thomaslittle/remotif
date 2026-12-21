//! Development check: print the raw OriginLM quota pools behind the TV widget.
//!
//! Run: cargo run -p remotif-kit --example usage_raw

fn main() -> Result<(), String> {
    use remotif_kit::Kit;
    let data = remotif_kit::data_dir();
    let mut client = remotif_kit::connect_client(&data, &data, "remotif-usage-raw")?;
    client.discovery.discover(&mut client.rpc, false)?;
    let pools = client
        .rpc
        .call("usage.read", serde_json::json!({}), remotif_kit::CALL)?;
    println!("{}", serde_json::to_string_pretty(&pools).map_err(|e| e.to_string())?);
    Ok(())
}
