//! `pocketshift`: command-line front end over `pocketshift-core`.

use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Args, Parser, Subcommand};
use pocketshift_core::caps::Capabilities;
use pocketshift_core::convert::Destination;
use pocketshift_core::encode::{CancelToken, Engine};
use pocketshift_core::plan::{Framing, Mode, Quality, Settings, SubtitleMode};
use pocketshift_core::tools::{self, Tools};
use pocketshift_core::{Error, device, info, scan};
use serde::Serialize;

/// Convert media for the players on PSP system software 6.61.
#[derive(Parser)]
#[command(name = "pocketshift", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert files and folders
    Convert(ConvertArgs),
    /// Print what PocketShift reads from a media file, as JSON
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

    /// Auto detects content. Audio extracts sound from video
    #[arg(short, long, default_value = "auto", value_parser = names(Mode::NAMES))]
    mode: String,

    #[arg(short, long, default_value = "best", value_parser = names(Quality::NAMES))]
    quality: String,

    /// Preserve the full frame or crop centrally to fill the PSP screen
    #[arg(long, default_value = "fit", value_parser = names(Framing::NAMES))]
    framing: String,

    /// auto burns in forced/default subtitle tracks or a Movie.srt/.ass beside the video
    #[arg(long, default_value = "auto", value_parser = names(SubtitleMode::NAMES))]
    subtitles: String,

    /// Write directly to a connected PSP or Memory Stick instead of -o
    #[arg(long)]
    psp: bool,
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
        eprintln!("PocketShift could not continue. {error}");
        ExitCode::FAILURE
    })
}

fn convert(args: &ConvertArgs) -> CliResult {
    let tools = Tools::locate()?;
    tools.check_features()?;
    let settings = Settings::new(
        args.mode.parse()?,
        args.quality.parse()?,
        args.framing.parse()?,
        args.subtitles.parse()?,
    )?;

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
    let mut failed = 0;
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
        match engine.convert(file, settings, &destination, &mut progress, &cancel) {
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
            Err(error) => {
                failed += 1;
                let name = file.file_name().unwrap_or(file.as_os_str());
                eprintln!("\r  Error converting {}. {error}", name.display());
            }
        }
    }
    say(format_args!(
        "Converted {} of {} files.",
        files.len() - failed,
        files.len()
    ));
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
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
        return Err("File not found.".into());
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

/// Decimal units, as the web interface shows them.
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
    Ok(ExitCode::SUCCESS)
}
