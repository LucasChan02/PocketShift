//! Showing results in the platform's file manager.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Opens the file manager with `path` selected (or its folder, where
/// selection isn't supported).
pub fn reveal(path: &Path) {
    // Explorer reads its own command line: only the path may be quoted.
    #[cfg(windows)]
    let result = std::os::windows::process::CommandExt::raw_arg(
        &mut Command::new("explorer"),
        format!("/select,\"{}\"", path.display()),
    )
    .spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn();
    // Nothing useful to report if the file manager can't start.
    let _ = result;
}

/// Opens a folder in the file manager.
pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    let result = Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open").arg(path).spawn();
    let _ = result;
}

/// The `LICENSES` folder of an installed package, if there is one.
pub fn licenses_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let macos = dir.parent().map(|contents| contents.join("Resources"));
    std::iter::once(dir.to_path_buf())
        .chain(macos)
        .map(|folder| folder.join("LICENSES"))
        .find(|folder| folder.is_dir())
}
