//! The window: a header with the Video and Audio switch, the file queue on the
//! left and the settings on the right.

use std::fmt;
use std::path::Path;

use iced::widget::{
    Space, button, canvas, center, column, container, mouse_area, opaque, pick_list, progress_bar,
    row, scrollable, stack, text, tooltip,
};
use iced::{Alignment, Color, Element, Fill, Length, Padding};
use pocketshift_core::plan::{Framing, Mode, Quality, SubtitleFont, SubtitleMode, SubtitleSize};
use pocketshift_core::tracks::{AudioTrack, SubtitleChoice, SubtitleTrack};

use crate::app::{App, EngineState, Message, SubtitleValue, Target};
use crate::art::DashedBorder;
use crate::icons::{self, Icon, icon};
use crate::queue::{Item, State};
use crate::theme::{self, SEMIBOLD, token};

// --- List entries -------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
struct QualityOption(Mode, Quality);

impl fmt::Display for QualityOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match (self.0, self.1) {
            (Mode::Video, Quality::Best) => "Best (up to 4 Mbps)",
            (Mode::Video, Quality::High) => "High (1,400 kbps)",
            (Mode::Video, Quality::Balanced) => "Balanced (768 kbps)",
            (Mode::Video, _) => "Compact (384 kbps)",
            (Mode::Audio, Quality::Best) => "Best (copy, or MP3 320 kbps)",
            (Mode::Audio, Quality::High) => "MP3 256 kbps",
            (Mode::Audio, Quality::Balanced) => "MP3 192 kbps",
            (Mode::Audio, Quality::Compact) => "MP3 128 kbps",
            (Mode::Audio, Quality::Pcm) => "WAV 16-bit (not compressed)",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FramingOption(Framing);

impl fmt::Display for FramingOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            Framing::Fit => "Fit: show the full picture",
            Framing::Fill => "Fill: cut the edges",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PolicyOption(SubtitleMode);

impl fmt::Display for PolicyOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            SubtitleMode::Default => "Burn in when available",
            SubtitleMode::Off => "No subtitles",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SizeOption(SubtitleSize);

impl fmt::Display for SizeOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            SubtitleSize::Small => "Small",
            SubtitleSize::Normal => "Normal",
            SubtitleSize::Large => "Large",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FontOption(SubtitleFont);

impl fmt::Display for FontOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            SubtitleFont::Tc => "Noto Sans TC",
            SubtitleFont::Sc => "Noto Sans SC",
            SubtitleFont::Jp => "Noto Sans JP",
        })
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Psp(psp) => write!(f, "PSP ({}) · {} free", psp.root.display(), bytes(psp.free)),
            Self::Folder(folder) => write!(f, "{}", shorten(&folder.display().to_string(), 36)),
        }
    }
}

/// An entry of a row's subtitle or audio list.
#[derive(Clone, PartialEq)]
struct Entry<T> {
    value: T,
    label: String,
}

impl<T> fmt::Display for Entry<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

fn language(code: &str) -> &str {
    match code {
        "eng" | "en" => "English",
        "chi" | "zho" | "zh" => "Chinese",
        "jpn" | "ja" => "Japanese",
        "kor" | "ko" => "Korean",
        "fre" | "fra" | "fr" => "French",
        "ger" | "deu" | "de" => "German",
        "spa" | "es" => "Spanish",
        "ita" | "it" => "Italian",
        "por" | "pt" => "Portuguese",
        "rus" | "ru" => "Russian",
        other => other,
    }
}

fn track_name(language_code: Option<&str>, title: Option<&str>, number: usize) -> String {
    match (language_code.map(language), title) {
        (Some(language), Some(title)) => format!("{language}: {}", shorten(title, 20)),
        (Some(language), None) => language.to_owned(),
        (None, Some(title)) => shorten(title, 28),
        (None, None) => format!("Track {number}"),
    }
}

fn subtitle_label(track: &SubtitleTrack) -> String {
    let format = match track.codec.as_str() {
        "ass" | "ssa" => "ASS",
        "subrip" | "srt" => "SRT",
        "hdmv_pgs_subtitle" => "PGS",
        "dvd_subtitle" => "DVD",
        "dvb_subtitle" => "DVB",
        "webvtt" => "VTT",
        _ => "text",
    };
    let mut label = format!(
        "{} · {format}",
        track_name(
            track.language.as_deref(),
            track.title.as_deref(),
            track.order as usize + 1
        )
    );
    if track.forced {
        label.push_str(" · forced");
    }
    label
}

fn audio_label(number: usize, track: &AudioTrack) -> String {
    let channels = match track.channels {
        0 => String::new(),
        1 => " mono".into(),
        2 => " stereo".into(),
        n => format!(" {n} ch"),
    };
    format!(
        "{} · {}{channels}",
        track_name(track.language.as_deref(), track.title.as_deref(), number),
        track.codec.to_uppercase()
    )
}

// --- Formatting -----------------------------------------------------------------

/// Decimal units.
pub fn bytes(value: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = value as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

fn length(seconds: f64) -> String {
    let total = seconds.round() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Shortens in the middle, keeping the end (episode number, extension) visible.
/// Chinese, Japanese and Korean characters count double.
fn shorten(name: &str, max: usize) -> String {
    let width = |c: &char| if *c >= '\u{2E80}' { 2 } else { 1 };
    if name.chars().map(|c| width(&c)).sum::<usize>() <= max {
        return name.to_owned();
    }
    let tail_budget = max / 2;
    let mut used = 0;
    let mut tail: Vec<char> = name
        .chars()
        .rev()
        .take_while(|c| {
            used += width(c);
            used <= tail_budget
        })
        .collect();
    tail.reverse();
    let mut used = 0;
    let head: String = name
        .chars()
        .take_while(|c| {
            used += width(c);
            used < max - tail_budget
        })
        .collect();
    format!("{head}…{}", tail.into_iter().collect::<String>())
}

// --- Small widgets -----------------------------------------------------------------

fn rule<'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(Fill)
        .height(1.0)
        .style(theme::rule)
        .into()
}

fn shade(enabled: bool) -> Color {
    if enabled {
        token::TEXT_PRIMARY
    } else {
        token::TEXT_DISABLED
    }
}

/// An icon-only button whose purpose shows on hover.
fn icon_action<'a>(
    glyph: Icon,
    hint: &'static str,
    message: Option<Message>,
    danger: bool,
) -> Element<'a, Message> {
    let control = button(icon(glyph, 16.0, shade(message.is_some())))
        .padding(10)
        .style(theme::icon_button(danger))
        .on_press_maybe(message);
    tooltip(
        control,
        container(text(hint).size(12))
            .padding(Padding::from([4, 8]))
            .style(theme::tag),
        tooltip::Position::Left,
    )
    .into()
}

fn labelled_button<'a>(
    label: &'a str,
    glyph: Icon,
    color: Color,
    style: fn(&iced::Theme, button::Status) -> button::Style,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(
        row![text(label).size(14), icon(glyph, 16.0, color)]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding(Padding::from([9, 16]))
    .style(style)
    .on_press_maybe(message)
    .into()
}

fn select<'a, T>(
    options: Vec<T>,
    selected: T,
    on_select: impl Fn(T) -> Message + 'a,
    enabled: bool,
    size: f32,
) -> Element<'a, Message>
where
    T: fmt::Display + Clone + PartialEq + 'a,
{
    let shown = selected.to_string();
    if !enabled {
        // Pick lists have no disabled state, so show the value as plain text.
        return container(text(shown).size(size).color(token::TEXT_DISABLED))
            .width(Fill)
            .padding(Padding::from([size - 4.0, 12.0]))
            .style(theme::thumb)
            .into();
    }
    pick_list(options, Some(selected), on_select)
        .width(Fill)
        .padding(Padding::from([size - 4.0, 12.0]))
        .text_size(size)
        .style(theme::select)
        .menu_style(theme::select_menu)
        .into()
}

fn field<'a>(label: &'a str, input: Element<'a, Message>) -> iced::widget::Column<'a, Message> {
    column![
        text(label).size(12).color(token::TEXT_SECONDARY),
        Space::new().height(8.0),
        input,
    ]
}

fn heading<'a>(glyph: Icon, title: &'a str, action: Element<'a, Message>) -> Element<'a, Message> {
    column![
        container(
            row![
                icon(glyph, 20.0, token::TEXT_SECONDARY),
                text(title).font(SEMIBOLD).size(16),
                Space::new().width(Fill),
                action
            ]
            .spacing(12)
            .align_y(Alignment::Center)
        )
        .padding(Padding {
            left: 16.0,
            right: 8.0,
            ..Padding::ZERO
        })
        .height(48.0)
        .align_y(Alignment::Center),
        rule(),
    ]
    .into()
}

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let panels = row![
            container(self.queue_panel()).width(Fill),
            container(self.settings_panel()).width(Length::Fixed(360.0)),
        ]
        .spacing(16)
        .height(Fill);
        let page = column![
            self.header(),
            container(container(panels).max_width(1440))
                .padding(16)
                .center_x(Fill)
                .height(Fill),
        ];
        let body = container(page).style(theme::page).width(Fill).height(Fill);
        if self.guide {
            stack![body, self.guide_dialog()].into()
        } else {
            body.into()
        }
    }

    fn header(&self) -> Element<'_, Message> {
        let brand = row![icons::logo(), text("PocketShift").font(SEMIBOLD).size(16)]
            .spacing(12)
            .align_y(Alignment::Center);
        let segment = |mode: Mode, glyph: Icon, label: &str| {
            let selected = self.mode == mode;
            let color = if selected {
                token::TEXT_INVERSE
            } else {
                token::TEXT_SECONDARY
            };
            let count = self.queue(mode).items.len();
            let label = if count == 0 {
                label.to_owned()
            } else {
                format!("{label} ({count})")
            };
            button(
                container(
                    row![icon(glyph, 16.0, color), text(label).size(14)]
                        .spacing(8)
                        .align_y(Alignment::Center),
                )
                .center(Fill),
            )
            .width(140.0)
            .height(32.0)
            .padding(0)
            .style(theme::switch(selected))
            .on_press(Message::SetMode(mode))
        };
        let modes = container(row![
            segment(Mode::Video, Icon::Video, "Video"),
            segment(Mode::Audio, Icon::Audio, "Audio"),
        ])
        .padding(1)
        .style(theme::switcher(true));
        let mut bar = row![
            brand,
            Space::new().width(32.0),
            modes,
            Space::new().width(Fill)
        ]
        .align_y(Alignment::Center)
        .height(52.0);
        // Say something about the encoder only while it can't be used.
        let status = match &self.engine {
            EngineState::Ready(_) => None,
            EngineState::Checking => Some((token::WARNING, "Starting FFmpeg…")),
            EngineState::Offline(_) => Some((token::ERROR, "FFmpeg is not available")),
        };
        if let Some((color, label)) = status {
            bar = bar.push(
                row![
                    icon(Icon::Ready, 16.0, color),
                    text(label).size(12).color(token::TEXT_SECONDARY)
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            bar = bar.push(Space::new().width(16.0));
        }
        bar = bar.push(labelled_button(
            "Transfer guide",
            Icon::Book,
            token::TEXT_PRIMARY,
            theme::header_action,
            Some(Message::Guide(true)),
        ));
        column![
            container(bar)
                .padding(Padding::from([0, 16]))
                .width(Fill)
                .style(theme::header),
            rule(),
        ]
        .into()
    }

    fn queue_panel(&self) -> Element<'_, Message> {
        let queue = self.queue(self.mode);
        let running_here = self.running.as_ref().is_some_and(|r| r.mode == self.mode);
        let can_clear = !running_here && !queue.items.is_empty();
        let clear = labelled_button(
            "Clear list",
            Icon::Trash,
            shade(can_clear),
            theme::ghost,
            can_clear.then_some(Message::ClearAll),
        );
        let title = match self.mode {
            Mode::Video => "Video files",
            Mode::Audio => "Audio files",
        };
        let body = if queue.items.is_empty() {
            self.drop_zone()
        } else {
            self.queue_list()
        };
        let panel = container(column![heading(Icon::List, title, clear), body])
            .style(theme::tile)
            .height(Fill);
        if self.dragging {
            container(panel)
                .style(theme::drag_outline)
                .padding(2)
                .into()
        } else {
            panel.into()
        }
    }

    fn drop_zone(&self) -> Element<'_, Message> {
        let (title, detail) = match self.mode {
            Mode::Video => (
                "Drop video files or folders here",
                "MKV, MP4, AVI, WebM and most other video formats",
            ),
            Mode::Audio => (
                "Drop audio or video files here",
                "From a video file, PocketShift saves the audio track only",
            ),
        };
        let content = column![
            icons::files_art(),
            Space::new().height(24.0),
            text(title).size(20),
            Space::new().height(8.0),
            text(detail).size(14).color(token::TEXT_SECONDARY),
            Space::new().height(24.0),
            row![
                labelled_button(
                    "Add files",
                    Icon::Plus,
                    token::TEXT_PRIMARY,
                    theme::primary,
                    Some(Message::BrowseFiles)
                ),
                labelled_button(
                    "Add folder",
                    Icon::Folder,
                    token::TEXT_PRIMARY,
                    theme::tertiary,
                    Some(Message::BrowseFolder)
                ),
            ]
            .spacing(16),
        ]
        .align_x(Alignment::Center);
        let zone = button(center(content).padding(Padding::from([24, 12])))
            .padding(0)
            .width(Fill)
            .height(Fill)
            .style(theme::drop_zone(self.dragging))
            .on_press(Message::BrowseFiles);
        container(
            stack![
                zone,
                canvas(DashedBorder {
                    highlighted: self.dragging
                })
                .width(Fill)
                .height(Fill),
            ]
            .height(Fill),
        )
        .padding(16)
        .height(Fill)
        .into()
    }

    fn queue_list(&self) -> Element<'_, Message> {
        let items = &self.queue(self.mode).items;
        let rows = items
            .iter()
            .map(|item| column![container(self.row(item)).padding([12, 0]), rule()].into());
        let list = scrollable(column(rows).padding(Padding {
            right: 12.0,
            ..Padding::ZERO
        }))
        .style(theme::scroll)
        .height(Fill);

        let total: u64 = items.iter().map(|i| i.size).sum();
        let done = items.iter().filter(|i| i.is_done()).count();
        let failed = items
            .iter()
            .filter(|i| matches!(i.state, State::Failed(_)))
            .count();
        let plural = if items.len() == 1 { "file" } else { "files" };
        let mut progress = format!("{done} of {} done", items.len());
        if failed > 0 {
            progress.push_str(&format!(" · {failed} failed"));
        }
        column![
            list,
            Space::new().height(12.0),
            row![
                labelled_button(
                    "Add files",
                    Icon::Plus,
                    token::TEXT_PRIMARY,
                    theme::tertiary,
                    Some(Message::BrowseFiles)
                ),
                labelled_button(
                    "Add folder",
                    Icon::Folder,
                    token::TEXT_PRIMARY,
                    theme::tertiary,
                    Some(Message::BrowseFolder)
                ),
                Space::new().width(Fill),
                text(format!(
                    "{} {plural} · {} · {progress}",
                    items.len(),
                    bytes(total)
                ))
                .size(12)
                .color(token::TEXT_SECONDARY),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
        ]
        .padding(Padding {
            top: 0.0,
            right: 16.0,
            bottom: 16.0,
            left: 16.0,
        })
        .into()
    }

    fn row<'a>(&'a self, item: &'a Item) -> Element<'a, Message> {
        let locked = self.locked(item.id);
        let tracks = item.info.as_ref().map(|info| &info.tracks);
        let from_video =
            self.mode == Mode::Audio && tracks.is_some_and(|tracks| tracks.video_size.is_some());

        let thumb = container(icon(
            match self.mode {
                Mode::Audio => Icon::Audio,
                Mode::Video => Icon::Video,
            },
            20.0,
            match self.mode {
                Mode::Audio => token::MUSIC,
                Mode::Video => token::LINK,
            },
        ))
        .center_x(40.0)
        .center_y(40.0)
        .style(theme::thumb);

        let mut facts = Vec::new();
        if from_video {
            facts.push("Audio from video".to_owned());
        }
        if let Some(tracks) = tracks {
            if tracks.duration > 0.0 {
                facts.push(length(tracks.duration));
            }
            if let (Mode::Video, Some((width, height))) = (self.mode, tracks.video_size) {
                facts.push(format!("{width}×{height}"));
            }
        }
        facts.push(bytes(item.size));
        let (status, color) = match &item.state {
            State::Reading => ("Reading…".to_owned(), token::TEXT_SECONDARY),
            State::Queued => (facts.join(" · "), token::TEXT_SECONDARY),
            State::Active => (
                format!("Converting {:.0}%", item.progress * 100.0),
                token::TEXT_PRIMARY,
            ),
            State::Done { summary, .. } => (summary.clone(), token::SUCCESS),
            State::Failed(error) => (error.clone(), token::TEXT_ERROR),
        };
        let mut info = column![
            text(shorten(&item.name, 72))
                .font(SEMIBOLD)
                .size(14)
                .wrapping(text::Wrapping::None),
            text(status).size(12).color(color),
        ]
        .spacing(4)
        .width(Fill);
        if let Some(lists) = self.track_lists(item, !locked) {
            info = info.push(Space::new().height(4.0)).push(lists);
        }
        if item.state == State::Active {
            info = info.push(
                container(
                    progress_bar(0.0..=1.0, item.progress)
                        .girth(4.0)
                        .style(theme::progress),
                )
                .padding(Padding {
                    top: 4.0,
                    ..Padding::ZERO
                }),
            );
        }

        let mut actions = row![].align_y(Alignment::Center);
        if self.mode == Mode::Video {
            actions = actions.push(icon_action(
                Icon::Audio,
                "Also save the audio track",
                Some(Message::CopyToAudio(item.id)),
                false,
            ));
        }
        if item.is_done() {
            actions = actions.push(icon_action(
                Icon::Folder,
                "Show the saved file",
                Some(Message::Reveal(item.id)),
                false,
            ));
        }
        actions = actions.push(icon_action(
            Icon::Close,
            "Remove from the list",
            (!locked).then_some(Message::Remove(item.id)),
            true,
        ));
        row![thumb, info, actions].spacing(12).into()
    }

    /// The subtitle and audio lists of a row, when there is something to choose.
    fn track_lists<'a>(&'a self, item: &'a Item, enabled: bool) -> Option<Element<'a, Message>> {
        let info = item.info.as_ref()?;
        let id = item.id;
        let mut lists = row![].spacing(12).align_y(Alignment::Center);
        let mut any = false;

        if self.mode == Mode::Video && self.caps().subtitles {
            let entry = |value, label: String| Entry { value, label };
            let off = entry(
                SubtitleValue::Choice(SubtitleChoice::Off),
                "No subtitles".to_owned(),
            );
            let mut options = vec![off.clone()];
            options.extend(info.tracks.subtitles.iter().map(|track| {
                entry(
                    SubtitleValue::Choice(SubtitleChoice::Track(track.stream)),
                    subtitle_label(track),
                )
            }));
            options.extend(info.external.iter().map(|file| {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                entry(
                    SubtitleValue::Choice(SubtitleChoice::File(file.clone())),
                    format!("File: {}", shorten(&name, 36)),
                )
            }));
            options.push(entry(SubtitleValue::Browse, "Select a file…".to_owned()));
            let shown = item.effective_subtitle(self.subtitles, &self.caps());
            let selected = options
                .iter()
                .find(|o| o.value == SubtitleValue::Choice(shown.clone()))
                .cloned()
                .unwrap_or(off);
            lists = lists.push(
                row![
                    text("Subtitles").size(12).color(token::TEXT_SECONDARY),
                    select(
                        options,
                        selected,
                        move |e: Entry<SubtitleValue>| Message::PickSubtitle(id, e.value),
                        enabled,
                        12.0,
                    )
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::FillPortion(3)),
            );
            any = true;
        }

        if info.tracks.audio.len() > 1 {
            let options: Vec<Entry<u32>> = info
                .tracks
                .audio
                .iter()
                .enumerate()
                .map(|(n, track)| Entry {
                    value: track.stream,
                    label: audio_label(n + 1, track),
                })
                .collect();
            let shown = item.audio.or(info.tracks.main_audio);
            if let Some(selected) = options.iter().find(|o| Some(o.value) == shown).cloned() {
                lists = lists.push(
                    row![
                        text("Audio").size(12).color(token::TEXT_SECONDARY),
                        select(
                            options,
                            selected,
                            move |e: Entry<u32>| Message::PickAudio(id, e.value),
                            enabled,
                            12.0,
                        )
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::FillPortion(2)),
                );
                any = true;
            }
        }
        any.then(|| lists.into())
    }

    fn settings_panel(&self) -> Element<'_, Message> {
        let mode = self.mode;
        let running = self.running.as_ref().map(|r| r.mode);
        let idle = running.is_none();
        let reset = labelled_button(
            "Reset",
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
        let label = match mode {
            Mode::Video => "Video quality",
            Mode::Audio => "Audio format",
        };
        let mut controls = column![field(
            label,
            select(
                qualities
                    .into_iter()
                    .map(|q| QualityOption(mode, q))
                    .collect(),
                QualityOption(mode, self.quality(mode)),
                |o: QualityOption| Message::SetQuality(o.1),
                idle,
                14.0,
            ),
        )]
        .spacing(20);

        if mode == Mode::Video {
            controls = controls.push(field(
                "Picture",
                select(
                    vec![FramingOption(Framing::Fit), FramingOption(Framing::Fill)],
                    FramingOption(self.framing),
                    |o: FramingOption| Message::SetFraming(o.0),
                    idle,
                    14.0,
                ),
            ));
            controls = controls.push(
                field(
                    "Subtitles",
                    select(
                        vec![
                            PolicyOption(SubtitleMode::Default),
                            PolicyOption(SubtitleMode::Off),
                        ],
                        PolicyOption(self.subtitles),
                        |o: PolicyOption| Message::SetSubtitles(o.0),
                        idle,
                        14.0,
                    ),
                )
                .push(Space::new().height(8.0))
                .push(
                    text("Order: file beside the video, forced track, default track. A choice on a row replaces this.")
                        .size(12)
                        .color(token::TEXT_HELPER),
                ),
            );
            let size = field(
                "Subtitle size",
                select(
                    [
                        SubtitleSize::Small,
                        SubtitleSize::Normal,
                        SubtitleSize::Large,
                    ]
                    .map(SizeOption)
                    .to_vec(),
                    SizeOption(self.subtitle_size),
                    |o: SizeOption| Message::SetSubtitleSize(o.0),
                    idle,
                    14.0,
                ),
            );
            let font = field(
                "Subtitle font",
                select(
                    [SubtitleFont::Tc, SubtitleFont::Sc, SubtitleFont::Jp]
                        .map(FontOption)
                        .to_vec(),
                    FontOption(self.subtitle_font),
                    |o: FontOption| Message::SetSubtitleFont(o.0),
                    idle,
                    14.0,
                ),
            );
            controls = controls.push(
                column![
                    row![
                        size.width(Length::FillPortion(2)),
                        font.width(Length::FillPortion(3))
                    ]
                    .spacing(12),
                    text("TC: Traditional Chinese. SC: Simplified Chinese. JP: Japanese. An ASS file keeps its own font if that font has the characters.")
                        .size(12)
                        .color(token::TEXT_HELPER),
                ]
                .spacing(8),
            );
        }

        let mut targets: Vec<Target> = self.psps.iter().cloned().map(Target::Psp).collect();
        targets.push(Target::Folder(self.folder.clone()));
        let destination = field(
            "Save to",
            row![
                select(targets, self.target.clone(), Message::SetTarget, idle, 14.0,),
                icon_action(
                    Icon::Folder,
                    "Select a folder",
                    idle.then_some(Message::ChooseFolder),
                    false,
                ),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
        );
        controls = controls.push(destination);
        controls = controls.push(
            text(match mode {
                Mode::Video => "Output: MP4, 480 × 272, AAC audio, with a thumbnail, in VIDEO.",
                Mode::Audio => "Output: MP3, M4A or WAV, in MUSIC.",
            })
            .size(12)
            .color(token::TEXT_SECONDARY),
        );
        if let EngineState::Offline(error) = &self.engine {
            controls = controls.push(
                container(text(error.as_str()).size(12))
                    .padding(Padding::from([12, 16]))
                    .width(Fill)
                    .style(theme::error_banner),
            );
        }

        let mut bottom = column![];
        if let Some(notice) = &self.notice {
            let mut body = column![text(notice.text.as_str()).size(12)].spacing(4);
            if let Some((label, message)) = &notice.action {
                body = body.push(
                    button(text(*label).size(12))
                        .padding(0)
                        .style(theme::ghost_link)
                        .on_press((**message).clone()),
                );
            }
            bottom = bottom.push(
                container(body)
                    .padding(Padding::from([12, 16]))
                    .width(Fill)
                    .style(theme::note),
            );
        }
        bottom = bottom.push(self.actions());

        container(column![
            heading(Icon::Sliders, "Settings", reset),
            scrollable(container(controls).padding(16))
                .style(theme::scroll)
                .height(Fill),
            bottom,
        ])
        .style(theme::tile)
        .height(Fill)
        .into()
    }

    /// The main button, which says exactly what it will do, and Open folder.
    fn actions(&self) -> Element<'_, Message> {
        let mode = self.mode;
        let noun = |count: usize| match (mode, count) {
            (Mode::Video, 1) => "1 video".to_owned(),
            (Mode::Video, n) => format!("{n} videos"),
            (Mode::Audio, 1) => "1 audio file".to_owned(),
            (Mode::Audio, n) => format!("{n} audio files"),
        };
        let items = &self.queue(mode).items;
        let ready = matches!(self.engine, EngineState::Ready(_));
        let reading = items.iter().any(|i| i.state == State::Reading);
        let pending = self.pending(mode);
        let (label, glyph, enabled) = match &self.running {
            Some(run) if run.mode == mode => ("Stop".to_owned(), Icon::Stop, true),
            Some(run) => {
                let other = match run.mode {
                    Mode::Video => "Video",
                    Mode::Audio => "Audio",
                };
                (format!("{other} conversion is running"), Icon::Play, false)
            }
            None if reading => ("Reading files…".to_owned(), Icon::Play, false),
            None if pending.is_empty() => ("Convert".to_owned(), Icon::Play, false),
            None => {
                let count = noun(pending.len());
                let label = if pending.iter().all(|i| i.is_done()) {
                    format!("Convert {count} again")
                } else if pending.iter().all(|i| matches!(i.state, State::Failed(_))) {
                    format!("Retry {count}")
                } else {
                    format!("Convert {count}")
                };
                (label, Icon::Play, ready)
            }
        };
        let style = if matches!(&self.running, Some(run) if run.mode == mode) {
            theme::danger
        } else {
            theme::primary
        };
        let big = |label: String,
                   glyph,
                   style: fn(&iced::Theme, button::Status) -> button::Style,
                   message: Option<Message>| {
            let color = if message.is_some() {
                token::TEXT_PRIMARY
            } else {
                token::TEXT_ON_COLOR_DISABLED
            };
            button(
                container(
                    row![
                        text(label).size(14),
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
        if done && Path::new(self.target.root()).is_dir() {
            actions = actions.push(big(
                "Open folder".to_owned(),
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

    fn guide_dialog(&self) -> Element<'_, Message> {
        let step = |n: u8, title: &'static str, body: &'static str| {
            row![
                text(format!("{n}."))
                    .font(SEMIBOLD)
                    .size(14)
                    .color(token::LINK)
                    .width(20.0),
                column![
                    text(title).font(SEMIBOLD).size(14),
                    text(body).size(14).color(token::TEXT_SECONDARY),
                ]
                .spacing(4)
                .width(Fill),
            ]
            .spacing(8)
        };
        let dialog = container(column![
            container(
                row![
                    text("Transfer guide").size(20),
                    Space::new().width(Fill),
                    button(icon(Icon::Close, 16.0, token::TEXT_PRIMARY))
                        .padding(12)
                        .style(theme::ghost)
                        .on_press(Message::Guide(false)),
                ]
                .align_y(Alignment::Center)
            )
            .padding(Padding {
                left: 24.0,
                right: 8.0,
                top: 8.0,
                bottom: 0.0,
            }),
            column![
                step(
                    1,
                    "Connect the PSP",
                    "Connect a USB data cable. On the PSP, select Settings → USB Connection. As an alternative, put the Memory Stick in a card reader."
                ),
                step(
                    2,
                    "Select where to save",
                    "Under Save to, select the PSP. PocketShift then writes the files to the PSP. You can also select a folder on this computer."
                ),
                step(
                    3,
                    "Copy files from a folder",
                    "If you saved to a folder, copy its VIDEO and MUSIC folders to the top level of the PSP. Keep each .THM file next to its video."
                ),
                step(
                    4,
                    "Disconnect and play",
                    "Eject the drive safely. On the PSP, open Video or Music."
                ),
            ]
            .spacing(16)
            .padding(Padding::from([20, 24])),
            container(
                text("Each output file is smaller than 4 GB. A video must be shorter than 6 h 30 min.")
                    .size(14)
            )
            .padding(Padding::from([16, 24]))
            .width(Fill)
            .style(theme::note),
        ])
        .width(480.0)
        .style(theme::dialog);
        opaque(
            mouse_area(center(opaque(dialog)).style(theme::backdrop))
                .on_press(Message::Guide(false)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_times_and_names() {
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500_000), "1.5 MB");
        assert_eq!(length(65.4), "1:05");
        assert_eq!(length(3725.0), "1:02:05");
        let long = format!("{} - 07.mkv", "a".repeat(100));
        assert!(shorten(&long, 30).ends_with(" - 07.mkv"));
        assert!(shorten(&long, 30).chars().count() <= 30);
        let wide = shorten(&"字".repeat(40), 20);
        assert!(wide.chars().count() <= 11, "{wide}");
    }
}
