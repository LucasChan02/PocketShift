//! Running a short-lived tool with captured output and a time limit.

use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::{Error, Result};

/// Creates a command that never reads stdin and, on Windows, never opens a
/// console window (which a GUI front end would otherwise flash).
pub(crate) fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs `command` to completion, killing it after `timeout`.
pub(crate) fn run(tool: &'static str, mut command: Command, timeout: Duration) -> Result<Output> {
    let launch = |source| Error::Launch { tool, source };
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(launch)?;

    // Drain both pipes concurrently so a chatty child can't block on a full one.
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().map_err(launch)? {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                // The child may exit between the check and the kill.
                let _ = child.kill();
                child.wait().map_err(launch)?;
                return Err(Error::ToolTimeout(tool));
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };

    let collect = |handle: thread::JoinHandle<io::Result<Vec<u8>>>| {
        handle
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("output reader failed")))
            .map_err(launch)
    };
    Ok(Output {
        status,
        stdout: collect(stdout)?,
        stderr: collect(stderr)?,
    })
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut data = Vec::new();
        if let Some(mut pipe) = pipe {
            pipe.read_to_end(&mut data)?;
        }
        Ok(data)
    })
}
