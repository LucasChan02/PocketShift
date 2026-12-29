//! The PSP profile: every tunable constant of the converter, in one place.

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
/// Reference frames written. With [`BFRAMES`] the stream has two references,
/// two consecutive B-frames and no B-pyramid. Use 1 and 0 for the most
/// conservative stream.
pub const REFS: u32 = 2;
/// Consecutive B-frames written.
pub const BFRAMES: u32 = 2;
/// Longest distance between keyframes in frames.
pub const KEYFRAME: u32 = 60;
/// x264 CRF of the Best preset. Lower is better.
pub const CRF_BEST: u32 = 15;
/// AAC rate of a video's sound in kbit/s for Best quality.
pub const SOUND_BEST: u32 = 192;
/// AAC rate of a video's sound in kbit/s for the other presets.
pub const SOUND: u32 = 128;

// The ranges below are for system software 6.6x, the only one targeted.

/// CRF values that can be chosen, as (lowest, highest).
pub const CRF: (u32, u32) = (12, 32);
/// Average video rates that can be chosen, in kbit/s.
pub const VIDEO_KBPS: (u32, u32) = (200, 8000);
/// Video peak rates that can be chosen, in kbit/s. Sony lists 10,000 as the
/// most at level 3.0, and used at most 4,000 for 480x272 itself.
pub const PEAK_KBPS: (u32, u32) = (768, 10_000);
/// Keyframe distances that can be chosen, in frames.
pub const KEYFRAMES: (u32, u32) = (30, 300);
/// Reference frames that can be chosen. The PSP rejects more than three.
pub const REF_RANGE: (u32, u32) = (1, 3);
/// Consecutive B-frames that can be chosen.
pub const BFRAME_RANGE: (u32, u32) = (0, 16);
/// Sound rates that can be chosen for video.
pub const SOUND_KBPS: [u32; 6] = [64, 96, 128, 160, 192, 256];
/// Rates that can be chosen for MP3 and AAC music.
pub const MUSIC_KBPS: [u32; 7] = [96, 128, 160, 192, 224, 256, 320];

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
/// Extensions of font files that can be chosen for subtitles.
pub const FONT_FILES: [&str; 4] = ["ttf", "otf", "ttc", "otc"];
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
        // 4 Mbps is the highest peak written for the PSP.
        Quality::Best => (0, 4000, 320),
        // Average bit rate targets.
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
