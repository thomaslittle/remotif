//! The Remotif virtual monitor: finding it, sizing it, and placing it.
//!
//! Extended desktop needs a display Windows believes exists. The MIT
//! Virtual-Display-Driver provides one ("VDD by MTT"); this module treats it as
//! an ordinary monitor afterwards, so capture and encoding are unchanged. The
//! driver is installed once; everything here is a live display configuration
//! change that Windows keeps in the registry.
//!
//! Placement is right of the existing physical desktop, aligned with the primary.
//! The monitor is active only while an AttachedDisplay session owns it.

use crate::monitor_identity::{self, MonitorInfo};

/// Friendly name the driver reports on the test machine.
pub const NAME_MARKER: &str = "VDD by MTT";
/// The EDID descriptor inside the stable target path.
pub const ID_MARKER: &str = "MTT1337";
/// The size a second monitor starts at.
pub const DEFAULT_SIZE: (u32, u32) = (1920, 1080);
/// The rate a second monitor starts at.
pub const DEFAULT_HZ: u32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.left + self.width as i32
    }
}

impl From<&MonitorInfo> for Rect {
    fn from(monitor: &MonitorInfo) -> Self {
        Self {
            left: monitor.left,
            top: monitor.top,
            width: monitor.width,
            height: monitor.height,
        }
    }
}

/// Where a second display goes: immediately right of `primary`, top-aligned.
pub fn right_of(primary: Rect) -> (i32, i32) {
    (primary.right(), primary.top)
}

/// Whether this monitor is the Remotif virtual display.
pub fn is_virtual(monitor: &MonitorInfo) -> bool {
    monitor.friendly_name.contains(NAME_MARKER) || monitor.stable_id.contains(ID_MARKER)
}

/// The virtual monitor, when the driver is installed and attached.
pub fn find() -> Result<Option<MonitorInfo>, String> {
    Ok(monitor_identity::list_monitors()?
        .into_iter()
        .find(is_virtual))
}

/// The primary display, which Windows always anchors at (0, 0).
pub fn primary() -> Result<Option<MonitorInfo>, String> {
    Ok(monitor_identity::list_monitors()?
        .into_iter()
        .find(|monitor| monitor.left == 0 && monitor.top == 0))
}

/// Activate the virtual monitor beside the physical desktop at the requested mode.
///
/// Returns the monitor as Windows reports it afterwards, so the caller captures
/// what was actually configured rather than what was asked for.
#[cfg(target_os = "windows")]
pub fn attach(size: (u32, u32), hz: u32) -> Result<MonitorInfo, String> {
    sys::enable()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let monitor = loop {
        if let Some(monitor) = find()? {
            break monitor;
        }
        if std::time::Instant::now() >= deadline {
            return Err("Windows did not expose the activated virtual display.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let name = monitor.gdi_device_name;
    let primary = primary()?.ok_or("No primary display was found.")?;
    let left = monitor_identity::list_monitors()?
        .iter()
        .filter(|monitor| !is_virtual(monitor))
        .map(|monitor| Rect::from(monitor).right())
        .max()
        .unwrap_or(primary.width as i32);
    let top = primary.top;
    sys::ensure_mode(&name, size.0, size.1, hz, left, top)?;
    // The desktop takes a moment to report the new mode, so read back until it
    // agrees instead of returning whatever the first enumeration saw.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let mut stable_since = None;
    loop {
        if let Some(placed) = find()?
            && placed.width == size.0
            && placed.height == size.1
            && placed.left == left
            && placed.top == top
        {
            let since = stable_since.get_or_insert_with(std::time::Instant::now);
            if since.elapsed() >= std::time::Duration::from_millis(750) {
                return Ok(placed);
            }
        } else {
            stable_since = None;
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(format!(
        "Windows did not activate the virtual display at {}x{} @ {hz} Hz.",
        size.0, size.1
    ))
}

#[cfg(not(target_os = "windows"))]
pub fn attach(_size: (u32, u32), _hz: u32) -> Result<MonitorInfo, String> {
    Err("extended desktop is Windows only".into())
}

/// A display owned by one active feature session.
pub struct AttachedDisplay {
    pub monitor: MonitorInfo,
}

impl AttachedDisplay {
    pub fn new(size: (u32, u32), hz: u32) -> Result<Self, String> {
        match attach(size, hz) {
            Ok(monitor) => Ok(Self { monitor }),
            Err(error) => {
                let _ = detach();
                Err(error)
            }
        }
    }
}

impl Drop for AttachedDisplay {
    fn drop(&mut self) {
        if let Err(error) = detach() {
            eprintln!("remotif-screen: detach virtual display: {error}");
        }
    }
}

/// Remove only the Remotif virtual monitor from the active desktop.
pub fn detach() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if let Some(monitor) = find()? {
        sys::detach(&monitor.gdi_device_name)?;
        if find()?.is_some() {
            return Err("Windows still reports the virtual monitor as active.".into());
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
mod sys {
    use std::mem::size_of;

    use windows::Win32::Graphics::Gdi::{
        CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
        DM_BITSPERPEL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, DM_POSITION,
        ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW,
    };
    use windows::core::PCWSTR;

    pub fn enable() -> Result<(), String> {
        use windows::Win32::Devices::Display::*;
        const DISPLAYCONFIG_PATH_ACTIVE: u32 = 1;
        const DISPLAYCONFIG_PATH_MODE_IDX_INVALID: u32 = u32::MAX;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        let mut path_count = 0;
        let mut mode_count = 0;
        // SAFETY: sized count outputs.
        let result =
            unsafe { GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut path_count, &mut mode_count) };
        if result != ERROR_SUCCESS {
            return Err(format!("Read display configuration: {}", result.0));
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: buffers have the sizes returned by Windows.
        let result = unsafe {
            QueryDisplayConfig(
                QDC_ALL_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if result != ERROR_SUCCESS {
            return Err(format!("Read display paths: {}", result.0));
        }
        paths.truncate(path_count as usize);
        modes.truncate(mode_count as usize);
        let mut selected: Vec<_> = paths
            .iter()
            .filter(|p| p.flags & DISPLAYCONFIG_PATH_ACTIVE != 0)
            .copied()
            .collect();
        let mut virtual_path = None;
        for path in paths {
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            // SAFETY: sized device-info buffer.
            if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0
                && (text(&target.monitorFriendlyDeviceName).contains(super::NAME_MARKER)
                    || text(&target.monitorDevicePath).contains(super::ID_MARKER))
            {
                if path.flags & DISPLAYCONFIG_PATH_ACTIVE != 0 {
                    return Ok(());
                }
                virtual_path = Some(path);
                break;
            }
        }
        let mut path =
            virtual_path.ok_or("The virtual display has no available Windows display path.")?;
        path.flags |= DISPLAYCONFIG_PATH_ACTIVE;
        path.sourceInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
        path.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
        selected.push(path);
        // Preserve all active physical paths/modes and add only the virtual target.
        // SAFETY: path mode indexes refer to the unmodified queried mode array.
        let result = unsafe {
            SetDisplayConfig(
                Some(&selected),
                Some(&modes),
                SDC_APPLY
                    | SDC_USE_SUPPLIED_DISPLAY_CONFIG
                    | SDC_ALLOW_CHANGES
                    | SDC_SAVE_TO_DATABASE,
            )
        };
        if result != 0 {
            return Err(format!("Activate virtual display path: {result}"));
        }
        Ok(())
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn device(name: &str) -> Vec<u16> {
        wide(name)
    }

    fn text(value: &[u16]) -> String {
        String::from_utf16_lossy(
            &value[..value.iter().position(|v| *v == 0).unwrap_or(value.len())],
        )
    }

    pub fn detach(name: &str) -> Result<(), String> {
        let mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            dmFields: DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT,
            ..Default::default()
        };
        apply(&device(name), &mode)
    }

    fn apply(name: &[u16], devmode: &DEVMODEW) -> Result<(), String> {
        // SAFETY: devmode is a fully owned, sized DEVMODEW for this device.
        let result = unsafe {
            ChangeDisplaySettingsExW(
                PCWSTR(name.as_ptr()),
                Some(devmode as *const DEVMODEW),
                None,
                CDS_UPDATEREGISTRY,
                None,
            )
        };
        if result != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "Windows refused the virtual display mode (code {}).",
                result.0
            ));
        }
        Ok(())
    }

    /// Select an exact mode that this display actually offers.
    pub fn ensure_mode(
        name: &str,
        width: u32,
        height: u32,
        hz: u32,
        left: i32,
        top: i32,
    ) -> Result<(), String> {
        let device_name = device(name);
        let mut devmode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let mut index = 0u32;
        loop {
            // SAFETY: same as `current`; `index` walks the driver's mode list.
            let ok = unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(device_name.as_ptr()),
                    ENUM_DISPLAY_SETTINGS_MODE(index),
                    &mut devmode,
                )
            };
            if !ok.as_bool() {
                return Err(format!(
                    "The virtual display does not offer {width}x{height} at {hz} Hz."
                ));
            }
            if devmode.dmPelsWidth == width
                && devmode.dmPelsHeight == height
                && devmode.dmDisplayFrequency == hz
            {
                devmode.dmFields = DM_BITSPERPEL
                    | DM_PELSWIDTH
                    | DM_PELSHEIGHT
                    | DM_DISPLAYFREQUENCY
                    | DM_POSITION;
                devmode.Anonymous1.Anonymous2.dmPosition.x = left;
                devmode.Anonymous1.Anonymous2.dmPosition.y = top;
                apply(&device_name, &devmode)?;
                // Windows may re-read the old mode while attaching/moving.
                // Apply the requested dimensions after the topology settles.
                devmode.dmFields =
                    DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
                return apply(&device_name, &devmode);
            }
            index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(left: i32, top: i32, width: u32, height: u32, name: &str, id: &str) -> MonitorInfo {
        MonitorInfo {
            index: 0,
            gdi_device_name: "\\\\.\\DISPLAY9".into(),
            stable_id: id.into(),
            friendly_name: name.into(),
            width,
            height,
            left,
            top,
            refresh_hz: 60,
        }
    }

    #[test]
    fn the_virtual_display_is_recognised_by_name_or_target_id() {
        assert!(is_virtual(&monitor(0, 0, 1920, 1080, "VDD by MTT", "x")));
        assert!(is_virtual(&monitor(
            0,
            0,
            1920,
            1080,
            "Generic PnP Monitor",
            "\\\\?\\DISPLAY#MTT1337#1&28a6823a&0&UID256#..."
        )));
        assert!(!is_virtual(&monitor(
            0, 0, 2560, 1440, "32GK850G", "GSM7709"
        )));
    }

    #[test]
    fn a_second_monitor_goes_right_of_the_primary_and_keeps_its_top() {
        let primary = Rect {
            left: 0,
            top: 0,
            width: 2560,
            height: 1440,
        };
        assert_eq!(right_of(primary), (2560, 0));
    }

    #[test]
    fn a_primary_that_does_not_start_at_origin_still_places_correctly() {
        // A primary offset by a monitor to its left starts at a positive x.
        let primary = Rect {
            left: 1920,
            top: 0,
            width: 1920,
            height: 1080,
        };
        assert_eq!(right_of(primary), (3840, 0));
    }

    #[test]
    fn a_primary_below_the_origin_keeps_its_offset() {
        let primary = Rect {
            left: -1920,
            top: -400,
            width: 1920,
            height: 1080,
        };
        assert_eq!(right_of(primary), (0, -400));
    }
}
