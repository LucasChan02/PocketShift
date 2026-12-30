//! Running FFmpeg with progress and cancellation.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use crate::ass::restyle;
use crate::caps::Capabilities;
use crate::charset::utf8_subtitle;
use crate::command::{
    BuildContext, Stage, bars_command, command, default_threads, extract_command, thumbnail_command,
};
use crate::fonts::{FontSet, bundled_dir, resolve};
use crate::plan::{Plan, Subtitle, SubtitleFont};
use crate::probe::positive_number;
use crate::scratch::{self, Scratch};
use crate::tools::Tools;
use crate::validate::validate;
use crate::{Error, Result, process};

const POLL: Duration = Duration::from_millis(250);
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(120);
/// How much of FFmpeg's error output is kept.
const LOG_BYTES: u64 = 4096;

/// A flag shared between the thread that encodes and the one that stops it.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// A token that has not been cancelled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the running work to stop.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether [`Self::cancel`] was called.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Fails with [`Error::Cancelled`] once cancelled.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// The located tools and what they can do.
#[derive(Clone, Debug)]
pub struct Engine {
    /// The executables to run.
    pub tools: Tools,
    /// Inputs to command building.
    pub context: BuildContext,
}

impl Engine {
    /// Detects the optional features of `tools`, and removes what an earlier
    /// run that was killed left in the temporary folder.
    pub fn new(tools: Tools) -> Self {
        scratch::sweep(&std::env::temp_dir());
        let context = BuildContext {
            caps: Capabilities::detect(&tools),
            threads: default_threads(),
            fonts: bundled_dir(),
            font: None,
        };
        Self { tools, context }
    }

    /// Encodes `source` to the temporary file `target` and checks the result.
    /// The caller publishes it afterwards (see [`crate::publish`]).
    ///
    /// Videos also receive a thumbnail at [`thumbnail_path`]`(target)`.
    /// `progress` gets fractions from 0 to 1.
    pub fn encode(
        &self,
        source: &Path,
        target: &Path,
        plan: &Plan,
        progress: &mut dyn FnMut(f64),
        cancel: &CancelToken,
    ) -> Result<()> {
        cancel.check()?;
        let work = Scratch::new_in(&std::env::temp_dir())?;
        let mut plan = plan.clone();
        let context = self.prepare_subtitle(source, &mut plan, work.path(), cancel)?;
        let plan = &plan;
        let mut run = |stage: Stage<'_>, offset: f64, scale: f64| {
            let args = command(&context, source, target, plan, stage)?;
            let share = Share { offset, scale };
            self.run_ffmpeg(args, plan, share, progress, cancel)
        };
        if plan.two_pass() {
            let log = work.path().join("x264");
            run(Stage::First(&log), 0.0, 0.45)?;
            run(Stage::Second(&log), 0.45, 0.55)?;
        } else {
            run(Stage::Single, 0.0, 1.0)?;
        }
        validate(&self.tools, target, plan)?;
        if plan.video.is_some() {
            self.make_thumbnail(target, plan.duration, plan.output_size());
        }
        progress(1.0);
        Ok(())
    }

    /// Readies a text subtitle inside `work`: other encodings become UTF-8, and
    /// an ASS script gets the chosen size and fonts it can use. Returns the
    /// context to build commands with.
    fn prepare_subtitle(
        &self,
        source: &Path,
        plan: &mut Plan,
        work: &Path,
        cancel: &CancelToken,
    ) -> Result<BuildContext> {
        let mut context = self.context.clone();
        let (file, stream) = match &plan.subtitle {
            Some(Subtitle::File(file)) => (Some(file.clone()), None),
            Some(Subtitle::Text { stream, .. }) => (None, Some(*stream)),
            _ => return Ok(context),
        };
        let chosen = resolve(plan.settings.subtitle_font(), self.context.fonts.as_deref())?;
        context.font = chosen.as_ref().map(|face| face.name.clone());
        // libass takes one font folder. A font file of the person's own, or
        // fonts attached to the source, need one made for this conversion.
        let own_file = matches!(plan.settings.subtitle_font(), SubtitleFont::File(_));
        let attached = plan.styled_subtitle && !plan.font_attachments.is_empty();
        let fonts = work.join("fonts");
        std::fs::create_dir(&fonts)?;
        if own_file || attached {
            if let Some(file) = chosen.as_ref().and_then(|face| face.file.as_ref()) {
                let to = fonts.join(file.file_name().unwrap_or_default());
                if std::fs::hard_link(file, &to).is_err() {
                    std::fs::copy(file, &to)?;
                }
            }
            context.fonts = Some(fonts.clone());
        }
        if !plan.styled_subtitle {
            if let Some(file) = file {
                plan.subtitle = Some(Subtitle::File(utf8_subtitle(&file, work)?));
            }
            return Ok(context);
        }

        let extracted = work.join("track.ass");
        if stream.is_some() || !plan.font_attachments.is_empty() {
            let args = extract_command(source, &plan.font_attachments, &fonts, stream, &extracted)?;
            let share = Share {
                offset: 0.0,
                scale: 0.0,
            };
            self.run_ffmpeg(args, plan, share, &mut |_| {}, cancel)?;
        }
        let script = match &file {
            Some(file) => utf8_subtitle(file, work)?,
            None => extracted,
        };
        let folders: Vec<&Path> = context.fonts.iter().map(PathBuf::as_path).collect();
        let available = FontSet::load(&folders);
        let text = std::fs::read_to_string(&script)?;
        let restyled = restyle(
            &text,
            plan.settings.subtitle_size().points(),
            context.font.as_deref(),
            &mut |font, characters| available.usable(font, characters),
        );
        let adjusted = work.join("subtitle.ass");
        std::fs::write(&adjusted, restyled)?;
        plan.subtitle = Some(Subtitle::File(adjusted));
        Ok(context)
    }

    /// A missing thumbnail never blocks playback, so failures only remove it.
    fn make_thumbnail(&self, video: &Path, duration: f64, size: (u32, u32)) {
        let thumbnail = thumbnail_path(video);
        let run = |args: Vec<OsString>| {
            let mut ffmpeg = process::command(&self.tools.ffmpeg);
            ffmpeg.args(args);
            process::run("ffmpeg", ffmpeg, THUMBNAIL_TIMEOUT)
        };
        // Without an answer about black bars, the whole picture is used.
        let bars = bars_command(video, duration)
            .and_then(run)
            .ok()
            .filter(|output| output.status.success())
            .map_or((0, 0), |output| {
                black_bars(&String::from_utf8_lossy(&output.stdout), size)
            });
        let made = thumbnail_command(video, &thumbnail, duration, bars).and_then(run);
        if !made.is_ok_and(|output| output.status.success()) {
            // It may not exist at all.
            let _ = std::fs::remove_file(thumbnail);
        }
    }

    fn run_ffmpeg(
        &self,
        args: Vec<OsString>,
        plan: &Plan,
        share: Share,
        progress: &mut dyn FnMut(f64),
        cancel: &CancelToken,
    ) -> Result<()> {
        let launch = |source| Error::Launch {
            tool: "ffmpeg",
            source,
        };
        let mut ffmpeg = process::command(&self.tools.ffmpeg);
        ffmpeg
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // The guard kills the child however this function is left.
        let mut child = Guard(process::spawn(&mut ffmpeg).map_err(launch)?);
        let stdout = child.0.stdout.take();
        let mut stderr = child.0.stderr.take();

        let duration = plan.duration;
        let (sender, receiver) = mpsc::channel();
        let reader = thread::spawn(move || {
            let Some(stdout) = stdout else { return };
            for line in BufReader::new(stdout).split(b'\n') {
                let Ok(line) = line else { break };
                if let Some(fraction) = share.progress(&line, duration)
                    && sender.send(fraction).is_err()
                {
                    break;
                }
            }
        });
        // Drained fully so FFmpeg never blocks on it; only the start is kept.
        let errors = thread::spawn(move || {
            let mut log = Vec::new();
            if let Some(stderr) = stderr.as_mut() {
                // A read error only shortens the diagnostic.
                let _ = stderr.by_ref().take(LOG_BYTES).read_to_end(&mut log);
                let _ = std::io::copy(stderr, &mut std::io::sink());
            }
            log
        });

        let status = loop {
            match receiver.recv_timeout(POLL) {
                Ok(fraction) => progress(fraction),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => thread::sleep(Duration::from_millis(10)),
            }
            if let Some(status) = child.0.try_wait().map_err(launch)? {
                break status;
            }
            cancel.check()?;
        };
        // Both pipes are closed now, so the threads finish.
        let _ = reader.join();
        receiver.try_iter().for_each(progress);
        let log = errors.join().unwrap_or_default();
        if status.success() {
            return Ok(());
        }
        // Ctrl+C can reach FFmpeg before the flag is seen here.
        cancel.check()?;
        // HDR and SDR BT.2020 both need the zscale filter.
        Err(failure(&log, plan.bt2020))
    }
}

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        // Both fail harmlessly if the child has already been reaped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The part of the overall progress bar one invocation fills.
#[derive(Clone, Copy)]
struct Share {
    offset: f64,
    scale: f64,
}

impl Share {
    /// Reads an `out_time_us=` line of `-progress` output.
    fn progress(self, line: &[u8], duration: f64) -> Option<f64> {
        let value = line.strip_prefix(b"out_time_us=")?;
        if duration == 0.0 {
            return None;
        }
        let elapsed = positive_number(std::str::from_utf8(value).ok()) / 1_000_000.0;
        Some((self.offset + self.scale * (elapsed / duration).min(1.0)).min(0.99))
    }
}

fn failure(log: &[u8], hdr: bool) -> Error {
    let log = String::from_utf8_lossy(log);
    if hdr && log.contains("No such filter") {
        return Error::HdrFiltersMissing;
    }
    let detail = log
        .trim()
        .split(['\r', '\n'])
        .find(|line| !line.is_empty())
        .unwrap_or("Check the input file.");
    Error::EncodeFailed(detail.chars().take(250).collect())
}

/// The black bars built into a picture of `size`, from what [`bars_command`]
/// printed: the width to cut from each side, and from the top and bottom. Only
/// what is black on both sides counts, so that a dark scene isn't cut into.
fn black_bars(report: &str, size: (u32, u32)) -> (u32, u32) {
    // The detected edges only widen, so the last ones cover every frame.
    let edge = |name: &str| {
        report
            .lines()
            .rev()
            .find_map(|line| {
                line.trim()
                    .strip_prefix("lavfi.cropdetect.")?
                    .strip_prefix(name)
            })
            .and_then(|value| value.strip_prefix('=')?.parse::<i64>().ok())
    };
    let bar = |first: &str, last: &str, length: u32| {
        let (Some(first), Some(last)) = (edge(first), edge(last)) else {
            return 0;
        };
        let both = first.min(i64::from(length) - 1 - last);
        // Rounded up to even, as 4:2:0 cropping needs, and two more for the
        // bar's blurred edge. A "bar" that leaves less than half is a black
        // picture, not a border.
        u32::try_from(both)
            .ok()
            .filter(|bar| *bar > 0)
            .map(|bar| bar.next_multiple_of(2).saturating_add(2))
            .filter(|bar| bar.saturating_mul(4) <= length)
            .unwrap_or(0)
    };
    (bar("x1", "x2", size.0), bar("y1", "y2", size.1))
}

/// The PSP pairs a video with a same-named JPEG thumbnail ending in `.THM`.
pub fn thumbnail_path(path: &Path) -> PathBuf {
    path.with_extension("THM")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_lines() {
        let whole = Share {
            offset: 0.0,
            scale: 1.0,
        };
        let second = Share {
            offset: 0.45,
            scale: 0.55,
        };
        assert_eq!(whole.progress(b"out_time_us=5000000", 10.0), Some(0.5));
        assert_eq!(whole.progress(b"out_time_us=5000000\r", 10.0), Some(0.5));
        assert_eq!(whole.progress(b"out_time_us=20000000", 10.0), Some(0.99));
        assert_eq!(whole.progress(b"out_time_us=N/A", 10.0), Some(0.0));
        assert_eq!(whole.progress(b"out_time_us=-7", 10.0), Some(0.0));
        let halfway = second.progress(b"out_time_us=2000000", 4.0).unwrap();
        assert!((halfway - 0.725).abs() < 1e-9);
        assert_eq!(whole.progress(b"out_time_us=1", 0.0), None);
        assert_eq!(whole.progress(b"frame=12", 10.0), None);
    }

    #[test]
    fn reports_the_first_error_line() {
        let message = |log: &[u8], hdr| failure(log, hdr).to_string();
        assert_eq!(
            message(b"\n  bad input\r\nmore\n", false),
            "FFmpeg failed. bad input"
        );
        assert_eq!(message(b"", false), "FFmpeg failed. Check the input file.");
        assert_eq!(
            message("é".repeat(300).as_bytes(), false),
            format!("FFmpeg failed. {}", "é".repeat(250))
        );
        assert!(message(b"No such filter: 'zscale'", true).contains("HDR"));
        assert!(message(b"No such filter: 'x'", false).starts_with("FFmpeg failed."));
    }

    #[test]
    fn only_bars_on_both_sides_are_cut_from_a_thumbnail() {
        let report = |x1, x2, y1, y2| {
            format!(
                "lavfi.cropdetect.x1={x1}\nlavfi.cropdetect.x2={x2}\n\
                 lavfi.cropdetect.y1={y1}\nlavfi.cropdetect.y2={y2}\n"
            )
        };
        let size = (480, 270);
        assert_eq!(black_bars(&report(0, 479, 0, 269), size), (0, 0));
        assert_eq!(black_bars(&report(0, 479, 35, 234), size), (0, 38));
        assert_eq!(black_bars(&report(60, 419, 0, 269), size), (62, 0));
        // Dark on one side only: that's the scene.
        assert_eq!(black_bars(&report(0, 479, 100, 269), size), (0, 0));
        // An all-black picture, and no report at all.
        assert_eq!(black_bars(&report(479, 0, 269, 0), size), (0, 0));
        assert_eq!(black_bars("", size), (0, 0));
    }

    #[test]
    fn thumbnail_sits_beside_the_video() {
        assert_eq!(
            thumbnail_path(Path::new("v/My.Clip (2).MP4")),
            Path::new("v/My.Clip (2).THM")
        );
    }
}
