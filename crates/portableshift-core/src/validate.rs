//! Structural PSP checks.

use std::path::Path;

use crate::framerate::FrameRate;
use crate::h264;
use crate::plan::{MusicFormat, Plan, Quality};
use crate::probe::{self, ProbeReport, positive_number};
use crate::profile::{AUDIO_RATES, MAX_FILE, VIDEO_LIMIT};
use crate::tools::Tools;
use crate::{Error, Result};

/// Common PSP profile checks for exports and quality-preserving remuxes. The
/// stream may declare up to `refs` reference frames, and B-frames only when
/// `bframes` is set. Any even picture up to 480x272 and H.264 level up to 5.2
/// is accepted.
pub fn matches_video(report: &ProbeReport, rate: FrameRate, refs: u32, bframes: bool) -> bool {
    let [video, audio] = report.streams.as_slice() else {
        return false;
    };
    let is = |value: &Option<String>, wanted: &str| value.as_deref() == Some(wanted);
    let sps_fits = video
        .extradata
        .as_deref()
        .and_then(h264::sps_from_dump)
        .is_some_and(|sps| (1..=refs).contains(&sps.max_num_ref_frames) && sps.frame_mbs_only);
    report
        .format
        .tags
        .get("major_brand")
        .is_some_and(|brand| brand == "MSNV")
        && is(&video.codec_name, "h264")
        && is(&video.profile, "Main")
        && (10..=52).contains(&video.level.unwrap_or(0))
        && is(&video.pix_fmt, "yuv420p")
        && video
            .width
            .is_some_and(|width| width > 0 && width <= 480 && width % 2 == 0)
        && video
            .height
            .is_some_and(|height| height > 0 && height <= 272 && height % 2 == 0)
        && is(&video.sample_aspect_ratio, "1:1")
        && video.has_b_frames.unwrap_or(0) <= i64::from(bframes)
        && is(&video.field_order, "progressive")
        && is(&video.avg_frame_rate, &rate.probe_string())
        && sps_fits
        && is(&audio.codec_name, "aac")
        && is(&audio.profile, "LC")
        && audio.channels == Some(2)
        && audio
            .sample_rate
            .as_deref()
            .is_some_and(|rate| AUDIO_RATES.contains(&rate))
}

/// Checks the probe report of a finished file of `size` bytes against its plan.
pub fn validate_report(report: &ProbeReport, plan: &Plan, size: u64) -> Result<()> {
    if size > MAX_FILE {
        return Err(Error::OutputTooLarge);
    }
    let streams = &report.streams;
    let format = &report.format;
    let sound: Vec<_> = streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("audio"))
        .collect();
    let art = streams
        .iter()
        .filter(|s| s.disposition.attached_pic != 0)
        .count();
    let Some(audio) = sound.first() else {
        return Err(Error::NoOutputAudio);
    };
    let duration = positive_number(format.duration.as_deref());
    let rate = if plan.video.is_some() {
        plan.audio_rate
    } else {
        44_100
    };
    let mut valid = sound.len() == 1
        && audio.channels == Some(2)
        && audio.sample_rate.as_deref() == Some(rate.to_string().as_str())
        && duration > 0.0;
    if plan.video.is_some() {
        let video = &streams[0];
        let drift =
            positive_number(audio.duration.as_deref()) - positive_number(video.duration.as_deref());
        if drift.abs() > 0.25 {
            return Err(Error::TrackLengthsDiffer);
        }
        let encoding = plan.encoding();
        let (width, height) = plan.output_size();
        valid = valid
            && video.width == Some(width)
            && video.height == Some(height)
            && plan.frame_rate.is_some_and(|rate| {
                let (refs, bframes) = (encoding.declared_refs(), encoding.bframes > 0);
                matches_video(report, rate, refs, bframes)
            });
        if duration > VIDEO_LIMIT {
            return Err(Error::OutputVideoTooLong);
        }
    } else {
        let format_name = format.format_name.as_deref().unwrap_or_default();
        let codec = audio.codec_name.as_deref();
        valid = valid && streams.len() == 1 + art && art <= 1;
        let aac = plan.preserve_aac
            || (plan.settings.quality() != Quality::Pcm
                && plan.settings.tuning().music_format == MusicFormat::Aac);
        valid = valid
            && if aac {
                format_name.split(',').any(|name| name == "mp4")
                    && codec == Some("aac")
                    && audio.profile.as_deref() == Some("LC")
            } else if plan.settings.quality() == Quality::Pcm {
                format_name == "wav" && codec == Some("pcm_s16le")
            } else {
                let bit_rate = audio.bit_rate.as_deref().and_then(|r| r.parse().ok());
                format_name == "mp3"
                    && codec == Some("mp3")
                    && (plan.preserve_mp3
                        || bit_rate == Some(i64::from(plan.encoding().music_kbps) * 1000))
            };
    }
    if valid {
        Ok(())
    } else {
        Err(Error::ProfileCheckFailed)
    }
}

/// Reopens the result independently and checks the actual encoded parameters.
pub fn validate(tools: &Tools, path: &Path, plan: &Plan) -> Result<ProbeReport> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_FILE {
        return Err(Error::OutputTooLarge);
    }
    let report = probe::probe(tools, path)?;
    validate_report(&report, plan, size)?;
    Ok(report)
}
