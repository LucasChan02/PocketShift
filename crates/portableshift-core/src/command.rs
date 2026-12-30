//! FFmpeg argument lists.
//!
//! The lists exclude the program name. The golden tests pin them argument for
//! argument.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::caps::Capabilities;
use crate::filters::{audio_filter, video_filter};
use crate::plan::{MusicFormat, Plan, Quality, Tune};
use crate::probe::FORMAT_WHITELIST;
use crate::profile::{COVER_SIZE, FAT32_BUDGET, MAX_FILE, THUMBNAIL};
use crate::tuning::RateControl;
use crate::{Error, Result};

/// What commands depend on besides the plan.
#[derive(Clone, Debug)]
pub struct BuildContext {
    /// Optional features of the FFmpeg build.
    pub caps: Capabilities,
    /// Threads for decoding, filtering and x264.
    pub threads: u32,
    /// Folder of fonts for libass, when the bundled font is available.
    pub fonts: Option<PathBuf>,
    /// Name of the chosen subtitle font.
    pub font: Option<String>,
}

/// Up to six threads, as many as there are processors.
pub fn default_threads() -> u32 {
    std::thread::available_parallelism().map_or(2, |n| n.get().min(6) as u32)
}

/// Which invocation of an encode to build.
#[derive(Clone, Copy, Debug)]
pub enum Stage<'a> {
    /// The only pass.
    Single,
    /// Analysis pass of a two-pass encode, with its statistics file prefix.
    First(&'a Path),
    /// Encoding pass of a two-pass encode.
    Second(&'a Path),
}

#[derive(Default)]
struct Args(Vec<OsString>);

impl Args {
    fn add<const N: usize>(&mut self, args: [&str; N]) {
        self.0.extend(args.map(OsString::from));
    }

    fn pair(&mut self, flag: &str, value: impl Into<OsString>) {
        self.0.push(flag.into());
        self.0.push(value.into());
    }
}

/// Highest average video kbit/s that keeps the MP4 inside a FAT32 file.
pub fn rate_budget(plan: &Plan) -> Option<i64> {
    if plan.duration == 0.0 {
        return None;
    }
    let total = MAX_FILE as f64 * FAT32_BUDGET * 8.0 / plan.duration / 1000.0;
    Some((total - f64::from(plan.audio_kbps()) - 24.0) as i64)
}

/// Average and maximum video rates in kbit/s, lowered to fit the budget. An
/// average of zero means constant quality.
pub fn video_rates(plan: &Plan) -> Result<(i64, i64)> {
    let encoding = plan.encoding();
    let rate = match encoding.rate {
        RateControl::Quality(_) => 0,
        RateControl::Average(kbps) => i64::from(kbps),
    };
    let mut ceiling = i64::from(encoding.peak_kbps);
    if let Some(budget) = rate_budget(plan) {
        if budget < 150 {
            return Err(Error::VideoTooLongForFile);
        }
        ceiling = ceiling.min(budget);
    }
    // The average can't be above the peak.
    Ok((rate.min(ceiling), ceiling))
}

/// Makes `path` absolute, leaving a rooted path without a drive alone.
pub(crate) fn absolute(path: &Path) -> Result<PathBuf> {
    let rooted_without_drive = cfg!(windows)
        && path.has_root()
        && !matches!(
            path.components().next(),
            Some(std::path::Component::Prefix(_))
        );
    if rooted_without_drive {
        Ok(path.to_owned())
    } else {
        Ok(std::path::absolute(path)?)
    }
}

fn aac_options(caps: &Capabilities, kbps: u32, args: &mut Args) {
    let (encoder, profile) = if caps.aac_at {
        ("aac_at", "0")
    } else if caps.libfdk_aac {
        ("libfdk_aac", "aac_low")
    } else {
        ("aac", "aac_low")
    };
    args.add(["-c:a", encoder, "-profile:a", profile, "-b:a"]);
    args.0.push(format!("{kbps}k").into());
}

/// Embeds front cover art as a small baseline JPEG.
fn cover_options(plan: &Plan, args: &mut Args) {
    let Some(cover) = plan.cover else {
        return;
    };
    let size = COVER_SIZE;
    args.pair("-map", format!("0:{cover}"));
    args.add(["-c:v", "mjpeg", "-q:v", "3"]);
    args.pair(
        "-vf",
        format!(
            "scale='min({size},iw)':'min({size},ih)':force_original_aspect_ratio=decrease:\
             force_divisible_by=2:flags=lanczos,format=yuvj420p"
        ),
    );
    args.add(["-disposition:v", "attached_pic"]);
}

fn music_options(ctx: &BuildContext, plan: &Plan, args: &mut Args) -> Result<()> {
    let quality = plan.settings.quality();
    if quality == Quality::Pcm {
        if plan.duration * 176_400.0 > (MAX_FILE - 65536) as f64 {
            return Err(Error::PcmTooLarge);
        }
        args.add(["-ac", "2", "-c:a", "pcm_s16le"]);
        args.pair(
            "-af",
            audio_filter(&ctx.caps, ":osf=s16:dither_method=triangular_hp", 44_100),
        );
        args.add(["-f", "wav"]);
        return Ok(());
    }
    if plan.preserve_aac {
        args.add(["-c:a", "copy"]);
        cover_options(plan, args);
        args.add(["-movflags", "+faststart", "-f", "ipod"]);
        return Ok(());
    }
    let kbps = plan.encoding().music_kbps;
    if plan.settings.tuning().music_format == MusicFormat::Aac {
        aac_options(&ctx.caps, kbps, args);
        args.add(["-ac", "2"]);
        args.pair("-af", audio_filter(&ctx.caps, "", 44_100));
        cover_options(plan, args);
        args.add(["-movflags", "+faststart", "-f", "ipod"]);
        return Ok(());
    }
    let size = plan.duration * f64::from(kbps) * 125.0;
    if !plan.preserve_mp3 && size > MAX_FILE as f64 * FAT32_BUDGET {
        return Err(Error::Mp3TooLong);
    }
    args.add(["-id3v2_version", "3"]);
    cover_options(plan, args);
    args.add(["-f", "mp3"]);
    if plan.preserve_mp3 {
        args.add(["-c:a", "copy"]);
    } else {
        args.add(["-c:a", "libmp3lame"]);
        args.pair("-b:a", format!("{kbps}k"));
        args.add(["-compression_level", "0", "-ac", "2"]);
        args.pair("-af", audio_filter(&ctx.caps, "", 44_100));
    }
    Ok(())
}

fn video_options(
    ctx: &BuildContext,
    plan: &Plan,
    stage: Stage<'_>,
    source: &Path,
    video: u32,
    args: &mut Args,
) -> Result<()> {
    if plan.preserve_video {
        args.pair("-map", format!("0:{video}"));
        args.add(["-c", "copy"]);
        return Ok(());
    }
    let encoding = plan.encoding();
    let (rate, ceiling) = video_rates(plan)?;
    // A plan with video always has a frame rate.
    let graph = video_filter(plan, source, ctx.fonts.as_deref(), ctx.font.as_deref())
        .ok_or(Error::NoVideoTrack)?;
    args.pair("-filter_complex", graph);
    args.add(["-map", "[v]", "-c:v", "libx264"]);
    args.pair("-threads:v", ctx.threads.to_string());
    args.pair("-preset", encoding.effort.as_str());
    if encoding.tune != Tune::None {
        args.pair("-tune", encoding.tune.as_str());
    }
    args.add(["-profile:v", "main", "-pix_fmt", "yuv420p"]);
    args.pair("-refs", encoding.refs.to_string());
    args.pair("-bf", encoding.bframes.to_string());
    args.pair("-g", encoding.keyframe.to_string());
    args.add(["-coder", "ac"]);
    // The PSP rejects B-pyramids and can glitch on weighted prediction. Its
    // player also needs BT.709 primaries and transfer; libx264 writes them
    // from these parameters.
    let mut x264 = vec![
        "aq-mode=3",
        "weightp=0",
        "colorprim=bt709",
        "transfer=bt709",
    ];
    if encoding.bframes != 0 {
        x264.push("b-pyramid=none");
    }
    args.pair("-x264-params", x264.join(":"));
    match encoding.rate {
        RateControl::Quality(crf) => args.pair("-crf", crf.to_string()),
        RateControl::Average(_) => args.pair("-b:v", format!("{rate}k")),
    }
    let pass = match stage {
        Stage::Single => None,
        Stage::First(log) => Some(("1", log)),
        Stage::Second(log) => Some(("2", log)),
    };
    if let Some((number, log)) = pass {
        args.pair("-pass", number);
        args.pair("-passlogfile", log);
    }
    args.pair("-maxrate:v", format!("{ceiling}k"));
    args.pair("-bufsize:v", format!("{}k", plan.vbv_buffer()));
    // The PSP shows corrupted colours when BT.2020 is tagged, so every export
    // is tagged BT.709 primaries and transfer with a BT.601 matrix.
    args.add([
        "-colorspace",
        "smpte170m",
        "-color_range",
        "tv",
        "-color_trc",
        "bt709",
        "-color_primaries",
        "bt709",
    ]);
    Ok(())
}

fn audio_track_options(ctx: &BuildContext, plan: &Plan, args: &mut Args) {
    if plan.preserve_video {
        // Copied tracks already have matching lengths; -shortest would drop a packet.
        if let Some(audio) = plan.audio {
            args.pair("-map", format!("0:{audio}"));
        }
        return;
    }
    // Finite padding keeps audio aligned even if one track is much shorter.
    let mut filter = audio_filter(&ctx.caps, ":async=1:first_pts=0", plan.audio_rate);
    if plan.duration != 0.0 && plan.audio.is_some() {
        let duration = plan.duration;
        filter += &format!(",apad=whole_dur={duration:.6},atrim=duration={duration:.6}");
    }
    if plan.duration != 0.0 || plan.audio.is_none() {
        args.add(["-shortest"]);
    }
    match plan.audio {
        Some(audio) => args.pair("-map", format!("0:{audio}")),
        None => args.pair("-map", "1:a:0"),
    }
    aac_options(&ctx.caps, plan.audio_kbps(), args);
    args.add(["-ac", "2"]);
    args.pair("-af", filter);
}

fn base(ctx: &BuildContext, source: &Path) -> Args {
    let threads = ctx.threads.to_string();
    let mut args = Args::default();
    args.add(["-nostdin", "-hide_banner", "-v", "error", "-y", "-xerror"]);
    args.add(["-abort_on", "empty_output_stream"]);
    args.add(["-progress", "pipe:1", "-nostats"]);
    args.pair("-filter_threads", threads.clone());
    args.pair("-threads", threads);
    args.add(["-protocol_whitelist", "file"]);
    args.pair("-format_whitelist", FORMAT_WHITELIST);
    args.pair("-i", source);
    args
}

fn finish(mut args: Args, target: &Path) -> Vec<OsString> {
    args.pair("-fs", (MAX_FILE + 1).to_string());
    args.0.push(target.into());
    args.0
}

/// One FFmpeg invocation.
pub fn command(
    ctx: &BuildContext,
    source: &Path,
    target: &Path,
    plan: &Plan,
    stage: Stage<'_>,
) -> Result<Vec<OsString>> {
    let source = absolute(source)?;
    let mut args = base(ctx, &source);
    let title = format!("title={}", plan.title);
    let Some(video) = plan.video else {
        let audio = plan.audio.ok_or(Error::NoAudioTrack)?;
        args.pair("-map", format!("0:{audio}"));
        args.add(["-map_metadata", "0", "-map_chapters", "-1"]);
        args.pair("-metadata", title);
        music_options(ctx, plan, &mut args)?;
        return Ok(finish(args, &absolute(target)?));
    };
    if matches!(stage, Stage::First(_)) {
        video_options(ctx, plan, stage, &source, video, &mut args)?;
        args.add(["-an", "-f", "null", "-"]);
        return Ok(args.0);
    }
    if plan.audio.is_none() {
        let mut silence = format!("anullsrc=r={}:cl=stereo", plan.audio_rate);
        if plan.duration != 0.0 {
            silence += &format!(":d={:.6}", plan.duration);
        }
        args.add(["-f", "lavfi"]);
        args.pair("-i", silence);
    }
    // FFmpeg's PSP muxer requires video first and exactly one audio track.
    video_options(ctx, plan, stage, &source, video, &mut args)?;
    audio_track_options(ctx, plan, &mut args);
    args.add(["-map_metadata", "-1", "-map_chapters", "-1"]);
    args.pair("-metadata", title);
    args.add(["-movflags", "+faststart", "-f", "psp"]);
    Ok(finish(args, &absolute(target)?))
}

/// Copies the source's attached fonts into `fonts` and, with `stream`, its
/// subtitle track into `script`, in one read of the file.
pub fn extract_command(
    source: &Path,
    attachments: &[u32],
    fonts: &Path,
    stream: Option<u32>,
    script: &Path,
) -> Result<Vec<OsString>> {
    let mut args = Args::default();
    args.add(["-nostdin", "-hide_banner", "-v", "error", "-y"]);
    args.add(["-protocol_whitelist", "file"]);
    args.pair("-format_whitelist", FORMAT_WHITELIST);
    // Our own file names: names inside the source can't be trusted.
    for index in attachments {
        args.pair(
            &format!("-dump_attachment:{index}"),
            fonts.join(format!("attached{index}.ttf")),
        );
    }
    args.pair("-i", absolute(source)?);
    match stream {
        Some(stream) => {
            args.pair("-map", format!("0:{stream}"));
            args.add(["-c:s", "copy"]);
            args.0.push(script.into());
        }
        // FFmpeg needs an output; this one reads nothing further.
        None => args.add(["-t", "0", "-f", "null", "-"]),
    }
    Ok(args.0)
}

/// Frames the thumbnail is picked from.
const THUMBNAIL_FRAMES: u32 = 48;

/// Opens `video` where the thumbnail is taken from, near its start.
fn thumbnail_input(video: &Path, duration: f64) -> Result<Args> {
    let start = (duration * 0.1).min(60.0);
    let mut args = Args::default();
    args.add(["-nostdin", "-hide_banner", "-v", "error", "-y"]);
    args.pair("-ss", format!("{start:.3}"));
    args.pair("-i", absolute(video)?);
    args.add(["-an"]);
    Ok(args)
}

/// Prints, for the frames the thumbnail is picked from, where the picture that
/// isn't black begins and ends.
pub fn bars_command(video: &Path, duration: f64) -> Result<Vec<OsString>> {
    let mut args = thumbnail_input(video, duration)?;
    args.pair("-frames:v", THUMBNAIL_FRAMES.to_string());
    args.add([
        "-vf",
        "cropdetect=round=2:skip=0,metadata=mode=print:file=-",
    ]);
    args.add(["-f", "null", "-"]);
    Ok(args.0)
}

/// A baseline JPEG from a representative frame near the start of `video`. The
/// picture fills the whole thumbnail, so what doesn't fit its shape is cut off
/// equally from both sides. `bars` is the width of black to cut from each side
/// and from the top and bottom first.
pub fn thumbnail_command(
    video: &Path,
    target: &Path,
    duration: f64,
    bars: (u32, u32),
) -> Result<Vec<OsString>> {
    let (width, height) = THUMBNAIL;
    let mut args = thumbnail_input(video, duration)?;
    args.add(["-frames:v", "1"]);
    let trim = match bars {
        (0, 0) => String::new(),
        (x, y) => format!("crop=iw-{}:ih-{},", 2 * x, 2 * y),
    };
    args.pair(
        "-vf",
        format!(
            "{trim}thumbnail={THUMBNAIL_FRAMES},scale={width}:{height}:\
             force_original_aspect_ratio=increase:force_divisible_by=2:flags=lanczos,\
             crop={width}:{height},setsar=1,format=yuvj420p"
        ),
    );
    args.add(["-c:v", "mjpeg", "-q:v", "2", "-f", "image2"]);
    args.0.push(absolute(target)?.into());
    Ok(args.0)
}
