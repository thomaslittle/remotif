//! Stable Windows monitor identity and current-topology resolution.
//!
//! Ported from Crntly Desktop's `engine/media-engine/src/capture/monitor_identity.rs`
//! (MIT, Copyright (c) 2026 livestreaming.tools). `HMONITOR` and
//! `\\.\DISPLAYn` are locators for the current topology, not persistent
//! identities. The CCD target device path is the identity; it is resolved back
//! to a live `HMONITOR` whenever capture starts, always fail-closed.

use std::mem::size_of;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows::core::PCWSTR;

use crate::config::MonitorSelector;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveMonitorIdentity {
    /// Current-topology GDI source name, e.g. `\\.\DISPLAY1`.
    pub gdi_device_name: String,
    /// Persistent physical target identity from CCD `monitorDevicePath`.
    pub stable_id: String,
    pub friendly_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CurrentMonitorLocator {
    gdi_device_name: String,
    handle: u64,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorInfo {
    pub index: usize,
    pub gdi_device_name: String,
    pub stable_id: String,
    pub friendly_name: String,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub refresh_hz: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorTarget {
    pub hmonitor: u64,
    pub stable_id: String,
    pub friendly_name: String,
    pub width: u32,
    pub height: u32,
}

fn utf16z(value: &[u16]) -> String {
    let len = value
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(value.len());
    String::from_utf16_lossy(&value[..len])
}

fn canonical_id(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_ascii_lowercase())
    }
}

fn unique_identity_by_stable_id<'a>(
    stable_id: &str,
    identities: &'a [ActiveMonitorIdentity],
) -> Result<Option<&'a ActiveMonitorIdentity>, String> {
    let Some(saved_id) = canonical_id(stable_id) else {
        return Ok(None);
    };
    let mut matches = identities.iter().filter(|identity| {
        canonical_id(&identity.stable_id).is_some_and(|candidate| candidate == saved_id)
    });
    let first = matches.next();
    if matches.next().is_some() {
        return Err(format!(
            "stable monitor identity is ambiguous in the active topology: {stable_id}"
        ));
    }
    Ok(first)
}

fn unique_locator_by_gdi_name<'a>(
    gdi_device_name: &str,
    locators: &'a [CurrentMonitorLocator],
) -> Result<Option<&'a CurrentMonitorLocator>, String> {
    let mut matches = locators.iter().filter(|locator| {
        locator
            .gdi_device_name
            .eq_ignore_ascii_case(gdi_device_name)
    });
    let first = matches.next();
    if matches.next().is_some() {
        return Err(format!(
            "GDI display name is ambiguous in DXGI enumeration: {gdi_device_name}"
        ));
    }
    Ok(first)
}

/// Enumerate active CCD source/target pairs.
pub fn active_monitor_identities() -> Result<Vec<ActiveMonitorIdentity>, String> {
    const MAX_ATTEMPTS: usize = 4;

    for _ in 0..MAX_ATTEMPTS {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        let sizes = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if sizes != ERROR_SUCCESS {
            return Err(format!(
                "GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS) failed: {}",
                sizes.0
            ));
        }

        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        let query = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if query == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if query != ERROR_SUCCESS {
            return Err(format!(
                "QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS) failed: {}",
                query.0
            ));
        }
        paths.truncate(path_count as usize);

        let mut identities = Vec::with_capacity(paths.len());
        for path in paths {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let source_result = unsafe { DisplayConfigGetDeviceInfo(&mut source.header) };
            if source_result != 0 {
                continue;
            }

            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let target_result = unsafe { DisplayConfigGetDeviceInfo(&mut target.header) };
            if target_result != 0 {
                continue;
            }

            let gdi_device_name = utf16z(&source.viewGdiDeviceName);
            let stable_id = utf16z(&target.monitorDevicePath);
            if gdi_device_name.is_empty() || stable_id.is_empty() {
                continue;
            }
            identities.push(ActiveMonitorIdentity {
                gdi_device_name,
                stable_id,
                friendly_name: utf16z(&target.monitorFriendlyDeviceName),
            });
        }
        return Ok(identities);
    }

    Err("display topology kept changing while QueryDisplayConfig was enumerating it".into())
}

fn current_monitor_locators() -> Result<Vec<CurrentMonitorLocator>, String> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
        .map_err(|error| format!("create DXGI factory for monitor resolution: {error}"))?;
    let mut locators = Vec::new();
    let mut adapter_index = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(adapter_index) } {
        let mut output_index = 0u32;
        while let Ok(output) = unsafe { adapter.EnumOutputs(output_index) } {
            if let Ok(desc) = unsafe { output.GetDesc() }
                && desc.AttachedToDesktop.as_bool()
            {
                let handle = desc.Monitor.0 as usize as u64;
                let rect = desc.DesktopCoordinates;
                let width = (rect.right - rect.left).max(0) as u32;
                let height = (rect.bottom - rect.top).max(0) as u32;
                if handle != 0 && width > 0 && height > 0 {
                    locators.push(CurrentMonitorLocator {
                        gdi_device_name: utf16z(&desc.DeviceName),
                        handle,
                        left: rect.left,
                        top: rect.top,
                        width,
                        height,
                    });
                }
            }
            output_index += 1;
        }
        adapter_index += 1;
    }
    Ok(locators)
}

fn current_refresh_hz(gdi_device_name: &str) -> u32 {
    let wide: Vec<u16> = gdi_device_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    if unsafe { EnumDisplaySettingsW(PCWSTR(wide.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }
        .as_bool()
    {
        mode.dmDisplayFrequency
    } else {
        0
    }
}

/// Active monitors in DXGI output order (index 0 is the primary output on the
/// primary adapter), joined to their CCD identities.
pub fn list_monitors() -> Result<Vec<MonitorInfo>, String> {
    let identities = active_monitor_identities()?;
    let locators = current_monitor_locators()?;
    let mut monitors = Vec::with_capacity(locators.len());
    for (index, locator) in locators.into_iter().enumerate() {
        let identity = identities.iter().find(|identity| {
            identity
                .gdi_device_name
                .eq_ignore_ascii_case(&locator.gdi_device_name)
        });
        let refresh_hz = current_refresh_hz(&locator.gdi_device_name);
        monitors.push(MonitorInfo {
            index,
            gdi_device_name: locator.gdi_device_name,
            stable_id: identity
                .map(|value| value.stable_id.clone())
                .unwrap_or_default(),
            friendly_name: identity
                .map(|value| value.friendly_name.clone())
                .unwrap_or_default(),
            width: locator.width,
            height: locator.height,
            left: locator.left,
            top: locator.top,
            refresh_hz,
        });
    }
    Ok(monitors)
}

/// Resolve a persisted physical identity to the live `HMONITOR` for it.
///
/// There is intentionally no fallback to primary/index/geometry/GDI name.
/// Capturing a different connected display would be a privacy bug.
pub fn resolve_monitor_handle(stable_id: &str) -> Result<Option<u64>, String> {
    let identities = active_monitor_identities()?;
    let locators = current_monitor_locators()?;
    let Some(identity) = unique_identity_by_stable_id(stable_id, &identities)? else {
        return Ok(None);
    };
    Ok(
        unique_locator_by_gdi_name(&identity.gdi_device_name, &locators)?
            .map(|locator| locator.handle),
    )
}

/// Resolve the CLI/pipeline selector to one live monitor.
pub fn resolve_selector(selector: &MonitorSelector) -> Result<MonitorTarget, String> {
    let monitors = list_monitors()?;
    let monitor = match selector {
        MonitorSelector::Index(index) => monitors
            .get(*index)
            .cloned()
            .ok_or_else(|| format!("monitor {index} does not exist; {} active", monitors.len()))?,
        MonitorSelector::StableId(stable_id) => monitors
            .iter()
            .find(|monitor| monitor.stable_id.eq_ignore_ascii_case(stable_id.trim()))
            .cloned()
            .ok_or_else(|| format!("monitor {stable_id} is not in the active topology"))?,
    };
    let locators = current_monitor_locators()?;
    let handle = unique_locator_by_gdi_name(&monitor.gdi_device_name, &locators)?
        .map(|locator| locator.handle)
        .ok_or_else(|| format!("monitor {} is not live", monitor.gdi_device_name))?;
    Ok(MonitorTarget {
        hmonitor: handle,
        stable_id: monitor.stable_id,
        friendly_name: monitor.friendly_name,
        width: monitor.width,
        height: monitor.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(gdi: &str, stable: &str) -> ActiveMonitorIdentity {
        ActiveMonitorIdentity {
            gdi_device_name: gdi.into(),
            stable_id: stable.into(),
            friendly_name: "Test monitor".into(),
        }
    }

    fn locator(gdi: &str, handle: u64) -> CurrentMonitorLocator {
        CurrentMonitorLocator {
            gdi_device_name: gdi.into(),
            handle,
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn utf16z_stops_at_the_first_nul() {
        assert_eq!(utf16z(&[b'A' as u16, b'B' as u16, 0, b'C' as u16]), "AB");
    }

    #[test]
    fn canonical_id_rejects_empty_and_normalizes_case() {
        assert_eq!(canonical_id("  "), None);
        assert_eq!(
            canonical_id(r"\\?\DISPLAY#ABC#UID1"),
            canonical_id(r"\\?\display#abc#uid1")
        );
    }

    fn resolve(
        stable_id: &str,
        identities: &[ActiveMonitorIdentity],
        locators: &[CurrentMonitorLocator],
    ) -> Result<Option<u64>, String> {
        let Some(identity) = unique_identity_by_stable_id(stable_id, identities)? else {
            return Ok(None);
        };
        Ok(
            unique_locator_by_gdi_name(&identity.gdi_device_name, locators)?
                .map(|locator| locator.handle),
        )
    }

    #[test]
    fn same_physical_monitor_resolves_after_hmonitor_changes() {
        let identities = [identity(r"\\.\DISPLAY2", r"\\?\DISPLAY#ABC#UID1")];
        assert_eq!(
            resolve(
                r"\\?\display#abc#uid1",
                &identities,
                &[locator(r"\\.\DISPLAY2", 9002)],
            )
            .unwrap(),
            Some(9002)
        );
    }

    #[test]
    fn absent_monitor_stays_disconnected_instead_of_retargeting() {
        let identities = [identity(r"\\.\DISPLAY1", r"\\?\DISPLAY#OTHER#UID2")];
        let locators = [locator(r"\\.\DISPLAY1", 111)];
        assert_eq!(
            resolve(r"\\?\DISPLAY#ABC#UID1", &identities, &locators).unwrap(),
            None
        );
    }

    #[test]
    fn ambiguous_stable_identity_is_rejected() {
        let stable_id = r"\\?\DISPLAY#DUP#UID1";
        let identities = [
            identity(r"\\.\DISPLAY1", stable_id),
            identity(r"\\.\DISPLAY2", stable_id),
        ];
        let locators = [locator(r"\\.\DISPLAY1", 1), locator(r"\\.\DISPLAY2", 2)];
        let error = resolve(stable_id, &identities, &locators).unwrap_err();
        assert!(error.contains("ambiguous"));
    }
}
