//! Working folders that are removed even when the program is killed: the next
//! run sweeps those whose owner is gone.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

const PREFIX: &str = ".portableshift-";
/// Held locked for as long as the folder is in use.
const LOCK: &str = "in-use";

/// A folder that is removed, with anything in it, when dropped.
#[derive(Debug)]
pub struct Scratch {
    lock: Option<File>,
    path: PathBuf,
}

impl Scratch {
    /// A new folder inside `parent`.
    pub fn new_in(parent: &Path) -> io::Result<Self> {
        let dir = tempfile::Builder::new().prefix(PREFIX).tempdir_in(parent)?;
        // Locked before it gets the name a sweep looks for. Where locks don't
        // work it never gets that name, so it is never swept.
        let new = dir.path().join("new");
        let lock = File::create(&new)?;
        if lock.try_lock().is_ok() {
            fs::rename(&new, dir.path().join(LOCK))?;
        }
        Ok(Self {
            lock: Some(lock),
            path: dir.keep(),
        })
    }

    /// Where the folder is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.lock = None;
        // Windows holds on to the files of a program that has only just ended.
        for _ in 0..5 {
            if remove(&self.path).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Removes a folder, its lock file last: one that could not be emptied keeps it,
/// and so is swept another time.
fn remove(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name() == LOCK {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    fs::remove_dir_all(folder)
}

/// Removes the folders left in `parent` by runs that ended without doing so.
/// Best effort.
pub fn sweep(parent: &Path) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX)
            || !entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            continue;
        }
        let lock = File::options().write(true).open(entry.path().join(LOCK));
        if lock.is_ok_and(|lock| lock.try_lock().is_ok()) {
            let _ = remove(&entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_goes_with_its_owner() {
        let parent = tempfile::tempdir().unwrap();
        let scratch = Scratch::new_in(parent.path()).unwrap();
        let path = scratch.path().to_path_buf();
        fs::write(path.join("pass.log"), b"x").unwrap();
        drop(scratch);
        assert!(!path.exists());
    }

    #[test]
    fn a_sweep_takes_only_abandoned_folders() {
        let parent = tempfile::tempdir().unwrap();
        let running = Scratch::new_in(parent.path()).unwrap();
        // What a killed program leaves: the folder, its lock file unlocked.
        let abandoned = parent.path().join(".portableshift-gone");
        fs::create_dir(&abandoned).unwrap();
        fs::write(abandoned.join(LOCK), b"").unwrap();
        // Not ours to judge.
        let other = parent.path().join("Movies");
        fs::create_dir(&other).unwrap();
        fs::write(other.join(LOCK), b"").unwrap();

        sweep(parent.path());

        assert!(running.path().exists());
        assert!(!abandoned.exists());
        assert!(other.exists());
    }
}
