//! Development check: print the usage projection the TV widget receives.
//!
//! Run: cargo run -p remotif-kit --example usage

fn main() -> Result<(), String> {
    let value = remotif_kit::usage::read()?;
    println!("{}", serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?);
    Ok(())
}
