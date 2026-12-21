//! Annex B helpers shared by the encoder and the wire sender.
//!
//! The splitter is ported from Crntly Desktop's `engine/rtmp/src/flv.rs`
//! (MIT, Copyright (c) 2026 livestreaming.tools). It handles the three- and
//! four-byte start codes that appear in the same access unit, and ignores
//! `00 00 02`, which is payload rather than a boundary.

/// H.264 NAL unit types this crate cares about.
pub const NAL_IDR: u8 = 5;
pub const NAL_SPS: u8 = 7;
pub const NAL_PPS: u8 = 8;

pub const HEVC_VPS: u8 = 32;
pub const HEVC_SPS: u8 = 33;
pub const HEVC_PPS: u8 = 34;

fn start_code_length(input: &[u8], index: usize) -> Option<usize> {
    if index + 3 < input.len()
        && input[index] == 0
        && input[index + 1] == 0
        && input[index + 2] == 0
        && input[index + 3] == 1
    {
        return Some(4);
    }
    if index + 2 < input.len()
        && input[index] == 0
        && input[index + 1] == 0
        && input[index + 2] == 1
    {
        return Some(3);
    }
    None
}

/// Iterate the NAL units in an Annex B bitstream, without start codes.
pub fn split_annex_b(input: &[u8]) -> Vec<&[u8]> {
    let mut units = Vec::new();
    let mut start = None;
    let mut index = 0;
    while index + 2 < input.len() {
        if let Some(code_length) = start_code_length(input, index) {
            if let Some(begin) = start {
                let unit = &input[begin..index];
                if !unit.is_empty() {
                    units.push(unit);
                }
            }
            index += code_length;
            start = Some(index);
            continue;
        }
        index += 1;
    }
    if let Some(begin) = start
        && begin < input.len()
    {
        units.push(&input[begin..]);
    }
    units
}

pub fn h264_nal_type(nalu: &[u8]) -> Option<u8> {
    nalu.first().map(|byte| byte & 0x1F)
}

/// The first SPS and PPS in an access unit or sequence header.
pub fn parameter_sets(input: &[u8]) -> (Option<&[u8]>, Option<&[u8]>) {
    let mut sps = None;
    let mut pps = None;
    for nalu in split_annex_b(input) {
        match h264_nal_type(nalu) {
            Some(NAL_SPS) if sps.is_none() => sps = Some(nalu),
            Some(NAL_PPS) if pps.is_none() => pps = Some(nalu),
            _ => {}
        }
    }
    (sps, pps)
}

/// Whether an access unit contains an IDR slice.
pub fn is_keyframe(input: &[u8]) -> bool {
    split_annex_b(input)
        .iter()
        .any(|nalu| h264_nal_type(nalu) == Some(NAL_IDR))
}

/// Prefix a keyframe with SPS/PPS when it does not already carry both.
///
/// Parameter sets must precede the IDR in the same access unit for a decoder
/// that started mid-stream, and calling this on every keyframe keeps a
/// reconnect and a TV-side decoder restart on the same path.
pub fn with_parameter_sets(access_unit: &[u8], sequence_header: &[u8]) -> Vec<u8> {
    let (has_sps, has_pps) = parameter_sets(access_unit);
    if has_sps.is_some() && has_pps.is_some() {
        return access_unit.to_vec();
    }
    let (sps, pps) = parameter_sets(sequence_header);
    if sps.is_none() || pps.is_none() {
        return access_unit.to_vec();
    }
    let mut out = Vec::with_capacity(sequence_header.len() + access_unit.len());
    out.extend_from_slice(sequence_header);
    out.extend_from_slice(access_unit);
    out
}

/// HEVC NAL unit type: `(byte0 >> 1) & 0x3f`.
pub fn hevc_nal_type(nalu: &[u8]) -> Option<u8> {
    nalu.first().map(|byte| (byte >> 1) & 0x3F)
}

pub type HevcParameterSets<'a> = (Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>);

/// The first VPS, SPS and PPS in an HEVC access unit or sequence header.
pub fn hevc_parameter_sets(input: &[u8]) -> HevcParameterSets<'_> {
    let mut vps = None;
    let mut sps = None;
    let mut pps = None;
    for nalu in split_annex_b(input) {
        match hevc_nal_type(nalu) {
            Some(HEVC_VPS) if vps.is_none() => vps = Some(nalu),
            Some(HEVC_SPS) if sps.is_none() => sps = Some(nalu),
            Some(HEVC_PPS) if pps.is_none() => pps = Some(nalu),
            _ => {}
        }
    }
    (vps, sps, pps)
}

/// Whether an HEVC access unit contains a BLA/IDR/CRA slice (types 16-21).
pub fn is_hevc_keyframe(input: &[u8]) -> bool {
    split_annex_b(input)
        .iter()
        .any(|nalu| hevc_nal_type(nalu).is_some_and(|kind| (16..=21).contains(&kind)))
}

/// Prefix an HEVC keyframe with VPS/SPS/PPS when it does not carry all three.
pub fn with_hevc_parameter_sets(access_unit: &[u8], sequence_header: &[u8]) -> Vec<u8> {
    let (vps, sps, pps) = hevc_parameter_sets(access_unit);
    if vps.is_some() && sps.is_some() && pps.is_some() {
        return access_unit.to_vec();
    }
    let (vps, sps, pps) = hevc_parameter_sets(sequence_header);
    if vps.is_none() || sps.is_none() || pps.is_none() {
        return access_unit.to_vec();
    }
    let mut out = Vec::with_capacity(sequence_header.len() + access_unit.len());
    out.extend_from_slice(sequence_header);
    out.extend_from_slice(access_unit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_and_four_byte_start_codes_split_one_access_unit() {
        let input = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4,
        ];
        let units = split_annex_b(&input);
        assert_eq!(
            units,
            vec![&[0x67, 1, 2][..], &[0x68, 3][..], &[0x65, 4][..]]
        );
    }

    #[test]
    fn a_start_code_pattern_inside_a_nalu_is_not_a_boundary() {
        let input = [0, 0, 0, 1, 0x65, 0, 0, 2, 0x99];
        let units = split_annex_b(&input);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0], &[0x65, 0, 0, 2, 0x99]);
    }

    #[test]
    fn parameter_sets_are_found_in_sequence_order() {
        let input = [
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F, // SPS
            0, 0, 0, 1, 0x68, 0xCE, 0x38, 0x80, // PPS
            0, 0, 0, 1, 0x65, 0x88, 0x84, // IDR
        ];
        let (sps, pps) = parameter_sets(&input);
        assert_eq!(sps, Some(&[0x67, 0x42, 0x00, 0x1F][..]));
        assert_eq!(pps, Some(&[0x68, 0xCE, 0x38, 0x80][..]));
        assert!(is_keyframe(&input));
    }

    #[test]
    fn a_delta_frame_is_not_a_keyframe() {
        assert!(!is_keyframe(&[0, 0, 0, 1, 0x41, 0x9A]));
    }

    #[test]
    fn a_keyframe_without_parameter_sets_is_prefixed() {
        let header = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3];
        let idr = [0, 0, 0, 1, 0x65, 4];
        let framed = with_parameter_sets(&idr, &header);
        assert_eq!(framed, [header.as_slice(), idr.as_slice()].concat());
    }

    #[test]
    fn a_keyframe_that_already_carries_parameter_sets_is_not_duplicated() {
        let header = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3];
        let idr = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 4];
        assert_eq!(with_parameter_sets(&idr, &header), idr.to_vec());
    }

    #[test]
    fn hevc_parameter_sets_and_keyframes_are_recognized() {
        let header = [
            0, 0, 0, 1, 0x40, 0x01, // VPS (32)
            0, 0, 0, 1, 0x42, 0x01, // SPS (33)
            0, 0, 0, 1, 0x44, 0x01, // PPS (34)
        ];
        let idr = [0, 0, 0, 1, 0x26, 0x01]; // IDR_W_RADL (19)
        let (vps, sps, pps) = hevc_parameter_sets(&header);
        assert!(vps.is_some() && sps.is_some() && pps.is_some());
        assert!(is_hevc_keyframe(&idr));
        assert!(!is_hevc_keyframe(&header));
        let framed = with_hevc_parameter_sets(&idr, &header);
        assert_eq!(framed, [header.as_slice(), idr.as_slice()].concat());
    }
}
