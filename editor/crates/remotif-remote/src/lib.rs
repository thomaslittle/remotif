//! Narrow native remote scene connection; no device/shell/filesystem tools.
#[cfg(feature = "connector")]
pub mod connector;
pub mod contract;
pub mod http;
pub mod oauth;
pub mod relay;
pub mod store;
