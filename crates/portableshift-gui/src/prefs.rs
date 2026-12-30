//! Remembered settings, stored as JSON in the user's configuration folder.

use std::fs;
use std::path::PathBuf;

use portableshift_core::tuning::{RateControl, Tuning};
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
    /// Show the Advanced menu.
    pub advanced: bool,
    pub video_tuning: Tuned,
    pub audio_tuning: Tuned,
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
            advanced: false,
            video_tuning: Tuned::default(),
            audio_tuning: Tuned::default(),
            folder: default_folder(),
            language: "system".into(),
            auto_psp: true,
            open_when_done: false,
        }
    }
}

/// A queue's values from the Advanced menu, as stored.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuned {
    pub crf: Option<u32>,
    pub video_kbps: Option<u32>,
    pub peak_kbps: Option<u32>,
    pub sound_kbps: Option<u32>,
    pub encoder_speed: Option<String>,
    pub keyframe: Option<u32>,
    pub refs: Option<u32>,
    pub bframes: Option<u32>,
    pub music_kbps: Option<u32>,
    pub music_format: String,
    pub tune: String,
}

impl Tuned {
    /// The values, leaving out any that can't be used.
    pub fn tuning(&self) -> Tuning {
        let quality = self.crf.map(RateControl::Quality);
        let average = self.video_kbps.map(RateControl::Average);
        Tuning {
            rate: quality.or(average),
            peak_kbps: self.peak_kbps,
            sound_kbps: self.sound_kbps,
            effort: self
                .encoder_speed
                .as_deref()
                .and_then(|text| text.parse().ok()),
            keyframe: self.keyframe,
            refs: self.refs,
            bframes: self.bframes,
            music_kbps: self.music_kbps,
            music_format: self.music_format.parse().unwrap_or_default(),
            tune: self.tune.parse().unwrap_or_default(),
        }
        .sanitized()
    }
}

impl From<Tuning> for Tuned {
    fn from(tuning: Tuning) -> Self {
        let (crf, video_kbps) = match tuning.rate {
            Some(RateControl::Quality(crf)) => (Some(crf), None),
            Some(RateControl::Average(kbps)) => (None, Some(kbps)),
            None => (None, None),
        };
        Self {
            crf,
            video_kbps,
            peak_kbps: tuning.peak_kbps,
            sound_kbps: tuning.sound_kbps,
            encoder_speed: tuning.effort.map(|effort| effort.as_str().into()),
            keyframe: tuning.keyframe,
            refs: tuning.refs,
            bframes: tuning.bframes,
            music_kbps: tuning.music_kbps,
            music_format: tuning.music_format.as_str().into(),
            tune: tuning.tune.as_str().into(),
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

/// The portable packages name a file beside themselves, to leave nothing in the
/// user's profile. Installed copies use the configuration folder.
fn file() -> Option<PathBuf> {
    if let Some(portable) =
        std::env::var_os("PORTABLESHIFT_SETTINGS").filter(|path| !path.is_empty())
    {
        return Some(portable.into());
    }
    Some(
        dirs::config_dir()?
            .join("PortableShift")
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
