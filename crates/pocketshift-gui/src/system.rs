//! Showing results in the platform's file manager.

use std::path::Path;
use std::process::Command;

/// Opens the file manager with `path` selected (or its folder, where
/// selection isn't supported).
pub fn reveal(path: &Path) {
    #[cfg(windows)]
    let result = Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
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
