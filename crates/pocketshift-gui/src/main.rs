//! PocketShift desktop app: converts video and audio for the PSP's built-in
//! players, with a native recreation of the IBM Carbon Gray 100 design.

// No console window behind the app on Windows.
#![windows_subsystem = "windows"]

mod app;
mod art;
mod icons;
mod prefs;
mod system;
mod theme;
mod worker;

use iced::{Size, window};

fn main() -> iced::Result {
    let icon = window::icon::from_file_data(
        include_bytes!("../../../packaging/icons/pocketshift-256.png"),
        None,
    )
    .ok();
    iced::application(app::App::new, app::App::update, app::App::view)
        .title(app::App::title)
        .subscription(app::App::subscription)
        .theme(|_: &app::App| theme::theme())
        .font(include_bytes!("../assets/fonts/IBMPlexSans-Light.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice())
        .default_font(theme::PLEX)
        .window(window::Settings {
            size: Size::new(1280.0, 900.0),
            min_size: Some(Size::new(1080.0, 720.0)),
            icon,
            // Matches StartupWMClass in pocketshift.desktop, so the desktop
            // shows the right icon and groups the window with its launcher.
            #[cfg(target_os = "linux")]
            platform_specific: window::settings::PlatformSpecific {
                application_id: "pocketshift".into(),
                ..Default::default()
            },
            ..window::Settings::default()
        })
        .antialiasing(true)
        .run()
}
