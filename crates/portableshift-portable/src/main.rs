//! The portable program: unpacks PortableShift into the temporary folder, runs it,
//! and removes it again. Settings stay beside the program.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app {
    use std::env;
    use std::fs::{self, File};
    use std::io;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use std::process::{Command, ExitCode};
    use std::thread;

    use portableshift_core::process;
    use portableshift_core::scratch::{self, Scratch};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};

    include!(concat!(env!("OUT_DIR"), "/files.rs"));

    /// Asks Windows to keep a file in memory rather than write it to the disk,
    /// as far as there is memory to spare.
    const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x100;

    pub fn run() -> ExitCode {
        match launch() {
            Ok(code) => code,
            Err(error) => {
                report(&format!("PortableShift could not start.\n\n{error}"));
                ExitCode::FAILURE
            }
        }
    }

    fn launch() -> io::Result<ExitCode> {
        if FILES.is_empty() {
            return Err(io::Error::other("This build does not contain the app."));
        }
        let temp = env::temp_dir();
        scratch::sweep(&temp);
        // Removed when dropped, once the app has ended.
        let folder = Scratch::new_in(&temp)?;
        unpack(folder.path())?;

        let settings = env::current_exe()?.with_file_name("PortableShift.settings.json");
        let mut app = Command::new(folder.path().join("PortableShift.exe"));
        app.args(env::args_os().skip(1))
            .env("PORTABLESHIFT_SETTINGS", settings);
        let status = process::spawn(&mut app)?.wait()?;
        Ok(if status.success() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }

    /// Writes every file below `folder`, all at once.
    fn unpack(folder: &Path) -> io::Result<()> {
        thread::scope(|scope| {
            let writers: Vec<_> = FILES
                .iter()
                .map(|&(name, packed)| {
                    scope.spawn(move || {
                        let path = folder.join(name);
                        if let Some(parent) = path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        let file = File::options()
                            .write(true)
                            .create_new(true)
                            .attributes(FILE_ATTRIBUTE_TEMPORARY)
                            .open(path)?;
                        zstd::stream::copy_decode(packed, file)
                    })
                })
                .collect();
            writers.into_iter().try_for_each(|writer| {
                writer
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("unpacking failed")))
            })
        })
    }

    #[allow(unsafe_code)]
    fn report(message: &str) {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (message, title) = (wide(message), wide("PortableShift"));
        // SAFETY: both texts end in a zero and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            )
        };
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("The portable program is for Windows only.");
    std::process::ExitCode::FAILURE
}
