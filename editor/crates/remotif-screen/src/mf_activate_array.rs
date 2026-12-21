//! Owns both layers returned by `MFTEnumEx`: the COM references and the
//! task-memory allocation that contains them.
//!
//! Ported from Crntly Desktop's `engine/media-engine/src/mf_activate_array.rs`
//! (MIT, Copyright (c) 2026 livestreaming.tools).

use windows::Win32::Media::MediaFoundation::IMFActivate;

pub(crate) struct ActivateArray {
    raw: *mut Option<IMFActivate>,
    count: usize,
}

impl ActivateArray {
    pub(crate) fn new(raw: *mut Option<IMFActivate>, count: u32) -> Self {
        Self {
            raw,
            count: count as usize,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.raw.is_null() || self.count == 0
    }

    pub(crate) fn as_slice(&self) -> &[Option<IMFActivate>] {
        if self.raw.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.raw, self.count) }
        }
    }
}

impl Drop for ActivateArray {
    fn drop(&mut self) {
        if self.raw.is_null() {
            return;
        }
        unsafe {
            for activate in std::slice::from_raw_parts_mut(self.raw, self.count) {
                let _ = activate.take();
            }
            windows::Win32::System::Com::CoTaskMemFree(Some(self.raw.cast()));
        }
    }
}
