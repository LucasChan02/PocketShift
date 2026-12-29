//! The panel beside the queue: what to make, where to save it, and the main
//! button.

use iced::widget::{Space, button, column, container, progress_bar, row, scrollable};
use iced::{Alignment, Element, Fill, Padding};
use pocketshift_core::plan::{
    Framing, Mode, MusicFormat, Quality, SubtitleFont, SubtitleMode, SubtitleSize,
};

use super::{ButtonStyle, Entry, bytes, rule, shorten};
use crate::app::{App, EngineState, Message, Target};
use crate::i18n::Lang;
use crate::icons::{Icon, icon};
use crate::queue::{Item, State};
use crate::theme::{self, token};

fn quality_label(lang: Lang, mode: Mode, quality: Quality, format: MusicFormat) -> String {
    let (best, high, balanced, compact) = match lang {
        Lang::En => ("Best (up to 4 Mbps)", "High", "Balanced", "Compact"),
        Lang::ZhTw => ("最佳（最高 4 Mbps）", "高", "均衡", "精簡"),
        Lang::ZhCn => ("最佳（最高 4 Mbps）", "高", "均衡", "精简"),
        Lang::Ja => ("最高（最大 4 Mbps）", "高", "標準", "軽量"),
    };
    let copy = match lang {
        Lang::En => "Best (copy, or MP3 320 kbps)",
        Lang::ZhTw => "最佳（直接複製或 MP3 320 kbps）",
        Lang::ZhCn => "最佳（直接复制或 MP3 320 kbps）",
        Lang::Ja => "最高（コピーまたは MP3 320 kbps）",
    };
    let music = match format {
        MusicFormat::Mp3 => "MP3",
        MusicFormat::Aac => "AAC",
    };
    let wav = match lang {
        Lang::En => "WAV 16-bit (not compressed)",
        Lang::ZhTw => "WAV 16-bit（未壓縮）",
        Lang::ZhCn => "WAV 16-bit（未压缩）",
        Lang::Ja => "WAV 16-bit（非圧縮）",
    };
    match (mode, quality) {
        (Mode::Video, Quality::Best) => best.into(),
        (Mode::Video, Quality::High) => format!("{high} (1,400 kbps)"),
        (Mode::Video, Quality::Balanced) => format!("{balanced} (768 kbps)"),
        (Mode::Video, _) => format!("{compact} (384 kbps)"),
        (Mode::Audio, Quality::Best) => copy.replace("MP3", music),
        (Mode::Audio, Quality::High) => format!("{music} 256 kbps"),
        (Mode::Audio, Quality::Balanced) => format!("{music} 192 kbps"),
        (Mode::Audio, Quality::Compact) => format!("{music} 128 kbps"),
        (Mode::Audio, Quality::Pcm) => wav.into(),
    }
}

/// What the subtitle font list offers.
#[derive(Clone, PartialEq)]
enum FontValue {
    Font(SubtitleFont),
    Browse,
}

/// The name of a font in the list.
fn font_label(font: &SubtitleFont) -> String {
    match font {
        SubtitleFont::NotoTc => "Noto Sans TC".into(),
        SubtitleFont::NotoSc => "Noto Sans SC".into(),
        SubtitleFont::NotoJp => "Noto Sans JP".into(),
        SubtitleFont::PlexTc => "IBM Plex Sans TC".into(),
        SubtitleFont::PlexSc => "IBM Plex Sans SC".into(),
        SubtitleFont::PlexJp => "IBM Plex Sans JP".into(),
        SubtitleFont::Installed(family) => shorten(family, 36),
        SubtitleFont::File(path) => {
            let name = path.file_name().unwrap_or(path.as_os_str());
            shorten(&name.to_string_lossy(), 36)
        }
    }
}

impl App {
    /// The bundled fonts, a font file, then the fonts of this computer.
    fn font_list(&self, idle: bool) -> Element<'_, Message> {
        let entry = |font: SubtitleFont| {
            let label = font_label(&font);
            Entry::new(FontValue::Font(font), label)
        };
        let mut entries: Vec<Entry<FontValue>> =
            SubtitleFont::BUNDLED.into_iter().map(entry).collect();
        let bundled: Vec<String> = entries.iter().map(|e| e.label.clone()).collect();
        let families = self
            .families
            .iter()
            .filter(|name| !bundled.contains(name))
            .map(|name| entry(SubtitleFont::Installed(name.clone())));
        let selected = entry(self.subtitle_font.clone());
        // A font file, or a family that is not listed, stays visible.
        let listed = match &self.subtitle_font {
            SubtitleFont::Installed(family) => self.families.contains(family),
            SubtitleFont::File(_) => false,
            _ => true,
        };
        if !listed {
            entries.push(selected.clone());
        }
        entries.push(Entry::new(FontValue::Browse, self.lang.select_font_file()));
        entries.extend(families);
        self.select_scrolling(
            entries,
            selected,
            |value| match value {
                FontValue::Font(font) => Message::SetSubtitleFont(font),
                FontValue::Browse => Message::BrowseSubtitleFont,
            },
            idle,
            14.0,
            320.0.into(),
        )
    }

    fn section<'a>(
        &self,
        title: &'a str,
        content: iced::widget::Column<'a, Message>,
    ) -> Element<'a, Message> {
        self.section_with(title, None, content)
    }

    /// A section with a control at the end of its title row.
    fn section_with<'a>(
        &self,
        title: &'a str,
        action: Option<Element<'a, Message>>,
        content: iced::widget::Column<'a, Message>,
    ) -> Element<'a, Message> {
        let mut heading =
            row![self.strong(title).size(14), Space::new().width(Fill)].align_y(Alignment::Center);
        if let Some(action) = action {
            heading = heading.push(action);
        }
        column![
            column![heading, content.spacing(12)]
                .spacing(12)
                .padding(16),
            rule(),
        ]
        .into()
    }

    pub(super) fn output_panel(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let mode = self.mode;
        let idle = self.running.is_none();
        let reset = self.labelled_button(
            lang.reset(),
            Icon::Reset,
            if idle {
                token::LINK
            } else {
                token::TEXT_DISABLED
            },
            theme::ghost_link,
            idle.then_some(Message::Reset),
        );

        let mut qualities = vec![
            Quality::Best,
            Quality::High,
            Quality::Balanced,
            Quality::Compact,
        ];
        if mode == Mode::Audio {
            qualities.push(Quality::Pcm);
        }
        let tuning = self.tuning(mode);
        let entry = |quality| {
            Entry::new(
                quality,
                quality_label(lang, mode, quality, tuning.music_format),
            )
        };
        let chosen = self.quality(mode);
        // A preset with changed values is no longer the preset.
        let selected = if tuning.replaces_preset() && chosen != Quality::Pcm {
            Entry::new(chosen, lang.custom())
        } else {
            entry(chosen)
        };
        let quality = self.select(
            qualities.into_iter().map(entry).collect(),
            selected,
            Message::SetQuality,
            idle,
            14.0,
        );

        let mut sections = column![];
        match mode {
            Mode::Video => {
                let picture = self.choose(
                    &[Framing::Fit, Framing::Fill],
                    self.framing,
                    |framing| match framing {
                        Framing::Fit => lang.fit(),
                        Framing::Fill => lang.fill(),
                    },
                    Message::SetFraming,
                    idle,
                );
                let mut video = column![
                    self.field(lang.video_quality(), quality),
                    self.field(lang.picture(), picture),
                ];
                if let Some(controls) = self.advanced_controls(idle) {
                    video = video.push(controls);
                }
                sections = sections.push(self.section_with(
                    lang.video(),
                    Some(self.advanced_toggle()),
                    video,
                ));
                sections = sections.push(self.subtitle_section(idle));
            }
            Mode::Audio => {
                let mut audio = column![self.field(lang.audio_format(), quality)];
                // WAV has nothing to tune.
                let toggle = (chosen != Quality::Pcm).then(|| self.advanced_toggle());
                if let Some(controls) = toggle.as_ref().and(self.advanced_controls(idle)) {
                    audio = audio.push(controls);
                }
                sections = sections.push(self.section_with(lang.audio(), toggle, audio));
            }
        }
        sections = sections.push(self.destination_section(idle));
        if let EngineState::Offline(failure) = &self.engine {
            sections = sections.push(
                container(self.body(lang.error(&failure.0)).size(12))
                    .padding(Padding::from([12, 16]))
                    .width(Fill)
                    .style(theme::error_banner),
            );
        }

        container(column![
            self.panel_heading(Icon::Sliders, lang.output(), reset),
            scrollable(sections).style(theme::scroll).height(Fill),
            self.status_area(),
        ])
        .style(theme::tile)
        .height(Fill)
        .into()
    }

    fn subtitle_section(&self, idle: bool) -> Element<'_, Message> {
        let lang = self.lang;
        let policy = self.choose(
            &[SubtitleMode::Default, SubtitleMode::Off],
            self.subtitles,
            |mode| match mode {
                SubtitleMode::Default => lang.burn_when_available(),
                SubtitleMode::Off => lang.no_subtitles(),
            },
            Message::SetSubtitles,
            idle,
        );
        let size = self.choose(
            &[
                SubtitleSize::Small,
                SubtitleSize::Normal,
                SubtitleSize::Large,
            ],
            self.subtitle_size,
            |size| match size {
                SubtitleSize::Small => lang.small(),
                SubtitleSize::Normal => lang.normal(),
                SubtitleSize::Large => lang.large(),
            },
            Message::SetSubtitleSize,
            idle,
        );
        self.section(
            lang.subtitles(),
            column![
                column![policy, self.hint(lang.subtitle_order())].spacing(6),
                self.field(lang.size(), size),
                column![
                    self.field(lang.font(), self.font_list(idle)),
                    self.hint(lang.font_hint()),
                ]
                .spacing(6),
            ],
        )
    }

    fn destination_section(&self, idle: bool) -> Element<'_, Message> {
        let lang = self.lang;
        let entry = |target: Target| {
            let label = match &target {
                Target::Psp(psp) => lang.psp_target(psp.root.display(), &bytes(psp.free)),
                Target::Folder(folder) => shorten(&folder.display().to_string(), 36),
            };
            Entry::new(target, label)
        };
        let mut targets: Vec<Entry<Target>> = self
            .psps
            .iter()
            .cloned()
            .map(|psp| entry(Target::Psp(psp)))
            .collect();
        targets.push(entry(Target::Folder(self.folder.clone())));
        let row = row![
            self.select(
                targets,
                entry(self.target.clone()),
                Message::SetTarget,
                idle,
                14.0
            ),
            self.icon_action(
                Icon::Folder,
                lang.select_folder(),
                idle.then_some(Message::ChooseFolder(true)),
                false,
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        let note = match self.mode {
            Mode::Video => lang.video_output(),
            Mode::Audio => lang.audio_output(),
        };
        self.section(lang.save_to(), column![row, self.hint(note)])
    }

    /// The notice, the progress of a batch, and the main buttons.
    fn status_area(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let mut area = column![];
        if let Some(notice) = &self.notice {
            let mut body = column![self.body(notice.text(lang)).size(12)]
                .spacing(4)
                .width(Fill);
            if let Some((label, message)) = notice.action(lang) {
                body = body.push(
                    button(self.body(label).size(12))
                        .padding(0)
                        .style(theme::ghost_link)
                        .on_press(message),
                );
            }
            let dismiss = self.icon_action(
                Icon::Close,
                lang.dismiss(),
                Some(Message::DismissNotice),
                false,
            );
            area = area.push(
                container(row![body, dismiss].spacing(8))
                    .padding(Padding {
                        top: 8.0,
                        right: 4.0,
                        bottom: 8.0,
                        left: 16.0,
                    })
                    .width(Fill)
                    .style(theme::note),
            );
        }
        let running_here = self.running.as_ref().is_some_and(|r| r.mode == self.mode);
        if running_here && let Some((current, total, share)) = self.batch_progress() {
            area = area.push(
                column![
                    self.hint(lang.batch_progress(current, total)),
                    progress_bar(0.0..=1.0, share)
                        .girth(4.0)
                        .style(theme::progress),
                ]
                .spacing(8)
                .padding(Padding::from([12, 16])),
            );
        }
        area.push(self.actions()).into()
    }

    /// The main button, which says exactly what it will do, and Open folder.
    fn actions(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let mode = self.mode;
        let items = &self.queue(mode).items;
        let ready = matches!(self.engine, EngineState::Ready(_));
        let reading = items.iter().any(|i| i.state == State::Reading);
        let pending = self.pending(mode);
        let (label, glyph, enabled) = match &self.running {
            Some(run) if run.mode == mode => (lang.stop().to_owned(), Icon::Stop, true),
            Some(run) => (lang.other_running(run.mode), Icon::Play, false),
            None if reading => (lang.reading_files().to_owned(), Icon::Play, false),
            None if pending.is_empty() => (lang.convert().to_owned(), Icon::Play, false),
            None => {
                let count = pending.len();
                let label = if pending.iter().all(|i| i.is_done()) {
                    lang.convert_again(mode, count)
                } else if pending.iter().all(|i| matches!(i.state, State::Failed(_))) {
                    lang.retry(mode, count)
                } else {
                    lang.convert_count(mode, count)
                };
                (label, Icon::Play, ready)
            }
        };
        let style: ButtonStyle = if matches!(&self.running, Some(run) if run.mode == mode) {
            theme::danger
        } else {
            theme::primary
        };
        let big = |label: String, glyph, style: ButtonStyle, message: Option<Message>| {
            let color = if message.is_some() {
                token::TEXT_PRIMARY
            } else {
                token::TEXT_ON_COLOR_DISABLED
            };
            button(
                container(
                    row![
                        self.body(label).size(14),
                        Space::new().width(Fill),
                        icon(glyph, 16.0, color)
                    ]
                    .align_y(Alignment::Center),
                )
                .center_y(Fill),
            )
            .width(Fill)
            .height(56.0)
            .padding(Padding::from([0, 16]))
            .style(style)
            .on_press_maybe(message)
        };
        let done = items.iter().any(Item::is_done) && self.running.is_none();
        let nothing_left = done && pending.is_empty() && !reading;
        let mut actions = row![];
        if !nothing_left {
            actions = actions.push(big(
                label,
                glyph,
                style,
                enabled.then_some(Message::StartOrStop),
            ));
        }
        if done && self.target.root().is_dir() {
            actions = actions.push(big(
                lang.open_folder().to_owned(),
                Icon::Folder,
                if nothing_left {
                    theme::primary
                } else {
                    theme::secondary
                },
                Some(Message::OpenDestination),
            ));
        }
        actions.into()
    }
}
