//! Finding mounted PSP storage: a Memory Stick in a reader, or a console in
//! USB mode. Ports `devices.py`.
//!
//! A volume qualifies when its root holds a `PSP` directory together with
//! either the `MEMSTICK.IND` marker or one of the folders the system creates
//! inside `PSP`. A lone folder named `PSP` is not enough.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

const SYSTEM_FOLDERS: [&str; 4] = ["GAME", "SAVEDATA", "SYSTEM", "COMMON"];

/// A volume that looks like PSP storage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Device {
    /// Root of the volume; `VIDEO` and `MUSIC` go directly inside it.
    pub root: PathBuf,
    /// Bytes available to the current user.
    #[serde(rename = "free")]
    pub free_bytes: u64,
    /// Size of the volume in bytes.
    #[serde(rename = "total")]
    pub total_bytes: u64,
}

/// Checks every mounted volume.
pub fn detect() -> Vec<Device> {
    let mut seen = HashSet::new();
    candidate_roots()
        .into_iter()
        .filter(|root| seen.insert(root.clone()))
        .filter_map(|root| inspect(&root))
        .collect()
}

/// Whether the volume mounted at `root` is formatted for a PSP.
pub fn looks_like_psp(root: &Path) -> bool {
    let psp = root.join("PSP");
    psp.is_dir()
        && (root.join("MEMSTICK.IND").is_file()
            || SYSTEM_FOLDERS.iter().any(|name| psp.join(name).is_dir()))
}

/// Describes `root` if it looks like PSP storage.
///
/// Returns `None` also when the volume's space can't be queried, as with a
/// volume that is being ejected.
pub fn inspect(root: &Path) -> Option<Device> {
    if !looks_like_psp(root) {
        return None;
    }
    Some(Device {
        root: root.to_owned(),
        free_bytes: fs4::available_space(root).ok()?,
        total_bytes: fs4::total_space(root).ok()?,
    })
}

/// Volume roots worth inspecting on this platform.
///
/// Windows: removable and fixed drive letters from `C:` on. Network drives are
/// skipped because an unreachable one can stall for a long time.
#[cfg(windows)]
pub fn candidate_roots() -> Vec<PathBuf> {
    // An empty card reader must not raise an "insert a disk" dialog.
    let _quiet = windows::SilenceDiskPrompts::new();
    windows::drive_roots()
}

/// Volume roots worth inspecting on this platform.
///
/// macOS: directories in `/Volumes`. Both macOS and Linux: directories in
/// `/media/$USER`, `/run/media/$USER`, `/media` and `/mnt`.
#[cfg(unix)]
pub fn candidate_roots() -> Vec<PathBuf> {
    let user = std::env::var_os("USER").unwrap_or_default();
    let volumes = cfg!(target_os = "macos").then(|| PathBuf::from("/Volumes"));
    volumes
        .into_iter()
        .chain([
            Path::new("/media").join(&user),
            Path::new("/run/media").join(&user),
            PathBuf::from("/media"),
            PathBuf::from("/mnt"),
        ])
        .flat_map(|parent| subdirectories(&parent))
        .collect()
}

/// Directories directly inside `parent`, sorted.
#[cfg(unix)]
fn subdirectories(parent: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

#[cfg(windows)]
mod windows {
    #![allow(unsafe_code)] // Three small Win32 calls with no safe equivalent.

    use std::path::PathBuf;

    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SEM_FAILCRITICALERRORS, SetThreadErrorMode,
    };

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    /// Suppresses critical-error dialogs on this thread until dropped.
    pub(super) struct SilenceDiskPrompts {
        previous: u32,
    }

    impl SilenceDiskPrompts {
        pub(super) fn new() -> Self {
            let mut previous = 0;
            // SAFETY: `previous` is a valid, writable `u32`.
            unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &raw mut previous) };
            Self { previous }
        }
    }

    impl Drop for SilenceDiskPrompts {
        fn drop(&mut self) {
            // SAFETY: a null output pointer is allowed.
            unsafe { SetThreadErrorMode(self.previous, std::ptr::null_mut()) };
        }
    }

    pub(super) fn drive_roots() -> Vec<PathBuf> {
        // SAFETY: takes no arguments and only returns a bit mask.
        let mask = unsafe { GetLogicalDrives() };
        // A: and B: are floppy letters.
        (2..26_u8)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| char::from(b'A' + bit))
            .filter(|letter| {
                let root = [
                    u16::from(*letter as u8),
                    u16::from(b':'),
                    u16::from(b'\\'),
                    0,
                ];
                // SAFETY: `root` is a NUL-terminated UTF-16 string that
                // outlives the call.
                let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
                matches!(kind, DRIVE_REMOVABLE | DRIVE_FIXED)
            })
            .map(|letter| PathBuf::from(format!("{letter}:\\")))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_a_psp_folder_plus_a_marker_or_system_folder() {
        let volume = tempfile::tempdir().unwrap();
        let root = volume.path();
        std::fs::write(root.join("MEMSTICK.IND"), b"").unwrap();
        assert_eq!(inspect(root), None, "marker without a PSP folder");

        std::fs::create_dir(root.join("PSP")).unwrap();
        let device = inspect(root).unwrap();
        assert!(device.total_bytes > 0 && device.free_bytes <= device.total_bytes);

        std::fs::remove_file(root.join("MEMSTICK.IND")).unwrap();
        assert_eq!(inspect(root), None, "a lone PSP folder");
        std::fs::create_dir(root.join("PSP").join("SAVEDATA")).unwrap();
        assert!(looks_like_psp(root));
    }

    #[test]
    fn a_file_named_psp_does_not_count() {
        let volume = tempfile::tempdir().unwrap();
        std::fs::write(volume.path().join("PSP"), b"").unwrap();
        std::fs::write(volume.path().join("MEMSTICK.IND"), b"").unwrap();
        assert_eq!(inspect(volume.path()), None);
    }

    #[test]
    fn detection_runs_on_this_machine() {
        for device in detect() {
            assert!(looks_like_psp(&device.root));
        }
    }
}
