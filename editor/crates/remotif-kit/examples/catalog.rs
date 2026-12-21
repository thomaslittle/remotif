//! Development check: print the OriginLM catalog Motif builds, with identity.
//!
//! Run: cargo run -p remotif-kit --example catalog
//! Read-only: passive discovery plus provider metadata probes, then snapshot and
//! selection resolution. No session, grant or TV operation is performed.

fn main() -> Result<(), String> {
    let data = remotif_kit::data_dir();
    let workspace = data.join("composer-workspace");
    std::fs::create_dir_all(&workspace).map_err(|error| error.to_string())?;
    let mut client = remotif_kit::connect_client(&workspace, &data, "remotif-catalog-check")?;
    let catalog = client.discovery.discover(&mut client.rpc, true)?;
    println!("providers: {:?}", catalog.providers);
    println!("host_mcp={} native_tools={}", catalog.host_mcp, catalog.native_tools);
    for notice in &catalog.notices {
        println!("notice: {notice}");
    }
    println!("models: {}", catalog.models.len());
    for model in &catalog.models {
        println!(
            "{} | {} | conn={} | account={:?} | eligible={} | tools={} | paid={} | reason={}",
            model.provider,
            model.name,
            model.connection_id,
            model.connection_label,
            model.eligible,
            model.host_tools,
            model.paid,
            model.reason
        );
    }
    Ok(())
}
