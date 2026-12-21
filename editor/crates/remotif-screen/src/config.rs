//! Capture selection and stream settings.

/// Which codec the sender puts on the wire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenCodec {
    #[default]
    H264,
    Hevc,
}

impl ScreenCodec {
    pub fn protocol_byte(self) -> u8 {
        match self {
            Self::H264 => crate::protocol::CODEC_H264,
            Self::Hevc => crate::protocol::CODEC_HEVC,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::Hevc => "HEVC",
        }
    }
}

/// Which monitor to mirror. An index is resolved against the active topology
/// once, before capture starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MonitorSelector {
    Index(usize),
    StableId(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorConfig {
    pub monitor: MonitorSelector,
    pub frame_rate: u32,
    /// Average bits per second. CBR is requested; the encoder's own floor is
    /// reported in the logs.
    pub bitrate: u32,
    pub keyframe_seconds: u32,
    pub show_cursor: bool,
    pub codec: ScreenCodec,
}

impl Default for MirrorConfig {
    fn default() -> Self {
        Self {
            monitor: MonitorSelector::Index(0),
            frame_rate: 60,
            bitrate: 12_000_000,
            keyframe_seconds: 2,
            show_cursor: true,
            codec: ScreenCodec::H264,
        }
    }
}

impl MirrorConfig {
    pub fn duration_of_keyframe(&self) -> u32 {
        self.keyframe_seconds.max(1) * self.frame_rate.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyframe_interval_is_frames_not_seconds() {
        let config = MirrorConfig {
            frame_rate: 60,
            keyframe_seconds: 2,
            ..MirrorConfig::default()
        };
        assert_eq!(config.duration_of_keyframe(), 120);
    }
}
