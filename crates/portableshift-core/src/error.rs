//! Error type shared by the core modules.

use std::io;

/// Result alias using [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A user-actionable problem. The `Display` text is meant to be shown as is.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `ffmpeg` or `ffprobe` was not found.
    #[error("PortableShift cannot find {0}. Install PortableShift again, or add FFmpeg to PATH.")]
    MissingTool(&'static str),

    /// The FFmpeg build lacks an encoder or muxer.
    #[error("This FFmpeg does not have {0}. Use the FFmpeg that comes with PortableShift.")]
    MissingFeature(&'static str),

    /// A tool could not be started or waited for.
    #[error("PortableShift cannot start {tool}. {source}")]
    Launch {
        /// Name of the tool.
        tool: &'static str,
        /// Operating system error.
        source: io::Error,
    },

    /// A tool did not finish in time and was killed.
    #[error("{0} did not answer in time.")]
    ToolTimeout(&'static str),

    /// ffprobe did not finish in time.
    #[error(
        "PortableShift cannot read this file in the time limit. Make sure that the file is not damaged."
    )]
    ProbeTimeout,

    /// ffprobe rejected the input or produced output that could not be read.
    #[error("PortableShift cannot read this file. Use an audio or video file that is not damaged.")]
    Unreadable {
        /// Diagnostic text for logs; not meant for the main message.
        detail: String,
    },

    /// The user stopped the work.
    #[error("Stopped.")]
    Cancelled,

    /// An input path is not a file.
    #[error("The file does not exist.")]
    FileNotFound,

    /// A setting has a value that does not exist.
    #[error("This output setting does not exist.")]
    UnknownSetting,

    /// PCM output was requested outside audio mode.
    #[error("WAV is an audio format. Select Audio.")]
    PcmNeedsAudio,

    /// Video mode, but no video track.
    #[error("This file has no video. Use the Audio queue.")]
    NoVideoTrack,

    /// Audio mode, but no audio track.
    #[error("This file has no audio track.")]
    NoAudioTrack,

    /// A chosen track is not in the file.
    #[error("The selected track is not in this file. Select a different track.")]
    TrackMissing,

    /// A chosen subtitle file cannot be read.
    #[error("PortableShift cannot read the subtitle file {0}.")]
    SubtitleMissing(String),

    /// A subtitle file that is not plausibly text.
    #[error("The subtitle file is larger than 32 MB. Select a different file.")]
    SubtitleTooLarge,

    /// A chosen font file cannot be read.
    #[error("PortableShift cannot read the font file {0}.")]
    FontUnreadable(String),

    /// Longer than the PSP can play.
    #[error("The video is longer than 6 h 30 min. Divide it into shorter parts.")]
    VideoTooLongForPsp,

    /// No usable bit rate fits FAT32.
    #[error("The video is too long for one file of 4 GB. Divide it into shorter parts.")]
    VideoTooLongForFile,

    /// Uncompressed audio would exceed FAT32.
    #[error("The WAV file would be larger than 4 GB. Use MP3, or divide the file.")]
    PcmTooLarge,

    /// MP3 output would exceed FAT32.
    #[error("The MP3 file would be larger than 4 GB. Divide the recording.")]
    Mp3TooLong,

    /// The HDR filters are not in this FFmpeg build.
    #[error("This FFmpeg cannot convert HDR video. Use the FFmpeg that comes with PortableShift.")]
    HdrFiltersMissing,

    /// FFmpeg exited with an error; holds its first message.
    #[error("FFmpeg failed. {0}")]
    EncodeFailed(String),

    /// The result exceeds FAT32.
    #[error("The result is larger than 4 GB. Select a lower quality, or divide the file.")]
    OutputTooLarge,

    /// The result has no audio.
    #[error("The result has no audio track. PortableShift did not save it.")]
    NoOutputAudio,

    /// Video and audio of the result differ in length.
    #[error(
        "The video and audio in the result have different lengths. PortableShift did not save it."
    )]
    TrackLengthsDiffer,

    /// The result is longer than the PSP can play.
    #[error("The result is longer than 6 h 30 min. Divide the video.")]
    OutputVideoTooLong,

    /// The result does not match the PSP profile.
    #[error("The result failed the compatibility check. PortableShift did not save it.")]
    ProfileCheckFailed,

    /// A file operation failed.
    #[error("{0}")]
    Io(#[from] io::Error),
}
