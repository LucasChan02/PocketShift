//! The PSP profile: every tunable constant of the converter, in one place.
//!
//! Mirrors the module constants at the top of `media.py`; the golden tests fail
//! if [`REFS`] or [`BFRAMES`] drift from the Python values.

use crate::plan::Quality;

/// Largest file FAT32 can hold.
pub const MAX_FILE: u64 = u32::MAX as u64;
/// Longest video the PSP plays, in seconds.
pub const VIDEO_LIMIT: f64 = 6.5 * 3600.0;
/// Share of [`MAX_FILE`] planned for, leaving room for container overhead and
/// rate-control overshoot.
pub const FAT32_BUDGET: f64 = 0.96;
/// x264 VBV buffer in kbit for Best quality.
pub const VBV_BUFFER_BEST: u32 = 4000;
/// x264 VBV buffer in kbit for the fixed bit rate presets.
pub const VBV_BUFFER: u32 = 2000;
/// Reference frames written. With [`BFRAMES`] this matches the structure Sony's
/// own PSP transcoder used: two references, two consecutive B-frames and no
/// B-pyramid. Use 1 and 0 for the most conservative stream.
pub const REFS: u32 = 2;
/// Consecutive B-frames written.
pub const BFRAMES: u32 = 2;
/// Audio sample rates the PSP accepts beside video.
pub const AUDIO_RATES: [&str; 2] = ["44100", "48000"];
/// Size of the `.THM` thumbnail.
pub const THUMBNAIL: (u32, u32) = (160, 120);
/// Longest side of embedded cover art.
pub const COVER_SIZE: u32 = 320;

/// Subtitle codecs rendered with the `subtitles` filter.
pub const TEXT_SUBTITLES: [&str; 17] = [
    "subrip",
    "srt",
    "ass",
    "ssa",
    "mov_text",
    "webvtt",
    "text",
    "microdvd",
    "subviewer",
    "subviewer1",
    "sami",
    "realtext",
    "pjs",
    "mpl2",
    "jacosub",
    "vplayer",
    "stl",
];
/// Subtitle codecs that are pictures, drawn with the `overlay` filter.
pub const BITMAP_SUBTITLES: [&str; 4] =
    ["hdmv_pgs_subtitle", "dvd_subtitle", "dvb_subtitle", "xsub"];
/// Extensions of subtitle files looked for beside a video.
pub const SIDECAR_SUBTITLES: [&str; 4] = ["ass", "ssa", "srt", "vtt"];

/// Bit rates of a quality preset, in kbit/s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    /// Average video rate; zero means constant quality (CRF).
    pub video: i64,
    /// Video VBV maximum rate.
    pub ceiling: i64,
    /// Standalone MP3 rate.
    pub mp3: i64,
}

/// The `PRESETS` table.
pub const fn preset(quality: Quality) -> Preset {
    let (video, ceiling, mp3) = match quality {
        // Sony's own PSP encoder capped peaks at 4 Mbps.
        Quality::Best => (0, 4000, 320),
        // ABR targets from the Media Manager video settings table.
        Quality::High => (1400, 2000, 256),
        Quality::Balanced => (768, 1200, 192),
        Quality::Compact => (384, 900, 128),
        Quality::Pcm => (0, 0, 0),
    };
    Preset {
        video,
        ceiling,
        mp3,
    }
}
