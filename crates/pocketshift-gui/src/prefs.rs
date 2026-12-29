//! Remembered settings, stored as JSON in the user's configuration folder.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What the app restores at launch. Unknown or missing values fall back to
/// the defaults, so older or hand-edited files never stop the app.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The queue on screen: "video" or "audio".
    pub mode: String,
    pub video_quality: String,
    pub framing: String,
    pub subtitles: String,
    pub subtitle_size: String,
    pub subtitle_font: String,
    pub audio_quality: String,
    pub folder: PathBuf,
    /// "system" or a language code.
    pub language: String,
    pub auto_psp: bool,
    pub open_when_done: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            mode: "video".into(),
            video_quality: "best".into(),
            framing: "fit".into(),
            subtitles: "default".into(),
            subtitle_size: "normal".into(),
            subtitle_font: "tc".into(),
            audio_quality: "best".into(),
            folder: default_folder(),
            language: "system".into(),
            auto_psp: true,
            open_when_done: false,
        }
    }
}

/// `Videos/PSP Export`, or the home folder's equivalent.
pub fn default_folder() -> PathBuf {
    dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PSP Export")
}

fn file() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("PocketShift")
            .join("settings.json"),
    )
}

impl Prefs {
    pub fn load() -> Self {
        file()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    /// Best effort: failing to remember settings never interrupts the user.
    pub fn save(&self) {
        let Some(path) = file() else { return };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_vec_pretty(self) {
            let _ = fs::write(path, data);
        }
    }
}
