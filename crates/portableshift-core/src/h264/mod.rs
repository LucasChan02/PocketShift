//! Just enough H.264 (ITU-T H.264) to read a sequence parameter set.
//!
//! ffprobe's summary leaves out things that matter for PSP playback, such as
//! the reference frame limit and interlace coding flags declared by the stream
//! itself. [`sps_from_extradata`] accepts either form of codec configuration
//! FFmpeg reports: the `avcC` box of MP4 and Matroska, or Annex B start codes
//! (MPEG-TS and raw streams).

mod bits;
mod dump;
mod sps;

pub use dump::decode_hexdump;
pub use sps::Sps;
use sps::parse_sps;

/// Why an SPS could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum H264Error {
    /// The data ended inside a field.
    #[error("H.264 data ended unexpectedly")]
    Truncated,
    /// A field holds a value the standard does not allow.
    #[error("invalid H.264 {0}")]
    Invalid(&'static str),
    /// No sequence parameter set was found.
    #[error("no H.264 sequence parameter set found")]
    NoSps,
}

const NAL_SPS: u8 = 7;

/// Parses the first SPS found in `extradata`.
pub fn sps_from_extradata(extradata: &[u8]) -> Result<Sps, H264Error> {
    // An AVCDecoderConfigurationRecord with at least one SPS; anything else is
    // searched for start codes.
    let avcc = matches!(extradata, [1, _, _, _, _, count, _, _, _, ..] if count & 0x1f != 0);
    let nal = if avcc {
        first_avcc_sps(extradata)
    } else {
        annex_b_units(extradata)
            .find(|unit| nal_type(unit) == Some(NAL_SPS))
            .ok_or(H264Error::NoSps)?
    };
    parse_sps(nal)
}

/// Parses the SPS out of ffprobe's `-show_data` text, if it has a readable one.
pub fn sps_from_dump(dump: &str) -> Option<Sps> {
    sps_from_extradata(&decode_hexdump(dump)?).ok()
}

fn nal_type(unit: &[u8]) -> Option<u8> {
    unit.first().map(|header| header & 0x1f)
}

/// ISO/IEC 14496-15: five header bytes, a count, then length-prefixed SPS NALs.
/// The caller has checked that nine bytes are present.
fn first_avcc_sps(avcc: &[u8]) -> &[u8] {
    let length = usize::from(u16::from_be_bytes([avcc[6], avcc[7]]));
    &avcc[8..avcc.len().min(8 + length)]
}

/// Splits a byte stream at `00 00 01` start codes.
fn annex_b_units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let starts: Vec<usize> = data
        .windows(3)
        .enumerate()
        .filter(|(_, window)| *window == [0, 0, 1])
        .map(|(position, _)| position + 3)
        .collect();
    (0..starts.len()).map(move |i| {
        let end = starts.get(i + 1).map_or(data.len(), |next| next - 3);
        let mut unit = &data[starts[i]..end];
        // Zeros before the next start code are padding, not payload.
        while let [head @ .., 0] = unit {
            unit = head;
        }
        unit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baseline 3.0, 480x272, one reference frame, assembled by hand.
    const PSP_SIZED_SPS: [u8; 8] = [0x67, 0x42, 0xc0, 0x1e, 0xf4, 0x0f, 0x04, 0x72];

    fn check(sps: Sps) {
        assert_eq!((sps.profile_idc, sps.level_idc), (66, 30));
        assert_eq!((sps.width, sps.height), (480, 272));
        assert_eq!(sps.max_num_ref_frames, 1);
        assert!(sps.frame_mbs_only && !sps.vui_present);
        // constraint_set0 and 1 are set, constraint_set2 is not.
        assert_eq!(sps.constraint_flags & 0xe0, 0xc0);
    }

    #[test]
    fn reads_avcc() {
        let mut avcc = vec![1, 0x42, 0xc0, 0x1e, 0xff, 0xe1, 0, 8];
        avcc.extend_from_slice(&PSP_SIZED_SPS);
        avcc.extend_from_slice(&[1, 0, 1, 0x68]);
        check(sps_from_extradata(&avcc).unwrap());
        assert_eq!(sps_from_extradata(&avcc[..10]), Err(H264Error::Truncated));
        assert_eq!(sps_from_extradata(&avcc[..6]), Err(H264Error::NoSps));
    }

    #[test]
    fn reads_annex_b_with_both_start_code_lengths() {
        // An access unit delimiter, then the SPS, then a PPS.
        let mut stream = vec![0, 0, 0, 1, 0x09, 0xf0, 0, 0, 1];
        stream.extend_from_slice(&PSP_SIZED_SPS);
        stream.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce]);
        check(sps_from_extradata(&stream).unwrap());
    }

    #[test]
    fn reports_missing_sps() {
        assert_eq!(sps_from_extradata(&[]), Err(H264Error::NoSps));
        assert_eq!(sps_from_extradata(&[9, 9]), Err(H264Error::NoSps));
        assert_eq!(sps_from_extradata(&[0, 0, 1, 0x68]), Err(H264Error::NoSps));
        assert_eq!(
            sps_from_extradata(&[1, 0, 0, 0, 0, 0xe0, 0, 0]),
            Err(H264Error::NoSps)
        );
    }
}
