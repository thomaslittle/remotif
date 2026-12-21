//! Windows Graphics Capture on a native D3D11 device.
//!
//! Ported from Crntly Desktop's `engine/media-engine/src/capture/wgc.rs` (MIT,
//! Copyright (c) 2026 livestreaming.tools), reduced to the mirror path: one
//! monitor, no compositor, no D3D12 fence handoff and no retained surface. The
//! capture session runs on its own thread; the encoder consumes the same
//! device's textures directly through Media Foundation.
//!
//! Frames are copied into a three-texture D3D11 ring. A slot is handed to the
//! encoder only when it has asked for input, so the ring bounds how far the
//! encoder can fall behind without ever blocking capture.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter1, IDXGIDevice};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Media::MediaFoundation::{IMFDXGIDeviceManager, MFCreateDXGIDeviceManager};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{Interface, factory};

use crate::monitor_identity::MonitorTarget;

pub const CAPTURE_BUFFER_COUNT: i32 = 5;
/// Three in-flight encoder inputs: about 50 ms at 60 fps.
pub const RING_SLOTS: usize = 3;

pub struct CaptureDevice {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub manager: IMFDXGIDeviceManager,
    pub adapter_luid: windows::Win32::Foundation::LUID,
    winrt_device: IDirect3DDevice,
}

impl CaptureDevice {
    pub fn create() -> Result<Self, String> {
        unsafe {
            // Both are process-wide services. An apartment already owned by
            // another caller is fine; only a real failure matters.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = RoInitialize(RO_INIT_MULTITHREADED);

            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|error| format!("create the D3D11 capture device: {error}"))?;
            let device: ID3D11Device = device.ok_or("D3D11CreateDevice returned no device")?;
            let context: ID3D11DeviceContext =
                context.ok_or("D3D11CreateDevice returned no immediate context")?;

            // WGC, this copy loop and the MF encoder share the immediate
            // context across internal threads. This is required by the original
            // Crntly reader contract as well as the MF DXGI device manager.
            let multithread: ID3D11Multithread = device
                .cast()
                .map_err(|error| format!("query D3D11 multithread protection: {error}"))?;
            let _ = multithread.SetMultithreadProtected(true);

            let dxgi_device: IDXGIDevice = device
                .cast()
                .map_err(|error| format!("query IDXGIDevice: {error}"))?;
            let adapter: IDXGIAdapter1 = dxgi_device
                .GetAdapter()
                .map_err(|error| format!("read the capture adapter: {error}"))?
                .cast()
                .map_err(|error| format!("query IDXGIAdapter1: {error}"))?;
            let adapter_luid = adapter
                .GetDesc1()
                .map_err(|error| format!("read the capture adapter LUID: {error}"))?
                .AdapterLuid;

            let mut reset_token = 0u32;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut reset_token, &mut manager)
                .map_err(|error| format!("create the DXGI device manager: {error}"))?;
            let manager = manager.ok_or("MFCreateDXGIDeviceManager returned no manager")?;
            manager
                .ResetDevice(&device, reset_token)
                .map_err(|error| format!("give the device manager our D3D11 device: {error}"))?;

            let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)
                .map_err(|error| format!("create the WinRT Direct3D device: {error}"))?;
            let winrt_device: IDirect3DDevice = inspectable
                .cast()
                .map_err(|error| format!("query IDirect3DDevice: {error}"))?;

            Ok(Self {
                device,
                context,
                manager,
                adapter_luid,
                winrt_device,
            })
        }
    }

    pub fn adapter_luid_u64(&self) -> u64 {
        ((self.adapter_luid.HighPart as u64) << 32) | u64::from(self.adapter_luid.LowPart)
    }
}

/// A WGC frame held until its pixels have been copied into the ring. Closing
/// the frame returns its buffer to the pool, so it must outlive the copy.
pub struct CapturedFrame {
    texture: ID3D11Texture2D,
    frame: Direct3D11CaptureFrame,
}

impl CapturedFrame {
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.texture
    }
}

impl Drop for CapturedFrame {
    fn drop(&mut self) {
        let _ = self.frame.Close();
    }
}

/// One monitor's live WGC session.
pub struct CaptureSource {
    frame_pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    item: GraphicsCaptureItem,
    pool_size: (u32, u32),
    frame_available: Arc<AtomicBool>,
    frames_arrived: Arc<AtomicU64>,
    arrival_gaps_us: Arc<std::sync::Mutex<Vec<u64>>>,
    closed: Arc<AtomicBool>,
    frame_arrived_token: i64,
    closed_token: i64,
}

impl CaptureSource {
    pub fn start(
        device: &CaptureDevice,
        target: &MonitorTarget,
        show_cursor: bool,
    ) -> Result<Self, String> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err("Windows Graphics Capture is unavailable on this system".into());
        }
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|error| format!("load the WGC item factory: {error}"))?;
        // A freshly attached display can be in CCD before WGC accepts its
        // HMONITOR. Re-resolve only the same stable target during that transition.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut handle = target.hmonitor;
        let item: GraphicsCaptureItem = loop {
            match unsafe { interop.CreateForMonitor(HMONITOR(handle as usize as *mut c_void)) } {
                Ok(item) => break item,
                Err(error)
                    if error.code() == windows::Win32::Foundation::E_INVALIDARG
                        && !target.stable_id.is_empty()
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    handle = crate::monitor_identity::resolve_monitor_handle(&target.stable_id)?
                        .ok_or("The selected monitor disappeared while capture was starting.")?;
                }
                Err(error) => {
                    return Err(format!(
                        "create a WGC item for monitor {} ({}): {error}",
                        target.friendly_name, handle
                    ));
                }
            }
        };
        let size = item
            .Size()
            .map_err(|error| format!("read the WGC target size: {error}"))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err(format!(
                "WGC target has invalid dimensions {}x{}",
                size.Width, size.Height
            ));
        }
        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            CAPTURE_BUFFER_COUNT,
            size,
        )
        .map_err(|error| format!("create the free-threaded WGC frame pool: {error}"))?;
        let session = frame_pool
            .CreateCaptureSession(&item)
            .map_err(|error| format!("create the WGC capture session: {error}"))?;
        let frame_available = Arc::new(AtomicBool::new(false));
        let callback_flag = Arc::clone(&frame_available);
        let frames_arrived = Arc::new(AtomicU64::new(0));
        let callback_arrivals = Arc::clone(&frames_arrived);
        let arrival_gaps_us = Arc::new(std::sync::Mutex::new(Vec::new()));
        let callback_gaps = Arc::clone(&arrival_gaps_us);
        let last_arrival = Arc::new(std::sync::Mutex::new(None));
        let callback_last = Arc::clone(&last_arrival);
        let frame_arrived_token = frame_pool
            .FrameArrived(&TypedEventHandler::new(move |_, _| {
                callback_flag.store(true, Ordering::Release);
                callback_arrivals.fetch_add(1, Ordering::AcqRel);
                let now = std::time::Instant::now();
                let mut last = callback_last
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(previous) = *last {
                    callback_gaps
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(now.duration_since(previous).as_micros() as u64);
                }
                *last = Some(now);
                Ok(())
            }))
            .map_err(|error| format!("subscribe to WGC frame arrivals: {error}"))?;
        let closed = Arc::new(AtomicBool::new(false));
        let callback_closed = Arc::clone(&closed);
        let closed_token = item
            .Closed(&TypedEventHandler::new(move |_, _| {
                callback_closed.store(true, Ordering::Release);
                Ok(())
            }))
            .map_err(|error| format!("subscribe to the WGC item closing: {error}"))?;
        let _ = session.SetIsCursorCaptureEnabled(show_cursor);
        let _ = session.SetIsBorderRequired(false);
        // Remove any compositor-side minimum update interval. Older Windows
        // builds do not expose this interface; the call then fails harmlessly.
        let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: 0 });
        session
            .StartCapture()
            .map_err(|error| format!("start WGC capture: {error}"))?;

        Ok(Self {
            frame_pool,
            session,
            item,
            pool_size: (size.Width as u32, size.Height as u32),
            frame_available,
            frames_arrived,
            arrival_gaps_us,
            closed,
            frame_arrived_token,
            closed_token,
        })
    }

    /// Frames the WGC callback has announced since the session started.
    pub fn arrivals(&self) -> u64 {
        self.frames_arrived.load(Ordering::Acquire)
    }

    /// Inter-callback intervals, for diagnosing a capture-rate ceiling.
    pub fn arrival_gaps(&self) -> Vec<u64> {
        self.arrival_gaps_us
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn size(&self) -> (u32, u32) {
        self.pool_size
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// The newest frame, or `None` when nothing arrived since the last call.
    pub fn newest_frame(
        &mut self,
        device: &CaptureDevice,
    ) -> Result<Option<CapturedFrame>, String> {
        if self.is_closed() {
            return Err("the captured monitor was closed".into());
        }
        if !self.frame_available.swap(false, Ordering::AcqRel) {
            return Ok(None);
        }
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        for _ in 0..CAPTURE_BUFFER_COUNT {
            match self.frame_pool.TryGetNextFrame() {
                Ok(frame) => {
                    if let Some(previous) = newest.replace(frame) {
                        let _ = previous.Close();
                    }
                }
                // S_OK wrapped as an error means the queue is empty.
                Err(error) if error.code().0 == 0 => break,
                Err(error) if newest.is_none() => {
                    return Err(format!("dequeue a WGC frame: {error}"));
                }
                Err(_) => break,
            }
        }
        let Some(frame) = newest else {
            return Ok(None);
        };
        let surface = frame
            .Surface()
            .map_err(|error| format!("read the WGC frame surface: {error}"))?;
        let access: IDirect3DDxgiInterfaceAccess = surface
            .cast()
            .map_err(|error| format!("query WGC DXGI surface access: {error}"))?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface() }
            .map_err(|error| format!("open the WGC D3D11 texture: {error}"))?;
        let mut description = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut description) };
        if description.Width == 0 || description.Height == 0 {
            let _ = frame.Close();
            return Ok(None);
        }
        if self.pool_size != (description.Width, description.Height) {
            self.frame_pool
                .Recreate(
                    &device.winrt_device,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    CAPTURE_BUFFER_COUNT,
                    SizeInt32 {
                        Width: description.Width as i32,
                        Height: description.Height as i32,
                    },
                )
                .map_err(|error| {
                    format!(
                        "resize the WGC frame pool to {}x{}: {error}",
                        description.Width, description.Height
                    )
                })?;
            self.pool_size = (description.Width, description.Height);
        }
        Ok(Some(CapturedFrame { texture, frame }))
    }
}

impl Drop for CaptureSource {
    fn drop(&mut self) {
        let _ = self.frame_pool.RemoveFrameArrived(self.frame_arrived_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.frame_pool.Close();
    }
}

/// The three textures the encoder reads from.
pub struct TextureRing {
    textures: Vec<ID3D11Texture2D>,
    next: usize,
    width: u32,
    height: u32,
}

impl TextureRing {
    pub fn new(device: &CaptureDevice, width: u32, height: u32) -> Result<Self, String> {
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut textures = Vec::with_capacity(RING_SLOTS);
        for _ in 0..RING_SLOTS {
            let mut texture = None;
            unsafe {
                device
                    .device
                    .CreateTexture2D(&description, None, Some(&mut texture))
                    .map_err(|error| {
                        format!("create a {width}x{height} capture ring texture: {error}")
                    })?;
            }
            textures.push(texture.ok_or("CreateTexture2D returned no texture")?);
        }
        Ok(Self {
            textures,
            next: 0,
            width,
            height,
        })
    }

    pub fn matches(&self, width: u32, height: u32) -> bool {
        self.width == width && self.height == height
    }

    /// Copy `source` into the next slot and return its index.
    pub fn copy_next(&mut self, context: &ID3D11DeviceContext, source: &ID3D11Texture2D) -> usize {
        let index = self.next;
        self.next = (self.next + 1) % self.textures.len();
        unsafe {
            context.CopyResource(&self.textures[index], source);
        }
        index
    }

    pub fn texture(&self, index: usize) -> &ID3D11Texture2D {
        &self.textures[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_bounds_encoder_inputs_at_three_slots() {
        assert_eq!(RING_SLOTS, 3);
        // The WGC pool is separate from the encoder ring: a deeper capture
        // pool absorbs compositor bursts without enlarging encoder ownership.
        assert_eq!(CAPTURE_BUFFER_COUNT, 5);
    }
}
