//! Application state, messages and the Carbon-styled view.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::widget::{
    Space, button, canvas, center, column, container, mouse_area, opaque, pick_list, progress_bar,
    row, scrollable, stack, text,
};
use iced::window;
use iced::{
    Alignment, Element, Event, Fill, Length, Padding, Radians, Subscription, Task, keyboard,
};
use pocketshift_core::convert::Destination;
use pocketshift_core::encode::{CancelToken, Engine};
use pocketshift_core::plan::{Framing, Mode, Quality, Settings, SubtitleMode};
use pocketshift_core::profile;

use crate::art::{DashedBorder, Waves};
use crate::icons::{self, Icon, icon};
use crate::prefs::Prefs;
use crate::system;
use crate::theme::{self, LIGHT, SEMIBOLD, token};
use crate::worker::{self, Job, Psp};

const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "m4b", "opus", "aac", "wav", "aiff", "aif", "oga", "wma", "ogg", "ape",
    "ac3", "eac3", "mka", "wv", "dts", "dsf", "tak", "alac", "aifc", "amr", "tta", "caf", "weba",
];

// --- State ----------------------------------------------------------------------

enum EngineState {
    Checking,
    Ready(Engine),
    Offline(String),
}

#[derive(Clone, Debug, PartialEq)]
enum ItemState {
    Queued,
    Active,
    Done { result: PathBuf, summary: String },
    Failed(String),
}

struct Item {
    id: u64,
    path: PathBuf,
    name: String,
    size: u64,
    audio_guess: bool,
    folder: Option<&'static str>,
    state: ItemState,
    progress: f32,
    /// Settings and destination the finished result was made with.
    made_with: Option<(Settings, PathBuf)>,
}

impl Item {
    fn is_audio(&self, mode: Mode) -> bool {
        match self.folder {
            Some(folder) => folder == "MUSIC",
            None => mode == Mode::Audio || (mode == Mode::Auto && self.audio_guess),
        }
    }
}

/// Where results are written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Psp(Psp),
    Folder(PathBuf),
}

impl Target {
    fn root(&self) -> &Path {
        match self {
            Self::Psp(psp) => &psp.root,
            Self::Folder(folder) => folder,
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Psp(psp) => write!(
                f,
                "PSP at {} · {} free",
                psp.root.display(),
                bytes(psp.free)
            ),
            Self::Folder(folder) => {
                write!(f, "Folder · {}", shorten(&folder.display().to_string(), 30))
            }
        }
    }
}

macro_rules! labelled {
    ($name:ident($inner:ty) { $($variant:path => $label:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        struct $name($inner);
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self.0 { $($variant => $label),+ })
            }
        }
    };
}

labelled!(QualityChoice(Quality) {
    Quality::Best => "Best quality",
    Quality::High => "High quality",
    Quality::Balanced => "Balanced",
    Quality::Compact => "Compact",
    Quality::Pcm => "PCM WAV · 16-bit stereo",
});
labelled!(FramingChoice(Framing) {
    Framing::Fit => "Fit · Keep entire picture",
    Framing::Fill => "Fill · Crop to screen",
});
labelled!(SubtitleChoice(SubtitleMode) {
    SubtitleMode::Auto => "Burn in default or forced track",
    SubtitleMode::Off => "Off",
});

pub struct App {
    engine: EngineState,
    queue: Vec<Item>,
    next_id: u64,
    mode: Mode,
    quality: Quality,
    framing: Framing,
    subtitles: SubtitleMode,
    folder: PathBuf,
    target: Target,
    psps: Vec<Psp>,
    /// Set while a batch runs.
    running: Option<CancelToken>,
    dragging: bool,
    guide: bool,
    waves: Waves,
    notice: Option<String>,
    /// Window height, for the compact layout on short screens.
    height: f32,
}

#[derive(Clone, Debug)]
pub enum Message {
    EngineChecked(Result<Engine, String>),
    DevicesFound(Vec<Psp>),
    PollDevices,
    BrowseFiles,
    BrowseFolder,
    Picked(Vec<PathBuf>),
    Added(Vec<PathBuf>),
    FileHovered,
    FileDropped(PathBuf),
    HoverLeft,
    Remove(u64),
    ClearAll,
    Reveal(u64),
    OpenDestination,
    SetMode(Mode),
    SetQuality(QualityChoiceMsg),
    SetFraming(FramingChoiceMsg),
    SetSubtitles(SubtitleChoiceMsg),
    SetTarget(TargetMsg),
    ChooseFolder,
    FolderChosen(Option<PathBuf>),
    Reset,
    StartOrStop,
    Worker(worker::Event),
    Guide(bool),
    Resized(f32),
    /// Development aid: a capture of the window to save (see `main.rs`).
    Screenshot(window::Screenshot),
}

// Message payloads keep the private wrapper types out of the public enum.
#[derive(Clone, Debug)]
pub struct QualityChoiceMsg(Quality);
#[derive(Clone, Debug)]
pub struct FramingChoiceMsg(Framing);
#[derive(Clone, Debug)]
pub struct SubtitleChoiceMsg(SubtitleMode);
#[derive(Clone, Debug)]
pub struct TargetMsg(Target);

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let prefs = Prefs::load();
        let app = Self {
            engine: EngineState::Checking,
            queue: Vec::new(),
            next_id: 1,
            mode: prefs.mode.parse().unwrap_or_default(),
            quality: prefs.quality.parse().unwrap_or_default(),
            framing: prefs.framing.parse().unwrap_or_default(),
            subtitles: prefs.subtitles.parse().unwrap_or_default(),
            target: Target::Folder(prefs.folder.clone()),
            folder: prefs.folder,
            psps: Vec::new(),
            running: None,
            dragging: false,
            guide: false,
            waves: Waves::default(),
            notice: None,
            height: 900.0,
        };
        let mut app = app;
        if app.quality == Quality::Pcm && app.mode != Mode::Audio {
            app.quality = Quality::Best;
        }
        app.guide = std::env::var_os("POCKETSHIFT_OPEN_GUIDE").is_some();
        // Files given on the command line ("Open with", or dropped on the
        // executable) start in the queue.
        let opened: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        let mut tasks = vec![
            Task::perform(worker::start_engine(), Message::EngineChecked),
            Task::perform(worker::find_psps(), Message::DevicesFound),
        ];
        if !opened.is_empty() {
            tasks.push(Task::perform(
                worker::expand(opened, app.target.root().to_path_buf()),
                Message::Added,
            ));
        }
        if std::env::var_os("POCKETSHIFT_SCREENSHOT").is_some() {
            tasks.push(
                Task::perform(
                    worker::blocking(|| std::thread::sleep(Duration::from_secs(4))),
                    |()| (),
                )
                .then(|()| window::latest())
                .and_then(window::screenshot)
                .map(Message::Screenshot),
            );
        }
        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        "PocketShift".into()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        iced::event::listen_with(|event, _status, _window| match event {
            Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered),
            Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
            Event::Window(window::Event::FilesHoveredLeft) => Some(Message::HoverLeft),
            Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size.height)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => Some(Message::Guide(false)),
            _ => None,
        })
    }

    fn settings(&self) -> Result<Settings, String> {
        let framing = if self.mode == Mode::Video {
            self.framing
        } else {
            Framing::Fit
        };
        let subtitles = if self.mode == Mode::Audio {
            SubtitleMode::Off
        } else {
            self.subtitles
        };
        Settings::new(self.mode, self.quality, framing, subtitles).map_err(|e| e.to_string())
    }

    fn save_prefs(&self) {
        Prefs {
            mode: self.mode.as_str().into(),
            quality: self.quality.as_str().into(),
            framing: self.framing.as_str().into(),
            subtitles: self.subtitles.as_str().into(),
            folder: self.folder.clone(),
        }
        .save();
    }

    fn current(&self) -> Option<(Settings, PathBuf)> {
        Some((self.settings().ok()?, self.target.root().to_path_buf()))
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EngineChecked(result) => {
                self.engine = match result {
                    Ok(engine) => EngineState::Ready(engine),
                    Err(error) => EngineState::Offline(error),
                };
            }
            Message::DevicesFound(found) => {
                let appeared = self.psps.is_empty() && found.len() == 1;
                if let Target::Psp(current) = &self.target {
                    match found.iter().find(|p| p.root == current.root) {
                        Some(updated) => self.target = Target::Psp(updated.clone()),
                        None if self.running.is_none() => {
                            self.target = Target::Folder(self.folder.clone());
                        }
                        None => {}
                    }
                }
                // Like Sony's device manager: a newly connected PSP becomes the destination.
                if appeared && self.running.is_none() {
                    self.target = Target::Psp(found[0].clone());
                }
                self.psps = found;
                return Task::perform(
                    worker::blocking(|| std::thread::sleep(Duration::from_secs(4))),
                    |()| Message::PollDevices,
                );
            }
            Message::PollDevices => {
                return Task::perform(worker::find_psps(), Message::DevicesFound);
            }
            Message::BrowseFiles => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Add video or audio")
                            .pick_files()
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|f| f.path().to_path_buf())
                            .collect()
                    },
                    Message::Picked,
                );
            }
            Message::BrowseFolder => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Add a folder of video or audio")
                            .pick_folders()
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|f| f.path().to_path_buf())
                            .collect()
                    },
                    Message::Picked,
                );
            }
            Message::Picked(paths) | Message::Added(paths) if paths.is_empty() => {}
            Message::Picked(paths) => {
                return Task::perform(
                    worker::expand(paths, self.target.root().to_path_buf()),
                    Message::Added,
                );
            }
            Message::Added(paths) => self.add(paths),
            Message::FileHovered => self.dragging = self.running.is_none(),
            Message::HoverLeft => self.dragging = false,
            Message::FileDropped(path) => {
                self.dragging = false;
                if self.running.is_none() {
                    return Task::perform(
                        worker::expand(vec![path], self.target.root().to_path_buf()),
                        Message::Added,
                    );
                }
            }
            Message::Remove(id) => {
                if self.running.is_none() {
                    self.queue.retain(|item| item.id != id);
                }
            }
            Message::ClearAll => {
                if self.running.is_none() {
                    self.queue.clear();
                    self.notice = None;
                }
            }
            Message::Reveal(id) => {
                if let Some(Item {
                    state: ItemState::Done { result, .. },
                    ..
                }) = self.queue.iter().find(|item| item.id == id)
                {
                    system::reveal(result);
                }
            }
            Message::OpenDestination => {
                let root = self.target.root();
                let folder = ["VIDEO", "MUSIC"]
                    .iter()
                    .map(|name| root.join(name))
                    .find(|path| path.is_dir())
                    .map(|_| root.to_path_buf())
                    .unwrap_or_else(|| root.to_path_buf());
                system::open_folder(&folder);
            }
            Message::SetMode(mode) => {
                self.mode = mode;
                if mode != Mode::Audio && self.quality == Quality::Pcm {
                    self.quality = Quality::Best;
                }
                self.save_prefs();
            }
            Message::SetQuality(QualityChoiceMsg(quality)) => {
                self.quality = quality;
                self.save_prefs();
            }
            Message::SetFraming(FramingChoiceMsg(framing)) => {
                self.framing = framing;
                self.save_prefs();
            }
            Message::SetSubtitles(SubtitleChoiceMsg(subtitles)) => {
                self.subtitles = subtitles;
                self.save_prefs();
            }
            Message::SetTarget(TargetMsg(target)) => self.target = target,
            Message::ChooseFolder => {
                let start = self.folder.clone();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Save converted files to")
                            .set_directory(start.parent().unwrap_or(&start))
                            .pick_folder()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::FolderChosen,
                );
            }
            Message::FolderChosen(Some(folder)) => {
                self.folder = folder.clone();
                self.target = Target::Folder(folder);
                self.save_prefs();
            }
            Message::FolderChosen(None) => {}
            Message::Reset => {
                self.mode = Mode::Auto;
                self.quality = Quality::Best;
                self.framing = Framing::Fit;
                self.subtitles = SubtitleMode::Auto;
                self.save_prefs();
            }
            Message::StartOrStop => return self.start_or_stop(),
            Message::Worker(event) => self.on_worker(event),
            Message::Guide(open) => self.guide = open,
            Message::Resized(height) => self.height = height,
            Message::Screenshot(shot) => {
                if let Some(path) = std::env::var_os("POCKETSHIFT_SCREENSHOT") {
                    save_png(&PathBuf::from(path), &shot);
                }
                return iced::exit();
            }
        }
        Task::none()
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        if self.running.is_some() {
            return;
        }
        for path in paths {
            if self.queue.iter().any(|item| item.path == path) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let audio_guess = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_lowercase().as_str()));
            self.queue.push(Item {
                id: self.next_id,
                size: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
                path,
                name,
                audio_guess,
                folder: None,
                state: ItemState::Queued,
                progress: 0.0,
                made_with: None,
            });
            self.next_id += 1;
        }
        self.notice = None;
    }

    fn start_or_stop(&mut self) -> Task<Message> {
        if let Some(cancel) = &self.running {
            cancel.cancel();
            return Task::none();
        }
        let EngineState::Ready(engine) = &self.engine else {
            return Task::none();
        };
        let settings = match self.settings() {
            Ok(settings) => settings,
            Err(error) => {
                self.notice = Some(error);
                return Task::none();
            }
        };
        if let Target::Psp(psp) = &self.target
            && !self.psps.iter().any(|p| p.root == psp.root)
        {
            self.notice =
                Some("The PSP is no longer connected. Reconnect it or choose a folder.".into());
            return Task::none();
        }
        let current = self.current();
        // Converting again with new settings or a new destination redoes
        // finished files, as the web version did.
        if self
            .queue
            .iter()
            .all(|i| matches!(i.state, ItemState::Done { .. }))
        {
            for item in &mut self.queue {
                if item.made_with != current {
                    item.state = ItemState::Queued;
                    item.folder = None;
                }
            }
        }
        let jobs: Vec<Job> = self
            .queue
            .iter_mut()
            .filter(|item| !matches!(item.state, ItemState::Done { .. }))
            .map(|item| {
                item.state = ItemState::Queued;
                item.progress = 0.0;
                Job {
                    id: item.id,
                    path: item.path.clone(),
                }
            })
            .collect();
        if jobs.is_empty() {
            return Task::none();
        }
        let destination = Destination {
            root: self.target.root().to_path_buf(),
            // Encode on the computer, not the slow and wear-prone Memory Stick.
            stage_locally: matches!(self.target, Target::Psp(_)),
        };
        let cancel = CancelToken::new();
        self.running = Some(cancel.clone());
        self.notice = None;
        Task::run(
            worker::run(engine.clone(), jobs, settings, destination, cancel),
            Message::Worker,
        )
    }

    fn on_worker(&mut self, event: worker::Event) {
        let current = self.current();
        fn find(queue: &mut [Item], id: u64) -> Option<&mut Item> {
            queue.iter_mut().find(|item| item.id == id)
        }
        match event {
            worker::Event::Started(id) => {
                if let Some(item) = find(&mut self.queue, id) {
                    item.state = ItemState::Active;
                    item.progress = 0.0;
                }
            }
            worker::Event::Progress(id, fraction) => {
                if let Some(item) = find(&mut self.queue, id) {
                    item.progress = fraction;
                }
            }
            worker::Event::Done {
                id,
                path,
                folder,
                bytes: size,
                preserved,
                subtitled,
            } => {
                if let Some(item) = find(&mut self.queue, id) {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let mut summary =
                        String::from(if preserved { "Copied · " } else { "Ready · " });
                    if subtitled {
                        summary.push_str("Subtitled · ");
                    }
                    summary.push_str(&format!("{folder}/{name} · {}", bytes(size)));
                    item.folder = Some(folder);
                    item.state = ItemState::Done {
                        result: path,
                        summary,
                    };
                    item.made_with = current;
                }
            }
            worker::Event::Failed(id, error) => {
                if let Some(item) = find(&mut self.queue, id) {
                    item.state = ItemState::Failed(error);
                }
            }
            worker::Event::Finished => {
                let stopped = self.running.as_ref().is_some_and(CancelToken::is_cancelled);
                for item in &mut self.queue {
                    if item.state == ItemState::Active {
                        item.state = ItemState::Queued;
                    }
                }
                self.running = None;
                let done = self
                    .queue
                    .iter()
                    .filter(|i| matches!(i.state, ItemState::Done { .. }))
                    .count();
                self.notice = Some(if stopped {
                    "Conversion stopped. Finished files were kept.".into()
                } else if let Target::Psp(_) = self.target {
                    format!(
                        "{done} of {} files are on the PSP. Eject it safely before unplugging.",
                        self.queue.len()
                    )
                } else {
                    format!("{done} of {} files converted.", self.queue.len())
                });
            }
        }
    }

    // --- View -------------------------------------------------------------------

    pub fn view(&self) -> Element<'_, Message> {
        // A desktop layout: the panels take the height left by the header,
        // hero and footer, and scroll their own contents.
        let page = column![
            self.header(),
            container(
                column![self.hero(), self.panels(), self.footer()]
                    .max_width(1120)
                    .width(Fill)
                    .height(Fill)
            )
            .padding(Padding::from([0, 64]))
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
        let (status_icon, status_color, status_text) = match &self.engine {
            EngineState::Checking => (Icon::Ready, token::WARNING, "Checking encoder…"),
            EngineState::Ready(_) => (Icon::Ready, token::SUCCESS, "Encoder ready"),
            EngineState::Offline(_) => (Icon::Ready, token::ERROR, "Encoder unavailable"),
        };
        let brand = row![icons::logo(), text("PocketShift").font(SEMIBOLD).size(16)]
            .spacing(12)
            .align_y(Alignment::Center);
        let status = row![
            icon(status_icon, 16.0, status_color),
            text(status_text).size(12).color(token::TEXT_SECONDARY)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let guide = button(
            container(
                row![
                    text("Transfer guide").size(14),
                    icon(Icon::Book, 16.0, token::TEXT_PRIMARY)
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .center_y(Fill),
        )
        .padding(Padding::from([0, 24]))
        .height(47.0)
        .style(theme::header_action)
        .on_press(Message::Guide(true));
        let bar = row![
            brand,
            Space::new().width(Fill),
            status,
            Space::new().width(24.0),
            container(Space::new())
                .width(1.0)
                .height(47.0)
                .style(theme::rule),
            container(guide).align_y(Alignment::Center),
        ]
        .align_y(Alignment::Center)
        .height(47.0);
        column![
            container(
                container(bar)
                    .max_width(1120 + 32)
                    .padding(Padding::from([0, 16]))
            )
            .center_x(Fill)
            .style(theme::header),
            container(Space::new())
                .width(Fill)
                .height(1.0)
                .style(theme::rule),
        ]
        .into()
    }

    fn hero(&self) -> Element<'_, Message> {
        let intro = column![
            text("PSP media converter")
                .font(LIGHT)
                .size(52)
                .line_height(1.18),
            text("Convert video and audio for your PlayStation Portable.")
                .size(16)
                .color(token::TEXT_SECONDARY),
        ]
        .spacing(12);
        let console = container(
            icons::console()
                .width(Fill)
                .height(Fill)
                .rotation(iced::Rotation::Floating(Radians(-6f32.to_radians()))),
        )
        .width(340.0)
        .height(Fill)
        .padding(Padding {
            right: 36.0,
            ..Padding::ZERO
        });
        let content = row![intro, Space::new().width(Fill), console]
            .align_y(Alignment::Center)
            .height(Fill);
        container(stack![
            canvas(&self.waves).width(Fill).height(Fill),
            content,
        ])
        // Carbon's compact rule for short viewports.
        .height(if self.height < 960.0 { 184.0 } else { 224.0 })
        .width(Fill)
        .into()
    }

    fn panels(&self) -> Element<'_, Message> {
        row![
            container(self.queue_panel()).width(Length::FillPortion(162)),
            container(self.settings_panel()).width(Length::FillPortion(100)),
        ]
        .spacing(16)
        .height(Fill)
        .into()
    }

    fn heading<'a>(
        glyph: Icon,
        title: &'a str,
        extra: Option<Element<'a, Message>>,
        action: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let mut title_row = row![
            icon(glyph, 20.0, token::TEXT_SECONDARY),
            text(title).font(SEMIBOLD).size(18)
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if let Some(extra) = extra {
            title_row = title_row.push(extra);
        }
        column![
            container(row![title_row, Space::new().width(Fill), action].align_y(Alignment::Center))
                .padding(Padding {
                    left: 24.0,
                    right: 8.0,
                    ..Padding::ZERO
                })
                .height(64.0)
                .align_y(Alignment::Center),
            container(Space::new())
                .width(Fill)
                .height(1.0)
                .style(theme::rule),
        ]
        .into()
    }

    fn small_button<'a>(
        label: &'a str,
        glyph: Icon,
        message: Option<Message>,
        link: bool,
    ) -> Element<'a, Message> {
        let color = match (message.is_some(), link) {
            (false, _) => token::TEXT_DISABLED,
            (true, true) => token::LINK,
            (true, false) => token::TEXT_PRIMARY,
        };
        let style = if link {
            theme::ghost_link
        } else {
            theme::ghost
        };
        button(
            row![text(label).size(14), icon(glyph, 16.0, color)]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding(Padding::from([7, 16]))
        .style(style)
        .on_press_maybe(message)
        .into()
    }

    fn queue_panel(&self) -> Element<'_, Message> {
        let idle = self.running.is_none();
        let count = container(text(self.queue.len().to_string()).size(12))
            .padding(Padding::from([2, 8]))
            .style(theme::tag);
        let clear = Self::small_button(
            "Clear all",
            Icon::Trash,
            (idle && !self.queue.is_empty()).then_some(Message::ClearAll),
            false,
        );
        let body: Element<'_, Message> = if self.queue.is_empty() {
            self.drop_zone()
        } else {
            self.queue_list()
        };
        let panel = container(column![
            Self::heading(Icon::List, "File queue", Some(count.into()), clear),
            body
        ])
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
        let content = column![
            icons::files_art(),
            Space::new().height(24.0),
            text("Drop your files here").size(24),
            Space::new().height(8.0),
            text("Add video or audio, including MKV, WebM and FLAC, or whole folders")
                .size(14)
                .color(token::TEXT_SECONDARY),
            Space::new().height(24.0),
            row![
                button(
                    row![
                        text("Browse files").size(14),
                        Space::new().width(32.0),
                        icon(Icon::Plus, 16.0, token::TEXT_PRIMARY)
                    ]
                    .align_y(Alignment::Center)
                )
                .padding(Padding::from([15, 16]))
                .style(theme::primary)
                .on_press(Message::BrowseFiles),
                button(
                    row![
                        text("Add folder").size(14),
                        Space::new().width(32.0),
                        icon(Icon::Folder, 16.0, token::TEXT_PRIMARY)
                    ]
                    .align_y(Alignment::Center)
                )
                .padding(Padding::from([14, 16]))
                .style(theme::tertiary)
                .on_press(Message::BrowseFolder),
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
        .padding(24)
        .height(Fill)
        .into()
    }

    fn queue_list(&self) -> Element<'_, Message> {
        let idle = self.running.is_none();
        let rows = self.queue.iter().map(|item| {
            let audio = item.is_audio(self.mode);
            let thumb = container(icon(
                if audio { Icon::Audio } else { Icon::Video },
                20.0,
                if audio { token::MUSIC } else { token::LINK },
            ))
            .width(40.0)
            .height(40.0)
            .center_x(40.0)
            .center_y(40.0)
            .style(theme::thumb);
            let (status, color) = match &item.state {
                ItemState::Queued => (
                    format!("{} · Queued", bytes(item.size)),
                    token::TEXT_SECONDARY,
                ),
                ItemState::Active => (
                    if item.progress > 0.0 {
                        format!("Converting · {:.0}%", item.progress * 100.0)
                    } else {
                        "Reading tracks…".into()
                    },
                    token::TEXT_SECONDARY,
                ),
                ItemState::Done { summary, .. } => (summary.clone(), token::SUCCESS),
                ItemState::Failed(error) => (error.clone(), token::TEXT_ERROR),
            };
            let mut info = column![
                text(shorten(&item.name, 64))
                    .font(SEMIBOLD)
                    .size(14)
                    .wrapping(text::Wrapping::None),
                text(status).size(12).color(color),
            ]
            .spacing(4)
            .width(Fill);
            if item.state == ItemState::Active {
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
            let mut line = row![thumb, info].spacing(12).align_y(Alignment::Center);
            if matches!(item.state, ItemState::Done { .. }) {
                line = line.push(
                    button(icon(Icon::Folder, 16.0, token::TEXT_PRIMARY))
                        .padding(12)
                        .style(theme::icon_button(false))
                        .on_press(Message::Reveal(item.id)),
                );
            }
            line = line.push(
                button(icon(
                    Icon::Close,
                    16.0,
                    if idle {
                        token::TEXT_PRIMARY
                    } else {
                        token::TEXT_DISABLED
                    },
                ))
                .padding(12)
                .style(theme::icon_button(true))
                .on_press_maybe(idle.then_some(Message::Remove(item.id))),
            );
            column![
                container(line).padding(Padding::from([16, 0])),
                container(Space::new())
                    .width(Fill)
                    .height(1.0)
                    .style(theme::rule),
            ]
            .into()
        });
        let list = scrollable(column(rows).padding(Padding {
            right: 8.0,
            ..Padding::ZERO
        }))
        .style(theme::scroll)
        .height(Fill);

        let total: u64 = self.queue.iter().map(|i| i.size).sum();
        let done = self
            .queue
            .iter()
            .filter(|i| matches!(i.state, ItemState::Done { .. }))
            .count();
        let failed = self
            .queue
            .iter()
            .filter(|i| matches!(i.state, ItemState::Failed(_)))
            .count();
        let plural = if self.queue.len() == 1 {
            "file"
        } else {
            "files"
        };
        let mut progress = format!("{done} of {} converted", self.queue.len());
        if failed > 0 {
            progress.push_str(&format!(" · {failed} failed"));
        }
        let add = |label, glyph, message| {
            button(
                row![
                    text(label).size(14),
                    Space::new().width(32.0),
                    icon(
                        glyph,
                        16.0,
                        if idle {
                            token::TEXT_PRIMARY
                        } else {
                            token::TEXT_DISABLED
                        }
                    )
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding::from([10, 16]))
            .style(theme::tertiary)
            .on_press_maybe(idle.then_some(message))
        };
        column![
            list,
            Space::new().height(16.0),
            row![
                add("Add files", Icon::Plus, Message::BrowseFiles),
                add("Add folder", Icon::Folder, Message::BrowseFolder)
            ]
            .spacing(16),
            Space::new().height(16.0),
            row![
                text(format!("{} {plural} · {}", self.queue.len(), bytes(total)))
                    .size(12)
                    .color(token::TEXT_SECONDARY),
                Space::new().width(Fill),
                text(progress).size(12).color(token::TEXT_SECONDARY),
            ],
        ]
        .padding(Padding {
            top: 0.0,
            right: 24.0,
            bottom: 24.0,
            left: 24.0,
        })
        .into()
    }

    fn field<'a>(label: &'a str, input: Element<'a, Message>) -> Element<'a, Message> {
        column![
            text(label).size(12).color(token::TEXT_SECONDARY),
            Space::new().height(8.0),
            input,
            container(Space::new())
                .width(Fill)
                .height(1.0)
                .style(|_: &iced::Theme| {
                    container::Style {
                        background: Some(token::BORDER_STRONG.into()),
                        ..container::Style::default()
                    }
                }),
        ]
        .into()
    }

    fn select<'a, T>(
        options: Vec<T>,
        selected: T,
        on_select: impl Fn(T) -> Message + 'a,
        enabled: bool,
    ) -> Element<'a, Message>
    where
        T: fmt::Display + Clone + PartialEq + 'a,
    {
        let list = pick_list(options, Some(selected), on_select)
            .width(Fill)
            .padding(Padding::from([11, 16]))
            .text_size(14)
            .style(theme::select)
            .menu_style(theme::select_menu);
        if enabled {
            list.into()
        } else {
            // Iced pick lists can't be disabled; block input while converting.
            container(opaque(list)).into()
        }
    }

    fn settings_panel(&self) -> Element<'_, Message> {
        let idle = self.running.is_none();
        let reset = Self::small_button("Reset", Icon::Reset, idle.then_some(Message::Reset), true);

        let segment = |mode: Mode, glyph: Icon, label: &'static str| {
            let selected = self.mode == mode;
            let color = if selected {
                token::TEXT_INVERSE
            } else if idle {
                token::TEXT_SECONDARY
            } else {
                token::TEXT_DISABLED
            };
            button(
                container(
                    row![icon(glyph, 16.0, color), text(label).size(14)]
                        .spacing(8)
                        .align_y(Alignment::Center),
                )
                .center(Fill),
            )
            .width(Fill)
            .height(38.0)
            .padding(Padding::from([0, 16]))
            .style(theme::switch(selected))
            .on_press_maybe(idle.then_some(Message::SetMode(mode)))
        };
        let modes = column![
            text("Output type").size(12).color(token::TEXT_SECONDARY),
            Space::new().height(8.0),
            container(row![
                segment(Mode::Auto, Icon::Auto, "Auto"),
                segment(Mode::Video, Icon::Video, "Video"),
                segment(Mode::Audio, Icon::Audio, "Audio"),
            ])
            .padding(1)
            .style(theme::switcher(idle)),
        ];

        let mut qualities = vec![
            Quality::Best,
            Quality::High,
            Quality::Balanced,
            Quality::Compact,
        ];
        if self.mode == Mode::Audio {
            qualities.push(Quality::Pcm);
        }
        let quality = Self::field(
            "Quality preset",
            Self::select(
                qualities.into_iter().map(QualityChoice).collect(),
                QualityChoice(self.quality),
                |c: QualityChoice| Message::SetQuality(QualityChoiceMsg(c.0)),
                idle,
            ),
        );
        let mut controls = column![modes, quality].spacing(24);
        if self.mode == Mode::Video {
            controls = controls.push(Self::field(
                "Video framing",
                Self::select(
                    vec![FramingChoice(Framing::Fit), FramingChoice(Framing::Fill)],
                    FramingChoice(self.framing),
                    |c: FramingChoice| Message::SetFraming(FramingChoiceMsg(c.0)),
                    idle,
                ),
            ));
        }
        if self.mode != Mode::Audio {
            controls = controls.push(Self::field(
                "Subtitles",
                Self::select(
                    vec![
                        SubtitleChoice(SubtitleMode::Auto),
                        SubtitleChoice(SubtitleMode::Off),
                    ],
                    SubtitleChoice(self.subtitles),
                    |c: SubtitleChoice| Message::SetSubtitles(SubtitleChoiceMsg(c.0)),
                    idle,
                ),
            ));
        }

        let mut targets: Vec<Target> = self.psps.iter().cloned().map(Target::Psp).collect();
        targets.push(Target::Folder(self.folder.clone()));
        let destination = column![
            text("Save to").size(12).color(token::TEXT_SECONDARY),
            Space::new().height(8.0),
            row![
                column![
                    Self::select(
                        targets,
                        self.target.clone(),
                        |t: Target| Message::SetTarget(TargetMsg(t)),
                        idle,
                    ),
                    container(Space::new())
                        .width(Fill)
                        .height(1.0)
                        .style(|_: &iced::Theme| {
                            container::Style {
                                background: Some(token::BORDER_STRONG.into()),
                                ..container::Style::default()
                            }
                        }),
                ]
                .width(Fill),
                button(icon(
                    Icon::Folder,
                    16.0,
                    if idle {
                        token::TEXT_PRIMARY
                    } else {
                        token::TEXT_DISABLED
                    }
                ))
                .padding(12)
                .style(theme::ghost)
                .on_press_maybe(idle.then_some(Message::ChooseFolder)),
            ]
            .align_y(Alignment::Start),
        ];
        controls = controls.push(destination);

        // Output summary, as in the web version.
        let preset = profile::preset(self.quality);
        let best = self.quality == Quality::Best;
        let aac = if best { 192 } else { 128 };
        let rate = if best {
            format!("Up to {} Mbps", preset.ceiling / 1000)
        } else {
            format!("{} kbps target", thousands(preset.video))
        };
        let audio_spec = match (self.mode, self.quality) {
            (Mode::Video, _) => format!("AAC-LC · {aac} kbps · Stereo"),
            (_, Quality::Pcm) => "WAV · 44.1 kHz · 16-bit".into(),
            (_, Quality::Best) => "Copy or 320 kbps MP3".into(),
            _ => format!("MP3 · {} kbps · Stereo", preset.mp3),
        };
        let hint = match (self.mode, self.quality) {
            (Mode::Audio, Quality::Pcm) => {
                "Uncompressed stereo uses about 635 MB per hour.".to_owned()
            }
            (Mode::Audio, Quality::Best) => {
                "Keeps compatible MP3 and AAC audio without re-encoding.".to_owned()
            }
            (Mode::Audio, _) => "Extracts or converts audio to 44.1 kHz stereo.".to_owned(),
            _ => format!("{rate} video with {aac} kbps AAC-LC audio, plus a .THM thumbnail."),
        };
        let detail = |glyph, label: &'static str, value: String| {
            column![
                container(Space::new())
                    .width(Fill)
                    .height(1.0)
                    .style(theme::rule),
                container(
                    row![
                        icon(glyph, 16.0, token::TEXT_SECONDARY),
                        text(label).size(14).color(token::TEXT_SECONDARY),
                        Space::new().width(Fill),
                        text(value).size(14),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                )
                .height(44.0)
                .align_y(Alignment::Center),
            ]
        };
        let mut details = column![];
        if self.mode != Mode::Audio {
            details = details.push(detail(
                Icon::Video,
                "Video",
                "MP4 · H.264 · 480 × 272".into(),
            ));
        }
        details = details.push(detail(Icon::Audio, "Audio", audio_spec));
        controls = controls
            .push(column![details, text(hint).size(12).color(token::TEXT_SECONDARY)].spacing(8));
        if let Some(notice) = &self.notice {
            controls = controls.push(text(notice.as_str()).size(12).color(token::TEXT_SECONDARY));
        }
        if let EngineState::Offline(error) = &self.engine {
            controls = controls.push(
                container(text(format!("FFmpeg is unavailable. {error}")).size(12))
                    .padding(Padding::from([12, 16]))
                    .width(Fill)
                    .style(theme::error_banner),
            );
        }

        // Actions.
        let ready = matches!(self.engine, EngineState::Ready(_));
        let done = self
            .queue
            .iter()
            .filter(|i| matches!(i.state, ItemState::Done { .. }))
            .count();
        let complete = !self.queue.is_empty() && done == self.queue.len();
        let changed = complete && self.queue.iter().any(|i| i.made_with != self.current());
        let failed = self
            .queue
            .iter()
            .any(|i| matches!(i.state, ItemState::Failed(_)));
        let fresh = self.queue.iter().any(|i| i.state == ItemState::Queued);
        let (label, glyph, style): (
            &str,
            Icon,
            fn(&iced::Theme, button::Status) -> button::Style,
        ) = if !idle {
            ("Stop conversion", Icon::Stop, theme::danger)
        } else if changed {
            ("Convert with new settings", Icon::Play, theme::primary)
        } else if failed && !fresh {
            ("Retry failed files", Icon::Play, theme::primary)
        } else {
            ("Start conversion", Icon::Play, theme::primary)
        };
        let can_start = ready && !self.queue.is_empty() && (!complete || changed);
        let start_enabled = !idle || can_start;
        let big = |label: &'static str, glyph, style, message: Option<Message>| {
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
            .padding(Padding::from([0, 24]))
            .style(style)
            .on_press_maybe(message)
        };
        let mut actions = row![];
        if !(complete && !changed && idle) {
            actions = actions.push(big(
                label,
                glyph,
                style,
                start_enabled.then_some(Message::StartOrStop),
            ));
        }
        if done > 0 && idle {
            let where_to = if matches!(self.target, Target::Psp(_)) {
                "Open PSP storage"
            } else {
                "Open folder"
            };
            actions = actions.push(big(
                where_to,
                Icon::Folder,
                if complete && !changed {
                    theme::primary
                } else {
                    theme::secondary
                },
                Some(Message::OpenDestination),
            ));
        }

        container(column![
            Self::heading(Icon::Sliders, "Output settings", None, reset),
            scrollable(container(controls).padding(24))
                .style(theme::scroll)
                .spacing(2)
                .height(Fill),
            actions,
        ])
        .style(theme::tile)
        .height(Fill)
        .into()
    }

    fn footer(&self) -> Element<'_, Message> {
        let privacy = match &self.engine {
            EngineState::Offline(_) => {
                "Encoder unavailable. Reinstall PocketShift or add FFmpeg to PATH."
            }
            _ => "Files are processed locally on this computer.",
        };
        container(
            row![
                row![
                    icon(Icon::Lock, 16.0, token::TEXT_HELPER),
                    text(privacy).size(12).color(token::TEXT_HELPER)
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                Space::new().width(Fill),
                row![
                    icon(Icon::Disk, 16.0, token::TEXT_HELPER),
                    text("PSP firmware 6.61").size(12).color(token::TEXT_HELPER)
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .align_y(Alignment::Center),
        )
        .padding(Padding {
            top: 16.0,
            bottom: 32.0,
            ..Padding::ZERO
        })
        .into()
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
        let dialog = container(
            column![
                container(
                    row![
                        text("Transfer guide").size(24),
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
                    step(1, "Choose where to save", "Pick a connected PSP under Save to and PocketShift writes straight to its Memory Stick or system storage. Otherwise pick a folder on this computer."),
                    step(2, "Connect your PSP", "Use a USB data cable and choose Settings → USB Connection, or put the Memory Stick in a card reader."),
                    step(3, "Copy folders saved on the computer", "Merge the VIDEO and MUSIC folders into the top level of the drive. Keep each video's same-named .THM thumbnail beside it, and keep existing files."),
                    step(4, "Eject and play", "Safely eject the drive. Open Video or Music on your PSP and select Memory Stick or System Storage."),
                ]
                .spacing(16)
                .padding(Padding::from([24, 32])),
                container(
                    row![
                        container(Space::new()).width(3.0).height(Fill).style(theme::note_bar),
                        container(
                            text("Designed for PSP system software 6.61. Each output stays under 4 GiB. Keep videos shorter than 6 hours 30 minutes.")
                                .size(14)
                        )
                        .padding(Padding::from([16, 24])),
                    ]
                    .height(Length::Shrink)
                )
                .style(theme::note),
            ],
        )
        .width(500.0)
        .style(theme::dialog);
        opaque(
            mouse_area(center(opaque(dialog)).style(theme::backdrop))
                .on_press(Message::Guide(false)),
        )
    }
}

/// Writes a window capture as PNG (development aid for documentation and
/// visual checks).
fn save_png(path: &Path, shot: &window::Screenshot) {
    let Ok(file) = std::fs::File::create(path) else {
        return;
    };
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        shot.size.width,
        shot.size.height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if let Ok(mut writer) = encoder.write_header() {
        let _ = writer.write_image_data(&shot.rgba);
    }
}

/// Decimal units, as Carbon's file uploader shows them.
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

fn thousands(value: i64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Shortens long names in the middle, keeping the extension visible.
fn shorten(name: &str, max: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max {
        return name.to_owned();
    }
    let tail = max / 3;
    let head = max - tail - 1;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_and_names() {
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500_000), "1.5 MB");
        assert_eq!(thousands(1400), "1,400");
        assert_eq!(thousands(384), "384");
        let long = format!("{}.mkv", "a".repeat(100));
        let short = shorten(&long, 30);
        assert_eq!(short.chars().count(), 30);
        assert!(short.ends_with(".mkv"));
    }
}
