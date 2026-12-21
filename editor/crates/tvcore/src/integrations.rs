//! Sanitized integration v1 contracts. No credentials, OAuth execution or mutation authority.
//! Time fields are Unix epoch milliseconds; all wire integers fit exactly in JavaScript.
//! Use `parse_snapshot`/`parse` at transport boundaries; only trusted native stores supply grants.
use serde::{
    de::{self, DeserializeOwned, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BYTES: usize = 32768;
pub const MAX_ENTRIES: usize = 50;
pub const MAX_DISPLAY_CODE_POINTS: usize = 256;
pub const MAX_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceId {
    FollowerCount,
    RecentFollowers,
    CreatorGoals,
    FollowAlerts,
}
impl SourceId {
    pub fn field(self) -> &'static str {
        match self {
            Self::FollowerCount => "count",
            Self::RecentFollowers => "followers",
            Self::CreatorGoals => "goals",
            Self::FollowAlerts => "events",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    LocalWidget,
    Mcp,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Ready,
    Stale,
    Unavailable,
    ReconnectRequired,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeOwner {
    Tv,
    Desktop,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    DeviceCode,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationError {
    SetupRequired,
    NotAuthorized,
    StaleRevision,
    WrongTarget,
    Expired,
    Cancelled,
    ReconnectRequired,
    Unavailable,
    InvalidData,
}
impl std::fmt::Display for IntegrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::SetupRequired => "setup_required",
            Self::NotAuthorized => "not_authorized",
            Self::StaleRevision => "stale_revision",
            Self::WrongTarget => "wrong_target",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
            Self::ReconnectRequired => "reconnect_required",
            Self::Unavailable => "unavailable",
            Self::InvalidData => "invalid_data",
        })
    }
}
impl std::error::Error for IntegrationError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderDescriptor {
    pub provider: String,
    pub display_name: String,
    pub runtime_owner: RuntimeOwner,
    pub auth_method: AuthMethod,
    pub capability_scopes: BTreeMap<SourceId, BTreeSet<String>>,
    pub source_schemas: BTreeMap<SourceId, u32>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountConnection {
    pub provider: String,
    pub account_id: String,
    pub display_identity: String,
    pub granted_capabilities: BTreeSet<SourceId>,
    pub health: Status,
    pub connected_at: u64,
    pub updated_at: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceBinding {
    pub schema_version: u32,
    pub provider: String,
    pub account_id: String,
    pub source_id: SourceId,
    pub fields: BTreeSet<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceGrants {
    pub provider: String,
    pub account_id: String,
    pub revision: u64,
    pub authorized_sources: BTreeSet<SourceId>,
    pub local_sources: BTreeMap<SourceId, BTreeSet<String>>,
    pub mcp_sources: BTreeMap<SourceId, BTreeSet<String>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSnapshot {
    pub schema_version: u32,
    pub provider: String,
    pub account_id: String,
    pub source_id: SourceId,
    pub revision: u64,
    pub observed_at: u64,
    pub fetched_at: u64,
    pub stale_after: u64,
    pub status: Status,
    pub data: SourceData,
}
/// Optional typed source fields preserve unknown/missing values; omission is never zero.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub followers: Option<Vec<Follower>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goals: Option<Vec<Goal>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<FollowEvent>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Follower {
    pub user_id: String,
    pub display_name: String,
    pub followed_at: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    pub id: String,
    pub description: String,
    pub r#type: String,
    pub current: u64,
    pub target: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowEvent {
    pub id: String,
    pub user_id: String,
    pub display_name: String,
    pub followed_at: u64,
}

pub trait Validate {
    fn validate(&self) -> Result<(), IntegrationError>;
}
fn require(ok: bool) -> Result<(), IntegrationError> {
    if ok {
        Ok(())
    } else {
        Err(IntegrationError::InvalidData)
    }
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
}
fn display(s: &str) -> bool {
    s == sanitize_display(s)
}
fn number(n: u64) -> bool {
    n <= MAX_INTEGER
}
fn source_fields(source: SourceId, fields: &BTreeSet<String>) -> bool {
    fields.len() == 1 && fields.contains(source.field())
}
fn identities(provider: &str, account: &str) -> bool {
    identifier(provider) && identifier(account)
}
impl Validate for SourceBinding {
    fn validate(&self) -> Result<(), IntegrationError> {
        require(
            self.schema_version == 1
                && identities(&self.provider, &self.account_id)
                && source_fields(self.source_id, &self.fields),
        )
    }
}
impl Validate for SourceGrants {
    fn validate(&self) -> Result<(), IntegrationError> {
        require(
            identities(&self.provider, &self.account_id)
                && number(self.revision)
                && self
                    .local_sources
                    .iter()
                    .chain(&self.mcp_sources)
                    .all(|(s, f)| f.is_empty() || source_fields(*s, f)),
        )
    }
}
impl Validate for AccountConnection {
    fn validate(&self) -> Result<(), IntegrationError> {
        require(
            identities(&self.provider, &self.account_id)
                && display(&self.display_identity)
                && number(self.connected_at)
                && number(self.updated_at),
        )
    }
}
impl Validate for ProviderDescriptor {
    fn validate(&self) -> Result<(), IntegrationError> {
        require(
            identifier(&self.provider)
                && display(&self.display_name)
                && self.source_schemas.values().all(|v| *v == 1)
                && self.capability_scopes.values().all(|scopes| {
                    scopes.iter().all(|s| {
                        matches!(
                            s.as_str(),
                            "moderator:read:followers" | "channel:read:goals"
                        )
                    })
                }),
        )
    }
}
impl Validate for SourceSnapshot {
    fn validate(&self) -> Result<(), IntegrationError> {
        require(
            self.schema_version == 1
                && identities(&self.provider, &self.account_id)
                && [
                    self.revision,
                    self.observed_at,
                    self.fetched_at,
                    self.stale_after,
                ]
                .into_iter()
                .all(number)
                && self.observed_at <= self.fetched_at
                && self.fetched_at <= self.stale_after,
        )?;
        let data = serde_json::to_value(&self.data).map_err(|_| IntegrationError::InvalidData)?;
        require(
            data.as_object()
                .is_some_and(|d| d.keys().all(|k| k == self.source_id.field())),
        )?;
        require(self.data.count.is_none_or(number))?;
        if let Some(items) = &self.data.followers {
            require(
                items.len() <= MAX_ENTRIES
                    && items.iter().all(|v| {
                        identifier(&v.user_id) && display(&v.display_name) && number(v.followed_at)
                    }),
            )?;
        }
        if let Some(items) = &self.data.goals {
            require(
                items.len() <= MAX_ENTRIES
                    && items.iter().all(|v| {
                        identifier(&v.id)
                            && display(&v.description)
                            && identifier(&v.r#type)
                            && number(v.current)
                            && number(v.target)
                    }),
            )?;
        }
        if let Some(items) = &self.data.events {
            require(
                items.len() <= MAX_ENTRIES
                    && items.iter().all(|v| {
                        identifier(&v.id)
                            && identifier(&v.user_id)
                            && display(&v.display_name)
                            && number(v.followed_at)
                    }),
            )?;
        }
        require(
            serde_json::to_vec(self)
                .map_err(|_| IntegrationError::InvalidData)?
                .len()
                <= MAX_BYTES,
        )
    }
}

/// Three-argument read defaults to MCP. Local widgets must explicitly choose their audience.
pub fn read(
    binding: &SourceBinding,
    grants: &SourceGrants,
    snapshot: &SourceSnapshot,
) -> Result<SourceSnapshot, IntegrationError> {
    read_for(binding, Audience::Mcp, grants, snapshot)
}
pub fn read_for(
    b: &SourceBinding,
    audience: Audience,
    g: &SourceGrants,
    s: &SourceSnapshot,
) -> Result<SourceSnapshot, IntegrationError> {
    b.validate()?;
    g.validate()?;
    s.validate()?;
    let fields = match audience {
        Audience::Mcp => &g.mcp_sources,
        Audience::LocalWidget => &g.local_sources,
    }
    .get(&b.source_id);
    if b.provider != g.provider
        || b.provider != s.provider
        || b.account_id != g.account_id
        || b.account_id != s.account_id
        || b.source_id != s.source_id
        || !g.authorized_sources.contains(&b.source_id)
        || !fields.is_some_and(|f| b.fields.is_subset(f))
    {
        return Err(IntegrationError::NotAuthorized);
    }
    // V1 deliberately exposes only the single typed field belonging to this source.
    Ok(s.clone())
}

/// Duplicate JSON keys must be rejected before Serde can collapse them into a map.
struct StrictValue(Value);
impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct StrictVisitor;
        impl<'de> Visitor<'de> for StrictVisitor {
            type Value = StrictValue;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("bounded integration JSON")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut m: M) -> Result<Self::Value, M::Error> {
                let mut out = serde_json::Map::new();
                while let Some((k, v)) = m.next_entry::<String, StrictValue>()? {
                    if out.insert(k, v.0).is_some() {
                        return Err(de::Error::custom("invalid_data"));
                    }
                }
                Ok(StrictValue(Value::Object(out)))
            }
            fn visit_seq<S: SeqAccess<'de>>(self, mut s: S) -> Result<Self::Value, S::Error> {
                let mut out = Vec::new();
                while let Some(v) = s.next_element::<StrictValue>()? {
                    if out.len() >= MAX_ENTRIES {
                        return Err(de::Error::custom("invalid_data"));
                    }
                    out.push(v.0);
                }
                Ok(StrictValue(Value::Array(out)))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(StrictValue(Value::String(v.into())))
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(StrictValue(Value::Bool(v)))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                if number(v) {
                    Ok(StrictValue(v.into()))
                } else {
                    Err(E::custom("invalid_data"))
                }
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                if v >= 0 {
                    self.visit_u64(v as u64)
                } else {
                    Err(E::custom("invalid_data"))
                }
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Err(E::custom("invalid_data"))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictValue(Value::Null))
            }
        }
        d.deserialize_any(StrictVisitor)
    }
}
fn check_tree(value: &Value, depth: usize) -> Result<(), IntegrationError> {
    require(depth <= 24)?;
    match value {
        Value::Object(o) => {
            for (key, v) in o {
                require(!v.is_null() || key == "count")?;
                check_tree(v, depth + 1)?;
            }
            if let (Some(source), Some(data)) = (o.get("source_id"), o.get("data")) {
                let source: SourceId = serde_json::from_value(source.clone())
                    .map_err(|_| IntegrationError::InvalidData)?;
                require(
                    data.as_object()
                        .is_some_and(|d| d.keys().all(|k| k == source.field())),
                )?;
            }
        }
        Value::Array(a) => {
            for v in a {
                check_tree(v, depth + 1)?;
            }
            if a.iter().all(Value::is_string) {
                require(
                    a.iter()
                        .map(|v| v.as_str().unwrap())
                        .collect::<BTreeSet<_>>()
                        .len()
                        == a.len(),
                )?;
            }
        }
        Value::String(s) => require(display(s))?,
        _ => (),
    }
    Ok(())
}
pub fn parse<T: DeserializeOwned + Serialize + Validate>(
    json: &str,
) -> Result<T, IntegrationError> {
    require(json.len() <= MAX_BYTES)?;
    let tree: StrictValue =
        serde_json::from_str(json).map_err(|_| IntegrationError::InvalidData)?;
    check_tree(&tree.0, 0)?;
    let value: T = serde_json::from_value(tree.0).map_err(|_| IntegrationError::InvalidData)?;
    value.validate()?;
    Ok(value)
}
pub fn parse_snapshot(json: &str) -> Result<SourceSnapshot, IntegrationError> {
    parse(json)
}
pub fn to_json<T: Serialize + Validate>(value: &T) -> Result<String, IntegrationError> {
    value.validate()?;
    let json = serde_json::to_string(value).map_err(|_| IntegrationError::InvalidData)?;
    require(json.len() <= MAX_BYTES)?;
    Ok(json)
}
pub fn sanitize_display(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !is_format(*c))
        .take(MAX_DISPLAY_CODE_POINTS)
        .collect()
}
fn is_format(c: char) -> bool {
    matches!(c as u32, 0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x890..=0x891 | 0x8e2 | 0x180e | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x2064 | 0x2066..=0x206f | 0xfeff | 0xfff9..=0xfffb | 0x110bd | 0x110cd | 0x13430..=0x1343f | 0x1bca0..=0x1bca3 | 0x1d173..=0x1d17a | 0xe0001 | 0xe0020..=0xe007f)
}
pub fn twitch_descriptor() -> ProviderDescriptor {
    ProviderDescriptor {
        provider: "twitch".into(),
        display_name: "Twitch".into(),
        runtime_owner: RuntimeOwner::Tv,
        auth_method: AuthMethod::DeviceCode,
        capability_scopes: BTreeMap::from([
            (SourceId::FollowerCount, BTreeSet::new()),
            (
                SourceId::RecentFollowers,
                BTreeSet::from(["moderator:read:followers".into()]),
            ),
            (
                SourceId::CreatorGoals,
                BTreeSet::from(["channel:read:goals".into()]),
            ),
            (
                SourceId::FollowAlerts,
                BTreeSet::from(["moderator:read:followers".into()]),
            ),
        ]),
        source_schemas: [
            SourceId::FollowerCount,
            SourceId::RecentFollowers,
            SourceId::CreatorGoals,
            SourceId::FollowAlerts,
        ]
        .into_iter()
        .map(|s| (s, 1))
        .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../schema/fixtures/integrations")
                .join(format!("{name}.json")),
        )
        .unwrap()
    }
    #[test]
    fn integrations_shared_fixtures() {
        let schema: Value =
            serde_json::from_str(include_str!("../../../../schema/integrations/v1.json")).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        for name in [
            "count-zero",
            "count-missing",
            "count-null",
            "followers",
            "followers-markup-near-limit",
            "goals-empty",
            "goals",
            "alerts",
        ] {
            let json = fixture(name);
            let s = parse_snapshot(&json).unwrap();
            assert!(
                validator.is_valid(&serde_json::from_str::<Value>(&json).unwrap()),
                "{name}"
            );
            assert_eq!(s, parse_snapshot(&to_json(&s).unwrap()).unwrap());
        }
        assert_eq!(
            Some(0),
            parse_snapshot(&fixture("count-zero")).unwrap().data.count
        );
        assert_eq!(
            None,
            parse_snapshot(&fixture("count-missing"))
                .unwrap()
                .data
                .count
        );
        assert_eq!(
            Status::Ready,
            parse_snapshot(&fixture("goals-empty")).unwrap().status
        );
        for name in [
            "invalid-version",
            "invalid-secret",
            "invalid-text",
            "invalid-source-data",
            "invalid-entries",
            "invalid-null-list",
            "invalid-wrong-source-null",
            "invalid-format",
            "invalid-new-format",
            "invalid-display-length",
        ] {
            let json = fixture(name);
            assert_eq!(
                Err(IntegrationError::InvalidData),
                parse_snapshot(&json),
                "{name}"
            );
            assert!(
                !validator.is_valid(&serde_json::from_str::<Value>(&json).unwrap()),
                "{name}"
            );
        }
    }
    #[test]
    fn integrations_bounds_and_secrets() {
        assert_eq!(
            "hi<script>literal</script>",
            sanitize_display("hi\n<script>literal</script>")
        );
        assert_eq!(256, sanitize_display(&"😀".repeat(257)).chars().count());
        let json = fixture("count-zero");
        for bad in [
            format!("{}{json}", " ".repeat(MAX_BYTES + 1)),
            json.replace("\"count\": 0", "\"count\": -1"),
            json.replace("\"count\": 0", "\"count\": 1.5"),
            json.replace("\"count\": 0", "\"count\": 9007199254740992"),
            json.replace("\"count\": 0", "\"count\": 0, \"count\": 1"),
        ] {
            assert_eq!(Err(IntegrationError::InvalidData), parse_snapshot(&bad));
        }
        let serialized = to_json(&parse_snapshot(&fixture("followers")).unwrap()).unwrap();
        assert!(!serialized.contains("token"));
        assert!(!serialized.contains("device_code"));
        assert_eq!(
            Err(IntegrationError::InvalidData),
            parse::<AccountConnection>("{\"access_token\":\"secret\"}")
        );
        assert!(twitch_descriptor().capability_scopes[&SourceId::FollowerCount].is_empty());
    }
    #[test]
    fn integrations_near_limit_markup_serialization_and_disclosure() {
        let snapshot = parse_snapshot(&fixture("followers-markup-near-limit")).unwrap();
        let json = to_json(&snapshot).unwrap();
        assert!(json.len() <= MAX_BYTES);
        assert!(json.contains(&"<".repeat(256)));
        assert!(!json.contains("\\u003c"));
        assert_eq!(snapshot, parse_snapshot(&json).unwrap());
        let binding = SourceBinding {
            schema_version: 1,
            provider: "twitch".into(),
            account_id: "synthetic-account".into(),
            source_id: SourceId::RecentFollowers,
            fields: BTreeSet::from(["followers".into()]),
        };
        let grants = SourceGrants {
            provider: "twitch".into(),
            account_id: "synthetic-account".into(),
            revision: 1,
            authorized_sources: BTreeSet::from([SourceId::RecentFollowers]),
            local_sources: BTreeMap::new(),
            mcp_sources: BTreeMap::from([(SourceId::RecentFollowers, binding.fields.clone())]),
        };
        assert_eq!(snapshot, read(&binding, &grants, &snapshot).unwrap());
        let mut oversized = snapshot;
        for follower in oversized.data.followers.as_mut().unwrap() {
            follower.display_name = "😀".repeat(256);
        }
        assert_eq!(Err(IntegrationError::InvalidData), to_json(&oversized));
    }
    #[test]
    fn integrations_disclosure() {
        let snapshot = parse_snapshot(&fixture("count-zero")).unwrap();
        let binding = SourceBinding {
            schema_version: 1,
            provider: "twitch".into(),
            account_id: "synthetic-account".into(),
            source_id: SourceId::FollowerCount,
            fields: BTreeSet::from(["count".into()]),
        };
        let mut grants = SourceGrants {
            provider: "twitch".into(),
            account_id: "synthetic-account".into(),
            revision: 2,
            authorized_sources: BTreeSet::from([SourceId::FollowerCount]),
            local_sources: BTreeMap::from([(SourceId::FollowerCount, binding.fields.clone())]),
            mcp_sources: BTreeMap::new(),
        };
        assert_eq!(
            Err(IntegrationError::NotAuthorized),
            read(&binding, &grants, &snapshot)
        );
        assert_eq!(
            Some(0),
            read_for(&binding, Audience::LocalWidget, &grants, &snapshot)
                .unwrap()
                .data
                .count
        );
        grants
            .mcp_sources
            .insert(SourceId::FollowerCount, BTreeSet::new());
        assert_eq!(
            Err(IntegrationError::NotAuthorized),
            read(&binding, &grants, &snapshot)
        );
        grants.mcp_sources = grants.local_sources.clone();
        assert!(read(&binding, &grants, &snapshot).is_ok());
        let mut wrong = binding.clone();
        wrong.account_id = "other-account".into();
        assert_eq!(
            Err(IntegrationError::NotAuthorized),
            read(&wrong, &grants, &snapshot)
        );
        grants.authorized_sources.clear();
        assert_eq!(
            Err(IntegrationError::NotAuthorized),
            read(&binding, &grants, &snapshot)
        );
    }
}
