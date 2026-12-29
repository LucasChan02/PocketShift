//! Application state and behaviour. The widgets are in `view.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::window;
use iced::{Event, Subscription, Task, keyboard};
use pocketshift_core::caps::Capabilities;
use pocketshift_core::convert::Destination;
use pocketshift_core::encode::{CancelToken, Engine};
use pocketshift_core::plan::{
    Framing, Mode, Quality, Settings, SubtitleFont, SubtitleMode, SubtitleSize,
};
use pocketshift_core::series;
use pocketshift_core::tracks::SubtitleChoice;

use crate::prefs::Prefs;
use crate::queue::{FileInfo, Item, Made, Pick, Queue, Spread, State};
use crate::system;
use crate::worker::{self, Job, Psp};

pub enum EngineState {
    Checking,
    Ready(Engine),
    Offline(String),
}

/// Where results are written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Psp(Psp),
    Folder(PathBuf),
}

impl Target {
    pub fn root(&self) -> &Path {
        match self {
            Self::Psp(psp) => &psp.root,
            Self::Folder(folder) => folder,
        }
    }
}

/// A short message above the main button, with an optional action.
#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub action: Option<(&'static str, Box<Message>)>,
}

impl Notice {
    fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            action: None,
        }
    }

    fn with(mut self, label: &'static str, message: Message) -> Self {
        self.action = Some((label, Box::new(message)));
        self
    }
}

/// A batch in progress.
pub struct Run {
    pub mode: Mode,
    cancel: CancelToken,
    /// The rows in the batch, with what each was asked to become.
    pub rows: HashMap<u64, Made>,
}

/// What the subtitle list of a row offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubtitleValue {
    Choice(SubtitleChoice),
    Browse,
}

pub struct App {
    pub engine: EngineState,
    /// The queue on screen.
    pub mode: Mode,
    pub video: Queue,
    pub audio: Queue,
    next_id: u64,
    pub video_quality: Quality,
    pub framing: Framing,
    pub subtitles: SubtitleMode,
    pub subtitle_size: SubtitleSize,
    pub subtitle_font: SubtitleFont,
    pub audio_quality: Quality,
    pub folder: PathBuf,
    pub target: Target,
    /// The person picked the destination, so a new PSP must not replace it.
    target_chosen: bool,
    pub psps: Vec<Psp>,
    pub running: Option<Run>,
    /// The window closes when the running conversion has stopped.
    closing: bool,
    pub dragging: bool,
    pub guide: bool,
    pub notice: Option<Notice>,
    /// Audio files refused by the video queue.
    refused: Vec<PathBuf>,
    /// Subtitle files added before their videos were read.
    waiting_subtitles: Vec<PathBuf>,
    /// Files dropped a moment ago. The window reports them one at a time.
    dropped: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum Message {
    EngineChecked(Result<Engine, String>),
    DevicesFound(Vec<Psp>),
    PollDevices,
    BrowseFiles,
    BrowseFolder,
    Picked(Vec<PathBuf>),
    Added(Mode, Vec<PathBuf>),
    Probed(Mode, u64, Result<FileInfo, String>),
    FileHovered,
    FileDropped(PathBuf),
    /// No more files are coming from this drop.
    DropEnded,
    HoverLeft,
    Remove(u64),
    ClearAll,
    Reveal(u64),
    OpenDestination,
    SetMode(Mode),
    SetQuality(Quality),
    SetFraming(Framing),
    SetSubtitles(SubtitleMode),
    SetSubtitleSize(SubtitleSize),
    SetSubtitleFont(SubtitleFont),
    SetTarget(Target),
    ChooseFolder,
    FolderChosen(Option<PathBuf>),
    Reset,
    PickSubtitle(u64, SubtitleValue),
    SubtitleFileChosen(u64, Option<PathBuf>),
    PickAudio(u64, u32),
    ApplyToSeries(u64, Pick),
    CopyToAudio(u64),
    AddRefusedToAudio,
    StartOrStop,
    Worker(worker::Event),
    Guide(bool),
    CloseRequested,
    /// Development aid: a capture of the window to save (see `main.rs`).
    Screenshot(window::Screenshot),
}

fn episodes(count: usize) -> String {
    match count {
        1 => "1 episode".into(),
        n => format!("{n} episodes"),
    }
}

impl App {
    /// The state at launch, before anything is loaded.
    fn with_prefs(prefs: Prefs) -> Self {
        let quality = |text: &str| text.parse::<Quality>().unwrap_or_default();
        let mut app = Self {
            engine: EngineState::Checking,
            mode: prefs.mode.parse().unwrap_or_default(),
            video: Queue::default(),
            audio: Queue::default(),
            next_id: 1,
            video_quality: quality(&prefs.video_quality),
            framing: prefs.framing.parse().unwrap_or_default(),
            subtitles: prefs.subtitles.parse().unwrap_or_default(),
            subtitle_size: prefs.subtitle_size.parse().unwrap_or_default(),
            subtitle_font: prefs.subtitle_font.parse().unwrap_or_default(),
            audio_quality: quality(&prefs.audio_quality),
            target: Target::Folder(prefs.folder.clone()),
            target_chosen: false,
            folder: prefs.folder,
            psps: Vec::new(),
            running: None,
            closing: false,
            dragging: false,
            guide: std::env::var_os("POCKETSHIFT_OPEN_GUIDE").is_some(),
            notice: None,
            refused: Vec::new(),
            waiting_subtitles: Vec::new(),
            dropped: Vec::new(),
        };
        if app.video_quality == Quality::Pcm {
            app.video_quality = Quality::Best;
        }
        app
    }

    pub fn new() -> (Self, Task<Message>) {
        let app = Self::with_prefs(Prefs::load());
        let mut tasks = vec![
            Task::perform(worker::start_engine(), Message::EngineChecked),
            Task::perform(worker::find_psps(), Message::DevicesFound),
        ];
        // Files given on the command line ("Open with", or dropped on the
        // executable) start in the queue on screen.
        let opened: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        if !opened.is_empty() {
            tasks.push(app.expand(opened));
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
        let events = iced::event::listen_with(|event, _status, _window| match event {
            Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered),
            Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
            Event::Window(window::Event::FilesHoveredLeft) => Some(Message::HoverLeft),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => Some(Message::Guide(false)),
            _ => None,
        });
        Subscription::batch([
            events,
            window::close_requests().map(|_| Message::CloseRequested),
        ])
    }

    pub fn queue(&self, mode: Mode) -> &Queue {
        match mode {
            Mode::Video => &self.video,
            Mode::Audio => &self.audio,
        }
    }

    fn queue_mut(&mut self, mode: Mode) -> &mut Queue {
        match mode {
            Mode::Video => &mut self.video,
            Mode::Audio => &mut self.audio,
        }
    }

    pub fn caps(&self) -> Capabilities {
        match &self.engine {
            EngineState::Ready(engine) => engine.context.caps,
            _ => Capabilities::default(),
        }
    }

    pub fn quality(&self, mode: Mode) -> Quality {
        match mode {
            Mode::Video => self.video_quality,
            Mode::Audio => self.audio_quality,
        }
    }

    /// The settings of one queue. Each queue keeps its own.
    fn settings(&self, mode: Mode) -> Result<Settings, String> {
        let (framing, subtitles) = match mode {
            Mode::Video => (self.framing, self.subtitles),
            Mode::Audio => (Framing::Fit, SubtitleMode::Off),
        };
        let settings = Settings::new(mode, self.quality(mode), framing, subtitles)
            .map_err(|e| e.to_string())?;
        Ok(match mode {
            Mode::Video => settings.with_subtitle_style(self.subtitle_size, self.subtitle_font),
            Mode::Audio => settings,
        })
    }

    /// What converting `item` now would ask for.
    pub fn made(&self, mode: Mode, item: &Item) -> Option<Made> {
        Some(Made {
            settings: self.settings(mode).ok()?,
            root: self.target.root().to_path_buf(),
            choices: item.choices(mode, self.subtitles, &self.caps()),
        })
    }

    /// The rows the main button converts: those not done yet, or, when all are
    /// done, those whose settings changed since.
    pub fn pending(&self, mode: Mode) -> Vec<&Item> {
        let items = &self.queue(mode).items;
        let all_done = items.iter().all(Item::is_done);
        items
            .iter()
            .filter(|item| match &item.state {
                State::Done { made, .. } => {
                    all_done && self.made(mode, item).is_some_and(|now| now != *made)
                }
                State::Reading => false,
                _ => true,
            })
            .collect()
    }

    fn save_prefs(&self) {
        Prefs {
            mode: self.mode.as_str().into(),
            video_quality: self.video_quality.as_str().into(),
            framing: self.framing.as_str().into(),
            subtitles: self.subtitles.as_str().into(),
            subtitle_size: self.subtitle_size.as_str().into(),
            subtitle_font: self.subtitle_font.as_str().into(),
            audio_quality: self.audio_quality.as_str().into(),
            folder: self.folder.clone(),
        }
        .save();
    }

    /// Expands folders off the UI thread, then adds to the queue on screen.
    fn expand(&self, paths: Vec<PathBuf>) -> Task<Message> {
        let mode = self.mode;
        Task::perform(
            worker::expand(paths, self.target.root().to_path_buf()),
            move |paths| Message::Added(mode, paths),
        )
    }

    fn add(&mut self, mode: Mode, paths: Vec<PathBuf>) -> Task<Message> {
        let (subtitles, media): (Vec<_>, Vec<_>) = paths
            .into_iter()
            .partition(|path| series::is_subtitle_file(path));
        let mut added = Vec::new();
        for path in media {
            if self.queue(mode).contains(&path) {
                continue;
            }
            let mut item = Item::new(self.next_id, path);
            if let EngineState::Offline(_) = self.engine {
                item.state = State::Failed("FFmpeg is not available.".into());
            } else {
                added.push((item.id, item.path.clone()));
            }
            self.queue_mut(mode).items.push(item);
            self.next_id += 1;
        }
        if mode == Mode::Video {
            self.waiting_subtitles.extend(subtitles);
        } else if !subtitles.is_empty() {
            self.notice = Some(Notice::new("Subtitle files apply to the Video queue only."));
        }
        self.place_subtitles();
        match &self.engine {
            // Rows added before the check ends are read when it does.
            EngineState::Ready(engine) if !added.is_empty() => {
                Task::run(worker::probe(engine.clone(), added), move |(id, info)| {
                    Message::Probed(mode, id, info)
                })
            }
            _ => Task::none(),
        }
    }

    /// Gives each waiting subtitle file to the video it is named for.
    fn place_subtitles(&mut self) {
        let reading = self
            .video
            .items
            .iter()
            .any(|item| item.state == State::Reading);
        if reading || self.waiting_subtitles.is_empty() {
            return;
        }
        let videos: Vec<PathBuf> = self
            .video
            .items
            .iter()
            .filter(|item| item.info.is_some())
            .map(|item| item.path.clone())
            .collect();
        for file in std::mem::take(&mut self.waiting_subtitles) {
            let anchor = series::anchor_for(&file, &videos)
                .and_then(|path| self.video.items.iter().find(|item| &item.path == path))
                .map(|item| item.id);
            match anchor {
                Some(id) => self.pick(id, Pick::Subtitle(SubtitleChoice::File(file))),
                None => {
                    self.notice = Some(Notice::new(
                        "Add the video first. Then add its subtitle file.",
                    ));
                }
            }
        }
    }

    fn probed(&mut self, mode: Mode, id: u64, result: Result<FileInfo, String>) {
        match result {
            Err(error) => {
                if let Some(item) = self.queue_mut(mode).get_mut(id) {
                    item.state = State::Failed(error);
                }
            }
            Ok(info) if mode == Mode::Video && info.tracks.video_size.is_none() => {
                // One way only: video files can give audio, not the reverse.
                if let Some(index) = self.video.items.iter().position(|item| item.id == id) {
                    self.refused.push(self.video.items.remove(index).path);
                    let count = self.refused.len();
                    let text = if count == 1 {
                        "1 file has no video. It is not in the Video queue.".to_owned()
                    } else {
                        format!("{count} files have no video. They are not in the Video queue.")
                    };
                    self.notice =
                        Some(Notice::new(text).with("Add to Audio", Message::AddRefusedToAudio));
                }
            }
            Ok(info) if info.tracks.audio.is_empty() && mode == Mode::Audio => {
                if let Some(item) = self.audio.get_mut(id) {
                    item.info = Some(info);
                    item.state = State::Failed("This file has no audio track.".into());
                }
            }
            Ok(info) => self.queue_mut(mode).read(id, info),
        }
        self.place_subtitles();
    }

    fn pick(&mut self, id: u64, pick: Pick) {
        let mode = self.mode_of(id);
        let spread = self.queue_mut(mode).pick(id, pick.clone());
        self.report(id, pick, &spread);
    }

    fn report(&mut self, id: u64, pick: Pick, spread: &Spread) {
        let missed = match spread.missed {
            0 => String::new(),
            n => format!(" No match for {}. Set those rows by hand.", episodes(n)),
        };
        self.notice = if spread.applied > 0 {
            Some(Notice::new(format!(
                "Also set for {}.{missed}",
                episodes(spread.applied)
            )))
        } else if spread.missed > 0 {
            Some(Notice::new(missed.trim_start().to_owned()))
        } else if spread.available > 0 {
            Some(
                Notice::new("Changed for this file only.")
                    .with("Apply to series", Message::ApplyToSeries(id, pick)),
            )
        } else {
            None
        };
    }

    fn mode_of(&self, id: u64) -> Mode {
        if self.audio.get(id).is_some() {
            Mode::Audio
        } else {
            Mode::Video
        }
    }

    /// Whether the running batch includes this row, so it can't change.
    pub fn locked(&self, id: u64) -> bool {
        self.running
            .as_ref()
            .is_some_and(|run| run.rows.contains_key(&id))
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EngineChecked(result) => match result {
                Ok(engine) => {
                    self.engine = EngineState::Ready(engine.clone());
                    let tasks = [Mode::Video, Mode::Audio].map(|mode| {
                        let waiting: Vec<(u64, PathBuf)> = self
                            .queue(mode)
                            .items
                            .iter()
                            .filter(|item| item.state == State::Reading)
                            .map(|item| (item.id, item.path.clone()))
                            .collect();
                        Task::run(worker::probe(engine.clone(), waiting), move |(id, info)| {
                            Message::Probed(mode, id, info)
                        })
                    });
                    return Task::batch(tasks);
                }
                Err(error) => {
                    for item in self.video.items.iter_mut().chain(&mut self.audio.items) {
                        item.state = State::Failed("FFmpeg is not available.".into());
                    }
                    self.engine = EngineState::Offline(error);
                }
            },
            Message::DevicesFound(found) => {
                let appeared = self.psps.is_empty() && found.len() == 1;
                if let Target::Psp(current) = &self.target {
                    match found.iter().find(|p| p.root == current.root) {
                        Some(updated) => self.target = Target::Psp(updated.clone()),
                        None if self.running.is_none() => {
                            self.target = Target::Folder(self.folder.clone());
                            self.target_chosen = false;
                            self.notice = Some(Notice::new(
                                "The PSP is disconnected. PocketShift now saves to the folder.",
                            ));
                        }
                        None => {}
                    }
                }
                // A newly connected PSP becomes the destination, unless the
                // person has already picked one.
                if appeared && self.running.is_none() && !self.target_chosen {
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
                let title = match self.mode {
                    Mode::Video => "Add video files",
                    Mode::Audio => "Add audio or video files",
                };
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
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
                            .set_title("Add folders")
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
            Message::Picked(paths) if !paths.is_empty() => {
                self.clear_notice();
                return self.expand(paths);
            }
            Message::Picked(_) => {}
            Message::Added(mode, paths) => return self.add(mode, paths),
            Message::Probed(mode, id, result) => self.probed(mode, id, result),
            Message::FileHovered => self.dragging = true,
            Message::HoverLeft => self.dragging = false,
            Message::FileDropped(path) => {
                self.dragging = false;
                // Take the whole drop as one batch, so that a subtitle file and
                // its video are seen together.
                self.dropped.push(path);
                if self.dropped.len() == 1 {
                    return Task::perform(
                        worker::blocking(|| std::thread::sleep(Duration::from_millis(200))),
                        |()| Message::DropEnded,
                    );
                }
            }
            Message::DropEnded => {
                let dropped = std::mem::take(&mut self.dropped);
                return self.expand(dropped);
            }
            Message::Remove(id) => {
                if !self.locked(id) {
                    let mode = self.mode;
                    self.queue_mut(mode).items.retain(|item| item.id != id);
                }
            }
            Message::ClearAll => {
                if self
                    .running
                    .as_ref()
                    .is_none_or(|run| run.mode != self.mode)
                {
                    let mode = self.mode;
                    self.queue_mut(mode).clear();
                    if mode == Mode::Video {
                        self.waiting_subtitles.clear();
                    }
                    self.clear_notice();
                }
            }
            Message::Reveal(id) => {
                if let Some(Item {
                    state: State::Done { result, .. },
                    ..
                }) = self.queue(self.mode).get(id)
                {
                    system::reveal(result);
                }
            }
            Message::OpenDestination => system::open_folder(self.target.root()),
            Message::SetMode(mode) => {
                self.mode = mode;
                self.save_prefs();
            }
            Message::SetQuality(quality) => {
                match self.mode {
                    Mode::Video => self.video_quality = quality,
                    Mode::Audio => self.audio_quality = quality,
                }
                self.save_prefs();
            }
            Message::SetFraming(framing) => {
                self.framing = framing;
                self.save_prefs();
            }
            Message::SetSubtitles(subtitles) => {
                self.subtitles = subtitles;
                self.save_prefs();
            }
            Message::SetSubtitleSize(size) => {
                self.subtitle_size = size;
                self.save_prefs();
            }
            Message::SetSubtitleFont(font) => {
                self.subtitle_font = font;
                self.save_prefs();
            }
            Message::SetTarget(target) => {
                self.target = target;
                self.target_chosen = true;
            }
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
                self.target_chosen = true;
                self.save_prefs();
            }
            Message::FolderChosen(None) => {}
            Message::Reset => {
                match self.mode {
                    Mode::Video => {
                        self.video_quality = Quality::Best;
                        self.framing = Framing::Fit;
                        self.subtitles = SubtitleMode::Default;
                        self.subtitle_size = SubtitleSize::default();
                        self.subtitle_font = SubtitleFont::default();
                    }
                    Mode::Audio => self.audio_quality = Quality::Best,
                }
                self.save_prefs();
            }
            Message::PickSubtitle(id, SubtitleValue::Choice(choice)) => {
                if !self.locked(id) {
                    self.pick(id, Pick::Subtitle(choice));
                }
            }
            Message::PickSubtitle(id, SubtitleValue::Browse) => {
                let folder = self
                    .video
                    .get(id)
                    .and_then(|item| item.path.parent().map(Path::to_path_buf))
                    .unwrap_or_default();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Select a subtitle file")
                            .add_filter("Subtitles", &profile_extensions())
                            .set_directory(folder)
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    move |file| Message::SubtitleFileChosen(id, file),
                );
            }
            Message::SubtitleFileChosen(id, Some(file)) => {
                if !self.locked(id) {
                    self.pick(id, Pick::Subtitle(SubtitleChoice::File(file)));
                }
            }
            Message::SubtitleFileChosen(_, None) => {}
            Message::PickAudio(id, stream) => {
                if !self.locked(id) {
                    self.pick(id, Pick::Audio(stream));
                }
            }
            Message::ApplyToSeries(id, pick) => {
                let mode = self.mode_of(id);
                if self.running.as_ref().is_none_or(|run| run.mode != mode) {
                    let spread = self.queue_mut(mode).apply_to_series(id, pick.clone());
                    self.report(id, pick, &spread);
                }
            }
            Message::CopyToAudio(id) => {
                if let Some(path) = self.video.get(id).map(|item| item.path.clone()) {
                    self.notice = Some(
                        Notice::new("Added to the Audio queue.")
                            .with("Show", Message::SetMode(Mode::Audio)),
                    );
                    return self.add(Mode::Audio, vec![path]);
                }
            }
            Message::AddRefusedToAudio => {
                let refused = std::mem::take(&mut self.refused);
                self.clear_notice();
                self.mode = Mode::Audio;
                self.save_prefs();
                return self.add(Mode::Audio, refused);
            }
            Message::StartOrStop => return self.start_or_stop(),
            Message::Worker(event) => return self.on_worker(event),
            Message::Guide(open) => self.guide = open,
            Message::CloseRequested => {
                // Stop FFmpeg and remove temporary files before the window goes.
                match &self.running {
                    Some(run) => {
                        run.cancel.cancel();
                        self.closing = true;
                        self.notice = Some(Notice::new(
                            "Stopping the conversion. Then the window closes.",
                        ));
                    }
                    None => return iced::exit(),
                }
            }
            Message::Screenshot(shot) => {
                if let Some(path) = std::env::var_os("POCKETSHIFT_SCREENSHOT") {
                    save_png(&PathBuf::from(path), &shot);
                }
                return iced::exit();
            }
        }
        Task::none()
    }

    fn clear_notice(&mut self) {
        self.notice = None;
        self.refused.clear();
    }

    fn start_or_stop(&mut self) -> Task<Message> {
        if let Some(run) = &self.running {
            run.cancel.cancel();
            return Task::none();
        }
        let EngineState::Ready(engine) = &self.engine else {
            return Task::none();
        };
        let engine = engine.clone();
        let mode = self.mode;
        let settings = match self.settings(mode) {
            Ok(settings) => settings,
            Err(error) => {
                self.notice = Some(Notice::new(error));
                return Task::none();
            }
        };
        if let Target::Psp(psp) = &self.target
            && !self.psps.iter().any(|p| p.root == psp.root)
        {
            self.notice = Some(Notice::new(
                "The PSP is disconnected. Connect it again, or select a folder.",
            ));
            return Task::none();
        }
        let batch: Vec<(Job, Made)> = self
            .pending(mode)
            .into_iter()
            .filter_map(|item| {
                let made = self.made(mode, item)?;
                let job = Job {
                    id: item.id,
                    path: item.path.clone(),
                    choices: made.choices.clone(),
                };
                Some((job, made))
            })
            .collect();
        if batch.is_empty() {
            return Task::none();
        }
        let mut jobs = Vec::new();
        let mut rows = HashMap::new();
        for (job, made) in batch {
            if let Some(item) = self.queue_mut(mode).get_mut(job.id) {
                item.state = State::Queued;
                item.progress = 0.0;
            }
            rows.insert(job.id, made);
            jobs.push(job);
        }
        let destination = Destination {
            root: self.target.root().to_path_buf(),
            // Encode on the computer, not the slow and wear-prone Memory Stick.
            stage_locally: matches!(self.target, Target::Psp(_)),
        };
        let cancel = CancelToken::new();
        self.queue_mut(mode).frozen = rows.keys().copied().collect();
        self.running = Some(Run {
            mode,
            cancel: cancel.clone(),
            rows,
        });
        self.clear_notice();
        Task::run(
            worker::run(engine, jobs, settings, destination, cancel),
            Message::Worker,
        )
    }

    fn on_worker(&mut self, event: worker::Event) -> Task<Message> {
        let Some(run) = &self.running else {
            return Task::none();
        };
        let mode = run.mode;
        match event {
            worker::Event::Started(id) => {
                if let Some(item) = self.queue_mut(mode).get_mut(id) {
                    item.state = State::Active;
                    item.progress = 0.0;
                }
            }
            worker::Event::Progress(id, fraction) => {
                if let Some(item) = self.queue_mut(mode).get_mut(id) {
                    item.progress = fraction;
                }
            }
            worker::Event::Done {
                id,
                path,
                folder,
                bytes,
                preserved,
                subtitled,
            } => {
                let made = run.rows.get(&id).cloned();
                if let (Some(item), Some(made)) = (self.queue_mut(mode).get_mut(id), made) {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let mut summary = String::from(if preserved {
                        "Copied without re-encoding · "
                    } else {
                        "Saved · "
                    });
                    if subtitled {
                        summary.push_str("with subtitles · ");
                    }
                    summary.push_str(&format!("{folder}/{name} · {}", crate::view::bytes(bytes)));
                    item.state = State::Done {
                        result: path,
                        summary,
                        made,
                    };
                }
            }
            worker::Event::Failed(id, error) => {
                if let Some(item) = self.queue_mut(mode).get_mut(id) {
                    item.state = State::Failed(error);
                }
            }
            worker::Event::Finished => {
                let Some(run) = self.running.take() else {
                    return Task::none();
                };
                if self.closing {
                    return iced::exit();
                }
                let queue = self.queue_mut(run.mode);
                queue.frozen.clear();
                for item in &mut queue.items {
                    if item.state == State::Active {
                        item.state = State::Queued;
                    }
                }
                let saved = queue
                    .items
                    .iter()
                    .filter(|item| item.is_done() && run.rows.contains_key(&item.id))
                    .count();
                let text = if run.cancel.is_cancelled() {
                    "Stopped. The finished files are kept.".to_owned()
                } else {
                    let mut text = format!("Saved {saved} of {} files.", run.rows.len());
                    if let Target::Psp(_) = self.target {
                        text.push_str(" Eject the PSP safely before you remove the cable.");
                    }
                    text
                };
                self.notice = Some(Notice::new(text));
            }
        }
        Task::none()
    }
}

fn profile_extensions() -> [&'static str; 4] {
    pocketshift_core::profile::SIDECAR_SUBTITLES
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

#[cfg(test)]
mod tests {
    //! The workflow rules, driven by messages. None of these saves settings.

    use super::*;
    use pocketshift_core::tracks::{AudioTrack, SubtitleTrack, Tracks};

    fn app() -> App {
        App::with_prefs(Prefs {
            folder: PathBuf::from("/out"),
            ..Prefs::default()
        })
    }

    fn info(video: bool) -> FileInfo {
        let track = |order: u32, language: &str| SubtitleTrack {
            stream: order + 2,
            order,
            language: Some(language.into()),
            title: None,
            codec: "ass".into(),
            forced: false,
            default: false,
            picture: false,
        };
        FileInfo {
            tracks: Tracks {
                duration: 60.0,
                video_size: video.then_some((1280, 720)),
                audio: vec![AudioTrack {
                    stream: 1,
                    language: None,
                    title: None,
                    codec: "aac".into(),
                    channels: 2,
                }],
                main_audio: Some(1),
                subtitles: vec![track(0, "eng"), track(1, "chi")],
            },
            external: Vec::new(),
        }
    }

    /// Adds files to a queue and reports what reading them found.
    fn add(app: &mut App, mode: Mode, files: &[(&str, bool)]) {
        let paths = files.iter().map(|(name, _)| PathBuf::from(name)).collect();
        let _ = app.update(Message::Added(mode, paths));
        for (name, video) in files {
            let item = app.queue(mode).items.iter().find(|i| i.name == *name);
            let id = item.expect("added").id;
            let _ = app.update(Message::Probed(mode, id, Ok(info(*video))));
        }
    }

    #[test]
    fn video_refuses_audio_files_and_audio_takes_both() {
        let mut app = app();
        add(
            &mut app,
            Mode::Video,
            &[("a.mkv", true), ("song.flac", false)],
        );
        assert_eq!(app.video.items.len(), 1);
        assert!(app.notice.as_ref().is_some_and(|n| n.action.is_some()));
        add(
            &mut app,
            Mode::Audio,
            &[("a.mkv", true), ("song.flac", false)],
        );
        assert_eq!(app.audio.items.len(), 2);
        assert!(app.audio.items.iter().all(|i| i.state == State::Queued));
    }

    #[test]
    fn each_queue_keeps_its_own_settings() {
        let mut app = app();
        app.video_quality = Quality::Compact;
        app.audio_quality = Quality::Pcm;
        app.framing = Framing::Fill;
        assert_eq!(
            app.settings(Mode::Video).unwrap().quality(),
            Quality::Compact
        );
        assert_eq!(app.settings(Mode::Video).unwrap().framing(), Framing::Fill);
        assert_eq!(app.settings(Mode::Audio).unwrap().quality(), Quality::Pcm);
        assert_eq!(
            app.settings(Mode::Video).unwrap().quality(),
            Quality::Compact
        );
    }

    #[test]
    fn a_subtitle_chosen_once_applies_to_the_series_until_changed_per_file() {
        let mut app = app();
        add(
            &mut app,
            Mode::Video,
            &[("Show - 01.mkv", true), ("Show - 02.mkv", true)],
        );
        let chinese = SubtitleValue::Choice(SubtitleChoice::Track(3));
        let _ = app.update(Message::PickSubtitle(1, chinese));
        assert_eq!(app.video.items[1].subtitle, Some(SubtitleChoice::Track(3)));
        assert!(
            app.notice
                .as_ref()
                .is_some_and(|n| n.text.contains("1 episode"))
        );

        let off = SubtitleValue::Choice(SubtitleChoice::Off);
        let _ = app.update(Message::PickSubtitle(2, off));
        assert_eq!(app.video.items[0].subtitle, Some(SubtitleChoice::Track(3)));
        let action = app.notice.as_ref().and_then(|n| n.action.clone()).unwrap();
        let _ = app.update(*action.1);
        assert_eq!(app.video.items[0].subtitle, Some(SubtitleChoice::Off));
    }

    #[test]
    fn a_choice_made_during_a_run_leaves_the_batch_alone() {
        let mut app = app();
        add(&mut app, Mode::Video, &[("Show - 01.mkv", true)]);
        app.video.frozen.insert(1);
        add(&mut app, Mode::Video, &[("Show - 02.mkv", true)]);
        let chinese = SubtitleValue::Choice(SubtitleChoice::Track(3));
        let _ = app.update(Message::PickSubtitle(2, chinese));
        assert_eq!(app.video.items[0].subtitle, None);
        assert_eq!(app.video.items[1].subtitle, Some(SubtitleChoice::Track(3)));
    }

    #[test]
    fn a_new_psp_is_selected_only_while_the_person_has_not_chosen() {
        let psp = Psp {
            root: PathBuf::from("/psp"),
            free: 1,
        };
        let mut fresh = app();
        let _ = fresh.update(Message::DevicesFound(vec![psp.clone()]));
        assert_eq!(fresh.target, Target::Psp(psp.clone()));

        let mut chosen = app();
        let folder = Target::Folder(PathBuf::from("/out"));
        let _ = chosen.update(Message::SetTarget(folder.clone()));
        let _ = chosen.update(Message::DevicesFound(vec![psp]));
        assert_eq!(chosen.target, folder);
    }

    #[test]
    fn finished_files_are_converted_again_only_after_a_change() {
        let mut app = app();
        add(&mut app, Mode::Audio, &[("song.flac", false)]);
        let made = app.made(Mode::Audio, &app.audio.items[0]).unwrap();
        app.audio.items[0].state = State::Done {
            result: PathBuf::from("/out/MUSIC/song.MP3"),
            summary: String::new(),
            made,
        };
        assert!(app.pending(Mode::Audio).is_empty());
        app.video_quality = Quality::Compact;
        assert!(
            app.pending(Mode::Audio).is_empty(),
            "video settings are separate"
        );
        app.audio_quality = Quality::Compact;
        assert_eq!(app.pending(Mode::Audio).len(), 1);
    }
}
