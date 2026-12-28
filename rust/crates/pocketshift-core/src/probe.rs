//! Reading media with ffprobe.
//!
//! Ports `probe()`, `seconds()` and the input restrictions from `media.py`.
//! Inputs are limited to the `file` protocol and to self-contained formats, so
//! a crafted file cannot make ffprobe open the network or other local files
//! through a playlist or manifest.
//!
//! Every field is optional: ffprobe omits what it does not know.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::tools::Tools;
use crate::{Error, Result, process};

/// Demuxers ffprobe may use. Keep identical to `FORMATS` in `media.py`.
///
/// No manifests, concat files, network streams, devices, or image sequences.
pub const FORMAT_WHITELIST: &str = concat!(
    "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,asf,flv,ogg,",
    "wav,flac,mp3,aac,aiff,ape,wv,tta,ac3,eac3,dts,amr,caf,au,dsf,mpc,",
    "mpc8,w64,opus,oma,rm,mxf,vob,ivf,h264,hevc,h263,m4v,vc1,nut,dv,yuv4mpegpipe,",
    "wtv,mjpeg,mjpeg_2000,asf_o,loas,aptx,aptx_hd,av1,obu,avs2,avs3,daud,dnxhd,dss,dsdiff,dtshd,",
    "dxa,flic,gif,h261,iff,ircam,live_flv,mlp,mmf,mpegvideo,nist_sphere,",
    "nsv,pvf,qcp,r3d,roq,sbc,shorten,smacker,sox,spdif,tak,truehd,vag,",
    "voc,vqf,vvc,wsaud,wve,xa,xmv,xwma,4xm,3dostr,ast,bink,binka,",
    "film_cpk,idcin,ipmovie,rl2,rpl,thp,vmd,vpk,",
    "apv,evc,iamf,lc3,osq,qoa,dhav,hca,adx,wsd,s337m,srt,ass,webvtt",
);

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Output of `ffprobe -show_streams -show_format`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProbeReport {
    /// Tracks in container order.
    pub streams: Vec<Stream>,
    /// Container-level information.
    pub format: Format,
}

/// Container-level information.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
#[allow(missing_docs)] // Names are ffprobe's own.
pub struct Format {
    pub format_name: Option<String>,
    pub duration: Option<String>,
    pub size: Option<String>,
    pub bit_rate: Option<String>,
    pub nb_streams: Option<u32>,
    pub tags: BTreeMap<String, String>,
}

/// One track. Numeric values that ffprobe prints as strings stay strings; use
/// [`positive_number`] to read them.
///
/// There is no `refs` field: current ffprobe no longer reports it. Read the
/// reference frame count from the SPS ([`crate::h264`]).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
#[allow(missing_docs)] // Names are ffprobe's own.
pub struct Stream {
    pub index: u32,
    pub codec_name: Option<String>,
    pub codec_type: Option<String>,
    pub codec_tag_string: Option<String>,
    pub profile: Option<String>,
    pub level: Option<i64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub pix_fmt: Option<String>,
    pub sample_aspect_ratio: Option<String>,
    pub display_aspect_ratio: Option<String>,
    pub field_order: Option<String>,
    pub has_b_frames: Option<i64>,
    pub avg_frame_rate: Option<String>,
    pub r_frame_rate: Option<String>,
    pub color_range: Option<String>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub sample_rate: Option<String>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub bit_rate: Option<String>,
    pub duration: Option<String>,
    pub disposition: Disposition,
    pub side_data_list: Vec<SideData>,
    pub tags: BTreeMap<String, String>,
    /// -show_data hexdump of the codec configuration.
    pub extradata: Option<String>,
}

impl Stream {
    /// Rotation in degrees from the display matrix, if there is a non-zero one.
    pub fn rotation(&self) -> Option<f64> {
        self.side_data_list
            .iter()
            .filter_map(|data| data.rotation)
            .find(|degrees| *degrees != 0.0)
    }
}

/// ffprobe's disposition flags (`0` or `1`).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
#[allow(missing_docs)] // Names are ffprobe's own.
pub struct Disposition {
    pub default: u8,
    pub comment: u8,
    pub forced: u8,
    pub attached_pic: u8,
    pub timed_thumbnails: u8,
    pub still_image: u8,
}

impl Disposition {
    /// Cover art, thumbnails and stills are never exported.
    pub fn is_artwork(&self) -> bool {
        self.attached_pic != 0 || self.timed_thumbnails != 0 || self.still_image != 0
    }
}

/// Per-stream side data, such as a display matrix or HDR metadata.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SideData {
    /// ffprobe's description of the block.
    pub side_data_type: Option<String>,
    /// Degrees, present on display matrices.
    pub rotation: Option<f64>,
}

/// A finite number greater than zero, or zero. Ports `seconds()`.
pub fn positive_number(value: Option<&str>) -> f64 {
    value
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|number| number.is_finite() && *number > 0.0)
        .unwrap_or(0.0)
}

/// Probes the streams and container of a local file.
pub fn probe(tools: &Tools, path: &Path) -> Result<ProbeReport> {
    // Extradata carries the H.264 SPS; newer ffprobe no longer reports refs.
    let query = ["-show_streams", "-show_format", "-show_data"];
    let json = run_ffprobe(tools, path, &query)?;
    parse_report(&json)
}

/// Parses ffprobe's JSON.
pub fn parse_report(json: &[u8]) -> Result<ProbeReport> {
    serde_json::from_slice(json).map_err(|error| Error::Unreadable {
        detail: error.to_string(),
    })
}

fn run_ffprobe(tools: &Tools, path: &Path, query: &[&str]) -> Result<Vec<u8>> {
    let command = ffprobe_command(&tools.ffprobe, path, query)?;
    let output = process::run("ffprobe", command, PROBE_TIMEOUT).map_err(|error| match error {
        Error::ToolTimeout(_) => Error::ProbeTimeout,
        other => other,
    })?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(Error::Unreadable {
            detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

fn ffprobe_command(ffprobe: &Path, path: &Path, query: &[&str]) -> Result<Command> {
    // An absolute path can't be mistaken for an option or a protocol.
    let path = std::path::absolute(path).map_err(|error| Error::Unreadable {
        detail: error.to_string(),
    })?;
    let mut command = process::command(ffprobe);
    command
        .args(["-v", "error"])
        .args(["-protocol_whitelist", "file"])
        .args(["-format_whitelist", FORMAT_WHITELIST])
        .args(query)
        .args(["-of", "json", "-i"])
        .arg(path);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_report_with_side_data_and_missing_fields() {
        let report = parse_report(
            br#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","level":30,
                  "disposition":{"default":1,"attached_pic":0,"dub":0},
                  "side_data_list":[{"side_data_type":"Display Matrix","rotation":-90,"displaymatrix":"..."}],
                  "unknown_key":true},
                 {"index":1,"codec_type":"attachment"}],
                "format":{"format_name":"mov,mp4","duration":"2.5","tags":{"major_brand":"MSNV"}}}"#,
        )
        .unwrap();
        assert_eq!(report.streams.len(), 2);
        assert_eq!(report.streams[0].disposition.default, 1);
        assert_eq!(report.streams[0].rotation(), Some(-90.0));
        assert_eq!(report.streams[1].codec_name, None);
        assert_eq!(report.format.tags["major_brand"], "MSNV");
    }

    #[test]
    fn rejects_output_that_is_not_json() {
        assert!(matches!(
            parse_report(b"nope"),
            Err(Error::Unreadable { .. })
        ));
    }

    #[test]
    fn positive_number_matches_python_seconds() {
        assert_eq!(positive_number(Some("12.5")), 12.5);
        for bad in ["0", "-1", "inf", "nan", "N/A", ""] {
            assert_eq!(positive_number(Some(bad)), 0.0, "{bad}");
        }
        assert_eq!(positive_number(None), 0.0);
    }

    #[test]
    fn command_restricts_inputs_and_passes_an_absolute_path() {
        let command =
            ffprobe_command(Path::new("ffprobe"), Path::new("-clip.mp4"), &["-x"]).unwrap();
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let after = |flag: &str| &args[args.iter().position(|a| a == flag).unwrap() + 1];
        assert_eq!(after("-protocol_whitelist"), "file");
        assert_eq!(after("-format_whitelist"), FORMAT_WHITELIST);
        assert!(Path::new(after("-i")).is_absolute());
    }
}
