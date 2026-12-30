//! The tracks a person can choose from in one file, and the default choice.

use std::path::PathBuf;

use crate::caps::Capabilities;
use crate::plan::main_track;
use crate::probe::{ProbeReport, Stream, positive_number};
use crate::profile;

/// Choices for one file. `None` means the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    /// Stream index of the audio track.
    pub audio_track: Option<u32>,
    /// The subtitle to burn in.
    pub subtitle: Option<SubtitleChoice>,
}

/// A subtitle selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubtitleChoice {
    /// Burn in nothing.
    Off,
    /// A track of the video, by stream index.
    Track(u32),
    /// A subtitle file.
    File(PathBuf),
}

/// One audio track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioTrack {
    /// Stream index.
    pub stream: u32,
    /// Language code from the file.
    pub language: Option<String>,
    /// Track title from the file.
    pub title: Option<String>,
    /// ffprobe's codec name.
    pub codec: String,
    /// Channel count, zero when unknown.
    pub channels: u32,
}

/// One subtitle track that this FFmpeg can draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleTrack {
    /// Stream index.
    pub stream: u32,
    /// Position among all subtitle tracks of the file.
    pub order: u32,
    /// Language code from the file.
    pub language: Option<String>,
    /// Track title from the file.
    pub title: Option<String>,
    /// ffprobe's codec name.
    pub codec: String,
    /// The track is marked forced.
    pub forced: bool,
    /// The track is marked default.
    pub default: bool,
    /// Pictures (PGS, DVD, DVB) instead of text.
    pub picture: bool,
}

/// What a file offers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    /// Seconds, or zero when unknown.
    pub duration: f64,
    /// Picture size, when there is a video track.
    pub video_size: Option<(u32, u32)>,
    /// Audio tracks in file order.
    pub audio: Vec<AudioTrack>,
    /// The audio track used unless another is chosen.
    pub main_audio: Option<u32>,
    /// Subtitle tracks in file order.
    pub subtitles: Vec<SubtitleTrack>,
}

fn tag(stream: &Stream, name: &str) -> Option<String> {
    stream
        .tags
        .get(name)
        .filter(|value| !value.is_empty() && value.as_str() != "und")
        .cloned()
}

/// The subtitle tracks `caps` can draw.
pub fn subtitle_tracks(report: &ProbeReport, caps: &Capabilities) -> Vec<SubtitleTrack> {
    let all = report
        .streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("subtitle"));
    (0_u32..)
        .zip(all)
        .filter_map(|(order, stream)| {
            let codec = stream.codec_name.clone().unwrap_or_default();
            let text = profile::TEXT_SUBTITLES.contains(&codec.as_str()) && caps.subtitles;
            let picture = profile::BITMAP_SUBTITLES.contains(&codec.as_str()) && caps.overlay;
            (text || picture).then(|| SubtitleTrack {
                stream: stream.index,
                order,
                language: tag(stream, "language"),
                title: tag(stream, "title"),
                codec,
                forced: stream.disposition.forced != 0,
                default: stream.disposition.default != 0,
                picture,
            })
        })
        .collect()
}

/// Reads the choices `report` offers.
pub fn tracks(report: &ProbeReport, caps: &Capabilities) -> Tracks {
    let video = main_track(&report.streams, "video");
    let audio = main_track(&report.streams, "audio");
    let duration = [
        video.and_then(|v| v.duration.as_deref()),
        audio.and_then(|a| a.duration.as_deref()),
        report.format.duration.as_deref(),
    ]
    .into_iter()
    .map(positive_number)
    .find(|seconds| *seconds > 0.0)
    .unwrap_or(0.0);
    Tracks {
        duration,
        video_size: video.map(|v| (v.width.unwrap_or(0), v.height.unwrap_or(0))),
        audio: report
            .streams
            .iter()
            .filter(|s| s.codec_type.as_deref() == Some("audio"))
            .filter(|s| s.codec_name.as_deref() != Some("unknown"))
            .map(|s| AudioTrack {
                stream: s.index,
                language: tag(s, "language"),
                title: tag(s, "title"),
                codec: s.codec_name.clone().unwrap_or_default(),
                channels: s.channels.unwrap_or(0),
            })
            .collect(),
        main_audio: audio.map(|a| a.index),
        subtitles: subtitle_tracks(report, caps),
    }
}

/// What is burned in when nothing is chosen: a subtitle file beside the video,
/// else the forced track, else the default track.
pub fn default_subtitle(
    tracks: &[SubtitleTrack],
    external: Option<PathBuf>,
    caps: &Capabilities,
) -> SubtitleChoice {
    if let Some(file) = external.filter(|_| caps.subtitles) {
        return SubtitleChoice::File(file);
    }
    tracks
        .iter()
        .find(|t| t.forced)
        .or_else(|| tracks.iter().find(|t| t.default))
        .map_or(SubtitleChoice::Off, |t| SubtitleChoice::Track(t.stream))
}

/// The track of `tracks` that corresponds to `wanted` from another episode:
/// same language and title, else same language, else same position.
pub fn similar_subtitle<'a>(
    tracks: &'a [SubtitleTrack],
    wanted: &SubtitleTrack,
) -> Option<&'a SubtitleTrack> {
    let kind = || tracks.iter().filter(|t| t.picture == wanted.picture);
    let language = || kind().filter(|t| t.language == wanted.language);
    language()
        .find(|t| t.title == wanted.title && t.forced == wanted.forced)
        .or_else(|| {
            wanted
                .language
                .as_ref()
                .and_then(|_| language().find(|t| t.forced == wanted.forced))
        })
        .or_else(|| kind().find(|t| t.order == wanted.order && t.language == wanted.language))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(order: u32, language: &str, title: &str) -> SubtitleTrack {
        SubtitleTrack {
            stream: order + 2,
            order,
            language: Some(language.to_owned()),
            title: Some(title.to_owned()),
            codec: "ass".into(),
            forced: false,
            default: order == 0,
            picture: false,
        }
    }

    #[test]
    fn finds_the_corresponding_track_of_another_episode() {
        let other = [
            track(0, "eng", "Full"),
            track(1, "chi", "繁"),
            track(2, "chi", "简"),
        ];
        let found = |wanted| similar_subtitle(&other, &wanted).map(|t| t.order);
        assert_eq!(found(track(1, "chi", "简")), Some(2));
        assert_eq!(found(track(0, "chi", "Simplified")), Some(1));
        assert_eq!(found(track(0, "fre", "Full")), None);
    }
}
