//! The file queue: the drop zone, and one row per file with its track choices.

use iced::widget::{
    Space, button, canvas, center, column, container, progress_bar, row, scrollable, stack, text,
};
use iced::{Alignment, Element, Fill, Length, Padding};
use pocketshift_core::plan::Mode;
use pocketshift_core::tracks::{AudioTrack, SubtitleChoice, SubtitleTrack};

use super::{Entry, bytes, rule, shade, shorten};
use crate::app::{App, Message, SubtitleValue};
use crate::art::DashedBorder;
use crate::i18n::Lang;
use crate::icons::{self, Icon, icon};
use crate::queue::{Item, Outcome, State};
use crate::theme::{self, token};

fn track_name(lang: Lang, code: Option<&str>, title: Option<&str>, number: usize) -> String {
    let language = code.map(|code| lang.track_language(code).unwrap_or(code));
    match (language, title) {
        (Some(language), Some(title)) => format!("{language}: {}", shorten(title, 20)),
        (Some(language), None) => language.to_owned(),
        (None, Some(title)) => shorten(title, 28),
        (None, None) => lang.track_number(number),
    }
}

fn subtitle_label(lang: Lang, track: &SubtitleTrack) -> String {
    let format = match track.codec.as_str() {
        "ass" | "ssa" => "ASS",
        "subrip" | "srt" => "SRT",
        "hdmv_pgs_subtitle" => "PGS",
        "dvd_subtitle" => "DVD",
        "dvb_subtitle" => "DVB",
        "webvtt" => "VTT",
        _ => "TXT",
    };
    let name = track_name(
        lang,
        track.language.as_deref(),
        track.title.as_deref(),
        track.order as usize + 1,
    );
    let mut label = format!("{name} · {format}");
    if track.forced {
        label.push_str(" · ");
        label.push_str(lang.forced());
    }
    label
}

fn audio_label(lang: Lang, number: usize, track: &AudioTrack) -> String {
    let channels = lang.channels(track.channels);
    let space = if channels.is_empty() { "" } else { " " };
    format!(
        "{} · {}{space}{channels}",
        track_name(
            lang,
            track.language.as_deref(),
            track.title.as_deref(),
            number
        ),
        track.codec.to_uppercase()
    )
}

fn summary(lang: Lang, path: &std::path::Path, outcome: Outcome) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut parts = vec![
        if outcome.preserved {
            lang.copied()
        } else {
            lang.saved_one()
        }
        .to_owned(),
    ];
    if outcome.subtitled {
        parts.push(lang.with_subtitles().to_owned());
    }
    parts.push(format!("{}/{name}", outcome.folder));
    parts.push(bytes(outcome.bytes));
    parts.join(" · ")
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

impl App {
    pub(super) fn queue_panel(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let queue = self.queue(self.mode);
        let running_here = self.running.as_ref().is_some_and(|r| r.mode == self.mode);
        let can_clear = !running_here && !queue.items.is_empty();
        let clear = self.labelled_button(
            lang.clear_list(),
            Icon::Trash,
            shade(can_clear),
            theme::ghost,
            can_clear.then_some(Message::ClearAll),
        );
        let title = match self.mode {
            Mode::Video => lang.video_files(),
            Mode::Audio => lang.audio_files(),
        };
        let body: Element<'_, Message> = if queue.items.is_empty() {
            self.drop_zone()
        } else if self.dragging {
            stack![
                self.queue_list(),
                center(self.strong(lang.drop_to_add()).size(20))
                    .style(theme::backdrop)
                    .width(Fill)
                    .height(Fill),
            ]
            .height(Fill)
            .into()
        } else {
            self.queue_list()
        };
        let panel = container(column![self.panel_heading(Icon::List, title, clear), body])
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

    fn add_buttons(&self, primary: bool) -> [Element<'_, Message>; 2] {
        let first = if primary {
            theme::primary
        } else {
            theme::tertiary
        };
        [
            self.labelled_button(
                self.lang.add_files(),
                Icon::Plus,
                token::TEXT_PRIMARY,
                first,
                Some(Message::BrowseFiles),
            ),
            self.labelled_button(
                self.lang.add_folder(),
                Icon::Folder,
                token::TEXT_PRIMARY,
                theme::tertiary,
                Some(Message::BrowseFolder),
            ),
        ]
    }

    fn drop_zone(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let (title, detail) = match self.mode {
            Mode::Video => (lang.drop_video(), lang.drop_video_hint()),
            Mode::Audio => (lang.drop_audio(), lang.drop_audio_hint()),
        };
        let [files, folder] = self.add_buttons(true);
        let content = column![
            icons::files_art(),
            Space::new().height(24.0),
            self.strong(title).size(20),
            Space::new().height(8.0),
            self.body(detail).size(14).color(token::TEXT_SECONDARY),
            Space::new().height(24.0),
            row![files, folder].spacing(16),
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
            left: 16.0,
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
        let [files, folder] = self.add_buttons(false);
        column![
            list,
            rule(),
            container(
                row![
                    files,
                    folder,
                    Space::new().width(Fill),
                    self.hint(
                        self.lang
                            .queue_summary(items.len(), &bytes(total), done, failed)
                    ),
                ]
                .spacing(16)
                .align_y(Alignment::Center)
            )
            .padding(16),
        ]
        .into()
    }

    fn row<'a>(&'a self, item: &'a Item) -> Element<'a, Message> {
        let lang = self.lang;
        let locked = self.locked(item.id);
        let tracks = item.info.as_ref().map(|info| &info.tracks);
        let from_video =
            self.mode == Mode::Audio && tracks.is_some_and(|tracks| tracks.video_size.is_some());

        let (glyph, tint) = match self.mode {
            Mode::Audio => (Icon::Audio, token::MUSIC),
            Mode::Video => (Icon::Video, token::LINK),
        };
        let thumb = container(icon(glyph, 20.0, tint))
            .center_x(40.0)
            .center_y(40.0)
            .style(theme::thumb);

        let mut facts = Vec::new();
        if from_video {
            facts.push(lang.audio_from_video().to_owned());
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
            State::Reading => (lang.reading().to_owned(), token::TEXT_SECONDARY),
            State::Queued => (facts.join(" · "), token::TEXT_SECONDARY),
            State::Active => (lang.converting(item.progress * 100.0), token::TEXT_PRIMARY),
            State::Done {
                result, outcome, ..
            } => (summary(lang, result, *outcome), token::SUCCESS),
            State::Failed(failure) => (lang.error(&failure.0), token::TEXT_ERROR),
        };
        let mut info = column![
            self.strong(shorten(&item.name, 72))
                .size(14)
                .wrapping(text::Wrapping::None),
            self.body(status).size(12).color(color),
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
            actions = actions.push(self.icon_action(
                Icon::Audio,
                lang.add_to_audio_queue(),
                Some(Message::CopyToAudio(item.id)),
                false,
            ));
        }
        if item.is_done() {
            actions = actions.push(self.icon_action(
                Icon::Folder,
                lang.show_file(),
                Some(Message::Reveal(item.id)),
                false,
            ));
        }
        actions = actions.push(self.icon_action(
            Icon::Close,
            lang.remove(),
            (!locked).then_some(Message::Remove(item.id)),
            true,
        ));
        row![thumb, info, actions].spacing(12).into()
    }

    /// The subtitle and audio lists of a row, when there is something to choose.
    fn track_lists<'a>(&'a self, item: &'a Item, enabled: bool) -> Option<Element<'a, Message>> {
        let lang = self.lang;
        let info = item.info.as_ref()?;
        let id = item.id;
        let label = |content| self.body(content).size(12).color(token::TEXT_SECONDARY);
        let mut lists = row![].spacing(12).align_y(Alignment::Center);
        let mut any = false;

        if self.mode == Mode::Video && self.caps().subtitles {
            let off = Entry::new(
                SubtitleValue::Choice(SubtitleChoice::Off),
                lang.no_subtitles(),
            );
            let mut options = vec![off.clone()];
            options.extend(info.tracks.subtitles.iter().map(|track| {
                Entry::new(
                    SubtitleValue::Choice(SubtitleChoice::Track(track.stream)),
                    subtitle_label(lang, track),
                )
            }));
            options.extend(info.external.iter().map(|file| {
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Entry::new(
                    SubtitleValue::Choice(SubtitleChoice::File(file.clone())),
                    lang.subtitle_file(&shorten(&name, 36)),
                )
            }));
            options.push(Entry::new(SubtitleValue::Browse, lang.select_file()));
            let shown = item.effective_subtitle(self.subtitles, &self.caps());
            let selected = options
                .iter()
                .find(|o| o.value == SubtitleValue::Choice(shown.clone()))
                .cloned()
                .unwrap_or(off);
            lists = lists.push(
                row![
                    label(lang.subtitles()),
                    self.select(
                        options,
                        selected,
                        move |value| Message::PickSubtitle(id, value),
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
                .map(|(n, track)| Entry::new(track.stream, audio_label(lang, n + 1, track)))
                .collect();
            let shown = item.audio.or(info.tracks.main_audio);
            if let Some(selected) = options.iter().find(|o| Some(o.value) == shown).cloned() {
                lists = lists.push(
                    row![
                        label(lang.audio_track()),
                        self.select(
                            options,
                            selected,
                            move |stream| Message::PickAudio(id, stream),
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
}
