//! Deciding what to do with one input file.
//!
//! Planning is pure: the same probe report, settings and capabilities always
//! give the same plan.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use crate::caps::Capabilities;
use crate::framerate::FrameRate;
use crate::probe::{ProbeReport, Stream, positive_number};
use crate::profile::{self, VIDEO_LIMIT};
use crate::tracks::{Choices, SubtitleChoice, default_subtitle, subtitle_tracks};
use crate::tuning::{Encoding, RateControl, Tuning};
use crate::{Error, Result, naming, series, validate};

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

            /// The spelling used by the command line and saved settings.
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
    Mode { Video = "video", Audio = "audio" }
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
    /// What to burn in when a file has no subtitle choice of its own.
    SubtitleMode { Default = "default", Off = "off" }
);
choices!(
    /// Size of subtitle dialogue on the screen.
    SubtitleSize { Normal = "normal", Small = "small", Large = "large" }
);
choices!(
    /// x264 speed preset, slowest and smallest first.
    Effort {
        VerySlow = "veryslow", Slower = "slower", Slow = "slow", Medium = "medium",
        Fast = "fast"
    }
);
choices!(
    /// x264 content tuning.
    Tune { None = "none", Film = "film", Animation = "animation" }
);
choices!(
    /// File type of encoded music.
    MusicFormat { Mp3 = "mp3", Aac = "aac" }
);
/// The font of plain subtitles, and of styled ones whose own font can't be
/// used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SubtitleFont {
    /// Noto Sans CJK with Traditional Chinese forms.
    #[default]
    NotoTc,
    /// Noto Sans CJK with Simplified Chinese forms.
    NotoSc,
    /// Noto Sans CJK with Japanese forms.
    NotoJp,
    /// IBM Plex Sans TC.
    PlexTc,
    /// IBM Plex Sans SC.
    PlexSc,
    /// IBM Plex Sans JP.
    PlexJp,
    /// A family installed on this computer.
    Installed(String),
    /// A font file.
    File(PathBuf),
}

impl SubtitleFont {
    /// The fonts that packages include.
    pub const BUNDLED: [Self; 6] = [
        Self::NotoTc,
        Self::NotoSc,
        Self::NotoJp,
        Self::PlexTc,
        Self::PlexSc,
        Self::PlexJp,
    ];
}

/// The spelling used by the command line and saved settings: a short code for a
/// bundled font, else the family name or the file path.
impl fmt::Display for SubtitleFont {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotoTc => "tc",
            Self::NotoSc => "sc",
            Self::NotoJp => "jp",
            Self::PlexTc => "plex-tc",
            Self::PlexSc => "plex-sc",
            Self::PlexJp => "plex-jp",
            Self::Installed(family) => family,
            Self::File(path) => return write!(f, "{}", path.display()),
        })
    }
}

impl FromStr for SubtitleFont {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        if let Some(bundled) = Self::BUNDLED.into_iter().find(|f| f.to_string() == text) {
            return Ok(bundled);
        }
        let is_file = Path::new(text)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                profile::FONT_FILES
                    .iter()
                    .any(|known| e.eq_ignore_ascii_case(known))
            });
        if is_file {
            Ok(Self::File(text.into()))
        } else if text.trim().is_empty() || text.contains(',') {
            // A comma would end the name in FFmpeg's style list.
            Err(Error::UnknownSetting)
        } else {
            Ok(Self::Installed(text.to_owned()))
        }
    }
}

impl SubtitleSize {
    /// Font size on a 288-line script. Normal gives Latin capitals about 12 and
    /// Han characters about 15 pixels tall on the PSP.
    pub fn points(self) -> u32 {
        match self {
            Self::Small => 22,
            Self::Normal => 26,
            Self::Large => 30,
        }
    }
}

/// The user's choices, already checked for consistency.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    mode: Mode,
    quality: Quality,
    framing: Framing,
    subtitles: SubtitleMode,
    subtitle_size: SubtitleSize,
    subtitle_font: SubtitleFont,
    tuning: Tuning,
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
            subtitle_size: SubtitleSize::default(),
            subtitle_font: SubtitleFont::default(),
            tuning: Tuning::default(),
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
    /// Requested subtitle size.
    pub fn subtitle_size(&self) -> SubtitleSize {
        self.subtitle_size
    }
    /// Requested subtitle font.
    pub fn subtitle_font(&self) -> &SubtitleFont {
        &self.subtitle_font
    }
    /// Values that replace the preset's.
    pub fn tuning(&self) -> Tuning {
        self.tuning
    }
    /// The same settings with values in place of the preset's. Fails when one
    /// is out of range.
    pub fn with_tuning(mut self, tuning: Tuning) -> Result<Self> {
        if tuning.sanitized() != tuning {
            return Err(Error::UnknownSetting);
        }
        self.tuning = tuning;
        Ok(self)
    }
    /// The same settings with another subtitle size and font.
    pub fn with_subtitle_style(mut self, size: SubtitleSize, font: SubtitleFont) -> Self {
        self.subtitle_size = size;
        self.subtitle_font = font;
        self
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
    /// The source uses BT.2020, which the PSP can't play, and is converted to
    /// BT.709. True for HDR too.
    pub bt2020: bool,
    /// HDR source without a matrix tag.
    pub assume_matrix: bool,
    /// HDR source without a primaries tag.
    pub assume_primaries: bool,
    /// SDR BT.2020 source without a transfer tag.
    pub assume_transfer: bool,
    /// Subtitles to burn in.
    pub subtitle: Option<Subtitle>,
    /// The subtitle is ASS or SSA, which places text itself.
    pub styled_subtitle: bool,
    /// Font files attached to the source, loaded for styled subtitles.
    pub font_attachments: Vec<u32>,
    /// Width and height as a player shows the source (after rotation and pixel
    /// shape), zero when unknown.
    pub display_size: (u32, u32),
    /// Height to scale picture subtitles to, when their own shape is wrong
    /// (DVD subtitles share the video's non-square pixels).
    pub picture_subtitle_height: Option<u32>,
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
        } else if self.settings.tuning.music_format == MusicFormat::Aac {
            ".M4A"
        } else {
            ".MP3"
        }
    }

    /// Whether subtitles will be burned in.
    pub fn subtitled(&self) -> bool {
        self.subtitle.is_some()
    }

    /// The encoder values of this conversion.
    pub fn encoding(&self) -> Encoding {
        self.settings.tuning.encoding(self.settings.quality)
    }

    /// Picture size written: 480x272 when cropping to fill, otherwise the
    /// largest even size fitting 480x272 at the source's display aspect.
    pub fn output_size(&self) -> (u32, u32) {
        output_size(self.display_size, self.settings.framing)
    }

    /// Whether the encode runs an analysis pass first.
    pub fn two_pass(&self) -> bool {
        self.video.is_some()
            && !self.preserve_video
            && matches!(self.encoding().rate, RateControl::Average(_))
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
        self.encoding().sound_kbps
    }
}

/// The best subtitle file beside `source`, as
/// [`series::external_subtitles`] ranks them.
pub fn sidecar_subtitle(source: &Path) -> Option<PathBuf> {
    series::external_subtitles(source).into_iter().next()
}

/// Plans the conversion of a probed file called `name`.
///
/// `sidecar` is a subtitle file found beside the input (see
/// [`sidecar_subtitle`]). `choices` override the default tracks.
pub fn plan_for(
    report: &ProbeReport,
    name: &str,
    settings: &Settings,
    caps: &Capabilities,
    sidecar: Option<PathBuf>,
    choices: &Choices,
) -> Result<Plan> {
    let streams = &report.streams;
    let mut video = main_track(streams, "video");
    let audio = match choices.audio_track {
        Some(wanted) => Some(
            streams
                .iter()
                .find(|s| s.index == wanted && s.codec_type.as_deref() == Some("audio"))
                .ok_or(Error::TrackMissing)?,
        ),
        None => main_track(streams, "audio"),
    };
    if settings.mode == Mode::Audio {
        video = None;
    }
    if settings.mode == Mode::Video && video.is_none() {
        return Err(Error::NoVideoTrack);
    }
    let primary = video.or(audio).ok_or(Error::NoAudioTrack)?;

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
    let bt2020 = hdr
        || video.is_some_and(|v| {
            v.color_primaries.as_deref() == Some("bt2020")
                || matches!(v.color_space.as_deref(), Some("bt2020nc" | "bt2020c"))
        });

    let subtitle = match video {
        Some(_) => burned_subtitle(report, settings, caps, sidecar, choices)?,
        None => None,
    };
    let subtitle_codec = |stream: u32| {
        streams
            .iter()
            .find(|s| s.index == stream)
            .and_then(|s| s.codec_name.as_deref())
    };
    let styled_subtitle = match &subtitle {
        Some(Subtitle::Text { stream, .. }) => {
            matches!(subtitle_codec(*stream), Some("ass" | "ssa"))
        }
        Some(Subtitle::File(file)) => file
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ass") || e.eq_ignore_ascii_case("ssa")),
        _ => false,
    };
    let display = video.map_or((0, 0), display_size);
    let dvd_shaped = matches!(&subtitle, Some(Subtitle::Bitmap { stream, .. })
        if subtitle_codec(*stream) == Some("dvd_subtitle"));
    let anamorphic = video.is_some_and(|v| pixel_aspect(v) != 1.0);
    let output = output_size(display, settings.framing);
    let picture_subtitle_height = (dvd_shaped && anamorphic && display.0 > 0).then(|| {
        let height = f64::from(output.0) * f64::from(display.1) / f64::from(display.0);
        (height / 2.0).round() as u32 * 2
    });

    // Never infer compatibility from the filename. Only skip compression for a
    // narrow subset of PSP-branded files with compatible track timings.
    let preserve_video = match (video, audio, frame_rate) {
        (Some(video), Some(audio), Some(rate)) => {
            let video_duration = positive_number(video.duration.as_deref());
            let video_rate = positive_number(video.bit_rate.as_deref());
            let audio_rate = positive_number(audio.bit_rate.as_deref());
            let ceiling = profile::preset(Quality::Best).ceiling * 1000;
            settings.quality == Quality::Best
                && !settings.tuning.replaces_preset()
                && settings.framing == Framing::Fit
                && subtitle.is_none()
                && validate::matches_video(report, rate, profile::REFS, profile::BFRAMES != 0)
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
            && settings.tuning.music_kbps.is_none()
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
    let preserve_mp3 = settings.tuning.music_format == MusicFormat::Mp3
        && copy_music.is_some_and(|a| a.codec_name.as_deref() == Some("mp3"));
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
        settings: settings.clone(),
        title,
        preserve_mp3,
        preserve_aac,
        preserve_video,
        hdr,
        bt2020,
        assume_matrix: bt2020 && video.is_some_and(|v| untagged(&v.color_space)),
        assume_primaries: bt2020 && video.is_some_and(|v| untagged(&v.color_primaries)),
        assume_transfer: !hdr && bt2020 && video.is_some_and(|v| untagged(&v.color_transfer)),
        subtitle,
        styled_subtitle,
        font_attachments: if styled_subtitle {
            font_attachments(streams)
        } else {
            Vec::new()
        },
        display_size: display,
        picture_subtitle_height,
        bt709_source: !bt2020
            && video.is_some_and(|v| untagged(&v.color_space) && v.height.unwrap_or(0) >= 600),
        cover,
        audio_rate: match audio.and_then(|a| a.sample_rate.as_deref()) {
            Some(rate) if profile::AUDIO_RATES.contains(&rate) => rate.parse().unwrap_or(48_000),
            _ => 48_000,
        },
    })
}

/// Size written for a source displayed at `display`.
fn output_size(display: (u32, u32), framing: Framing) -> (u32, u32) {
    if framing == Framing::Fill || display.0 == 0 || display.1 == 0 {
        return (480, 272);
    }
    let dar = f64::from(display.0) / f64::from(display.1);
    let even = |side: f64| (2.0 * (side / 2.0).round()).max(2.0) as u32;
    (
        even(480.0_f64.min(272.0 * dar)),
        even(272.0_f64.min(480.0 / dar)),
    )
}

/// Attached files that are fonts.
fn font_attachments(streams: &[Stream]) -> Vec<u32> {
    streams
        .iter()
        .filter(|s| s.codec_type.as_deref() == Some("attachment"))
        .filter(|s| {
            matches!(s.codec_name.as_deref(), Some("ttf" | "otf"))
                || s.tags.get("mimetype").is_some_and(|mime| {
                    let mime = mime.to_lowercase();
                    mime.contains("font") || mime.contains("truetype") || mime.contains("opentype")
                })
        })
        .map(|s| s.index)
        // More than any real release carries.
        .take(64)
        .collect()
}

/// Width of a source pixel over its height; 1 when unknown.
fn pixel_aspect(video: &Stream) -> f64 {
    video
        .sample_aspect_ratio
        .as_deref()
        .and_then(|ratio| ratio.split_once(':'))
        .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .map_or(1.0, |(w, h)| w / h)
}

/// The picture size a player shows.
fn display_size(video: &Stream) -> (u32, u32) {
    let height = video.height.unwrap_or(0);
    let width = (f64::from(video.width.unwrap_or(0)) * pixel_aspect(video)).round() as u32;
    let quarter_turn = video
        .rotation()
        .is_some_and(|degrees| (degrees.abs() % 180.0 - 90.0).abs() < 1.0);
    if quarter_turn {
        (height, width)
    } else {
        (width, height)
    }
}

/// The track of `kind` a player would pick: default first, then not a
/// commentary, then the largest picture. Ties go to the earliest.
pub(crate) fn main_track<'a>(streams: &'a [Stream], kind: &str) -> Option<&'a Stream> {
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

/// The file's own choice, else what the settings ask for.
fn burned_subtitle(
    report: &ProbeReport,
    settings: &Settings,
    caps: &Capabilities,
    sidecar: Option<PathBuf>,
    choices: &Choices,
) -> Result<Option<Subtitle>> {
    let tracks = subtitle_tracks(report, caps);
    let choice = match &choices.subtitle {
        Some(choice) => choice.clone(),
        None if settings.subtitles == SubtitleMode::Off => SubtitleChoice::Off,
        None => default_subtitle(&tracks, sidecar, caps),
    };
    Ok(match choice {
        SubtitleChoice::Off => None,
        SubtitleChoice::File(file) if caps.subtitles => Some(Subtitle::File(file)),
        SubtitleChoice::File(_) => return Err(Error::MissingFeature("the subtitles filter")),
        SubtitleChoice::Track(wanted) => {
            let track = tracks
                .iter()
                .find(|t| t.stream == wanted)
                .ok_or(Error::TrackMissing)?;
            let (stream, order) = (track.stream, track.order);
            Some(if track.picture {
                Subtitle::Bitmap { stream, order }
            } else {
                Subtitle::Text { stream, order }
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_validated() {
        assert!(matches!(
            Settings::new(
                Mode::Video,
                Quality::Pcm,
                Framing::Fit,
                SubtitleMode::Default
            ),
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
        assert!(matches!("auto".parse::<Mode>(), Err(Error::UnknownSetting)));
    }
}
