//! The window: a header for moving around, then either the queue beside its
//! output panel, or the program settings. Dialogs sit on top.

mod advanced;
mod output;
mod queue;
mod settings;

use std::fmt;
use std::path::Path;

use iced::widget::{
    Space, Text, button, center, column, container, mouse_area, opaque, pick_list, row, stack,
    text, tooltip,
};
use iced::{Alignment, Color, Element, Fill, Length, Padding};
use portableshift_core::plan::Mode;

use crate::app::{App, Dialog, EngineState, Message, Screen};
use crate::icons::{self, Icon, icon};
use crate::theme::{self, token};

/// Widest the content grows on large windows.
const PAGE_WIDTH: f32 = 1440.0;

/// An entry of a drop-down list: a value and the text shown for it.
#[derive(Clone, PartialEq)]
struct Entry<T> {
    value: T,
    label: String,
}

impl<T> Entry<T> {
    fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
        }
    }
}

impl<T> fmt::Display for Entry<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

// --- Formatting -----------------------------------------------------------------

/// Decimal units.
fn bytes(value: u64) -> String {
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

/// The file name of `path` as text, empty when it has none.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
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

type ButtonStyle = fn(&iced::Theme, button::Status) -> button::Style;

impl App {
    /// Body text in the current language's font.
    fn body<'a>(&self, content: impl text::IntoFragment<'a>) -> Text<'a> {
        text(content).font(self.fonts().0)
    }

    /// Heading text in the current language's font.
    fn strong<'a>(&self, content: impl text::IntoFragment<'a>) -> Text<'a> {
        text(content).font(self.fonts().1)
    }

    fn labelled_button<'a>(
        &self,
        label: impl text::IntoFragment<'a>,
        glyph: Icon,
        color: Color,
        style: ButtonStyle,
        message: Option<Message>,
    ) -> Element<'a, Message> {
        button(
            row![self.body(label).size(14), icon(glyph, 16.0, color)]
                .spacing(12)
                .align_y(Alignment::Center),
        )
        .padding(Padding::from([9, 16]))
        .style(style)
        .on_press_maybe(message)
        .into()
    }

    fn tip<'a>(
        &self,
        control: impl Into<Element<'a, Message>>,
        hint: &'a str,
        position: tooltip::Position,
    ) -> Element<'a, Message> {
        tooltip(
            control,
            container(self.body(hint).size(12))
                .padding(Padding::from([4, 8]))
                .style(theme::tag),
            position,
        )
        .into()
    }

    /// An icon-only button whose purpose shows on hover.
    fn icon_action<'a>(
        &self,
        glyph: Icon,
        hint: &'a str,
        message: Option<Message>,
        danger: bool,
    ) -> Element<'a, Message> {
        let control = button(icon(glyph, 16.0, shade(message.is_some())))
            .padding(10)
            .style(theme::icon_button(danger))
            .on_press_maybe(message);
        self.tip(control, hint, tooltip::Position::Left)
    }

    fn select<'a, T>(
        &self,
        options: Vec<Entry<T>>,
        selected: Entry<T>,
        on_select: impl Fn(T) -> Message + 'a,
        enabled: bool,
        size: f32,
    ) -> Element<'a, Message>
    where
        T: Clone + PartialEq + 'a,
    {
        self.select_scrolling(options, selected, on_select, enabled, size, Length::Shrink)
    }

    /// A list whose menu is no taller than `menu_height`.
    fn select_scrolling<'a, T>(
        &self,
        options: Vec<Entry<T>>,
        selected: Entry<T>,
        on_select: impl Fn(T) -> Message + 'a,
        enabled: bool,
        size: f32,
        menu_height: Length,
    ) -> Element<'a, Message>
    where
        T: Clone + PartialEq + 'a,
    {
        let font = self.fonts().0;
        if !enabled {
            // Pick lists have no disabled state, so show the value as plain text.
            return container(
                text(selected.label)
                    .font(font)
                    .size(size)
                    .color(token::TEXT_DISABLED),
            )
            .width(Fill)
            .padding(Padding::from([size - 4.0, 12.0]))
            .style(theme::thumb)
            .into();
        }
        pick_list(options, Some(selected), move |entry: Entry<T>| {
            on_select(entry.value)
        })
        .font(font)
        .width(Fill)
        .padding(Padding::from([size - 4.0, 12.0]))
        .text_size(size)
        .menu_height(menu_height)
        .style(theme::select)
        .menu_style(theme::select_menu)
        .into()
    }

    /// A list built from values and a label for each.
    fn choose<'a, T>(
        &self,
        values: &[T],
        selected: T,
        label: impl Fn(T) -> &'static str,
        on_select: impl Fn(T) -> Message + 'a,
        enabled: bool,
    ) -> Element<'a, Message>
    where
        T: Copy + PartialEq + 'a,
    {
        let entry = |value| Entry::new(value, label(value));
        self.select(
            values.iter().copied().map(entry).collect(),
            entry(selected),
            on_select,
            enabled,
            14.0,
        )
    }

    fn field<'a>(
        &self,
        label: &'a str,
        input: Element<'a, Message>,
    ) -> iced::widget::Column<'a, Message> {
        column![
            self.body(label).size(12).color(token::TEXT_SECONDARY),
            Space::new().height(6.0),
            input,
        ]
    }

    fn hint<'a>(&self, content: impl text::IntoFragment<'a>) -> Text<'a> {
        self.body(content).size(12).color(token::TEXT_HELPER)
    }

    fn panel_heading<'a>(
        &self,
        glyph: Icon,
        title: &'a str,
        action: Element<'a, Message>,
    ) -> Element<'a, Message> {
        column![
            container(
                row![
                    icon(glyph, 20.0, token::TEXT_SECONDARY),
                    self.strong(title).size(16),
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

    // --- The window -------------------------------------------------------------

    pub fn view(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.screen {
            Screen::Queue => {
                let panels = row![
                    container(self.queue_panel()).width(Fill),
                    container(self.output_panel()).width(Length::Fixed(360.0)),
                ]
                .spacing(16)
                .height(Fill);
                container(container(panels).max_width(PAGE_WIDTH))
                    .padding(16)
                    .center_x(Fill)
                    .height(Fill)
                    .into()
            }
            Screen::Settings => self.settings_screen(),
        };
        let body = container(column![self.header(), content])
            .style(theme::page)
            .width(Fill)
            .height(Fill);
        match self.dialog {
            Some(Dialog::Guide) => stack![body, self.guide_dialog()].into(),
            Some(Dialog::ConfirmClose) => stack![body, self.close_dialog()].into(),
            None => body.into(),
        }
    }

    fn header(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let brand = row![
            icons::logo(),
            text("PortableShift").font(theme::SEMIBOLD).size(16)
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let tab = |mode: Mode, glyph: Icon, label: &'static str| {
            let selected = self.screen == Screen::Queue && self.mode == mode;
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
                    row![icon(glyph, 16.0, color), self.body(label).size(14)]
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
        let tabs = container(row![
            tab(Mode::Video, Icon::Video, lang.video()),
            tab(Mode::Audio, Icon::Audio, lang.audio()),
        ])
        .padding(1)
        .style(theme::switcher);
        let mut bar = row![
            brand,
            Space::new().width(32.0),
            tabs,
            Space::new().width(Fill)
        ]
        .align_y(Alignment::Center)
        .height(52.0);
        // Say something about the encoder only while it can't be used.
        let status = match &self.engine {
            EngineState::Ready(_) => None,
            EngineState::Checking => Some((token::WARNING, lang.starting_ffmpeg())),
            EngineState::Offline(_) => Some((token::ERROR, lang.no_ffmpeg())),
        };
        if let Some((color, label)) = status {
            bar = bar
                .push(
                    row![
                        icon(Icon::Ready, 16.0, color),
                        self.body(label).size(12).color(token::TEXT_SECONDARY)
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .push(Space::new().width(16.0));
        }
        let action = |label, glyph, active: bool, message| {
            let (color, style): (Color, ButtonStyle) = if active {
                (token::LINK, theme::ghost_link)
            } else {
                (token::TEXT_PRIMARY, theme::ghost)
            };
            self.labelled_button(label, glyph, color, style, Some(message))
        };
        bar = bar
            .push(action(
                lang.guide(),
                Icon::Book,
                false,
                Message::SetDialog(Some(Dialog::Guide)),
            ))
            .push(action(
                lang.settings(),
                Icon::Settings,
                self.screen == Screen::Settings,
                Message::Show(Screen::Settings),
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

    // --- Dialogs ----------------------------------------------------------------

    /// Centres `content` over a dimmed window. A click outside dismisses it.
    fn modal<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
        let dialog = container(content).width(480.0).style(theme::dialog);
        opaque(
            mouse_area(center(opaque(dialog)).style(theme::backdrop))
                .on_press(Message::SetDialog(None)),
        )
    }

    fn close_dialog(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let choice = |label: &'static str, style: ButtonStyle, message| {
            button(
                container(self.body(label).size(14))
                    .padding(Padding::from([0, 16]))
                    .center_y(Fill),
            )
            .width(Fill)
            .height(56.0)
            .padding(0)
            .style(style)
            .on_press(message)
        };
        Self::modal(
            column![
                column![
                    self.strong(lang.close_title()).size(20),
                    self.body(lang.close_body())
                        .size(14)
                        .color(token::TEXT_SECONDARY),
                ]
                .spacing(12)
                .padding(24),
                row![
                    choice(
                        lang.keep_converting(),
                        theme::secondary,
                        Message::SetDialog(None)
                    ),
                    choice(lang.stop_and_close(), theme::danger, Message::StopAndClose),
                ],
            ]
            .into(),
        )
    }

    fn guide_dialog(&self) -> Element<'_, Message> {
        let lang = self.lang;
        let step = |n: u8, title: &'static str, body: &'static str| {
            row![
                self.strong(format!("{n}."))
                    .size(14)
                    .color(token::LINK)
                    .width(20.0),
                column![
                    self.strong(title).size(14),
                    self.body(body).size(14).color(token::TEXT_SECONDARY),
                ]
                .spacing(4)
                .width(Fill),
            ]
            .spacing(8)
        };
        Self::modal(
            column![
                container(
                    row![
                        self.strong(lang.guide()).size(20),
                        Space::new().width(Fill),
                        button(icon(Icon::Close, 16.0, token::TEXT_PRIMARY))
                            .padding(12)
                            .style(theme::ghost)
                            .on_press(Message::SetDialog(None)),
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
                    step(1, lang.step1_title(), lang.step1_body()),
                    step(2, lang.step2_title(), lang.step2_body()),
                    step(3, lang.step3_title(), lang.step3_body()),
                    step(4, lang.step4_title(), lang.step4_body()),
                ]
                .spacing(16)
                .padding(Padding::from([20, 24])),
                container(self.body(lang.guide_limits()).size(14))
                    .padding(Padding::from([16, 24]))
                    .width(Fill)
                    .style(theme::note),
            ]
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_and_names() {
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500_000), "1.5 MB");
        let long = format!("{} - 07.mkv", "a".repeat(100));
        assert!(shorten(&long, 30).ends_with(" - 07.mkv"));
        assert!(shorten(&long, 30).chars().count() <= 30);
        let wide = shorten(&"字".repeat(40), 20);
        assert!(wide.chars().count() <= 11, "{wide}");
    }
}
