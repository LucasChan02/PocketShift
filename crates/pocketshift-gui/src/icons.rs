//! Carbon icons (Apache-2.0) and artwork, embedded in the executable.

use std::sync::LazyLock;

use iced::Color;
use iced::widget::{Svg, svg};

use crate::theme;

macro_rules! icons {
    ($($name:ident = $file:literal),+ $(,)?) => {
        /// Icons by name.
        #[derive(Clone, Copy, Debug)]
        pub enum Icon { $($name),+ }

        impl Icon {
            fn handle(self) -> svg::Handle {
                $(
                    #[allow(non_upper_case_globals)]
                    static $name: LazyLock<svg::Handle> = LazyLock::new(|| {
                        svg::Handle::from_memory(include_bytes!(concat!("../assets/icons/", $file, ".svg")))
                    });
                )+
                match self { $(Self::$name => $name.clone()),+ }
            }
        }
    };
}

icons!(
    Book = "book",
    Trash = "trash",
    Reset = "reset-icon",
    Auto = "auto",
    Video = "video",
    Audio = "audio",
    Folder = "folder",
    Play = "play",
    Lock = "lock",
    Close = "close",
    Plus = "plus",
    Stop = "stop",
    Disk = "disk",
    Ready = "ready",
    List = "list",
    Sliders = "sliders",
);

/// An icon of `size` pixels in `color`.
pub fn icon<'a>(icon: Icon, size: f32, color: Color) -> Svg<'a> {
    svg(icon.handle())
        .width(size)
        .height(size)
        .style(theme::tint(color))
}

static LOGO: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(include_bytes!("../assets/icon.svg")));
static CONSOLE: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(include_bytes!("../assets/console.svg")));
static FILES_ART: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(include_bytes!("../assets/files-art.svg")));

/// The PocketShift chevrons.
pub fn logo<'a>() -> Svg<'a> {
    svg(LOGO.clone()).width(22).height(20)
}

/// The handheld console illustration of the hero.
pub fn console<'a>() -> Svg<'a> {
    svg(CONSOLE.clone())
}

/// The music-and-video illustration of the empty queue.
pub fn files_art<'a>() -> Svg<'a> {
    svg(FILES_ART.clone()).width(112).height(80)
}
