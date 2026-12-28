//! Moving finished results into place. Ports `publish()` from `pocketshift.py`.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use crate::Result;
use crate::encode::thumbnail_path;
use crate::naming::{self, NameSet};

/// How a file gets to its destination.
pub type Transfer = fn(&Path, &Path) -> io::Result<()>;

/// Renames within one filesystem, replacing the destination.
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

/// Like [`replace_file`], but copies when renaming isn't possible, as from the
/// computer to a Memory Stick.
pub fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // Copy only the content: FAT volumes reject Unix permissions.
    let mut source = File::open(from)?;
    let mut target = File::create(to)?;
    io::copy(&mut source, &mut target)?;
    // Surface write errors of removable media before reporting success.
    target.sync_all()?;
    fs::remove_file(from)
}

/// Moves a finished result and its thumbnail into `folder` under an unused name
/// derived from `name`, and returns the new path.
pub fn publish(
    temp: &Path,
    folder: &Path,
    name: &str,
    extension: &str,
    transfer: Transfer,
) -> Result<PathBuf> {
    let mut existing = Vec::new();
    for entry in fs::read_dir(folder)? {
        existing.push(entry?.file_name().to_string_lossy().into_owned());
    }
    // The thumbnail name is reserved with the media file so the pair matches.
    let mut taken: NameSet = existing.iter().collect();
    for name in &existing {
        if let Some((stem, last)) = name.rsplit_once('.')
            && last.eq_ignore_ascii_case("thm")
        {
            taken.insert(&format!("{stem}{extension}"));
        }
    }
    let thumbnail = thumbnail_path(temp);
    let stem = naming::output_stem(name);
    loop {
        let result = folder.join(taken.unique(&stem, extension));
        // Reserve the name even on filesystems without hard-link support.
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&result)
        {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
        let moved = transfer(temp, &result).and_then(|()| {
            if thumbnail.is_file() {
                transfer(&thumbnail, &thumbnail_path(&result))
            } else {
                Ok(())
            }
        });
        return match moved {
            Ok(()) => Ok(result),
            Err(error) => {
                // Report the original error even if cleaning up also fails.
                let _ = fs::remove_file(&result);
                Err(error.into())
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(dir: &Path, thumbnail: bool) -> PathBuf {
        let temp = dir.join("pending.MP4");
        fs::write(&temp, b"video").unwrap();
        if thumbnail {
            fs::write(thumbnail_path(&temp), b"thumb").unwrap();
        }
        temp
    }

    #[test]
    fn publishes_the_pair_under_one_unused_name() {
        let work = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let put = |name: &str| fs::write(folder.path().join(name), b"old").unwrap();
        put("movie.mp4");
        // An orphan thumbnail reserves its name too.
        put("MOVIE (2).thm");
        let temp = pending(work.path(), true);
        let result = publish(&temp, folder.path(), "Movie.mkv", ".MP4", replace_file).unwrap();
        assert_eq!(result, folder.path().join("Movie (3).MP4"));
        assert_eq!(fs::read(&result).unwrap(), b"video");
        assert_eq!(
            fs::read(folder.path().join("Movie (3).THM")).unwrap(),
            b"thumb"
        );
        assert_eq!(fs::read(folder.path().join("movie.mp4")).unwrap(), b"old");
        assert!(!temp.exists());
    }

    #[test]
    fn works_without_a_thumbnail() {
        let work = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let temp = pending(work.path(), false);
        let result = publish(&temp, folder.path(), "a.wav", ".MP4", move_file).unwrap();
        assert_eq!(result, folder.path().join("a.MP4"));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_move_leaves_no_placeholder() {
        let work = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let temp = pending(work.path(), false);
        let fail: Transfer = |_, _| Err(io::Error::other("disk full"));
        let error = publish(&temp, folder.path(), "a", ".MP4", fail).unwrap_err();
        assert_eq!(error.to_string(), "disk full");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
