//! Encoder values that can be set one by one in place of a quality preset's.
//!
//! The ranges are those in [`profile`], which keep every file inside what the
//! PSP is reported to play.

use crate::plan::{Effort, MusicFormat, Quality, Tune};
use crate::profile::{self, preset};

/// How the video bit rate is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateControl {
    /// Constant quality (x264 CRF, lower is better) in one pass.
    Quality(u32),
    /// An average bit rate in kbit/s, in two passes.
    Average(u32),
}

/// The values that replace a preset's. `None` keeps the preset's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tuning {
    /// Video rate control.
    pub rate: Option<RateControl>,
    /// Video peak rate in kbit/s.
    pub peak_kbps: Option<u32>,
    /// AAC rate of a video's sound in kbit/s.
    pub sound_kbps: Option<u32>,
    /// x264 speed preset.
    pub effort: Option<Effort>,
    /// Longest distance between keyframes, in frames.
    pub keyframe: Option<u32>,
    /// Reference frames.
    pub refs: Option<u32>,
    /// Consecutive B-frames.
    pub bframes: Option<u32>,
    /// MP3 or AAC rate of music in kbit/s. Music is then always encoded.
    pub music_kbps: Option<u32>,
    /// File type of encoded music.
    pub music_format: MusicFormat,
    /// x264 content tuning.
    pub tune: Tune,
}

/// The values one encode uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    /// Video rate control.
    pub rate: RateControl,
    /// Video peak rate in kbit/s.
    pub peak_kbps: u32,
    /// AAC rate of a video's sound in kbit/s.
    pub sound_kbps: u32,
    /// x264 speed preset.
    pub effort: Effort,
    /// Longest distance between keyframes, in frames.
    pub keyframe: u32,
    /// Reference frames asked of x264.
    pub refs: u32,
    /// Consecutive B-frames.
    pub bframes: u32,
    /// MP3 or AAC rate of music in kbit/s.
    pub music_kbps: u32,
    /// x264 content tuning.
    pub tune: Tune,
}

impl Encoding {
    /// Most reference frames the finished stream may declare: x264 keeps at
    /// least two when it writes B-frames.
    pub fn declared_refs(&self) -> u32 {
        self.refs.max(if self.bframes > 0 { 2 } else { 1 })
    }
}

impl Tuning {
    /// This tuning without the values that are out of range.
    pub fn sanitized(self) -> Self {
        let within = |value: Option<u32>, (low, high): (u32, u32)| {
            value.filter(|value| (low..=high).contains(value))
        };
        Self {
            rate: self.rate.filter(|rate| match *rate {
                RateControl::Quality(crf) => within(Some(crf), profile::CRF).is_some(),
                RateControl::Average(kbps) => within(Some(kbps), profile::VIDEO_KBPS).is_some(),
            }),
            peak_kbps: within(self.peak_kbps, profile::PEAK_KBPS),
            sound_kbps: self
                .sound_kbps
                .filter(|kbps| profile::SOUND_KBPS.contains(kbps)),
            effort: self.effort,
            keyframe: within(self.keyframe, profile::KEYFRAMES),
            refs: within(self.refs, profile::REF_RANGE),
            bframes: within(self.bframes, profile::BFRAME_RANGE),
            music_kbps: self
                .music_kbps
                .filter(|kbps| profile::MUSIC_KBPS.contains(kbps)),
            music_format: self.music_format,
            tune: self.tune,
        }
    }

    /// Whether any of a preset's values is replaced. The music file type is
    /// not one of them.
    pub fn replaces_preset(&self) -> bool {
        *self
            != Self {
                music_format: self.music_format,
                ..Self::default()
            }
    }

    /// The preset of `quality` with these values in place.
    pub fn encoding(&self, quality: Quality) -> Encoding {
        let preset = preset(quality);
        let best = quality == Quality::Best;
        let rate = if preset.video == 0 {
            RateControl::Quality(profile::CRF_BEST)
        } else {
            RateControl::Average(preset.video as u32)
        };
        Encoding {
            rate: self.rate.unwrap_or(rate),
            peak_kbps: self.peak_kbps.unwrap_or(preset.ceiling as u32),
            sound_kbps: self.sound_kbps.unwrap_or(if best {
                profile::SOUND_BEST
            } else {
                profile::SOUND
            }),
            effort: self.effort.unwrap_or(if best {
                Effort::VerySlow
            } else {
                Effort::Slower
            }),
            keyframe: self.keyframe.unwrap_or(profile::KEYFRAME),
            refs: self.refs.unwrap_or(profile::REFS),
            bframes: self.bframes.unwrap_or(profile::BFRAMES),
            music_kbps: self.music_kbps.unwrap_or(preset.mp3 as u32),
            tune: self.tune,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_outside_the_ranges_are_dropped() {
        let tuning = Tuning {
            rate: Some(RateControl::Average(9000)),
            peak_kbps: Some(11_000),
            sound_kbps: Some(100),
            keyframe: Some(10),
            refs: Some(4),
            bframes: Some(17),
            music_kbps: Some(200),
            music_format: MusicFormat::Aac,
            effort: Some(Effort::Fast),
            tune: Tune::Film,
        };
        assert_eq!(
            tuning.sanitized(),
            Tuning {
                effort: Some(Effort::Fast),
                music_format: MusicFormat::Aac,
                tune: Tune::Film,
                ..Tuning::default()
            }
        );
    }

    #[test]
    fn only_changed_values_differ_from_the_preset() {
        let preset = Tuning::default().encoding(Quality::High);
        assert_eq!(preset.rate, RateControl::Average(1400));
        assert_eq!((preset.peak_kbps, preset.sound_kbps), (2000, 128));
        let tuning = Tuning {
            peak_kbps: Some(3000),
            ..Tuning::default()
        };
        assert_eq!(
            tuning.encoding(Quality::High),
            Encoding {
                peak_kbps: 3000,
                ..preset
            }
        );
        assert!(tuning.replaces_preset());
        let format = Tuning {
            music_format: MusicFormat::Aac,
            ..Tuning::default()
        };
        assert!(!format.replaces_preset());
    }

    #[test]
    fn b_frames_need_two_reference_frames() {
        let one = Tuning {
            refs: Some(1),
            ..Tuning::default()
        };
        assert_eq!(one.encoding(Quality::Best).declared_refs(), 2);
        let none = Tuning {
            bframes: Some(0),
            ..one
        };
        assert_eq!(none.encoding(Quality::Best).declared_refs(), 1);
    }
}
