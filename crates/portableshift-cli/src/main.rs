//! `portableshift`: command-line front end over `portableshift-core`.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Args, Parser, Subcommand};
use portableshift_core::caps::Capabilities;
use portableshift_core::convert::Destination;
use portableshift_core::encode::{CancelToken, Engine};
use portableshift_core::plan::{
    Effort, Framing, Mode, MusicFormat, Quality, Settings, SubtitleMode, SubtitleSize, Tune,
};
use portableshift_core::tools::{self, Tools};
use portableshift_core::tracks::{Choices, SubtitleChoice};
use portableshift_core::tuning::{RateControl, Tuning};
use portableshift_core::{Error, device, fonts, info, profile, scan, series};
use serde::Serialize;

/// Convert video and audio files for the PlayStation Portable.
#[derive(Parser)]
#[command(name = "portableshift", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert files and folders
    Convert(Box<ConvertArgs>),
    /// Print what PortableShift reads from a media file, as JSON
    Probe {
        /// A local audio or video file
        file: PathBuf,
    },
    /// List mounted PSP storage
    Devices {
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Check that FFmpeg is installed with everything needed
    Doctor,
}

#[derive(Args)]
struct ConvertArgs {
    /// Files or folders to convert recursively
    #[arg(required = true)]
    inputs: Vec<PathBuf>,

    /// Destination for VIDEO and MUSIC
    #[arg(short, long, default_value = "PSP Export")]
    output: PathBuf,

    /// video: make PSP video. audio: make PSP music, also from video files
    #[arg(short, long, value_parser = names(Mode::NAMES))]
    mode: String,

    #[arg(short, long, default_value = "best", value_parser = names(Quality::NAMES))]
    quality: String,

    #[command(flatten)]
    advanced: AdvancedArgs,

    /// Preserve the full frame or crop centrally to fill the PSP screen
    #[arg(long, default_value = "fit", value_parser = names(Framing::NAMES))]
    framing: String,

    /// default burns in a subtitle file beside the video, else the forced or default track
    #[arg(long, default_value = "default", value_parser = names(SubtitleMode::NAMES))]
    subtitles: String,

    /// Subtitle file for one video. Other episodes of the series get their matching files
    #[arg(long, value_name = "FILE", conflicts_with = "subtitle_track")]
    subtitle_file: Option<PathBuf>,

    /// Size of text subtitles
    #[arg(long, default_value = "normal", value_parser = names(SubtitleSize::NAMES))]
    subtitle_size: String,

    /// tc, sc or jp (Noto Sans CJK), plex-tc, plex-sc or plex-jp (IBM Plex),
    /// an installed font family, or a font file
    #[arg(long, default_value = "tc")]
    subtitle_font: String,

    /// Burn in the Nth subtitle track of each video, counted from 1
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    subtitle_track: Option<u32>,

    /// Use the Nth audio track of each file, counted from 1
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    audio_track: Option<u32>,

    /// Write directly to a connected PSP or Memory Stick instead of -o
    #[arg(long)]
    psp: bool,
}

/// Values that replace the quality preset's.
#[derive(Args)]
#[command(next_help_heading = "Advanced")]
struct AdvancedArgs {
    /// Constant video quality, x264 CRF 12 to 32. Lower is better
    #[arg(long, value_name = "CRF", conflicts_with = "video_bitrate", value_parser = within(profile::CRF))]
    crf: Option<u32>,

    /// Average video bit rate, 200 to 8000 kbit/s, encoded in two passes
    #[arg(long, value_name = "KBPS", value_parser = within(profile::VIDEO_KBPS))]
    video_bitrate: Option<u32>,

    /// Highest video bit rate, 768 to 10000 kbit/s. Above 4000 is beyond what
    /// Sony used for this picture size
    #[arg(long, value_name = "KBPS", value_parser = within(profile::PEAK_KBPS))]
    max_video_bitrate: Option<u32>,

    /// Video mode: AAC sound at 64, 96, 128, 160, 192 or 256 kbit/s. Audio
    /// mode: MP3 or AAC at 96, 128, 160, 192, 224, 256 or 320 kbit/s
    #[arg(long, value_name = "KBPS")]
    audio_bitrate: Option<u32>,

    /// File type of encoded music
    #[arg(long, default_value = "mp3", value_parser = names(MusicFormat::NAMES))]
    audio_format: String,

    /// x264 speed preset. Slower gives better pictures for the size
    #[arg(long, value_parser = names(Effort::NAMES))]
    encoder_speed: Option<String>,

    /// x264 content tuning
    #[arg(long, default_value = "none", value_parser = names(Tune::NAMES))]
    tune: String,

    /// Longest distance between keyframes, 30 to 300 frames
    #[arg(long, value_name = "FRAMES", value_parser = within(profile::KEYFRAMES))]
    keyframe_interval: Option<u32>,

    /// Reference frames, 1 to 3
    #[arg(long, value_name = "N", value_parser = within(profile::REF_RANGE))]
    refs: Option<u32>,

    /// Consecutive B-frames, 0 to 16
    #[arg(long, value_name = "N", value_parser = within(profile::BFRAME_RANGE))]
    bframes: Option<u32>,
}

impl AdvancedArgs {
    /// The tuning the flags ask for.
    fn tuning(&self, mode: Mode) -> Result<Tuning, Box<dyn std::error::Error>> {
        let allowed: &[u32] = match mode {
            Mode::Video => &profile::SOUND_KBPS,
            Mode::Audio => &profile::MUSIC_KBPS,
        };
        if let Some(kbps) = self.audio_bitrate.filter(|kbps| !allowed.contains(kbps)) {
            let list: Vec<String> = allowed.iter().map(u32::to_string).collect();
            let list = list.join(", ");
            return Err(format!("--audio-bitrate {kbps} is not offered. Use {list}.").into());
        }
        let quality = self.crf.map(RateControl::Quality);
        let average = self.video_bitrate.map(RateControl::Average);
        let effort = self.encoder_speed.as_deref().map(str::parse).transpose()?;
        let (sound_kbps, music_kbps) = match mode {
            Mode::Video => (self.audio_bitrate, None),
            Mode::Audio => (None, self.audio_bitrate),
        };
        Ok(Tuning {
            rate: quality.or(average),
            peak_kbps: self.max_video_bitrate,
            sound_kbps,
            effort,
            keyframe: self.keyframe_interval,
            refs: self.refs,
            bframes: self.bframes,
            music_kbps,
            music_format: self.audio_format.parse()?,
            tune: self.tune.parse()?,
        })
    }
}

/// Accepts the whole numbers from the first of `range` to the second.
fn within(range: (u32, u32)) -> clap::builder::RangedI64ValueParser<u32> {
    clap::value_parser!(u32).range(i64::from(range.0)..=i64::from(range.1))
}

fn names(allowed: &'static [&'static str]) -> PossibleValuesParser {
    PossibleValuesParser::new(allowed)
}

type CliResult = Result<ExitCode, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Convert(args) => convert(&args),
        Command::Probe { file } => probe(&file),
        Command::Devices { json } => devices(json),
        Command::Doctor => doctor(),
    };
    result.unwrap_or_else(|error| {
        eprintln!("PortableShift could not continue. {error}");
        ExitCode::FAILURE
    })
}

fn convert(args: &ConvertArgs) -> CliResult {
    let tools = Tools::locate()?;
    tools.check_features()?;
    let mode: Mode = args.mode.parse()?;
    let settings = Settings::new(
        mode,
        args.quality.parse()?,
        args.framing.parse()?,
        args.subtitles.parse()?,
    )?
    .with_subtitle_style(args.subtitle_size.parse()?, args.subtitle_font.parse()?)
    .with_tuning(args.advanced.tuning(mode)?)?;

    // Stop FFmpeg and remove temporary files instead of dying mid-write.
    let cancel = CancelToken::new();
    let interrupt = cancel.clone();
    ctrlc::set_handler(move || interrupt.cancel())?;

    let output = if args.psp {
        let found = device::detect();
        let [psp] = found.as_slice() else {
            let roots: Vec<String> = found.iter().map(|d| d.root.display().to_string()).collect();
            let roots = if roots.is_empty() {
                "none".to_owned()
            } else {
                roots.join(", ")
            };
            return Err(
                format!("Connect exactly one PSP in USB mode or use -o. Found: {roots}.").into(),
            );
        };
        say(format_args!("Writing to the PSP at {}", psp.root.display()));
        psp.root.clone()
    } else {
        args.output.clone()
    };
    let destination = Destination {
        root: scan::resolve(&output)?,
        stage_locally: args.psp,
    };
    let files = scan::inputs(&args.inputs, &destination.root)?;
    if files.is_empty() {
        return Err("No input files found outside the output folder.".into());
    }

    let engine = Engine::new(tools);
    let matched = match &args.subtitle_file {
        Some(file) => {
            if !file.is_file() {
                return Err(Error::SubtitleMissing(file.display().to_string()).into());
            }
            series::anchor_for(file, &files)
                .map(|anchor| series::match_series(anchor, file, &files))
                .unwrap_or_default()
        }
        None => Vec::new(),
    };
    let (mut failed, mut skipped) = (0, 0);
    for (index, file) in files.iter().enumerate() {
        if cancel.is_cancelled() {
            return Ok(stopped());
        }
        say(format_args!(
            "[{}/{}] {}",
            index + 1,
            files.len(),
            file.display()
        ));
        let mut progress = show_progress;
        let result = choices(&engine, file, args, matched.get(index)).and_then(|choices| {
            engine.convert(
                file,
                settings.clone(),
                &choices,
                &destination,
                &mut progress,
                &cancel,
            )
        });
        match result {
            Ok(done) => {
                let extra = if done.plan.subtitled() {
                    " with subtitles"
                } else {
                    ""
                };
                say(format_args!("\r  Saved {}{extra}", done.path.display()));
            }
            Err(Error::Cancelled) => return Ok(stopped()),
            Err(_) if cancel.is_cancelled() => return Ok(stopped()),
            Err(Error::NoVideoTrack) => {
                skipped += 1;
                say(format_args!("  Skipped. This file has no video."));
            }
            Err(error) => {
                failed += 1;
                let name = file.file_name().unwrap_or(file.as_os_str());
                eprintln!("\r  Error converting {}. {error}", name.display());
            }
        }
    }
    let converted = files.len() - failed - skipped;
    say(format_args!(
        "Converted {converted} of {} files.",
        files.len()
    ));
    Ok(if failed == 0 && converted > 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The tracks and subtitle file the flags select for one input.
fn choices(
    engine: &Engine,
    file: &Path,
    args: &ConvertArgs,
    matched: Option<&Option<PathBuf>>,
) -> portableshift_core::Result<Choices> {
    let mut choices = Choices::default();
    if let Some(matched) = matched {
        match matched {
            Some(subtitle) => choices.subtitle = Some(SubtitleChoice::File(subtitle.clone())),
            None => say(format_args!(
                "  No matching subtitle file. Using the default."
            )),
        }
    }
    if args.audio_track.is_none() && args.subtitle_track.is_none() {
        return Ok(choices);
    }
    let tracks = engine.tracks(file)?;
    let nth = |number: u32| number as usize - 1;
    if let Some(number) = args.audio_track {
        let track = tracks.audio.get(nth(number)).ok_or(Error::TrackMissing)?;
        choices.audio_track = Some(track.stream);
    }
    if let Some(number) = args.subtitle_track.filter(|_| tracks.video_size.is_some()) {
        let track = tracks
            .subtitles
            .iter()
            .find(|track| track.order as usize == nth(number))
            .ok_or(Error::TrackMissing)?;
        choices.subtitle = Some(SubtitleChoice::Track(track.stream));
    }
    Ok(choices)
}

/// A line of status on stdout. A closed pipe mustn't stop the conversions.
fn say(line: std::fmt::Arguments<'_>) {
    let _ = writeln!(io::stdout(), "{line}");
}

fn show_progress(fraction: f64) {
    let mut out = io::stderr();
    if out.is_terminal() {
        let percent = format!("{:.0}%", fraction * 100.0);
        // Progress is cosmetic.
        let _ = write!(out, "\r  {percent:>4}").and_then(|()| out.flush());
    }
}

fn stopped() -> ExitCode {
    say(format_args!("\nStopped."));
    ExitCode::from(130)
}

/// Writes to stdout, returning errors (such as a closed pipe) instead of
/// panicking like `println!`.
fn print_json(value: &impl Serialize) -> Result<(), Box<dyn std::error::Error>> {
    let text = serde_json::to_string_pretty(value)?;
    writeln!(io::stdout().lock(), "{text}")?;
    Ok(())
}

fn probe(file: &Path) -> CliResult {
    if !file.is_file() {
        return Err("The file does not exist.".into());
    }
    print_json(&info::inspect(&Tools::locate()?, file)?)?;
    Ok(ExitCode::SUCCESS)
}

fn devices(json: bool) -> CliResult {
    let found = device::detect();
    if json {
        print_json(&found)?;
    } else if found.is_empty() {
        say(format_args!("No PSP storage found."));
    } else {
        let mut out = io::stdout().lock();
        for device in found {
            writeln!(
                out,
                "{}\t{} free of {}",
                device.root.display(),
                gigabytes(device.free_bytes),
                gigabytes(device.total_bytes)
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Decimal units.
fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

fn doctor() -> CliResult {
    let mut out = io::stdout().lock();
    let dirs = tools::search_dirs();
    for name in ["ffmpeg", "ffprobe"] {
        match tools::find_executable(name, &dirs) {
            Some(path) => writeln!(out, "ok       {name}: {}", path.display())?,
            None => writeln!(out, "MISSING  {name}")?,
        }
    }
    let tools = Tools::locate_in(&dirs)?;
    writeln!(out, "         {}", tools.version()?)?;

    let missing = tools.missing_features()?;
    for name in tools::REQUIRED_ENCODERS
        .iter()
        .chain(&tools::REQUIRED_MUXERS)
    {
        let state = if missing.contains(name) {
            "MISSING"
        } else {
            "ok"
        };
        writeln!(out, "{state:<8} {name}")?;
    }
    tools.check_features()?;
    let caps = Capabilities::detect(&tools);
    for (name, available) in [
        ("subtitles filter (text subtitles)", caps.subtitles),
        ("overlay filter (bitmap subtitles)", caps.overlay),
        ("zscale filter (HDR)", caps.zscale),
        ("tonemap filter (HDR)", caps.tonemap),
        ("soxr resampler", caps.soxr),
    ] {
        let state = if available { "ok" } else { "absent" };
        writeln!(out, "{state:<8} optional: {name}")?;
    }
    match fonts::bundled_dir() {
        Some(folder) => writeln!(
            out,
            "ok       optional: Noto CJK font ({})",
            folder.display()
        )?,
        None => writeln!(
            out,
            "absent   optional: Noto CJK font (system fonts are used)"
        )?,
    }
    let plex = fonts::bundled_dir().is_some_and(|folder| {
        [fonts::PLEX_TC, fonts::PLEX_SC, fonts::PLEX_JP]
            .iter()
            .flatten()
            .all(|file| folder.join(file).is_file())
    });
    let state = if plex { "ok" } else { "absent" };
    writeln!(out, "{state:<8} optional: IBM Plex Sans CJK fonts")?;
    Ok(ExitCode::SUCCESS)
}
