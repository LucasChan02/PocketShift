//! IBM Carbon Gray 100 design tokens and widget styles, recreated natively.

use iced::border::Radius;
use iced::font::Weight;
use iced::widget::{
    button, container, pick_list, progress_bar, scrollable, slider as range, svg, toggler,
};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, color, overlay};

/// The IBM Plex Sans family bundled with the app.
pub const PLEX: Font = Font::with_name("IBM Plex Sans");
/// Plex SemiBold, for headings and emphasis.
pub const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..PLEX
};

/// Carbon Gray 100 colour tokens.
pub mod token {
    use super::{Color, color};

    pub const BACKGROUND: Color = color!(0x161616);
    pub const LAYER_01: Color = color!(0x262626);
    pub const LAYER_02: Color = color!(0x393939);
    pub const LAYER_03: Color = color!(0x525252);
    pub const LAYER_HOVER_01: Color = color!(0x333333);
    pub const LAYER_HOVER_02: Color = color!(0x474747);
    pub const BORDER_SUBTLE: Color = color!(0x393939);
    pub const BORDER_STRONG: Color = color!(0x6f6f6f);
    pub const TEXT_PRIMARY: Color = color!(0xf4f4f4);
    pub const TEXT_SECONDARY: Color = color!(0xc6c6c6);
    pub const TEXT_HELPER: Color = color!(0xa8a8a8);
    pub const TEXT_DISABLED: Color = Color::from_rgba(0.957, 0.957, 0.957, 0.25);
    pub const TEXT_ON_COLOR_DISABLED: Color = color!(0x8d8d8d);
    pub const TEXT_ERROR: Color = color!(0xff8389);
    pub const TEXT_INVERSE: Color = color!(0x161616);
    pub const LINK: Color = color!(0x78a9ff);
    pub const INTERACTIVE: Color = color!(0x4589ff);
    pub const BUTTON_PRIMARY: Color = color!(0x0f62fe);
    pub const BUTTON_PRIMARY_HOVER: Color = color!(0x0050e6);
    pub const BUTTON_PRIMARY_ACTIVE: Color = color!(0x002d9c);
    pub const BUTTON_SECONDARY: Color = color!(0x6f6f6f);
    pub const BUTTON_SECONDARY_HOVER: Color = color!(0x5e5e5e);
    pub const BUTTON_DANGER: Color = color!(0xda1e28);
    pub const BUTTON_DANGER_HOVER: Color = color!(0xb81921);
    pub const BUTTON_DISABLED: Color = color!(0x525252);
    pub const SUCCESS: Color = color!(0x42be65);
    pub const ERROR: Color = color!(0xfa4d56);
    pub const WARNING: Color = color!(0xf1c21b);
    pub const MUSIC: Color = color!(0xbe95ff);
    pub const TAG_GRAY: Color = color!(0x525252);
    pub const TAG_TEXT: Color = color!(0xe0e0e0);
    pub const FOCUS: Color = color!(0xffffff);
}

use token::*;

/// The application theme: Carbon's palette mapped onto Iced's.
pub fn theme() -> Theme {
    Theme::custom(
        "Carbon Gray 100",
        iced::theme::Palette {
            background: BACKGROUND,
            text: TEXT_PRIMARY,
            primary: BUTTON_PRIMARY,
            success: SUCCESS,
            warning: WARNING,
            danger: ERROR,
        },
    )
}

fn square(width: f32, color: Color) -> Border {
    Border {
        color,
        width,
        radius: Radius::from(0.0),
    }
}

// --- Containers -------------------------------------------------------------

pub fn page(_: &Theme) -> container::Style {
    container::Style {
        background: Some(BACKGROUND.into()),
        text_color: Some(TEXT_PRIMARY),
        ..container::Style::default()
    }
}

pub fn header(_: &Theme) -> container::Style {
    container::Style {
        background: Some(BACKGROUND.into()),
        border: square(0.0, BORDER_SUBTLE),
        ..container::Style::default()
    }
}

pub fn tile(_: &Theme) -> container::Style {
    container::Style {
        background: Some(LAYER_01.into()),
        text_color: Some(TEXT_PRIMARY),
        ..container::Style::default()
    }
}

/// A one-pixel rule in the subtle border colour.
pub fn rule(_: &Theme) -> container::Style {
    container::Style {
        background: Some(BORDER_SUBTLE.into()),
        ..container::Style::default()
    }
}

pub fn thumb(_: &Theme) -> container::Style {
    container::Style {
        background: Some(LAYER_02.into()),
        ..container::Style::default()
    }
}

pub fn tag(_: &Theme) -> container::Style {
    container::Style {
        background: Some(TAG_GRAY.into()),
        text_color: Some(TAG_TEXT),
        border: Border {
            radius: Radius::from(12.0),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Queue panel outline while files are dragged over the window.
pub fn drag_outline(_: &Theme) -> container::Style {
    container::Style {
        border: square(2.0, FOCUS),
        ..container::Style::default()
    }
}

pub fn backdrop(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgba8(0, 0, 0, 0.67).into()),
        ..container::Style::default()
    }
}

pub fn dialog(_: &Theme) -> container::Style {
    container::Style {
        background: Some(LAYER_01.into()),
        text_color: Some(TEXT_PRIMARY),
        shadow: Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.5),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    }
}

pub fn note(_: &Theme) -> container::Style {
    container::Style {
        background: Some(LAYER_02.into()),
        text_color: Some(TEXT_SECONDARY),
        ..container::Style::default()
    }
}

/// Error banner shown when FFmpeg is missing.
pub fn error_banner(_: &Theme) -> container::Style {
    container::Style {
        background: Some(color!(0x2d1a1c).into()),
        text_color: Some(TEXT_PRIMARY),
        border: Border {
            color: ERROR,
            width: 1.0,
            radius: Radius::from(0.0),
        },
        ..container::Style::default()
    }
}

// --- Buttons ----------------------------------------------------------------

fn filled(background: Color, text_color: Color) -> button::Style {
    button::Style {
        background: Some(background.into()),
        text_color,
        border: square(0.0, Color::TRANSPARENT),
        shadow: Shadow::default(),
        snap: true,
    }
}

fn disabled() -> button::Style {
    filled(BUTTON_DISABLED, TEXT_ON_COLOR_DISABLED)
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active => filled(BUTTON_PRIMARY, TEXT_PRIMARY),
        button::Status::Hovered => filled(BUTTON_PRIMARY_HOVER, TEXT_PRIMARY),
        button::Status::Pressed => filled(BUTTON_PRIMARY_ACTIVE, TEXT_PRIMARY),
        button::Status::Disabled => disabled(),
    }
}

pub fn secondary(_: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active => filled(BUTTON_SECONDARY, TEXT_PRIMARY),
        button::Status::Hovered | button::Status::Pressed => {
            filled(BUTTON_SECONDARY_HOVER, TEXT_PRIMARY)
        }
        button::Status::Disabled => disabled(),
    }
}

pub fn danger(_: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Active => filled(BUTTON_DANGER, TEXT_PRIMARY),
        button::Status::Hovered | button::Status::Pressed => {
            filled(BUTTON_DANGER_HOVER, TEXT_PRIMARY)
        }
        button::Status::Disabled => disabled(),
    }
}

pub fn tertiary(_: &Theme, status: button::Status) -> button::Style {
    let outline = |text_color, background: Option<Color>| button::Style {
        background: background.map(Background::Color),
        text_color,
        border: square(1.0, TEXT_PRIMARY),
        shadow: Shadow::default(),
        snap: true,
    };
    match status {
        button::Status::Active => outline(TEXT_PRIMARY, None),
        button::Status::Hovered | button::Status::Pressed => {
            outline(TEXT_INVERSE, Some(TEXT_PRIMARY))
        }
        button::Status::Disabled => button::Style {
            border: square(1.0, TEXT_DISABLED),
            ..outline(TEXT_DISABLED, None)
        },
    }
}

pub fn ghost(_: &Theme, status: button::Status) -> button::Style {
    let base = button::Style {
        background: None,
        text_color: TEXT_PRIMARY,
        border: square(0.0, Color::TRANSPARENT),
        shadow: Shadow::default(),
        snap: true,
    };
    match status {
        button::Status::Active => base,
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(LAYER_HOVER_01.into()),
            ..base
        },
        button::Status::Disabled => button::Style {
            text_color: TEXT_DISABLED,
            ..base
        },
    }
}

/// Ghost button whose label uses the link colour, like Carbon's "Reset".
pub fn ghost_link(theme: &Theme, status: button::Status) -> button::Style {
    let style = ghost(theme, status);
    if status == button::Status::Disabled {
        style
    } else {
        button::Style {
            text_color: LINK,
            ..style
        }
    }
}

/// The whole empty-queue area acts as a button.
pub fn drop_zone(hovered: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let lit = hovered || matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(if lit { LAYER_HOVER_01 } else { BACKGROUND }.into()),
            text_color: TEXT_PRIMARY,
            border: square(0.0, Color::TRANSPARENT),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// One segment of Carbon's content switcher.
pub fn switch(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (background, text_color) = if selected {
            (Some(TEXT_PRIMARY), TEXT_INVERSE)
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (Some(LAYER_HOVER_01), TEXT_PRIMARY)
        } else if status == button::Status::Disabled {
            (None, TEXT_DISABLED)
        } else {
            (None, TEXT_SECONDARY)
        };
        button::Style {
            background: background.map(Background::Color),
            text_color,
            border: square(0.0, Color::TRANSPARENT),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Outline around the content switcher.
pub fn switcher(enabled: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        border: Border {
            color: if enabled { TEXT_PRIMARY } else { TEXT_DISABLED },
            width: 1.0,
            radius: Radius::from(4.0),
        },
        ..container::Style::default()
    }
}

/// Small icon-only row action; `danger` turns it red on hover.
pub fn icon_button(danger: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = ghost(theme, status);
        if danger && matches!(status, button::Status::Hovered | button::Status::Pressed) {
            style.text_color = TEXT_ERROR;
        }
        style
    }
}

// --- Inputs ------------------------------------------------------------------

pub fn select(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    let hovered = matches!(
        status,
        pick_list::Status::Hovered | pick_list::Status::Opened { is_hovered: true }
    );
    let opened = matches!(status, pick_list::Status::Opened { .. });
    pick_list::Style {
        text_color: TEXT_PRIMARY,
        placeholder_color: TEXT_HELPER,
        handle_color: TEXT_PRIMARY,
        background: if hovered { LAYER_HOVER_02 } else { LAYER_02 }.into(),
        border: Border {
            // Carbon fields have only a bottom border; a full outline in the
            // focus colour marks the open state.
            color: if opened { FOCUS } else { BORDER_STRONG },
            width: if opened { 2.0 } else { 0.0 },
            radius: Radius::from(0.0),
        },
    }
}

pub fn select_menu(_: &Theme) -> overlay::menu::Style {
    overlay::menu::Style {
        background: LAYER_02.into(),
        border: square(0.0, Color::TRANSPARENT),
        text_color: TEXT_SECONDARY,
        selected_text_color: TEXT_PRIMARY,
        selected_background: LAYER_HOVER_02.into(),
        shadow: Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.3),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 6.0,
        },
    }
}

/// Carbon's slider: a thin track, filled up to a round handle.
pub fn slider(_: &Theme, status: range::Status) -> range::Style {
    let held = !matches!(status, range::Status::Active);
    range::Style {
        rail: range::Rail {
            backgrounds: (TEXT_PRIMARY.into(), LAYER_03.into()),
            width: 2.0,
            border: square(0.0, Color::TRANSPARENT),
        },
        handle: range::Handle {
            shape: range::HandleShape::Circle {
                radius: if held { 8.0 } else { 7.0 },
            },
            background: TEXT_PRIMARY.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn progress(_: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: LAYER_03.into(),
        bar: INTERACTIVE.into(),
        border: square(0.0, Color::TRANSPARENT),
    }
}

pub fn scroll(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let scroller = |rail: &mut scrollable::Rail| {
        rail.background = None;
        rail.border = square(0.0, Color::TRANSPARENT);
        rail.scroller.background = LAYER_03.into();
        rail.scroller.border = Border {
            radius: Radius::from(2.0),
            ..Border::default()
        };
    };
    scroller(&mut style.vertical_rail);
    scroller(&mut style.horizontal_rail);
    style
}

/// Carbon's toggle: a green pill when on.
pub fn toggle(_: &Theme, status: toggler::Status) -> toggler::Style {
    let (on, enabled) = match status {
        toggler::Status::Active { is_toggled } | toggler::Status::Hovered { is_toggled } => {
            (is_toggled, true)
        }
        toggler::Status::Disabled { is_toggled } => (is_toggled, false),
    };
    let background = match (on, enabled) {
        (_, false) => BUTTON_DISABLED,
        (true, true) => SUCCESS,
        (false, true) => BORDER_STRONG,
    };
    toggler::Style {
        background: background.into(),
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: TEXT_PRIMARY.into(),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        text_color: None,
        border_radius: None,
        padding_ratio: 0.12,
    }
}

// --- Text and icons -----------------------------------------------------------

pub fn tint(color: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |_, _| svg::Style { color: Some(color) }
}
