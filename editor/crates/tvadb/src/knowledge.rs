//! Pinned community reports for reading. Never a source of executable policy.
use serde::Deserialize;
use std::sync::LazyLock;

pub const COMMIT: &str = "2dddc26058c59f5b308a4064d20b17be1346b105";

#[derive(Deserialize)]
pub struct Upstream {
    pub repository: String,
    pub commit: String,
    pub commit_date: String,
}
#[derive(Deserialize)]
pub struct Profile {
    pub id: String,
    pub title: String,
    pub source: String,
    pub path: String,
    pub sha256: String,
    pub text: String,
}
#[derive(Deserialize)]
pub struct Catalog {
    pub schema_version: u32,
    pub upstream: Upstream,
    pub evidence_only: bool,
    pub profiles: Vec<Profile>,
}
impl Catalog {
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles
            .binary_search_by(|p| p.id.as_str().cmp(id))
            .ok()
            .map(|i| &self.profiles[i])
    }
}

pub fn catalog() -> Result<&'static Catalog, &'static str> {
    static CATALOG: LazyLock<Result<Catalog, ()>> = LazyLock::new(|| {
        let catalog: Catalog = serde_json::from_str(include_str!(
            "../../../../schema/upstream/cleanyourtv/catalog.json"
        ))
        .map_err(|_| ())?;
        let prefix = format!("https://github.com/Gathin23/cleanyourtv/blob/{COMMIT}/");
        if catalog.schema_version != 1
            || !catalog.evidence_only
            || catalog.upstream.repository != "Gathin23/cleanyourtv"
            || catalog.upstream.commit != COMMIT
            || catalog.profiles.is_empty()
            || catalog.profiles.windows(2).any(|p| p[0].id >= p[1].id)
            || catalog.profiles.iter().any(|p| {
                p.id.is_empty()
                    || !p
                        .id
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                    || p.path != format!("examples/{}/debloat.txt", p.id)
                    || p.source != format!("{prefix}{}", p.path)
                    || p.sha256.len() != 64
                    || !p.sha256.bytes().all(|c| c.is_ascii_hexdigit())
                    || p.text.is_empty()
            })
        {
            return Err(());
        }
        Ok(catalog)
    });
    CATALOG.as_ref().map_err(
        |_| "The bundled community notes could not be verified. Cleanup rules are unchanged.",
    )
}
