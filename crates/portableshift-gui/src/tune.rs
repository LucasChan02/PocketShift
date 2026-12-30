//! The controls of the Advanced menu: what each one changes, and the steps its
//! slider offers.

use portableshift_core::plan::{Effort, MusicFormat, Quality, Tune};
use portableshift_core::profile;
use portableshift_core::tuning::{RateControl, Tuning};

/// Average video rates on the slider, in kbit/s.
pub const VIDEO_KBPS: [u32; 15] = [
    200, 300, 384, 500, 768, 1000, 1400, 2000, 2500, 3000, 3500, 4000, 5000, 6000, 8000,
];
/// Video peak rates on the slider, in kbit/s.
pub const PEAK_KBPS: [u32; 12] = [
    768, 900, 1200, 1500, 2000, 2500, 3000, 4000, 5000, 6000, 8000, 10_000,
];
/// B-frame counts on the slider.
pub const BFRAMES: [u32; 7] = [0, 1, 2, 3, 4, 8, 16];
/// Encoder speeds on the slider, the best picture last.
pub const EFFORTS: [Effort; 5] = [
    Effort::Fast,
    Effort::Medium,
    Effort::Slow,
    Effort::Slower,
    Effort::VerySlow,
];
/// Constant quality offered when a fixed bit rate preset is switched to it.
const CRF_SWITCHED: u32 = 20;
/// Average rate offered when Best is switched to one.
const KBPS_SWITCHED: u32 = 2000;

/// The CRF at a slider position, and the position of a CRF: the two ends swap,
/// so that further right is a better picture.
pub fn mirrored_crf(value: u32) -> u32 {
    profile::CRF.0 + profile::CRF.1 - value
}

/// One control of the Advanced menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    /// An average bit rate, or else constant quality.
    Average(bool),
    Crf(u32),
    VideoKbps(u32),
    Peak(u32),
    Sound(u32),
    Effort(Effort),
    Keyframe(u32),
    Refs(u32),
    Bframes(u32),
    Music(u32),
    Format(MusicFormat),
    Tune(Tune),
}

impl Knob {
    /// `tuning` after this control moves. A value that matches the preset of
    /// `quality` is not kept, so that the preset is shown as unchanged.
    pub fn apply(self, mut tuning: Tuning, quality: Quality) -> Tuning {
        let preset = Tuning::default().encoding(quality);
        let now = tuning.encoding(quality);
        match self {
            Self::Average(average) => {
                tuning.rate = match preset.rate {
                    RateControl::Quality(_) if average => {
                        Some(RateControl::Average(KBPS_SWITCHED.min(now.peak_kbps)))
                    }
                    RateControl::Average(_) if !average => Some(RateControl::Quality(CRF_SWITCHED)),
                    // Back to the preset's average, held under a lowered peak.
                    RateControl::Average(kbps) if average => {
                        Some(RateControl::Average(kbps.min(now.peak_kbps)))
                    }
                    _ => None,
                };
            }
            Self::Crf(crf) => tuning.rate = Some(RateControl::Quality(crf)),
            // The average can't be above the peak: each pushes the other.
            Self::VideoKbps(kbps) => {
                tuning.rate = Some(RateControl::Average(kbps));
                if kbps > now.peak_kbps {
                    tuning.peak_kbps = Some(kbps.max(profile::PEAK_KBPS.0));
                }
            }
            Self::Peak(peak) => {
                tuning.peak_kbps = Some(peak);
                if matches!(now.rate, RateControl::Average(kbps) if kbps > peak) {
                    tuning.rate = Some(RateControl::Average(peak));
                }
            }
            Self::Sound(kbps) => tuning.sound_kbps = Some(kbps),
            Self::Effort(effort) => tuning.effort = Some(effort),
            Self::Keyframe(frames) => tuning.keyframe = Some(frames),
            Self::Refs(refs) => tuning.refs = Some(refs),
            Self::Bframes(bframes) => tuning.bframes = Some(bframes),
            Self::Music(kbps) => tuning.music_kbps = Some(kbps),
            Self::Format(format) => tuning.music_format = format,
            Self::Tune(tune) => tuning.tune = tune,
        }
        tuning.rate = tuning.rate.filter(|rate| *rate != preset.rate);
        tuning.peak_kbps = tuning.peak_kbps.filter(|v| *v != preset.peak_kbps);
        tuning.sound_kbps = tuning.sound_kbps.filter(|v| *v != preset.sound_kbps);
        tuning.effort = tuning.effort.filter(|v| *v != preset.effort);
        tuning.keyframe = tuning.keyframe.filter(|v| *v != preset.keyframe);
        tuning.refs = tuning.refs.filter(|v| *v != preset.refs);
        tuning.bframes = tuning.bframes.filter(|v| *v != preset.bframes);
        tuning.music_kbps = tuning.music_kbps.filter(|v| *v != preset.music_kbps);
        tuning.sanitized()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_a_control_back_to_the_preset_leaves_nothing_behind() {
        let moved = Knob::Keyframe(90).apply(Tuning::default(), Quality::Best);
        assert_eq!(moved.keyframe, Some(90));
        let back = Knob::Keyframe(60).apply(moved, Quality::Best);
        assert_eq!(back, Tuning::default());
    }

    #[test]
    fn the_average_and_the_peak_push_each_other() {
        let up = Knob::VideoKbps(3000).apply(Tuning::default(), Quality::High);
        assert_eq!(up.peak_kbps, Some(3000));
        let down = Knob::Peak(900).apply(up, Quality::High);
        assert_eq!(down.rate, Some(RateControl::Average(900)));
    }

    #[test]
    fn a_lowered_peak_still_holds_the_average_after_switching_back() {
        let low = Knob::Peak(900).apply(Tuning::default(), Quality::High);
        let constant = Knob::Average(false).apply(low, Quality::High);
        let back = Knob::Average(true).apply(constant, Quality::High);
        assert_eq!(back.rate, Some(RateControl::Average(900)));
    }

    #[test]
    fn switching_the_rate_control_and_back() {
        let average = Knob::Average(true).apply(Tuning::default(), Quality::Best);
        assert_eq!(average.rate, Some(RateControl::Average(2000)));
        let back = Knob::Average(false).apply(average, Quality::Best);
        assert_eq!(back, Tuning::default());
        let constant = Knob::Average(false).apply(Tuning::default(), Quality::High);
        assert_eq!(constant.rate, Some(RateControl::Quality(20)));
    }

    #[test]
    fn every_slider_step_is_a_value_the_core_accepts() {
        for quality in [Quality::Best, Quality::High, Quality::Compact] {
            let knobs = VIDEO_KBPS
                .map(Knob::VideoKbps)
                .into_iter()
                .chain(PEAK_KBPS.map(Knob::Peak))
                .chain(BFRAMES.map(Knob::Bframes))
                .chain(profile::SOUND_KBPS.map(Knob::Sound))
                .chain(profile::MUSIC_KBPS.map(Knob::Music))
                .chain(EFFORTS.map(Knob::Effort))
                .chain((profile::CRF.0..=profile::CRF.1).map(Knob::Crf));
            for knob in knobs {
                let tuning = knob.apply(Tuning::default(), quality);
                // Either kept, or dropped only because it is the preset's.
                let same = knob.apply(tuning, quality);
                assert_eq!(tuning, same, "{knob:?} with {quality:?}");
                assert_eq!(tuning, tuning.sanitized(), "{knob:?}");
            }
        }
    }
}
