//! Running conversions off the UI thread.
//!
//! A batch runs on one background thread, converting files in order, and
//! reports to the interface through a channel that Iced consumes as a stream.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use futures::channel::{mpsc, oneshot};
use futures::{Future, Stream};
use pocketshift_core::convert::Destination;
use pocketshift_core::encode::{CancelToken, Engine};
use pocketshift_core::plan::Settings;
use pocketshift_core::series::external_subtitles;
use pocketshift_core::tools::Tools;
use pocketshift_core::tracks::Choices;
use pocketshift_core::{Error, device};

use crate::queue::{Failure, FileInfo, Outcome};

/// One file to convert.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: u64,
    pub path: PathBuf,
    pub choices: Choices,
}

/// Progress of a batch.
#[derive(Clone, Debug)]
pub enum Event {
    Started(u64),
    Progress(u64, f32),
    Done {
        id: u64,
        path: PathBuf,
        outcome: Outcome,
    },
    Failed(u64, Failure),
    /// The batch ended, finished or stopped.
    Finished,
}

/// Runs `jobs` one after another; the stream ends after [`Event::Finished`].
pub fn run(
    engine: Engine,
    jobs: Vec<Job>,
    settings: Settings,
    destination: Destination,
    cancel: CancelToken,
) -> impl Stream<Item = Event> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || {
        let send = |event| {
            let _ = sender.unbounded_send(event);
        };
        for job in jobs {
            if cancel.is_cancelled() {
                break;
            }
            send(Event::Started(job.id));
            // Throttle progress to about ten updates a second.
            let mut last = Instant::now() - Duration::from_secs(1);
            let mut progress = |fraction: f64| {
                if last.elapsed() >= Duration::from_millis(100) || fraction >= 1.0 {
                    last = Instant::now();
                    send(Event::Progress(job.id, fraction as f32));
                }
            };
            match engine.convert(
                &job.path,
                settings.clone(),
                &job.choices,
                &destination,
                &mut progress,
                &cancel,
            ) {
                Ok(done) => send(Event::Done {
                    id: job.id,
                    outcome: Outcome {
                        folder: done.plan.folder(),
                        bytes: std::fs::metadata(&done.path).map(|m| m.len()).unwrap_or(0),
                        preserved: done.plan.preserved(),
                        subtitled: done.plan.subtitled(),
                    },
                    path: done.path,
                }),
                Err(_) if cancel.is_cancelled() => break,
                Err(Error::Cancelled) => break,
                Err(error) => send(Event::Failed(job.id, error.into())),
            }
        }
        send(Event::Finished);
    });
    receiver
}

/// Reads the tracks and subtitle files of each row, one after another.
pub fn probe(
    engine: Engine,
    rows: Vec<(u64, PathBuf)>,
) -> impl Stream<Item = (u64, Result<FileInfo, Failure>)> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || {
        for (id, path) in rows {
            let info = engine
                .tracks(&path)
                .map(|tracks| FileInfo {
                    external: match tracks.video_size {
                        Some(_) => external_subtitles(&path),
                        None => Vec::new(),
                    },
                    tracks,
                })
                .map_err(Failure::from);
            // The window has closed when nobody listens.
            if sender.unbounded_send((id, info)).is_err() {
                break;
            }
        }
    });
    receiver
}

/// Runs blocking work on its own thread and resolves with its result.
pub fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = T> {
    let (sender, receiver) = oneshot::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    async move {
        receiver
            .await
            .expect("worker thread ended without a result")
    }
}

/// A working encoder and the version it reports.
#[derive(Clone, Debug)]
pub struct Encoder {
    pub engine: Engine,
    pub version: String,
}

/// Finds FFmpeg and checks its features.
pub async fn start_engine() -> Result<Encoder, Failure> {
    blocking(|| {
        let tools = Tools::locate()?;
        tools.check_features()?;
        // "ffmpeg version 9.1 Copyright …": the third word.
        let version = tools
            .version()?
            .split_whitespace()
            .nth(2)
            .unwrap_or_default()
            .to_owned();
        Ok(Encoder {
            engine: Engine::new(tools),
            version,
        })
    })
    .await
}

/// A mounted PSP, as shown in the interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Psp {
    pub root: PathBuf,
    pub free: u64,
}

/// Looks for PSP storage.
pub async fn find_psps() -> Vec<Psp> {
    blocking(|| {
        device::detect()
            .into_iter()
            .map(|d| Psp {
                root: d.root,
                free: d.free_bytes,
            })
            .collect()
    })
    .await
}

/// Expands dropped folders into media files.
pub async fn expand(paths: Vec<PathBuf>, exclude_root: PathBuf) -> Vec<PathBuf> {
    blocking(move || {
        let root = pocketshift_core::scan::resolve(&exclude_root).unwrap_or(exclude_root);
        pocketshift_core::scan::inputs(&paths, &root).unwrap_or(paths)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use pocketshift_core::plan::{Framing, Mode, Quality, SubtitleMode};
    use std::process::Command;

    /// Converts a real file through the background worker when FFmpeg exists.
    #[test]
    fn batch_reports_progress_done_and_finished() {
        let Ok(Encoder { engine, .. }) = futures::executor::block_on(start_engine()) else {
            eprintln!("skipped: FFmpeg not available");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("tone.flac");
        let made = Command::new(&engine.tools.ffmpeg)
            .args([
                "-v", "error", "-f", "lavfi", "-i", "sine=d=1", "-c:a", "flac",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let missing = dir.path().join("missing.mkv");
        let jobs = vec![
            Job {
                id: 1,
                path: source,
                choices: Choices::default(),
            },
            Job {
                id: 2,
                path: missing,
                choices: Choices::default(),
            },
        ];
        let destination = Destination {
            root: dir.path().join("out"),
            stage_locally: false,
        };
        let events: Vec<Event> = futures::executor::block_on(
            run(
                engine,
                jobs,
                Settings::new(Mode::Audio, Quality::Best, Framing::Fit, SubtitleMode::Off).unwrap(),
                destination,
                CancelToken::new(),
            )
            .collect(),
        );
        assert!(matches!(events.first(), Some(Event::Started(1))));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Done {
                id: 1,
                outcome: Outcome {
                    folder: "MUSIC",
                    ..
                },
                ..
            }
        )));
        assert!(events.iter().any(|e| matches!(e, Event::Failed(2, _))));
        assert!(matches!(events.last(), Some(Event::Finished)));
    }

    #[test]
    fn cancelled_batch_stops_before_the_next_file() {
        let Ok(Encoder { engine, .. }) = futures::executor::block_on(start_engine()) else {
            return;
        };
        let cancel = CancelToken::new();
        cancel.cancel();
        let jobs = vec![Job {
            id: 1,
            path: PathBuf::from("anything.mkv"),
            choices: Choices::default(),
        }];
        let destination = Destination {
            root: std::env::temp_dir(),
            stage_locally: false,
        };
        let events: Vec<Event> = futures::executor::block_on(
            run(engine, jobs, Settings::default(), destination, cancel).collect(),
        );
        assert!(matches!(events.as_slice(), [Event::Finished]));
    }
}
