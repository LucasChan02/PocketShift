//! The Advanced menu of the output panel: encoder values on sliders.

use iced::widget::{Space, button, column, row, slider};
use iced::{Alignment, Element, Fill};
use pocketshift_core::plan::{Effort, Mode, MusicFormat, Quality, Tune};
use pocketshift_core::profile;
use pocketshift_core::tuning::RateControl;

use crate::app::{App, Message};
use crate::i18n::Lang;
use crate::icons::{Icon, icon};
use crate::theme::{self, token};
use crate::tune::{self, Knob};

/// A number with its thousands separated: "10,000".
fn thousands(value: u32) -> String {
    match value {
        0..1000 => value.to_string(),
        _ => format!("{},{:03}", value / 1000, value % 1000),
    }
}

fn kbps(value: u32) -> String {
    format!("{} kbps", thousands(value))
}

fn effort_name(lang: Lang, effort: Effort) -> &'static str {
    match effort {
        Effort::VerySlow => lang.very_slow(),
        Effort::Slower => lang.slower(),
        Effort::Slow => lang.slow(),
        Effort::Medium => lang.medium(),
        Effort::Fast => lang.fast(),
    }
}

/// The step closest to `value`.
fn nearest(steps: &[u32], value: u32) -> u32 {
    let distance = |index: &usize| steps[*index].abs_diff(value);
    (0..steps.len()).min_by_key(distance).unwrap_or(0) as u32
}

impl App {
    /// A label and its value over a slider. While converting, only the text
    /// shows.
    fn dial<'a>(
        &self,
        label: &'a str,
        shown: String,
        (low, high, step): (u32, u32, u32),
        position: u32,
        knob: impl Fn(u32) -> Knob + 'a,
        idle: bool,
    ) -> Element<'a, Message> {
        let heading = row![
            self.body(label).size(12).color(token::TEXT_SECONDARY),
            Space::new().width(Fill),
            self.body(shown).size(12).color(if idle {
                token::TEXT_PRIMARY
            } else {
                token::TEXT_DISABLED
            }),
        ]
        .spacing(8);
        let mut content = column![heading].spacing(4);
        if idle {
            content = content.push(
                slider(low..=high, position, move |value| {
                    Message::Tune(knob(value))
                })
                .step(step)
                .style(theme::slider),
            );
        }
        content.into()
    }

    /// A slider over a list of values.
    fn ladder<'a>(
        &self,
        label: &'a str,
        shown: String,
        steps: &'static [u32],
        value: u32,
        knob: fn(u32) -> Knob,
        idle: bool,
    ) -> Element<'a, Message> {
        let last = steps.len() as u32 - 1;
        let at = move |index: u32| knob(steps[index as usize]);
        self.dial(label, shown, (0, last, 1), nearest(steps, value), at, idle)
    }

    /// The link beside a section title that opens and closes the menu.
    pub(super) fn advanced_toggle(&self) -> Element<'_, Message> {
        let chevron = if self.advanced {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        };
        button(
            row![
                self.body(self.lang.advanced()).size(12),
                icon(chevron, 16.0, token::LINK),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding(0)
        .style(theme::ghost_link)
        .on_press(Message::ToggleAdvanced)
        .into()
    }

    /// The controls of the queue on screen, when the menu is open.
    pub(super) fn advanced_controls(&self, idle: bool) -> Option<Element<'_, Message>> {
        if !self.advanced {
            return None;
        }
        let mut menu = column![match self.mode {
            Mode::Video => self.video_controls(idle),
            Mode::Audio => self.music_controls(idle),
        }]
        .spacing(12);
        if idle && self.tuning(self.mode).replaces_preset() {
            menu = menu.push(
                button(self.body(self.lang.reset_to_preset()).size(12))
                    .padding(0)
                    .style(theme::ghost_link)
                    .on_press(Message::ResetTuning),
            );
        }
        Some(menu.into())
    }

    fn video_controls(&self, idle: bool) -> Element<'_, Message> {
        let lang = self.lang;
        let now = self.tuning(Mode::Video).encoding(self.quality(Mode::Video));
        let average = matches!(now.rate, RateControl::Average(_));
        let control = self.choose(
            &[false, true],
            average,
            |average| {
                if average {
                    lang.average_bit_rate()
                } else {
                    lang.constant_quality()
                }
            },
            |average| Message::Tune(Knob::Average(average)),
            idle,
        );
        let rate = match now.rate {
            RateControl::Quality(crf) => self.dial(
                lang.picture_quality(),
                format!("CRF {crf}"),
                (profile::CRF.0, profile::CRF.1, 1),
                tune::mirrored_crf(crf),
                |position| Knob::Crf(tune::mirrored_crf(position)),
                idle,
            ),
            RateControl::Average(value) => self.ladder(
                lang.video_bit_rate(),
                kbps(value),
                &tune::VIDEO_KBPS,
                value,
                Knob::VideoKbps,
                idle,
            ),
        };
        let effort = tune::EFFORTS
            .iter()
            .position(|effort| *effort == now.effort)
            .unwrap_or(0) as u32;
        let (shortest, longest) = profile::KEYFRAMES;
        let (fewest, most) = profile::REF_RANGE;
        let mut controls = column![
            self.field(lang.rate_control(), control),
            rate,
            self.ladder(
                lang.peak_bit_rate(),
                kbps(now.peak_kbps),
                &tune::PEAK_KBPS,
                now.peak_kbps,
                Knob::Peak,
                idle,
            ),
        ]
        .spacing(12);
        if now.peak_kbps > 4000 {
            controls = controls.push(self.hint(lang.peak_hint()));
        }
        controls = controls
            .push(self.ladder(
                lang.sound_bit_rate(),
                kbps(now.sound_kbps),
                &profile::SOUND_KBPS,
                now.sound_kbps,
                Knob::Sound,
                idle,
            ))
            .push(self.dial(
                lang.encoder_speed(),
                effort_name(lang, now.effort).to_owned(),
                (0, tune::EFFORTS.len() as u32 - 1, 1),
                effort,
                |index| Knob::Effort(tune::EFFORTS[index as usize]),
                idle,
            ))
            .push(self.editor_tune(now.tune, idle))
            .push(self.dial(
                lang.keyframe_interval(),
                lang.frames(now.keyframe),
                (shortest, longest, shortest),
                now.keyframe,
                Knob::Keyframe,
                idle,
            ))
            .push(self.dial(
                lang.reference_frames(),
                now.refs.to_string(),
                (fewest, most, 1),
                now.refs,
                Knob::Refs,
                idle,
            ))
            .push(self.ladder(
                lang.b_frames(),
                now.bframes.to_string(),
                &tune::BFRAMES,
                now.bframes,
                Knob::Bframes,
                idle,
            ));
        controls.into()
    }

    fn editor_tune(&self, tune: Tune, idle: bool) -> Element<'_, Message> {
        let lang = self.lang;
        let control = self.choose(
            &[Tune::None, Tune::Film, Tune::Animation],
            tune,
            |tune| match tune {
                Tune::None => lang.tune_none(),
                Tune::Film => lang.tune_film(),
                Tune::Animation => lang.tune_animation(),
            },
            |tune| Message::Tune(Knob::Tune(tune)),
            idle,
        );
        self.field(lang.tune(), control).into()
    }

    fn music_controls(&self, idle: bool) -> Element<'_, Message> {
        let lang = self.lang;
        let tuning = self.tuning(Mode::Audio);
        let now = tuning.encoding(self.quality(Mode::Audio));
        let format = self.choose(
            &[MusicFormat::Mp3, MusicFormat::Aac],
            tuning.music_format,
            |format| match format {
                MusicFormat::Mp3 => "MP3",
                MusicFormat::Aac => "AAC (M4A)",
            },
            |format| Message::Tune(Knob::Format(format)),
            idle,
        );
        let mut controls = column![
            self.field(lang.file_type(), format),
            self.ladder(
                lang.bit_rate(),
                kbps(now.music_kbps),
                &profile::MUSIC_KBPS,
                now.music_kbps,
                Knob::Music,
                idle,
            ),
        ]
        .spacing(12);
        // Best copies compatible files until a bit rate is chosen.
        if self.quality(Mode::Audio) == Quality::Best && tuning.music_kbps.is_some() {
            controls = controls.push(self.hint(lang.no_copy_hint()));
        }
        controls.into()
    }
}
