//! Minimal Media Foundation H.264 encoder for a mirror stream.
//!
//! Ported from Crntly Desktop's `engine/media-engine/src/encode_core.rs` (MIT,
//! Copyright (c) 2026 livestreaming.tools), with the compositor, provenance,
//! sample leases and software fallback removed. Input stays BGRA on the GPU:
//! WGC writes a D3D11 texture, `MFCreateDXGISurfaceBuffer` wraps it, and the
//! hardware MFT reads it through a shared device manager. No NV12 conversion
//! or readback sits in the path.
//!
//! Latency knobs are applied before `SetOutputType` because Media Foundation
//! accepts `ICodecAPI` values after the media types and then ignores them. Each
//! refusal is logged; none is fatal.

use std::sync::OnceLock;

use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonLowLatency, CODECAPI_AVEncCommonMeanBitRate,
    CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncCommonRealTime,
    CODECAPI_AVEncMPVDefaultBPictureCount, CODECAPI_AVEncMPVGOPSize,
    CODECAPI_AVEncVideoForceKeyFrame, CODECAPI_AVLowLatencyMode, ICodecAPI, IMF2DBuffer,
    IMFActivate, IMFDXGIDeviceManager, IMFMediaEventGenerator, IMFMediaType, IMFSample,
    IMFTransform, METransformDrainComplete, METransformHaveOutput, METransformNeedInput,
    MF_E_NO_EVENTS_AVAILABLE, MF_EVENT_FLAG_NO_WAIT, MF_MT_ALL_SAMPLES_INDEPENDENT,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG_SEQUENCE_HEADER, MF_MT_MPEG2_PROFILE, MF_MT_SUBTYPE, MF_TRANSFORM_ASYNC_UNLOCK,
    MF_VERSION, MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateSample, MFMediaType_Video,
    MFSTARTUP_NOSOCKET, MFStartup, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_ADAPTER_LUID,
    MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER, MFT_FRIENDLY_NAME_Attribute,
    MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
    MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER, MFT_REGISTER_TYPE_INFO, MFTEnumEx,
    MFVideoFormat_ARGB32, MFVideoFormat_H264, MFVideoFormat_HEVC, MFVideoInterlace_Progressive,
    eAVEncCommonRateControlMode_CBR, eAVEncH264VProfile_Main,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::Interface;

use crate::config::ScreenCodec;
use crate::mf_activate_array::ActivateArray;

const ENCODER_RECOVERY_ATTEMPTS: u32 = 3;
const ENCODER_RECOVERY_DELAY: std::time::Duration = std::time::Duration::from_millis(100);

#[derive(Clone, Debug)]
pub struct EncoderConfig {
    pub width: u32,
    pub height: u32,
    pub frame_rate: u32,
    pub bitrate: u32,
    /// Seconds between keyframes. A stream that joins mid-GOP must wait for the
    /// next one, so the mirror keeps this short.
    pub keyframe_seconds: u32,
    pub adapter_luid: LUID,
    pub codec: ScreenCodec,
}

impl EncoderConfig {
    pub fn gop_frames(&self) -> u32 {
        self.keyframe_seconds.max(1) * self.frame_rate.max(1)
    }
}

/// Media Foundation is process-wide and started once.
pub fn ensure_media_foundation() -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
                .map_err(|error| format!("Media Foundation startup: {error}"))
        })
        .clone()
}

struct EncoderSession {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    name: String,
}

pub struct H264Encoder {
    session: Option<EncoderSession>,
    config: EncoderConfig,
    manager: IMFDXGIDeviceManager,
    input_requests: u32,
    submitted_inputs: u64,
    recovery_count: u64,
}

impl H264Encoder {
    pub fn new(config: EncoderConfig, manager: IMFDXGIDeviceManager) -> Result<Self, String> {
        ensure_media_foundation()?;
        let session = create_session(&config, &manager)?;
        Ok(Self {
            session: Some(session),
            config,
            manager,
            input_requests: 0,
            submitted_inputs: 0,
            recovery_count: 0,
        })
    }

    fn session(&self) -> Result<&EncoderSession, String> {
        self.session
            .as_ref()
            .ok_or_else(|| "the video encoder is not active".to_string())
    }

    pub fn name(&self) -> &str {
        self.session
            .as_ref()
            .map_or("<recovering>", |session| session.name.as_str())
    }

    pub fn recovery_count(&self) -> u64 {
        self.recovery_count
    }

    pub fn wants_input(&self) -> bool {
        self.input_requests > 0
    }

    /// Read every event the MFT has ready and collect encoded access units.
    pub fn pump(&mut self) -> Result<Vec<IMFSample>, String> {
        let mut encoded = Vec::new();
        for _ in 0..64 {
            let event_result = {
                let session = self.session()?;
                unsafe { session.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) }
            };
            let event = match event_result {
                Ok(event) => event,
                Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => break,
                Err(error) => {
                    self.recover("read an encoder event", &error.to_string())?;
                    break;
                }
            };
            if let Err(error) = unsafe { event.GetStatus() }.and_then(|status| status.ok()) {
                self.recover("read an encoder event status", &error.to_string())?;
                break;
            }
            let Ok(event_type) = (unsafe { event.GetType() }) else {
                self.recover("read an encoder event type", "GetType failed")?;
                break;
            };
            if event_type == METransformNeedInput.0 as u32 {
                self.input_requests = self.input_requests.saturating_add(1);
            } else if event_type == METransformHaveOutput.0 as u32 {
                match self.collect_output() {
                    Ok(Some(sample)) => encoded.push(sample),
                    Ok(None) => {}
                    Err(error) => {
                        self.recover("collect encoder output", &error)?;
                        break;
                    }
                }
            }
        }
        Ok(encoded)
    }

    pub fn submit(
        &mut self,
        texture: &ID3D11Texture2D,
        time_hns: i64,
        duration_hns: i64,
    ) -> Result<(), String> {
        let sample = sample_from_texture(texture, time_hns, duration_hns)?;
        let result = {
            let session = self.session()?;
            unsafe { session.transform.ProcessInput(0, &sample, 0) }
        };
        match result {
            Ok(()) => {
                self.input_requests = self.input_requests.saturating_sub(1);
                self.submitted_inputs = self.submitted_inputs.saturating_add(1);
                Ok(())
            }
            Err(error) => {
                self.recover("feed the encoder", &format!("ProcessInput: {error}"))?;
                Ok(())
            }
        }
    }

    /// Ask the encoder for the next IDR.
    pub fn request_keyframe(&mut self) -> Result<(), String> {
        let codec = self
            .session()?
            .transform
            .cast::<ICodecAPI>()
            .map_err(|error| format!("the encoder exposes no keyframe control: {error}"))?;
        unsafe {
            codec
                .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32))
                .map_err(|error| format!("force a keyframe: {error}"))
        }
    }

    /// Rebuild the MFT. A fresh encoder always starts with an IDR, so this is
    /// the fallback when an MFT accepts `CODECAPI_AVEncVideoForceKeyFrame` and
    /// then ignores it.
    pub fn restart(&mut self) -> Result<(), String> {
        if let Some(session) = self.session.take() {
            let _ = unsafe {
                session
                    .transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)
            };
            drop(session);
        }
        self.input_requests = 0;
        self.session = Some(create_session(&self.config, &self.manager)?);
        self.recovery_count = self.recovery_count.saturating_add(1);
        Ok(())
    }

    /// SPS/PPS from the negotiated output type, once the encoder has produced
    /// its first sample. `None` before that, or when the MFT does not expose it.
    pub fn sequence_header(&self) -> Result<Option<Vec<u8>>, String> {
        let session = self.session()?;
        let output = unsafe { session.transform.GetOutputCurrentType(0) }
            .map_err(|error| format!("read the encoder output type: {error}"))?;
        let size = match unsafe { output.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) } {
            Ok(size) if size > 0 => size,
            _ => return Ok(None),
        };
        let mut buffer = vec![0u8; size as usize];
        let mut length = size;
        unsafe {
            output
                .GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut buffer, Some(&mut length))
                .map_err(|error| format!("read the encoder sequence header: {error}"))?;
        }
        buffer.truncate(length as usize);
        Ok(Some(buffer))
    }

    /// Flush samples still inside the encoder at stop.
    pub fn drain(&mut self) -> Result<Vec<IMFSample>, String> {
        {
            let session = self.session()?;
            unsafe {
                session
                    .transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)
                    .map_err(|error| format!("end of stream: {error}"))?;
                session
                    .transform
                    .ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)
                    .map_err(|error| format!("drain: {error}"))?;
            }
        }
        let mut encoded = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if std::time::Instant::now() > deadline {
                break;
            }
            let event_result = {
                let session = self.session()?;
                unsafe { session.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) }
            };
            let event = match event_result {
                Ok(event) => event,
                Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    continue;
                }
                Err(_) => break,
            };
            let Ok(event_type) = (unsafe { event.GetType() }) else {
                continue;
            };
            if event_type == METransformHaveOutput.0 as u32 {
                if let Some(sample) = self.collect_output()? {
                    encoded.push(sample);
                }
            } else if event_type == METransformDrainComplete.0 as u32 {
                break;
            }
        }
        Ok(encoded)
    }

    fn collect_output(&self) -> Result<Option<IMFSample>, String> {
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER::default()];
        let mut status = 0u32;
        let session = self.session()?;
        unsafe {
            session
                .transform
                .ProcessOutput(0, &mut buffers, &mut status)
                .map_err(|error| format!("collect encoder output: {error}"))?;
        }
        if let Some(events) = buffers[0].pEvents.take() {
            drop(events);
        }
        Ok(buffers[0].pSample.take())
    }

    fn recover(&mut self, operation: &str, original_error: &str) -> Result<(), String> {
        if let Some(session) = self.session.take() {
            let _ = unsafe {
                session
                    .transform
                    .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)
            };
            drop(session);
        }
        self.input_requests = 0;
        let mut attempts = Vec::new();
        for attempt in 1..=ENCODER_RECOVERY_ATTEMPTS {
            if attempt > 1 {
                std::thread::sleep(ENCODER_RECOVERY_DELAY);
            }
            match create_session(&self.config, &self.manager) {
                Ok(session) => {
                    self.session = Some(session);
                    self.recovery_count = self.recovery_count.saturating_add(1);
                    eprintln!(
                        "remotif-screen: encoder recovered after {operation} ({original_error}), attempt {attempt}"
                    );
                    return Ok(());
                }
                Err(error) => attempts.push(format!("attempt {attempt}: {error}")),
            }
        }
        Err(format!(
            "{operation} failed: {original_error}; encoder recovery also failed: {}",
            attempts.join("; ")
        ))
    }
}

fn create_session(
    config: &EncoderConfig,
    manager: &IMFDXGIDeviceManager,
) -> Result<EncoderSession, String> {
    let (transform, name) = activate_for_device(config, manager)?;
    apply_knobs(&transform, config);
    set_output_type(&transform, config)?;
    set_input_type(&transform, config)?;
    let events: IMFMediaEventGenerator = transform
        .cast()
        .map_err(|error| format!("the encoder is not an event generator: {error}"))?;
    unsafe {
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            .map_err(|error| format!("begin streaming: {error}"))?;
        transform
            .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
            .map_err(|error| format!("start of stream: {error}"))?;
    }
    Ok(EncoderSession {
        transform,
        events,
        name,
    })
}

fn activate_for_device(
    config: &EncoderConfig,
    manager: &IMFDXGIDeviceManager,
) -> Result<(IMFTransform, String), String> {
    let output_type = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: codec_subtype(config.codec),
    };
    let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            None,
            Some(&output_type),
            &mut activates,
            &mut count,
        )
        .map_err(|error| format!("enumerate hardware H.264 encoders: {error}"))?;
    }
    let activates = ActivateArray::new(activates, count);
    if activates.is_empty() {
        return Err("no hardware H.264 encoder is registered on this PC".into());
    }
    let mut candidates: Vec<&IMFActivate> = activates.as_slice().iter().flatten().collect();
    let wanted_luid = luid_to_u64(config.adapter_luid);
    candidates.sort_by_key(|activate| {
        let claims_ours = unsafe { activate.GetUINT64(&MFT_ENUM_ADAPTER_LUID) }
            .map(|value| value == wanted_luid)
            .unwrap_or(false);
        u8::from(!claims_ours)
    });
    let mut attempts = Vec::new();
    for activate in candidates {
        let name = friendly_name(activate);
        match try_bind(activate, manager) {
            Ok(transform) => {
                eprintln!("remotif-screen: using {name}");
                return Ok((transform, name));
            }
            Err(error) => attempts.push(format!("{name}: {error}")),
        }
    }
    Err(format!(
        "no hardware H.264 encoder accepted this GPU — tried {}",
        attempts.join("; ")
    ))
}

fn try_bind(
    activate: &IMFActivate,
    manager: &IMFDXGIDeviceManager,
) -> Result<IMFTransform, String> {
    let transform: IMFTransform =
        unsafe { activate.ActivateObject() }.map_err(|error| format!("activate: {error}"))?;
    unsafe {
        let attributes = transform
            .GetAttributes()
            .map_err(|error| format!("attributes: {error}"))?;
        attributes
            .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
            .map_err(|error| format!("unlock the async encoder: {error}"))?;
        transform
            .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)
            .map_err(|error| {
                let _ = activate.ShutdownObject();
                format!("attach the D3D device manager: {error}")
            })?;
    }
    Ok(transform)
}

fn friendly_name(activate: &IMFActivate) -> String {
    let mut raw = windows::core::PWSTR::null();
    let mut length = 0u32;
    let read =
        unsafe { activate.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut raw, &mut length) };
    match read {
        Ok(()) if !raw.is_null() => {
            let value = unsafe { raw.to_string() }.unwrap_or_default();
            unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as *const _)) };
            value
        }
        _ => "<unnamed encoder>".into(),
    }
}

fn luid_to_u64(luid: LUID) -> u64 {
    ((luid.HighPart as u64) << 32) | u64::from(luid.LowPart)
}

fn set_ratio(media_type: &IMFMediaType, key: &windows::core::GUID, high: u32, low: u32) {
    let packed = (u64::from(high) << 32) | u64::from(low);
    let _ = unsafe { media_type.SetUINT64(key, packed) };
}

fn codec_subtype(codec: ScreenCodec) -> windows::core::GUID {
    match codec {
        ScreenCodec::H264 => MFVideoFormat_H264,
        ScreenCodec::Hevc => MFVideoFormat_HEVC,
    }
}

fn set_output_type(transform: &IMFTransform, config: &EncoderConfig) -> Result<(), String> {
    let output =
        unsafe { MFCreateMediaType() }.map_err(|error| format!("MFCreateMediaType: {error}"))?;
    let is_h264 = config.codec == ScreenCodec::H264;
    unsafe {
        output
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|error| format!("output major type: {error}"))?;
        output
            .SetGUID(&MF_MT_SUBTYPE, &codec_subtype(config.codec))
            .map_err(|error| format!("output subtype: {error}"))?;
        output
            .SetUINT32(&MF_MT_AVG_BITRATE, config.bitrate.max(1_000_000))
            .map_err(|error| format!("output bitrate: {error}"))?;
        output
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|error| format!("output interlace: {error}"))?;
        output
            .SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 0)
            .map_err(|error| format!("output independence: {error}"))?;
        if is_h264 {
            output
                .SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)
                .map_err(|error| format!("output profile: {error}"))?;
        }
    }
    set_ratio(&output, &MF_MT_FRAME_SIZE, config.width, config.height);
    set_ratio(&output, &MF_MT_FRAME_RATE, config.frame_rate, 1);
    match unsafe { transform.SetOutputType(0, &output, 0) } {
        Ok(()) => Ok(()),
        // A profile the MFT cannot do must not cost the whole encoder.
        Err(error) if is_h264 => {
            eprintln!("remotif-screen: H.264 Main profile refused ({error}); keeping the default");
            let _ = unsafe { output.DeleteItem(&MF_MT_MPEG2_PROFILE) };
            unsafe { transform.SetOutputType(0, &output, 0) }
                .map_err(|error| format!("set the encoder output type: {error}"))
        }
        Err(error) => Err(format!("set the encoder output type: {error}")),
    }
}

fn set_input_type(transform: &IMFTransform, config: &EncoderConfig) -> Result<(), String> {
    let input =
        unsafe { MFCreateMediaType() }.map_err(|error| format!("MFCreateMediaType: {error}"))?;
    unsafe {
        input
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|error| format!("input major type: {error}"))?;
        // WGC already produces BGRA; this is the no-conversion path.
        input
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_ARGB32)
            .map_err(|error| format!("input subtype: {error}"))?;
        input
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|error| format!("input interlace: {error}"))?;
    }
    set_ratio(&input, &MF_MT_FRAME_SIZE, config.width, config.height);
    set_ratio(&input, &MF_MT_FRAME_RATE, config.frame_rate, 1);
    unsafe { transform.SetInputType(0, &input, 0) }
        .map_err(|error| format!("set the encoder input type: {error}"))
}

/// The low-latency knobs from the plan, all best effort.
fn apply_knobs(transform: &IMFTransform, config: &EncoderConfig) {
    let Ok(codec) = transform.cast::<ICodecAPI>() else {
        eprintln!("remotif-screen: encoder exposes no ICodecAPI; keeping its defaults");
        return;
    };
    let note_support = |key: &windows::core::GUID, knob: &str| {
        if let Err(error) = unsafe { codec.IsSupported(key) } {
            eprintln!("remotif-screen: encoder reports {knob} unsupported: {error}");
        }
    };
    let set_u32 = |key: &windows::core::GUID, value: u32, knob: &str| match unsafe {
        codec.SetValue(key, &VARIANT::from(value))
    } {
        Ok(()) => eprintln!("remotif-screen: encoder {knob}={value}"),
        Err(error) => eprintln!("remotif-screen: encoder refused {knob}={value}: {error}"),
    };
    // Some MFTs declare VT_BOOL for these and some only accept VT_UI4.
    let set_flag = |key: &windows::core::GUID, knob: &str| match unsafe {
        codec.SetValue(key, &VARIANT::from(true))
    } {
        Ok(()) => eprintln!("remotif-screen: encoder {knob}=true"),
        Err(first) => match unsafe { codec.SetValue(key, &VARIANT::from(1u32)) } {
            Ok(()) => eprintln!("remotif-screen: encoder {knob}=1"),
            Err(second) => {
                eprintln!(
                    "remotif-screen: encoder refused {knob} (VT_BOOL: {first}; VT_UI4: {second})"
                )
            }
        },
    };
    // `IsSupported` is only a diagnostic: this NVIDIA MFT answers E_NOTIMPL
    // for keys it accepts, so every knob is still attempted.
    note_support(&CODECAPI_AVEncCommonLowLatency, "low_latency");
    set_flag(&CODECAPI_AVEncCommonLowLatency, "low_latency");
    note_support(&CODECAPI_AVLowLatencyMode, "low_latency_mode");
    set_flag(&CODECAPI_AVLowLatencyMode, "low_latency_mode");
    note_support(&CODECAPI_AVEncCommonRealTime, "real_time");
    set_flag(&CODECAPI_AVEncCommonRealTime, "real_time");
    note_support(&CODECAPI_AVEncMPVDefaultBPictureCount, "b_frames");
    set_u32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0, "b_frames");
    set_u32(&CODECAPI_AVEncMPVGOPSize, config.gop_frames(), "gop_frames");
    set_u32(
        &CODECAPI_AVEncCommonRateControlMode,
        eAVEncCommonRateControlMode_CBR.0 as u32,
        "rate_control=cbr",
    );
    set_u32(
        &CODECAPI_AVEncCommonMeanBitRate,
        config.bitrate.max(1_000_000),
        "bitrate",
    );
}

fn sample_from_texture(
    texture: &ID3D11Texture2D,
    time_hns: i64,
    duration_hns: i64,
) -> Result<IMFSample, String> {
    unsafe {
        let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)
            .map_err(|error| format!("wrap the texture: {error}"))?;
        // A DXGI buffer's current length is zero until set; the real size only
        // comes from IMF2DBuffer, and without this ProcessInput rejects the
        // sample with a bare E_INVALIDARG.
        let two_d: IMF2DBuffer = buffer
            .cast()
            .map_err(|error| format!("the texture buffer is not 2D: {error}"))?;
        let length = two_d
            .GetContiguousLength()
            .map_err(|error| format!("measure the texture buffer: {error}"))?;
        buffer
            .SetCurrentLength(length)
            .map_err(|error| format!("set the texture buffer length: {error}"))?;
        let sample = MFCreateSample().map_err(|error| format!("MFCreateSample: {error}"))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|error| format!("attach the texture buffer: {error}"))?;
        sample
            .SetSampleTime(time_hns)
            .map_err(|error| format!("set the sample time: {error}"))?;
        sample
            .SetSampleDuration(duration_hns)
            .map_err(|error| format!("set the sample duration: {error}"))?;
        Ok(sample)
    }
}

/// Copy an encoded sample's payload out of Media Foundation memory.
pub fn sample_payload(sample: &IMFSample) -> Result<Vec<u8>, String> {
    let buffer = unsafe { sample.ConvertToContiguousBuffer() }
        .map_err(|error| format!("read the encoded buffer: {error}"))?;
    let mut pointer = std::ptr::null_mut();
    let mut length = 0u32;
    unsafe {
        buffer
            .Lock(&mut pointer, None, Some(&mut length))
            .map_err(|error| format!("lock the encoded buffer: {error}"))?;
    }
    let bytes = unsafe { std::slice::from_raw_parts(pointer, length as usize) }.to_vec();
    let _ = unsafe { buffer.Unlock() };
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyframe_interval_is_expressed_in_frames() {
        let config = EncoderConfig {
            width: 1920,
            height: 1080,
            frame_rate: 60,
            bitrate: 12_000_000,
            keyframe_seconds: 2,
            adapter_luid: LUID {
                LowPart: 0,
                HighPart: 0,
            },
            codec: ScreenCodec::H264,
        };
        assert_eq!(config.gop_frames(), 120);
    }
}
