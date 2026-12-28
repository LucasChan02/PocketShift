//! `seq_parameter_set_data()` (ITU-T H.264 §7.3.2.1.1).

use serde::Serialize;

use super::bits::{BitReader, unescape};
use super::{H264Error, NAL_SPS};

/// The parts of a sequence parameter set relevant to device compatibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sps {
    /// 66 Baseline, 77 Main, 100 High, …
    pub profile_idc: u8,
    /// `constraint_set0_flag` in the top bit through the two reserved bits.
    pub constraint_flags: u8,
    /// Ten times the level number, e.g. 30 for level 3.0.
    pub level_idc: u8,
    /// 0 monochrome, 1 4:2:0, 2 4:2:2, 3 4:4:4.
    pub chroma_format_idc: u8,
    /// Luma sample depth.
    pub bit_depth_luma: u8,
    /// Chroma sample depth.
    pub bit_depth_chroma: u8,
    /// Size of the reference frame buffer the stream asks for.
    pub max_num_ref_frames: u32,
    /// False when the stream may contain field or MBAFF (interlaced) coding.
    pub frame_mbs_only: bool,
    /// Picture width in pixels after cropping.
    pub width: u32,
    /// Picture height in pixels after cropping.
    pub height: u32,
    /// Whether VUI parameters (aspect ratio, colour, timing) follow.
    pub vui_present: bool,
}

impl Sps {
    /// `constraint_set<n>_flag` for `n` in `0..=5`.
    pub fn constraint_set(&self, n: u8) -> bool {
        n <= 5 && self.constraint_flags & (0x80 >> n) != 0
    }
}

/// Profiles whose SPS carries chroma format and bit depth.
const EXTENDED_PROFILES: [u8; 13] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135];

/// Upper bound on either picture dimension in macroblocks, far above any level.
const MAX_MACROBLOCKS: u32 = 4096;

/// Parses an SPS NAL unit, including its one-byte header but no start code.
pub fn parse_sps(nal: &[u8]) -> Result<Sps, H264Error> {
    let (&header, payload) = nal.split_first().ok_or(H264Error::Truncated)?;
    if header & 0x1f != NAL_SPS {
        return Err(H264Error::Invalid("SPS NAL header"));
    }
    let rbsp = unescape(payload);
    let mut r = BitReader::new(&rbsp);

    let profile_idc = r.bits(8)? as u8;
    let constraint_flags = r.bits(8)? as u8;
    let level_idc = r.bits(8)? as u8;
    r.ue_max(31, "seq_parameter_set_id")?;

    let mut chroma_format_idc = 1;
    let mut separate_colour_plane = false;
    let mut bit_depth_luma = 8;
    let mut bit_depth_chroma = 8;
    if EXTENDED_PROFILES.contains(&profile_idc) {
        chroma_format_idc = r.ue_max(3, "chroma_format_idc")? as u8;
        if chroma_format_idc == 3 {
            separate_colour_plane = r.flag()?;
        }
        bit_depth_luma = 8 + r.ue_max(6, "bit_depth_luma")? as u8;
        bit_depth_chroma = 8 + r.ue_max(6, "bit_depth_chroma")? as u8;
        r.flag()?; // qpprime_y_zero_transform_bypass_flag
        if r.flag()? {
            skip_scaling_matrix(&mut r, chroma_format_idc)?;
        }
    }

    r.ue_max(12, "log2_max_frame_num")?;
    match r.ue_max(2, "pic_order_cnt_type")? {
        0 => {
            r.ue_max(12, "log2_max_pic_order_cnt_lsb")?;
        }
        1 => {
            r.flag()?; // delta_pic_order_always_zero_flag
            r.se()?; // offset_for_non_ref_pic
            r.se()?; // offset_for_top_to_bottom_field
            for _ in 0..r.ue_max(255, "pic_order_cnt_cycle")? {
                r.se()?;
            }
        }
        _ => {}
    }

    let max_num_ref_frames = r.ue()?;
    r.flag()?; // gaps_in_frame_num_value_allowed_flag
    let width_mbs = r.ue_max(MAX_MACROBLOCKS - 1, "picture width")? + 1;
    let height_map_units = r.ue_max(MAX_MACROBLOCKS - 1, "picture height")? + 1;
    let frame_mbs_only = r.flag()?;
    if !frame_mbs_only {
        r.flag()?; // mb_adaptive_frame_field_flag
    }
    r.flag()?; // direct_8x8_inference_flag

    // Crop offsets count chroma samples, and field pairs when interlaced.
    let field_factor = if frame_mbs_only { 1 } else { 2 };
    let (sub_width, sub_height) = match chroma_format_idc {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let (unit_x, unit_y) = if separate_colour_plane {
        (1, field_factor)
    } else {
        (sub_width, sub_height * field_factor)
    };

    let mut width = width_mbs * 16;
    let mut height = height_map_units * 16 * field_factor;
    if r.flag()? {
        let [left, right, top, bottom] = [r.ue()?, r.ue()?, r.ue()?, r.ue()?];
        let crop = |size: u32, a: u32, b: u32, unit: u32| {
            a.checked_add(b)
                .and_then(|sum| sum.checked_mul(unit))
                .filter(|cut| *cut < size)
                .map(|cut| size - cut)
                .ok_or(H264Error::Invalid("frame cropping"))
        };
        width = crop(width, left, right, unit_x)?;
        height = crop(height, top, bottom, unit_y)?;
    }
    let vui_present = r.flag()?;

    Ok(Sps {
        profile_idc,
        constraint_flags,
        level_idc,
        chroma_format_idc,
        bit_depth_luma,
        bit_depth_chroma,
        max_num_ref_frames,
        frame_mbs_only,
        width,
        height,
        vui_present,
    })
}

/// The matrices aren't needed, but their variable length must be consumed.
fn skip_scaling_matrix(r: &mut BitReader<'_>, chroma_format_idc: u8) -> Result<(), H264Error> {
    let lists = if chroma_format_idc == 3 { 12 } else { 8 };
    for index in 0..lists {
        if !r.flag()? {
            continue;
        }
        let size = if index < 6 { 16 } else { 64 };
        let mut last = 8_i32;
        let mut next = 8_i32;
        for _ in 0..size {
            if next != 0 {
                let delta = r.se()?;
                if !(-128..=127).contains(&delta) {
                    return Err(H264Error::Invalid("scaling list"));
                }
                next = (last + delta + 256) % 256;
            }
            if next != 0 {
                last = next;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds SPS NAL units field by field.
    #[derive(Default)]
    struct Writer {
        bits: Vec<bool>,
    }

    impl Writer {
        fn u(&mut self, count: u32, value: u32) -> &mut Self {
            self.bits
                .extend((0..count).rev().map(|i| value >> i & 1 == 1));
            self
        }
        fn ue(&mut self, value: u32) -> &mut Self {
            let code = value + 1;
            let length = 32 - code.leading_zeros();
            self.u(length - 1, 0).u(length, code)
        }
        fn se(&mut self, value: i32) -> &mut Self {
            let code = if value > 0 { value * 2 - 1 } else { -value * 2 };
            self.ue(code as u32)
        }
        /// Adds the stop bit, emulation prevention and the NAL header.
        fn nal(&mut self) -> Vec<u8> {
            self.u(1, 1);
            let mut out = vec![0x67];
            let mut zeros = 0;
            for chunk in self.bits.chunks(8) {
                let byte = chunk
                    .iter()
                    .enumerate()
                    .fold(0_u8, |b, (i, bit)| b | u8::from(*bit) << (7 - i));
                if zeros >= 2 && byte <= 3 {
                    out.push(3);
                    zeros = 0;
                }
                zeros = if byte == 0 { zeros + 1 } else { 0 };
                out.push(byte);
            }
            out
        }
    }

    #[test]
    fn high_profile_1080p_with_scaling_lists_and_cropping() {
        let mut w = Writer::default();
        w.u(8, 100).u(8, 0).u(8, 40).ue(0); // High, level 4.0
        w.ue(1).ue(0).ue(0).u(1, 0); // 4:2:0, 8 bit
        w.u(1, 1); // scaling matrix present
        w.u(1, 1).se(-8); // list 0: immediately falls back to the default
        w.u(1, 1); // list 1: sixteen explicit deltas
        for _ in 0..16 {
            w.se(1);
        }
        w.u(6, 0); // lists 2..8 absent
        w.ue(0).ue(0).ue(2); // frame_num, POC type 0, POC lsb
        w.ue(4).u(1, 0); // four references
        w.ue(119).ue(67).u(1, 1).u(1, 1); // 1920x1088, progressive
        w.u(1, 1).ue(0).ue(0).ue(0).ue(4); // crop 8 lines
        w.u(1, 1); // VUI
        let sps = parse_sps(&w.nal()).unwrap();
        assert_eq!(
            sps,
            Sps {
                profile_idc: 100,
                constraint_flags: 0,
                level_idc: 40,
                chroma_format_idc: 1,
                bit_depth_luma: 8,
                bit_depth_chroma: 8,
                max_num_ref_frames: 4,
                frame_mbs_only: true,
                width: 1920,
                height: 1080,
                vui_present: true,
            }
        );
    }

    #[test]
    fn interlaced_444_ten_bit_with_poc_type_1() {
        let mut w = Writer::default();
        w.u(8, 244).u(8, 0).u(8, 31).ue(0);
        w.ue(3).u(1, 0).ue(2).ue(2).u(1, 0).u(1, 0);
        w.ue(4).ue(1).u(1, 0).se(-2).se(3).ue(2).se(1).se(-1);
        w.ue(2).u(1, 0);
        w.ue(44).ue(17).u(1, 0).u(1, 1).u(1, 1); // field pairs: 720x576
        w.u(1, 1).ue(1).ue(1).ue(0).ue(0); // one luma column each side
        w.u(1, 0);
        let sps = parse_sps(&w.nal()).unwrap();
        assert_eq!((sps.chroma_format_idc, sps.bit_depth_luma), (3, 10));
        assert_eq!((sps.width, sps.height), (718, 576));
        assert!(!sps.frame_mbs_only && !sps.vui_present);
        assert_eq!(sps.max_num_ref_frames, 2);
    }

    #[test]
    fn survives_emulation_prevention_inside_a_field() {
        let mut w = Writer::default();
        // Thirty leading zeros span whole zero bytes, forcing `00 00 03` into
        // the middle of the field.
        w.u(8, 66).u(8, 0).u(8, 30).ue(0);
        w.ue(0).ue(2).ue(1 << 30).u(1, 0);
        w.ue(29).ue(16).u(1, 1).u(1, 1).u(1, 0).u(1, 0);
        let nal = w.nal();
        assert!(nal.windows(3).any(|bytes| bytes == [0, 0, 3]));
        let sps = parse_sps(&nal).unwrap();
        assert_eq!(sps.max_num_ref_frames, 1 << 30);
        assert_eq!((sps.width, sps.height), (480, 272));
    }

    #[test]
    fn rejects_bad_input_without_panicking() {
        assert_eq!(parse_sps(&[]), Err(H264Error::Truncated));
        assert_eq!(
            parse_sps(&[0x68, 0, 0]),
            Err(H264Error::Invalid("SPS NAL header"))
        );

        let mut w = Writer::default();
        w.u(8, 66).u(8, 0).u(8, 30).ue(0).ue(0).ue(2).ue(1).u(1, 0);
        w.ue(0).ue(0).u(1, 1).u(1, 1);
        w.u(1, 1).ue(8).ue(0).ue(0).ue(0).u(1, 0); // crops the whole width
        let nal = w.nal();
        assert_eq!(parse_sps(&nal), Err(H264Error::Invalid("frame cropping")));
        for length in 0..nal.len() {
            assert!(parse_sps(&nal[..length]).is_err(), "prefix of {length}");
        }
    }
}
