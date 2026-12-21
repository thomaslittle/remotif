//! Remotif Screen: mirror one PC monitor to a Remotif TV over the LAN.
//!
//! The cross-platform half is the wire protocol, the latest-frame sender and
//! the fake receiver used by tests and the measurement CLI. Windows Graphics
//! Capture and the Media Foundation H.264 encoder live behind
//! `#[cfg(target_os = "windows")]`.

pub mod annexb;
pub mod config;
pub mod fake_receiver;
pub mod panic_containment;
pub mod protocol;
pub mod sender;
pub mod sink;
pub mod worker_thread;

#[cfg(target_os = "windows")]
pub mod capture;
#[cfg(target_os = "windows")]
pub mod encode;
#[cfg(target_os = "windows")]
pub mod mf_activate_array;
#[cfg(target_os = "windows")]
pub mod monitor_identity;
#[cfg(target_os = "windows")]
pub mod pipeline;
#[cfg(target_os = "windows")]
pub mod session;
#[cfg(target_os = "windows")]
pub mod virtual_display;

pub use config::{MirrorConfig, MonitorSelector};
pub use sender::{LinkSnapshot, NetworkSink, StreamServer};
pub use sink::{EncodedFrame, EncodedSink, FileSink, SubmitOutcome};
