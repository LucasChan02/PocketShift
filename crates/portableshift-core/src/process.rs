//! Starting child processes, and running a short-lived tool with captured
//! output and a time limit.

use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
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

/// Spawns `command` so that it ends if this program does without stopping it,
/// as when killed from the task manager. macOS offers no way to ask for that.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    #[cfg(target_os = "linux")]
    die_with_parent(command);
    let child = command.spawn()?;
    #[cfg(windows)]
    join_job(&child);
    Ok(child)
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn die_with_parent(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: between fork and exec the closure only makes one system call,
    // which touches no memory of the program.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
}

/// Puts `child` in a job that Windows empties when this program ends. Its own
/// children stay out of it.
#[cfg(windows)]
#[allow(unsafe_code)]
fn join_job(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    // The handle is never closed, so it closes however the program ends.
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| {
        // SAFETY: no name or security attributes; `limits` is a plain
        // structure, valid when zeroed, whose size is passed along.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            );
            job as usize
        }
    });
    // SAFETY: both handles are open. A failure leaves the child as it was.
    unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle()) };
}

/// Runs `command` to completion, killing it after `timeout`.
pub(crate) fn run(tool: &'static str, mut command: Command, timeout: Duration) -> Result<Output> {
    let launch = |source| Error::Launch { tool, source };
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = spawn(&mut command).map_err(launch)?;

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
