//! The plan-relevant summary of one input file.
//!
//! This reports facts only. Choosing tracks and deciding whether to copy or
//! encode is planning, which lives in [`crate::plan`].

use std::path::Path;

use serde::Serialize;

use crate::framerate::FrameRate;
use crate::h264::{self, Sps};
use crate::probe::{self, ProbeReport, Stream, positive_number};
use crate::tools::Tools;
use crate::{Result, naming};

/// Summary of a probed file.
#[derive(Clone, Debug, Serialize)]
pub struct MediaInfo {
    /// ffprobe's comma-separated container names.
    pub format_name: Option<String>,
    /// Container duration, or zero when unknown.
    pub duration: f64,
    /// Embedded title tag.
    pub title: Option<String>,
    /// MP4 major brand (`MSNV` for PSP files).
    pub major_brand: Option<String>,
    /// File name stem any export of this file would use.
    pub output_stem: String,
    /// Video tracks, including artwork (see [`VideoTrack::artwork`]).
    pub video: Vec<VideoTrack>,
    /// Audio tracks.
    pub audio: Vec<AudioTrack>,
    /// Subtitle tracks.
    pub subtitles: Vec<SubtitleTrack>,
}

/// A video track.
#[derive(Clone, Debug, Serialize)]
#[allow(missing_docs)] // Mostly ffprobe's own names.
pub struct VideoTrack {
    pub index: u32,
    pub codec: Option<String>,
    pub profile: Option<String>,
    pub level: Option<i64>,
    pub pix_fmt: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sample_aspect_ratio: Option<String>,
    pub field_order: Option<String>,
    pub has_b_frames: Option<i64>,
    pub avg_frame_rate: Option<String>,
    /// Frame rate a fresh PSP encode of this track would use.
    pub output_frame_rate: FrameRate,
    pub rotation: Option<f64>,
    pub color_space: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    /// PQ or HLG, which must be tone-mapped.
    pub hdr: bool,
    pub duration: f64,
    pub bit_rate: u64,
    pub default: bool,
    /// Cover art, thumbnail or still image.
    pub artwork: bool,
    /// Parsed sequence parameter set of an H.264 track.
    pub h264_sps: Option<Sps>,
    /// Why `h264_sps` is missing for an H.264 track.
    pub h264_sps_error: Option<String>,
}

/// An audio track.
#[derive(Clone, Debug, Serialize)]
#[allow(missing_docs)] // ffprobe's own names.
pub struct AudioTrack {
    pub index: u32,
    pub codec: Option<String>,
    pub codec_tag: Option<String>,
    pub profile: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub duration: f64,
    pub bit_rate: u64,
    pub default: bool,
}

/// A subtitle track.
#[derive(Clone, Debug, Serialize)]
#[allow(missing_docs)] // ffprobe's own names.
pub struct SubtitleTrack {
    pub index: u32,
    pub codec: Option<String>,
    pub language: Option<String>,
    pub default: bool,
}

/// Probes `path` and parses the SPS of every H.264 video track.
pub fn inspect(tools: &Tools, path: &Path) -> Result<MediaInfo> {
    let report = probe::probe(tools, path)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut info = summarize(&report, &name);
    for track in &mut info.video {
        if track.codec.as_deref() != Some("h264") || track.artwork {
            continue;
        }
        let parsed = report
            .streams
            .iter()
            .find(|stream| stream.index == track.index)
            .and_then(|stream| stream.extradata.as_deref())
            .and_then(h264::decode_hexdump)
            .ok_or_else(|| "no codec configuration data".to_owned())
            .and_then(|data| h264::sps_from_extradata(&data).map_err(|error| error.to_string()));
        match parsed {
            Ok(sps) => track.h264_sps = Some(sps),
            Err(error) => track.h264_sps_error = Some(error),
        }
    }
    Ok(info)
}

/// Builds the summary from an existing report, without the SPS.
pub fn summarize(report: &ProbeReport, name: &str) -> MediaInfo {
    let of_type = |kind: &'static str| {
        report
            .streams
            .iter()
            .filter(move |stream| stream.codec_type.as_deref() == Some(kind))
    };
    MediaInfo {
        format_name: report.format.format_name.clone(),
        duration: positive_number(report.format.duration.as_deref()),
        title: report.format.tags.get("title").cloned(),
        major_brand: report.format.tags.get("major_brand").cloned(),
        output_stem: naming::output_stem(name),
        video: of_type("video").map(video_track).collect(),
        audio: of_type("audio").map(audio_track).collect(),
        subtitles: of_type("subtitle")
            .map(|stream| SubtitleTrack {
                index: stream.index,
                codec: stream.codec_name.clone(),
                language: stream.tags.get("language").cloned(),
                default: stream.disposition.default != 0,
            })
            .collect(),
    }
}

fn video_track(stream: &Stream) -> VideoTrack {
    VideoTrack {
        index: stream.index,
        codec: stream.codec_name.clone(),
        profile: stream.profile.clone(),
        level: stream.level,
        pix_fmt: stream.pix_fmt.clone(),
        width: stream.width,
        height: stream.height,
        sample_aspect_ratio: stream.sample_aspect_ratio.clone(),
        field_order: stream.field_order.clone(),
        has_b_frames: stream.has_b_frames,
        avg_frame_rate: stream.avg_frame_rate.clone(),
        output_frame_rate: FrameRate::for_stream(stream),
        rotation: stream.rotation(),
        color_space: stream.color_space.clone(),
        color_transfer: stream.color_transfer.clone(),
        color_primaries: stream.color_primaries.clone(),
        hdr: matches!(
            stream.color_transfer.as_deref(),
            Some("smpte2084" | "arib-std-b67")
        ),
        duration: positive_number(stream.duration.as_deref()),
        bit_rate: positive_number(stream.bit_rate.as_deref()) as u64,
        default: stream.disposition.default != 0,
        artwork: stream.disposition.is_artwork(),
        h264_sps: None,
        h264_sps_error: None,
    }
}

fn audio_track(stream: &Stream) -> AudioTrack {
    AudioTrack {
        index: stream.index,
        codec: stream.codec_name.clone(),
        codec_tag: stream.codec_tag_string.clone(),
        profile: stream.profile.clone(),
        sample_rate: stream.sample_rate.as_deref().and_then(|v| v.parse().ok()),
        channels: stream.channels,
        duration: positive_number(stream.duration.as_deref()),
        bit_rate: positive_number(stream.bit_rate.as_deref()) as u64,
        default: stream.disposition.default != 0,
    }
}
