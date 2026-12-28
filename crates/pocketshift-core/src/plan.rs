//! Deciding what to do with one input file. Ports `Settings`, `Plan`,
//! `sidecar_subtitle()` and `plan_for()`.
//!
//! Planning is pure: the same probe report, settings and capabilities always
//! give the same plan.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::caps::Capabilities;
use crate::framerate::FrameRate;
use crate::probe::{ProbeReport, Stream, positive_number};
use crate::profile::{self, VIDEO_LIMIT};
use crate::{Error, Result, naming, scan, validate};

macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        #[allow(missing_docs)] // The strings say what they are.
        pub enum $name {
            #[default]
            $($variant),+
        }

        impl $name {
            /// The accepted spellings, default first.
            pub const NAMES: &'static [&'static str] = &[$($text),+];

            /// The spelling used by the command line and web interface.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(text: &str) -> Result<Self> {
                match text {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(Error::UnknownSetting),
                }
            }
        }
    };
}

choices!(
    /// Which kind of output to make.
    Mode { Auto = "auto", Video = "video", Audio = "audio" }
);
choices!(
    /// Quality preset; see [`profile::preset`].
    Quality { Best = "best", High = "high", Balanced = "balanced", Compact = "compact", Pcm = "pcm" }
);
choices!(
    /// How to fit the picture to the 480x272 screen.
    Framing { Fit = "fit", Fill = "fill" }
);
choices!(
    /// Whether to burn in subtitles.
    SubtitleMode { Auto = "auto", Off = "off" }
);

/// The user's choices, already checked for consistency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    mode: Mode,
    quality: Quality,
    framing: Framing,
    subtitles: SubtitleMode,
}

impl Settings {
    /// Rejects combinations that make no sense.
    pub fn new(
        mode: Mode,
        quality: Quality,
        framing: Framing,
        subtitles: SubtitleMode,
    ) -> Result<Self> {
        if quality == Quality::Pcm && mode != Mode::Audio {
            return Err(Error::PcmNeedsAudio);
        }
        Ok(Self {
            mode,
            quality,
            framing,
            subtitles,
        })
    }

    /// Requested kind of output.
    pub fn mode(&self) -> Mode {
        self.mode
    }
    /// Requested quality preset.
    pub fn quality(&self) -> Quality {
        self.quality
    }
    /// Requested framing.
    pub fn framing(&self) -> Framing {
        self.framing
    }
    /// Requested subtitle handling.
    pub fn subtitles(&self) -> SubtitleMode {
        self.subtitles
    }
}

/// A subtitle source to burn into the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subtitle {
    /// A text track of the input.
    Text {
        /// Stream index in the input.
        stream: u32,
        /// Position among the input's subtitle tracks.
        order: u32,
    },
    /// A picture track of the input.
    Bitmap {
        /// Stream index in the input.
        stream: u32,
        /// Position among the input's subtitle tracks.
        order: u32,
    },
    /// A subtitle file beside the input.
    File(PathBuf),
}

/// Everything decided about one conversion.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// Video stream to export.
    pub video: Option<u32>,
    /// Audio stream to export. A video without one gets a silent track.
    pub audio: Option<u32>,
    /// Seconds, or zero when unknown.
    pub duration: f64,
    /// Output cadence; set exactly when `video` is.
    pub frame_rate: Option<FrameRate>,
    /// The settings the plan was made with.
    pub settings: Settings,
    /// Title tag to write.
    pub title: String,
    /// Copy the MP3 packets.
    pub preserve_mp3: bool,
    /// Copy the AAC packets into M4A.
    pub preserve_aac: bool,
    /// Remux an already PSP-compatible video.
    pub preserve_video: bool,
    /// The source is PQ or HLG and must be tone-mapped.
    pub hdr: bool,
    /// HDR source without a matrix tag.
    pub assume_matrix: bool,
    /// HDR source without a primaries tag.
    pub assume_primaries: bool,
    /// Subtitles to burn in.
    pub subtitle: Option<Subtitle>,
    /// Width and height of the source picture, zero when unknown.
    pub source_size: (u32, u32),
    /// Read the untagged source as BT.709, as HD video normally is.
    pub bt709_source: bool,
    /// Cover art stream to embed in music.
    pub cover: Option<u32>,
    /// Sample rate of a video's soundtrack. A 44.1 kHz source keeps its rate;
    /// everything else uses 48 kHz, so typical video audio isn't resampled.
    pub audio_rate: u32,
}

impl Plan {
    /// Top-level folder on the PSP.
    pub fn folder(&self) -> &'static str {
        if self.video.is_some() {
            "VIDEO"
        } else {
            "MUSIC"
        }
    }

    /// Whether media packets are copied without re-encoding.
    pub fn preserved(&self) -> bool {
        self.preserve_mp3 || self.preserve_aac || self.preserve_video
    }

    /// Output extension, including the dot.
    pub fn extension(&self) -> &'static str {
        if self.preserve_aac {
            ".M4A"
        } else if self.settings.quality == Quality::Pcm {
            ".WAV"
        } else if self.video.is_some() {
            ".MP4"
        } else {
            ".MP3"
        }
    }

    /// Whether subtitles will be burned in.
    pub fn subtitled(&self) -> bool {
        self.subtitle.is_some()
    }

    /// Whether the encode runs an analysis pass first.
    pub fn two_pass(&self) -> bool {
        self.video.is_some() && !self.preserve_video && self.settings.quality != Quality::Best
    }

    /// x264 VBV buffer in kbit.
    pub fn vbv_buffer(&self) -> u32 {
        if self.settings.quality == Quality::Best {
            profile::VBV_BUFFER_BEST
        } else {
            profile::VBV_BUFFER
        }
    }

    /// AAC rate of a video's sound, in kbit/s.
    pub fn audio_kbps(&self) -> u32 {
        if self.settings.quality == Quality::Best {
            192
        } else {
            128
        }
    }
}

/// Finds `Movie.srt` or `Movie.en.ass` next to `Movie.mkv`. An exact stem wins
/// over a suffixed one, then the first path in order.
pub fn sidecar_subtitle(source: &Path) -> Option<PathBuf> {
    let source = scan::tidy(source);
    let wanted = source.file_stem()?.to_owned();
    let parent = source.parent()?;
    let listed = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    std::fs::read_dir(listed)
        .ok()?
        .filter_map(std::result::Result::ok)
        .filter_map(|entry| {
            let path = parent.join(entry.file_name());
            let extension = path.extension()?.to_str()?.to_lowercase();
            if !profile::SIDECAR_SUBTITLES.contains(&extension.as_str()) || !path.is_file() {
                return None;
            }
            let stem = path.file_stem()?.to_str()?;
            let wanted = wanted.to_str()?;
            let exact = stem == wanted;
            let tagged = stem
                .rsplit_once('.')
                .is_some_and(|(base, _)| base == wanted);
            (exact || tagged).then_some((!exact, path))
        })
        .min_by(|a, b| (a.0, a.1.as_os_str()).cmp(&(b.0, b.1.as_os_str())))
        .map(|(_, path)| path)
}

/// Plans the conversion of a probed file called `name`.
///
/// `sidecar` is a subtitle file found beside the input (see
/// [`sidecar_subtitle`]); it is used only if no embedded track is chosen.
pub fn plan_for(
    report: &ProbeReport,
    name: &str,
    settings: Settings,
    caps: &Capabilities,
    sidecar: Option<PathBuf>,
) -> Result<Plan> {
    let streams = &report.streams;
    let mut video = main_track(streams, "video");
    let audio = main_track(streams, "audio");
    if settings.mode == Mode::Audio {
        video = None;
    }
    if settings.mode == Mode::Video && video.is_none() {
        return Err(Error::NoVideoTrack);
    }
    let Some(primary) = video.or(audio) else {
        return Err(if settings.mode == Mode::Audio {
            Error::NoAudioTrack
        } else {
            Error::NoPlayableTracks
        });
    };

    let container = &report.format;
    let mut duration = positive_number(primary.duration.as_deref());
    if duration == 0.0 {
        duration = positive_number(container.duration.as_deref());
    }
    if video.is_some() && duration > VIDEO_LIMIT {
        return Err(Error::VideoTooLongForPsp);
    }
    let title = match container.tags.get("title") {
        Some(title) if !title.is_empty() => title.clone(),
        _ => naming::output_stem(name),
    };
    let title = title
        .chars()
        .map(|c| if c < ' ' { ' ' } else { c })
        .take(100)
        .collect();
    let frame_rate = video.map(FrameRate::for_stream);
    let hdr = video.is_some_and(|v| {
        matches!(
            v.color_transfer.as_deref(),
            Some("smpte2084" | "arib-std-b67")
        )
    });

    // Burn the track a desktop player would show by default.
    let subtitle = if video.is_some() && settings.subtitles == SubtitleMode::Auto {
        default_subtitle(streams, caps)
            .or_else(|| sidecar.filter(|_| caps.subtitles).map(Subtitle::File))
    } else {
        None
    };

    // Never infer compatibility from the filename. Only skip compression for a
    // narrow subset of PSP-branded files with compatible track timings.
    let preserve_video = match (video, audio, frame_rate) {
        (Some(video), Some(audio), Some(rate)) => {
            let video_duration = positive_number(video.duration.as_deref());
            let video_rate = positive_number(video.bit_rate.as_deref());
            let audio_rate = positive_number(audio.bit_rate.as_deref());
            let ceiling = profile::preset(Quality::Best).ceiling * 1000;
            settings.quality == Quality::Best
                && settings.framing == Framing::Fit
                && subtitle.is_none()
                && validate::matches_video(report, rate)
                && !hdr
                && video.rotation().is_none()
                && video_rate > 0.0
                && video_rate <= ceiling as f64
                && audio_rate > 0.0
                && audio_rate <= 256_000.0
                && video_duration > 0.0
                && (positive_number(audio.duration.as_deref()) - video_duration).abs() <= 0.1
        }
        _ => false,
    };

    // Copying and cover art apply to music only.
    let music = if video.is_none() { audio } else { None };
    let copy_music = music.filter(|audio| {
        let rate = positive_number(audio.bit_rate.as_deref());
        settings.quality == Quality::Best
            && audio.sample_rate.as_deref() == Some("44100")
            && audio.channels == Some(2)
            && (32000.0..=320_000.0).contains(&rate)
    });
    let cover = (video.is_none() && settings.quality != Quality::Pcm)
        .then(|| {
            streams.iter().find(|stream| {
                stream.codec_type.as_deref() == Some("video")
                    && stream.disposition.attached_pic != 0
                    && stream.width.unwrap_or(0) > 0
            })
        })
        .flatten()
        .map(|stream| stream.index);

    let untagged =
        |value: &Option<String>| matches!(value.as_deref(), None | Some("unknown" | "unspecified"));
    let preserve_mp3 = copy_music.is_some_and(|a| a.codec_name.as_deref() == Some("mp3"));
    let preserve_aac = copy_music.is_some_and(|a| {
        a.codec_name.as_deref() == Some("aac")
            && a.profile.as_deref() == Some("LC")
            && a.codec_tag_string.as_deref() == Some("mp4a")
            && container
                .format_name
                .as_deref()
                .is_some_and(|names| names.split(',').any(|name| name == "mp4"))
    });

    Ok(Plan {
        video: video.map(|v| v.index),
        audio: audio.map(|a| a.index),
        duration,
        frame_rate,
        settings,
        title,
        preserve_mp3,
        preserve_aac,
        preserve_video,
        hdr,
        assume_matrix: hdr && video.is_some_and(|v| untagged(&v.color_space)),
        assume_primaries: hdr && video.is_some_and(|v| untagged(&v.color_primaries)),
        subtitle,
        source_size: video.map_or((0, 0), |v| (v.width.unwrap_or(0), v.height.unwrap_or(0))),
        bt709_source: !hdr
            && video.is_some_and(|v| untagged(&v.color_space) && v.height.unwrap_or(0) >= 600),
        cover,
        audio_rate: match audio.and_then(|a| a.sample_rate.as_deref()) {
            Some("44100") => 44_100,
            _ => 48_000,
        },
    })
}

/// The track of `kind` a player would pick: default first, then not a
/// commentary, then the largest picture. Ties go to the earliest.
fn main_track<'a>(streams: &'a [Stream], kind: &str) -> Option<&'a Stream> {
    let key = |s: &Stream| {
        (
            s.disposition.default != 0,
            s.disposition.comment == 0,
            u64::from(s.width.unwrap_or(0)) * u64::from(s.height.unwrap_or(0)),
        )
    };
    streams
        .iter()
        .filter(|s| {
            s.codec_type.as_deref() == Some(kind)
                && s.codec_name.as_deref() != Some("unknown")
                && !s.disposition.is_artwork()
                && (kind != "video" || (s.width != Some(0) && s.height != Some(0)))
        })
        // `max_by_key` would return the last of equal tracks.
        .reduce(|best, s| if key(s) > key(best) { s } else { best })
}

/// The first forced subtitle track, else the first default one, that this
/// FFmpeg can draw.
fn default_subtitle(streams: &[Stream], caps: &Capabilities) -> Option<Subtitle> {
    let mut chosen: Option<(u8, Subtitle)> = None;
    let subtitles = streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("subtitle"));
    for (order, stream) in (0_u32..).zip(subtitles) {
        let codec = stream.codec_name.as_deref().unwrap_or_default();
        let index = stream.index;
        let track = if profile::TEXT_SUBTITLES.contains(&codec) && caps.subtitles {
            Subtitle::Text {
                stream: index,
                order,
            }
        } else if profile::BITMAP_SUBTITLES.contains(&codec) && caps.overlay {
            Subtitle::Bitmap {
                stream: index,
                order,
            }
        } else {
            continue;
        };
        let rank = if stream.disposition.forced != 0 {
            2
        } else if stream.disposition.default != 0 {
            1
        } else {
            continue;
        };
        if chosen.as_ref().is_none_or(|(best, _)| rank > *best) {
            chosen = Some((rank, track));
        }
    }
    chosen.map(|(_, track)| track)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_validated() {
        assert!(matches!(
            Settings::new(Mode::Auto, Quality::Pcm, Framing::Fit, SubtitleMode::Auto),
            Err(Error::PcmNeedsAudio)
        ));
        assert!(Settings::new(Mode::Audio, Quality::Pcm, Framing::Fit, SubtitleMode::Off).is_ok());
        assert!(matches!(
            "4k".parse::<Quality>(),
            Err(Error::UnknownSetting)
        ));
        for name in Quality::NAMES {
            assert_eq!(name.parse::<Quality>().unwrap().as_str(), *name);
        }
        assert_eq!(Mode::default().as_str(), "auto");
    }

    #[test]
    fn sidecar_prefers_the_exact_stem() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Movie.mkv");
        let add = |name: &str| std::fs::write(dir.path().join(name), b"").unwrap();
        assert_eq!(sidecar_subtitle(&source), None);
        add("Movie 2.srt");
        add("Movie.txt");
        add("Movie.en.ass");
        add("Movie.de.srt");
        assert_eq!(
            sidecar_subtitle(&source),
            Some(dir.path().join("Movie.de.srt"))
        );
        add("Movie.VTT");
        assert_eq!(
            sidecar_subtitle(&source),
            Some(dir.path().join("Movie.VTT"))
        );
    }
}
