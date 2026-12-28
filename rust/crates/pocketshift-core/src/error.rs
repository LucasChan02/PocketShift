//! Error type shared by the core modules.

use std::io;

/// Result alias using [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A user-actionable problem. The `Display` text is meant to be shown as is.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `ffmpeg` or `ffprobe` was not found.
    #[error("Install FFmpeg with ffprobe and add both to PATH. Missing {0}.")]
    MissingTool(&'static str),

    /// The FFmpeg build lacks an encoder or muxer.
    #[error("Your FFmpeg build lacks {0}. Install a full build.")]
    MissingFeature(&'static str),

    /// A tool could not be started or waited for.
    #[error("Couldn't run {tool}. {source}")]
    Launch {
        /// Name of the tool.
        tool: &'static str,
        /// Operating system error.
        source: io::Error,
    },

    /// A tool did not finish in time and was killed.
    #[error("{0} did not respond in time.")]
    ToolTimeout(&'static str),

    /// ffprobe did not finish in time.
    #[error("Reading the media timed out. Check the source file.")]
    ProbeTimeout,

    /// ffprobe rejected the input or produced output that could not be read.
    #[error("Can't read this file. Choose a valid, supported audio or video file.")]
    Unreadable {
        /// Diagnostic text for logs; not meant for the main message.
        detail: String,
    },

    /// The user stopped the work.
    #[error("Cancelled.")]
    Cancelled,

    /// An input path is not a file.
    #[error("File not found.")]
    FileNotFound,

    /// A setting has a value that does not exist.
    #[error("Unknown output setting.")]
    UnknownSetting,

    /// PCM output was requested outside audio mode.
    #[error("Select Audio to export PCM WAV.")]
    PcmNeedsAudio,

    /// Video mode, but no video track.
    #[error("No video track found. Choose Auto or Audio for this file.")]
    NoVideoTrack,

    /// Audio mode, but no audio track.
    #[error("No audio track found.")]
    NoAudioTrack,

    /// Neither video nor audio.
    #[error("No playable media tracks found.")]
    NoPlayableTracks,

    /// Longer than the PSP can play.
    #[error("Video exceeds the PSP's approximate 6 h 30 min limit. Split it first.")]
    VideoTooLongForPsp,

    /// No usable bit rate fits FAT32.
    #[error("This video is too long to fit in one PSP file. Split it first.")]
    VideoTooLongForFile,

    /// Uncompressed audio would exceed FAT32.
    #[error("PCM would exceed FAT32. Split the source or use MP3.")]
    PcmTooLarge,

    /// MP3 output would exceed FAT32.
    #[error("This recording is too long for one MP3 file. Split it first.")]
    Mp3TooLong,

    /// The HDR filters are not in this FFmpeg build.
    #[error("Install a full FFmpeg build with zscale and tonemap for HDR video.")]
    HdrFiltersMissing,

    /// FFmpeg exited with an error; holds its first message.
    #[error("Encoding failed. {0}")]
    EncodeFailed(String),

    /// The result exceeds FAT32.
    #[error("Output exceeds the FAT32 file limit. Split it or choose lower quality.")]
    OutputTooLarge,

    /// The result has no audio.
    #[error("The output has no readable audio track.")]
    NoOutputAudio,

    /// Video and audio of the result differ in length.
    #[error("Output track lengths differ. Check the source timestamps.")]
    TrackLengthsDiffer,

    /// The result is longer than the PSP can play.
    #[error("Video exceeds 6 h 30 min. Split it into shorter parts.")]
    OutputVideoTooLong,

    /// The result does not match the PSP profile.
    #[error("The encoded file did not pass the PSP profile checks.")]
    ProfileCheckFailed,

    /// A file operation failed.
    #[error("{0}")]
    Io(#[from] io::Error),
}
