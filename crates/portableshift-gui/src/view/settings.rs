//! The program settings screen.

use iced::widget::{Space, column, container, row, scrollable, toggler};
use iced::{Alignment, Element, Fill, Padding};
use portableshift_core::fonts;

use super::{Entry, rule, shorten};
use crate::app::{App, EngineState, Message, Screen};
use crate::i18n::{Lang, Language};
use crate::icons::Icon;
use crate::system;
use crate::theme::{self, token};

/// Keys as they are labelled on this computer.
const fn keys() -> [&'static str; 8] {
    if cfg!(target_os = "macos") {
        ["⌘O", "⇧⌘O", "⌘1", "⌘2", "⌘↩", "⌘,", "F1", "Esc"]
    } else {
        [
            "Ctrl+O",
            "Ctrl+Shift+O",
            "Ctrl+1",
            "Ctrl+2",
            "Ctrl+Enter",
            "Ctrl+,",
            "F1",
            "Esc",
        ]
    }
}

impl App {
    fn card<'a>(
        &self,
        title: &'a str,
        content: iced::widget::Column<'a, Message>,
    ) -> Element<'a, Message> {
        container(column![
            container(self.strong(title).size(16)).padding(Padding::from([14, 16])),
            rule(),
            content.spacing(16).padding(16),
        ])
        .width(Fill)
        .style(theme::tile)
        .into()
    }

    /// A label on the left, its value or control on the right.
    fn line<'a>(
        &self,
        label: &'a str,
        control: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        row![self.body(label).size(14).width(Fill), control.into()]
            .spacing(16)
            .align_y(Alignment::Center)
            .into()
    }

    pub(super) fn settings_screen(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let idle = self.running.is_none();
        let back = self.labelled_button(
            lang.back(),
            Icon::Back,
            token::TEXT_PRIMARY,
            theme::ghost,
            Some(Message::Show(Screen::Queue)),
        );

        let language_entry = |language| {
            let label = match language {
                Language::System => lang.same_as_system(),
                Language::Fixed(fixed) => fixed.own_name(),
            };
            Entry::new(language, label)
        };
        let languages = std::iter::once(Language::System)
            .chain(Lang::ALL.map(Language::Fixed))
            .map(language_entry)
            .collect();
        let language = container(self.select(
            languages,
            language_entry(self.language),
            Message::SetLanguage,
            true,
            14.0,
        ))
        .width(240.0);

        let folder = shorten(&self.folder.display().to_string(), 48);
        let change = self.labelled_button(
            lang.change(),
            Icon::Folder,
            super::shade(idle),
            theme::tertiary,
            idle.then_some(Message::ChooseFolder(false)),
        );
        let saving = column![
            row![
                column![self.body(lang.default_folder()).size(14), self.hint(folder),]
                    .spacing(4)
                    .width(Fill),
                change,
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            self.line(
                lang.auto_psp(),
                toggler(self.auto_psp)
                    .on_toggle(Message::SetAutoPsp)
                    .size(22)
                    .style(theme::toggle),
            ),
            self.line(
                lang.open_when_done(),
                toggler(self.open_when_done)
                    .on_toggle(Message::SetOpenWhenDone)
                    .size(22)
                    .style(theme::toggle),
            ),
        ];

        let actions = [
            lang.add_files(),
            lang.add_folder(),
            lang.video_files(),
            lang.audio_files(),
            lang.start_or_stop(),
            lang.settings(),
            lang.guide(),
            lang.close_or_back(),
        ];
        let shortcuts = column(actions.into_iter().zip(keys()).map(|(action, key)| {
            self.line(action, self.body(key).size(14).color(token::TEXT_SECONDARY))
        }));

        let value = |content: String| self.body(content).size(14).color(token::TEXT_SECONDARY);
        let ffmpeg = match &self.engine {
            EngineState::Ready(encoder) => encoder.version.clone(),
            EngineState::Checking => lang.starting_ffmpeg().to_owned(),
            EngineState::Offline(_) => lang.no_ffmpeg().to_owned(),
        };
        let font = if fonts::bundled_dir().is_some() {
            lang.included()
        } else {
            lang.missing()
        };
        let mut about = column![
            self.line(lang.version(), value(env!("CARGO_PKG_VERSION").to_owned())),
            self.line("FFmpeg", value(ffmpeg)),
            self.line(lang.subtitle_font(), value(font.to_owned())),
        ];
        if system::licenses_dir().is_some() {
            about = about.push(self.labelled_button(
                lang.open_licenses(),
                Icon::Book,
                token::TEXT_PRIMARY,
                theme::tertiary,
                Some(Message::OpenLicenses),
            ));
        }

        let restore = self.labelled_button(
            lang.restore_defaults(),
            Icon::Reset,
            super::shade(idle),
            theme::tertiary,
            idle.then_some(Message::RestoreDefaults),
        );

        let page = column![
            row![back, self.strong(lang.settings()).size(20)]
                .spacing(16)
                .align_y(Alignment::Center),
            self.card(
                lang.general(),
                column![self.line(lang.language(), language)]
            ),
            self.card(lang.saving(), saving),
            self.card(lang.shortcuts(), shortcuts),
            self.card(lang.about(), about),
            row![Space::new().width(Fill), restore],
        ]
        .spacing(16)
        .max_width(720);
        scrollable(container(page).padding(16).center_x(Fill))
            .style(theme::scroll)
            .height(Fill)
            .into()
    }
}
