//! Locating the FFmpeg executables and checking what they can do.
//!
//! Ports `check_tools()` from `media.py` and the `bin` directory lookup from
//! `pocketshift.py`.

use std::env;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;

use crate::{Error, Result, process};

/// Encoders every build must provide.
pub const REQUIRED_ENCODERS: [&str; 3] = ["libx264", "aac", "libmp3lame"];
/// Muxers every build must provide.
pub const REQUIRED_MUXERS: [&str; 1] = ["psp"];

const LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// Paths of the two executables PocketShift drives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tools {
    /// The `ffmpeg` executable.
    pub ffmpeg: PathBuf,
    /// The `ffprobe` executable.
    pub ffprobe: PathBuf,
}

impl Tools {
    /// Finds both tools in the default [`search_dirs`].
    pub fn locate() -> Result<Self> {
        Self::locate_in(&search_dirs())
    }

    /// Finds both tools in `dirs`, earlier directories taking precedence.
    pub fn locate_in(dirs: &[PathBuf]) -> Result<Self> {
        let find = |name| find_executable(name, dirs).ok_or(Error::MissingTool(name));
        Ok(Self {
            ffmpeg: find("ffmpeg")?,
            ffprobe: find("ffprobe")?,
        })
    }

    /// Required encoders and muxers this FFmpeg build does not offer.
    pub fn missing_features(&self) -> Result<Vec<&'static str>> {
        let mut missing = Vec::new();
        for (flag, needed) in [
            ("-encoders", &REQUIRED_ENCODERS[..]),
            ("-muxers", &REQUIRED_MUXERS[..]),
        ] {
            let listing = self.ffmpeg_output(&["-hide_banner", flag])?;
            missing.extend(
                needed
                    .iter()
                    .copied()
                    .filter(|name| !lists_feature(&listing, name)),
            );
        }
        Ok(missing)
    }

    /// Fails on the first missing feature, like `check_tools()`.
    pub fn check_features(&self) -> Result<()> {
        match self.missing_features()?.first() {
            Some(name) => Err(Error::MissingFeature(name)),
            None => Ok(()),
        }
    }

    /// The first line of `ffmpeg -version`.
    pub fn version(&self) -> Result<String> {
        let text = self.ffmpeg_output(&["-version"])?;
        Ok(text.lines().next().unwrap_or_default().to_owned())
    }

    fn ffmpeg_output(&self, args: &[&str]) -> Result<String> {
        let mut command = process::command(&self.ffmpeg);
        command.args(args);
        let output = process::run("ffmpeg", command, LIST_TIMEOUT)?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// Bundled FFmpeg locations first, then `PATH`.
///
/// Packages place `ffmpeg`/`ffprobe` in a `bin` directory beside the executable
/// (Windows and Linux) or in `Contents/Resources/bin` of the macOS app bundle.
/// The executable's own directory is also searched.
///
/// Relative `PATH` entries are skipped so that a tool is never picked up from
/// whatever the current directory happens to be.
pub fn search_dirs() -> Vec<PathBuf> {
    let mut local = Vec::new();
    if let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        local.push(dir.join("bin"));
        if let Some(contents) = dir.parent() {
            local.push(contents.join("Resources").join("bin"));
        }
        local.push(dir);
    }
    let path = env::var_os("PATH").unwrap_or_default();
    local
        .into_iter()
        .chain(env::split_paths(&path).filter(|dir| dir.is_absolute()))
        .collect()
}

/// Looks for the executable `name` (without extension) in `dirs`.
pub fn find_executable(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    dirs.iter()
        .map(|dir| dir.join(&file))
        .find(|path| is_executable(path))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Whether `name` stands as a word of its own in an FFmpeg listing.
pub(crate) fn lists_feature(listing: &str, name: &str) -> bool {
    listing.split_ascii_whitespace().any(|word| word == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_whole_words_like_check_tools() {
        let listing = " ------\n V....D libx264rgb  libx264 H.264 RGB (codec h264)\n A....D aac_mf  AAC (codec aac)\n  E  psp   PSP MP4\n";
        assert!(lists_feature(listing, "libx264rgb"));
        assert!(lists_feature(listing, "psp"));
        // "libx264" appears as a word in a description, as Python also accepts.
        assert!(lists_feature(listing, "libx264"));
        assert!(!lists_feature(listing, "aac"));
    }

    #[test]
    fn earlier_directories_win_and_both_tools_are_required() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let dirs = vec![first.path().to_owned(), second.path().to_owned()];
        let add = |dir: &Path, name: &str| {
            let path = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            std::fs::write(&path, b"").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            path
        };

        let ffmpeg = add(second.path(), "ffmpeg");
        assert!(matches!(
            Tools::locate_in(&dirs),
            Err(Error::MissingTool("ffprobe"))
        ));
        let ffprobe = add(second.path(), "ffprobe");
        assert_eq!(Tools::locate_in(&dirs).unwrap(), Tools { ffmpeg, ffprobe });
        let preferred = add(first.path(), "ffmpeg");
        assert_eq!(Tools::locate_in(&dirs).unwrap().ffmpeg, preferred);
    }
}
