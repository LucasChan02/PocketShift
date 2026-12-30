//! Application state and behaviour. The widgets are in `view/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::font::Weight;
use iced::window;
use iced::{Event, Font, Subscription, Task, keyboard};
use portableshift_core::caps::Capabilities;
use portableshift_core::convert::Destination;
use portableshift_core::encode::{CancelToken, Engine};
use portableshift_core::plan::{
    Framing, Mode, Quality, Settings, SubtitleFont, SubtitleMode, SubtitleSize,
};
use portableshift_core::tracks::SubtitleChoice;
use portableshift_core::tuning::Tuning;
use portableshift_core::{Error, fonts, profile, series};

use crate::i18n::{Lang, Language};
use crate::prefs::Prefs;
use crate::queue::{Failure, FileInfo, Item, Made, Outcome, Pick, Queue, Spread, State};
use crate::system;
use crate::theme;
use crate::tune::Knob;
use crate::worker::{self, Encoder, Job, Psp};

pub enum EngineState {
    Checking,
    Ready(Encoder),
    Offline(Failure),
}

/// What fills the window below the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Queue,
    Settings,
}

/// A dialog over the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Guide,
    ConfirmClose,
}

/// Keyboard shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    AddFiles,
    AddFolder,
    Video,
    Audio,
    StartOrStop,
    Settings,
    Guide,
    Escape,
}

fn shortcut(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Shortcut> {
    use keyboard::key::Named;
    match key.as_ref() {
        keyboard::Key::Named(Named::Escape) => Some(Shortcut::Escape),
        keyboard::Key::Named(Named::F1) => Some(Shortcut::Guide),
        keyboard::Key::Named(Named::Enter) if modifiers.command() => Some(Shortcut::StartOrStop),
        keyboard::Key::Character(c) if modifiers.command() => match c {
            "o" | "O" if modifiers.shift() => Some(Shortcut::AddFolder),
            "o" | "O" => Some(Shortcut::AddFiles),
            "1" => Some(Shortcut::Video),
            "2" => Some(Shortcut::Audio),
            "," => Some(Shortcut::Settings),
            _ => None,
        },
        _ => None,
    }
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

/// A short message above the main button. Kept as data so that it follows the
/// interface language.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    SubtitlesNeedVideoQueue,
    AddVideoFirst,
    /// Files the Video queue refused.
    NoVideo(usize),
    Series {
        applied: usize,
        missed: usize,
    },
    OnlyThisFile {
        id: u64,
        pick: Pick,
    },
    AddedToAudio,
    PspGoneToFolder,
    PspGone,
    Stopped,
    /// A chosen font file that can't be used.
    FontUnreadable(String),
    Saved {
        saved: usize,
        total: usize,
        to_psp: bool,
    },
    Closing,
}

impl Notice {
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Self::SubtitlesNeedVideoQueue => lang.subtitle_video_only().into(),
            Self::AddVideoFirst => lang.add_video_first().into(),
            Self::NoVideo(count) => lang.no_video(*count),
            Self::Series { applied, missed } => lang.series_result(*applied, *missed),
            Self::OnlyThisFile { .. } => lang.only_this_file().into(),
            Self::AddedToAudio => lang.added_to_audio().into(),
            Self::PspGoneToFolder => lang.psp_gone_to_folder().into(),
            Self::PspGone => lang.psp_gone().into(),
            Self::Stopped => lang.stopped().into(),
            Self::FontUnreadable(file) => lang.error(&Error::FontUnreadable(file.clone())),
            Self::Saved {
                saved,
                total,
                to_psp,
            } => lang.batch_saved(*saved, *total, *to_psp),
            Self::Closing => lang.closing().into(),
        }
    }

    /// The link under the message, if it offers one.
    pub fn action(&self, lang: Lang) -> Option<(&'static str, Message)> {
        match self {
            Self::NoVideo(_) => Some((lang.add_to_audio(), Message::AddRefusedToAudio)),
            Self::OnlyThisFile { id, pick } => Some((
                lang.apply_to_series(),
                Message::ApplyToSeries(*id, pick.clone()),
            )),
            Self::AddedToAudio => Some((lang.show(), Message::SetMode(Mode::Audio))),
            _ => None,
        }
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
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    /// The language setting, and the language it stands for now.
    pub language: Language,
    pub lang: Lang,
    system_lang: Lang,
    /// The Chinese and Japanese interface fonts that have been loaded.
    cjk_fonts: Vec<Lang>,
    /// The font families installed on this computer, once listed.
    pub families: Vec<String>,
    pub auto_psp: bool,
    pub open_when_done: bool,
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
    /// Values that replace each queue's preset.
    pub video_tuning: Tuning,
    pub audio_tuning: Tuning,
    /// The Advanced menu is open.
    pub advanced: bool,
    pub folder: PathBuf,
    pub target: Target,
    /// The person picked the destination, so a new PSP must not replace it.
    target_chosen: bool,
    pub psps: Vec<Psp>,
    pub running: Option<Run>,
    /// The window closes when the running conversion has stopped.
    closing: bool,
    pub dragging: bool,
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
    EngineChecked(Result<Encoder, Failure>),
    DevicesFound(Vec<Psp>),
    PollDevices,
    /// The regular and semibold files of an interface font.
    FontRead(Lang, Option<[Vec<u8>; 2]>),
    FontLoaded(Lang, bool),
    FamiliesListed(Vec<String>),
    BrowseSubtitleFont,
    SubtitleFontChosen(Option<PathBuf>),
    Key(Shortcut),
    Show(Screen),
    SetDialog(Option<Dialog>),
    BrowseFiles,
    BrowseFolder,
    Picked(Vec<PathBuf>),
    Added(Mode, Vec<PathBuf>),
    Probed(Mode, u64, Result<FileInfo, Failure>),
    FileHovered,
    FileDropped(PathBuf),
    /// No more files are coming from this drop.
    DropEnded,
    HoverLeft,
    Remove(u64),
    ClearAll,
    Reveal(u64),
    OpenDestination,
    OpenLicenses,
    SetMode(Mode),
    SetQuality(Quality),
    ToggleAdvanced,
    Tune(Knob),
    ResetTuning,
    SetFraming(Framing),
    SetSubtitles(SubtitleMode),
    SetSubtitleSize(SubtitleSize),
    SetSubtitleFont(SubtitleFont),
    SetTarget(Target),
    SetLanguage(Language),
    SetAutoPsp(bool),
    SetOpenWhenDone(bool),
    /// Pick the folder to save to; `true` also selects it as the destination.
    ChooseFolder(bool),
    FolderChosen(bool, Option<PathBuf>),
    Reset,
    RestoreDefaults,
    DismissNotice,
    PickSubtitle(u64, SubtitleValue),
    SubtitleFileChosen(u64, Option<PathBuf>),
    PickAudio(u64, u32),
    ApplyToSeries(u64, Pick),
    CopyToAudio(u64),
    AddRefusedToAudio,
    StartOrStop,
    StopAndClose,
    Worker(worker::Event),
    CloseRequested,
}

/// Reads the tracks of rows waiting in one queue.
fn probe(engine: Engine, mode: Mode, rows: Vec<(u64, PathBuf)>) -> Task<Message> {
    Task::run(worker::probe(engine, rows), move |(id, info)| {
        Message::Probed(mode, id, info)
    })
}

/// The language of the computer's user interface.
fn system_language() -> Lang {
    sys_locale::get_locale().map_or(Lang::En, |locale| Lang::from_locale(&locale))
}

impl App {
    /// The state at launch, before anything is loaded.
    fn with_prefs(prefs: Prefs, system_lang: Lang) -> Self {
        let quality = |text: &str| text.parse::<Quality>().unwrap_or_default();
        let language = Language::parse(&prefs.language);
        let mut app = Self {
            engine: EngineState::Checking,
            screen: Screen::Queue,
            dialog: None,
            language,
            lang: language.resolve(system_lang),
            system_lang,
            cjk_fonts: Vec::new(),
            families: Vec::new(),
            auto_psp: prefs.auto_psp,
            open_when_done: prefs.open_when_done,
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
            video_tuning: prefs.video_tuning.tuning(),
            audio_tuning: prefs.audio_tuning.tuning(),
            advanced: prefs.advanced,
            target: Target::Folder(prefs.folder.clone()),
            target_chosen: false,
            folder: prefs.folder,
            psps: Vec::new(),
            running: None,
            closing: false,
            dragging: false,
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
        let app = Self::with_prefs(Prefs::load(), system_language());
        let mut tasks = vec![
            Task::perform(worker::start_engine(), Message::EngineChecked),
            Task::perform(worker::find_psps(), Message::DevicesFound),
            app.load_font(),
            Task::perform(
                worker::blocking(fonts::installed_families),
                Message::FamiliesListed,
            ),
        ];
        // Files given on the command line ("Open with", or dropped on the
        // executable) start in the queue on screen.
        let opened: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        if !opened.is_empty() {
            tasks.push(app.expand(opened));
        }
        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        "PortableShift".into()
    }

    /// The fonts for body text and for headings. Chinese and Japanese use the
    /// bundled fonts, so that the computer's fallback can't pick the wrong
    /// character shapes.
    pub fn fonts(&self) -> (Font, Font) {
        let family = match self.lang {
            Lang::ZhTw => "IBM Plex Sans TC",
            Lang::ZhCn => "IBM Plex Sans SC",
            Lang::Ja => "IBM Plex Sans JP",
            Lang::En => return (theme::PLEX, theme::SEMIBOLD),
        };
        if !self.cjk_fonts.contains(&self.lang) {
            return (theme::PLEX, theme::SEMIBOLD);
        }
        let regular = Font::with_name(family);
        let semibold = Font {
            weight: Weight::Semibold,
            ..regular
        };
        (regular, semibold)
    }

    /// Reads a language's font the first time it is needed.
    fn load_font(&self) -> Task<Message> {
        let lang = self.lang;
        let files = match lang {
            Lang::ZhTw => fonts::PLEX_TC,
            Lang::ZhCn => fonts::PLEX_SC,
            Lang::Ja => fonts::PLEX_JP,
            Lang::En => return Task::none(),
        };
        if self.cjk_fonts.contains(&lang) {
            return Task::none();
        }
        Task::perform(
            worker::blocking(move || {
                let folder = fonts::bundled_dir()?;
                let read = |file| std::fs::read(folder.join(file)).ok();
                Some([read(files[0])?, read(files[1])?])
            }),
            move |bytes| Message::FontRead(lang, bytes),
        )
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(|event, _status, _window| match event {
            Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered),
            Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
            Event::Window(window::Event::FilesHoveredLeft) => Some(Message::HoverLeft),
            // A held key counts once, or it would start and then stop a run.
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat: false,
                ..
            }) => shortcut(&key, modifiers).map(Message::Key),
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
            EngineState::Ready(encoder) => encoder.engine.context.caps,
            _ => Capabilities::default(),
        }
    }

    pub fn quality(&self, mode: Mode) -> Quality {
        match mode {
            Mode::Video => self.video_quality,
            Mode::Audio => self.audio_quality,
        }
    }

    pub fn tuning(&self, mode: Mode) -> Tuning {
        match mode {
            Mode::Video => self.video_tuning,
            Mode::Audio => self.audio_tuning,
        }
    }

    fn set_tuning(&mut self, mode: Mode, tuning: Tuning) {
        match mode {
            Mode::Video => self.video_tuning = tuning,
            Mode::Audio => self.audio_tuning = tuning,
        }
    }

    /// Takes the queue on screen back to its preset. The music file type is
    /// not part of a preset, so it stays.
    fn reset_tuning(&mut self) {
        let music_format = self.tuning(self.mode).music_format;
        let tuning = Tuning {
            music_format,
            ..Tuning::default()
        };
        self.set_tuning(self.mode, tuning);
    }

    /// The settings of one queue. Each queue keeps its own.
    fn settings(&self, mode: Mode) -> portableshift_core::Result<Settings> {
        let (framing, subtitles) = match mode {
            Mode::Video => (self.framing, self.subtitles),
            Mode::Audio => (Framing::Fit, SubtitleMode::Off),
        };
        let settings = Settings::new(mode, self.quality(mode), framing, subtitles)?
            .with_tuning(self.tuning(mode))?;
        Ok(match mode {
            Mode::Video => {
                settings.with_subtitle_style(self.subtitle_size, self.subtitle_font.clone())
            }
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
                    all_done && self.made(mode, item).is_some_and(|now| now != **made)
                }
                State::Reading => false,
                _ => true,
            })
            .collect()
    }

    /// The running batch: the file in work (from 1), the file count and the
    /// share of the whole batch that is done.
    pub fn batch_progress(&self) -> Option<(usize, usize, f32)> {
        let run = self.running.as_ref()?;
        let (mut finished, mut current) = (0, 0.0);
        for item in &self.queue(run.mode).items {
            if !run.rows.contains_key(&item.id) {
                continue;
            }
            match item.state {
                State::Done { .. } | State::Failed(_) => finished += 1,
                State::Active => current = item.progress,
                _ => {}
            }
        }
        let total = run.rows.len();
        let share = (finished as f32 + current) / total.max(1) as f32;
        Some(((finished + 1).min(total), total, share))
    }

    fn save_prefs(&self) {
        // Tests drive these messages and must not touch the real settings.
        if cfg!(test) {
            return;
        }
        Prefs {
            mode: self.mode.as_str().into(),
            video_quality: self.video_quality.as_str().into(),
            framing: self.framing.as_str().into(),
            subtitles: self.subtitles.as_str().into(),
            subtitle_size: self.subtitle_size.as_str().into(),
            subtitle_font: self.subtitle_font.to_string(),
            audio_quality: self.audio_quality.as_str().into(),
            video_tuning: self.video_tuning.into(),
            audio_tuning: self.audio_tuning.into(),
            advanced: self.advanced,
            folder: self.folder.clone(),
            language: self.language.code().into(),
            auto_psp: self.auto_psp,
            open_when_done: self.open_when_done,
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
            if let EngineState::Offline(failure) = &self.engine {
                item.state = State::Failed(failure.clone());
            } else {
                added.push((item.id, item.path.clone()));
            }
            self.queue_mut(mode).items.push(item);
            self.next_id += 1;
        }
        if mode == Mode::Video {
            self.waiting_subtitles.extend(subtitles);
        } else if !subtitles.is_empty() {
            self.notice = Some(Notice::SubtitlesNeedVideoQueue);
        }
        self.place_subtitles();
        match &self.engine {
            // Rows added before the check ends are read when it does.
            EngineState::Ready(encoder) if !added.is_empty() => {
                probe(encoder.engine.clone(), mode, added)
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
                None => self.notice = Some(Notice::AddVideoFirst),
            }
        }
    }

    fn probed(&mut self, mode: Mode, id: u64, result: Result<FileInfo, Failure>) {
        match result {
            Err(failure) => {
                if let Some(item) = self.queue_mut(mode).get_mut(id) {
                    item.state = State::Failed(failure);
                }
            }
            Ok(info) if mode == Mode::Video && info.tracks.video_size.is_none() => {
                // One way only: video files can give audio, not the reverse.
                if let Some(index) = self.video.items.iter().position(|item| item.id == id) {
                    let path = self.video.items.remove(index).path;
                    if !self.refused.contains(&path) {
                        self.refused.push(path);
                    }
                    self.notice = Some(Notice::NoVideo(self.refused.len()));
                }
            }
            Ok(info) if info.tracks.audio.is_empty() && mode == Mode::Audio => {
                if let Some(item) = self.audio.get_mut(id) {
                    item.info = Some(info);
                    item.state = State::Failed(Error::NoAudioTrack.into());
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
        if spread.applied > 0 || spread.missed > 0 {
            self.notice = Some(Notice::Series {
                applied: spread.applied,
                missed: spread.missed,
            });
        } else if spread.available > 0 {
            self.notice = Some(Notice::OnlyThisFile { id, pick });
        } else if matches!(
            self.notice,
            Some(Notice::Series { .. } | Notice::OnlyThisFile { .. })
        ) {
            // Only a choice's own messages are out of date now.
            self.notice = None;
        }
    }

    fn mode_of(&self, id: u64) -> Mode {
        if self.audio.get(id).is_some() {
            Mode::Audio
        } else {
            Mode::Video
        }
    }

    /// Whether the queue on screen is being converted.
    pub fn running_here(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|run| run.mode == self.mode)
    }

    /// Whether the running batch includes this row, so it can't change.
    pub fn locked(&self, id: u64) -> bool {
        self.running
            .as_ref()
            .is_some_and(|run| run.rows.contains_key(&id))
    }

    fn key(&mut self, pressed: Shortcut) -> Task<Message> {
        if pressed == Shortcut::Escape {
            if self.dialog.take().is_none() {
                self.screen = Screen::Queue;
            }
            return Task::none();
        }
        // A dialog waits for its own answer.
        if self.dialog.is_some() {
            return Task::none();
        }
        let message = match pressed {
            Shortcut::AddFiles => Message::BrowseFiles,
            Shortcut::AddFolder => Message::BrowseFolder,
            Shortcut::Video => Message::SetMode(Mode::Video),
            Shortcut::Audio => Message::SetMode(Mode::Audio),
            Shortcut::StartOrStop if self.screen == Screen::Queue => Message::StartOrStop,
            Shortcut::Settings => Message::Show(Screen::Settings),
            Shortcut::Guide => Message::SetDialog(Some(Dialog::Guide)),
            Shortcut::StartOrStop | Shortcut::Escape => return Task::none(),
        };
        self.update(message)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::EngineChecked(result) => match result {
                Ok(encoder) => {
                    let engine = encoder.engine.clone();
                    self.engine = EngineState::Ready(encoder);
                    let tasks = [Mode::Video, Mode::Audio].map(|mode| {
                        let waiting: Vec<(u64, PathBuf)> = self
                            .queue(mode)
                            .items
                            .iter()
                            .filter(|item| item.state == State::Reading)
                            .map(|item| (item.id, item.path.clone()))
                            .collect();
                        probe(engine.clone(), mode, waiting)
                    });
                    return Task::batch(tasks);
                }
                Err(failure) => {
                    for item in self.video.items.iter_mut().chain(&mut self.audio.items) {
                        item.state = State::Failed(failure.clone());
                    }
                    self.engine = EngineState::Offline(failure);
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
                            self.notice = Some(Notice::PspGoneToFolder);
                        }
                        None => {}
                    }
                }
                // A newly connected PSP becomes the destination, unless the
                // person has already picked one or turned this off.
                if appeared && self.auto_psp && self.running.is_none() && !self.target_chosen {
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
            Message::FontRead(lang, Some([regular, semibold])) => {
                return iced::font::load(regular)
                    .then(move |_| iced::font::load(semibold.clone()))
                    .map(move |result| Message::FontLoaded(lang, result.is_ok()));
            }
            // Without the bundled fonts the computer's fonts are used.
            Message::FontRead(_, None) => {}
            Message::FontLoaded(lang, loaded) => {
                if loaded && !self.cjk_fonts.contains(&lang) {
                    self.cjk_fonts.push(lang);
                }
            }
            Message::FamiliesListed(families) => self.families = families,
            Message::BrowseSubtitleFont => {
                let title = self.lang.dialog_font();
                let filter = self.lang.font();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter(filter, &profile::FONT_FILES)
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::SubtitleFontChosen,
                );
            }
            Message::SubtitleFontChosen(Some(file)) => {
                let font = SubtitleFont::File(file);
                match fonts::resolve(&font, None) {
                    Ok(_) => return self.update(Message::SetSubtitleFont(font)),
                    Err(_) => self.notice = Some(Notice::FontUnreadable(font.to_string())),
                }
            }
            Message::SubtitleFontChosen(None) => {}
            Message::Key(pressed) => return self.key(pressed),
            Message::Show(screen) => self.screen = screen,
            Message::SetDialog(dialog) => self.dialog = dialog,
            Message::BrowseFiles => {
                self.screen = Screen::Queue;
                let title = match self.mode {
                    Mode::Video => self.lang.dialog_add_video(),
                    Mode::Audio => self.lang.dialog_add_audio(),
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
                self.screen = Screen::Queue;
                let title = self.lang.dialog_add_folders();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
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
                self.screen = Screen::Queue;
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
                if !self.running_here() {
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
            Message::OpenLicenses => {
                if let Some(folder) = system::licenses_dir() {
                    system::open_folder(&folder);
                }
            }
            Message::SetMode(mode) => {
                self.mode = mode;
                self.screen = Screen::Queue;
                self.save_prefs();
            }
            Message::SetQuality(quality) => {
                match self.mode {
                    Mode::Video => self.video_quality = quality,
                    Mode::Audio => self.audio_quality = quality,
                }
                // Choosing a preset means its own values.
                self.reset_tuning();
                self.save_prefs();
            }
            Message::ToggleAdvanced => {
                self.advanced = !self.advanced;
                self.save_prefs();
            }
            Message::Tune(knob) => {
                let mode = self.mode;
                let tuning = knob.apply(self.tuning(mode), self.quality(mode));
                self.set_tuning(mode, tuning);
                self.save_prefs();
            }
            Message::ResetTuning => {
                self.reset_tuning();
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
            Message::SetLanguage(language) => {
                self.language = language;
                self.lang = language.resolve(self.system_lang);
                self.save_prefs();
                return self.load_font();
            }
            Message::SetAutoPsp(on) => {
                self.auto_psp = on;
                self.save_prefs();
            }
            Message::SetOpenWhenDone(on) => {
                self.open_when_done = on;
                self.save_prefs();
            }
            Message::ChooseFolder(select) => {
                let start = self.folder.clone();
                let title = self.lang.dialog_save_to();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .set_directory(start.parent().unwrap_or(&start))
                            .pick_folder()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    move |folder| Message::FolderChosen(select, folder),
                );
            }
            Message::FolderChosen(select, Some(folder)) => {
                self.folder = folder.clone();
                if select || matches!(self.target, Target::Folder(_)) {
                    self.target = Target::Folder(folder);
                }
                self.target_chosen |= select;
                self.save_prefs();
            }
            Message::FolderChosen(_, None) => {}
            Message::Reset => {
                match self.mode {
                    Mode::Video => self.reset_video(),
                    Mode::Audio => self.reset_audio(),
                }
                self.save_prefs();
            }
            Message::RestoreDefaults => {
                if self.running.is_some() {
                    return Task::none();
                }
                let defaults = Prefs::default();
                self.reset_video();
                self.reset_audio();
                self.folder = defaults.folder.clone();
                self.target = Target::Folder(defaults.folder);
                self.target_chosen = false;
                self.auto_psp = defaults.auto_psp;
                self.open_when_done = defaults.open_when_done;
                // A PSP that is already connected is picked up again.
                if self.auto_psp
                    && let [psp] = self.psps.as_slice()
                {
                    self.target = Target::Psp(psp.clone());
                }
                return self.update(Message::SetLanguage(Language::System));
            }
            Message::DismissNotice => self.clear_notice(),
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
                let title = self.lang.dialog_subtitle();
                let filter = self.lang.subtitles();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter(filter, &profile::SIDECAR_SUBTITLES)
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
            // Rows in a running batch are frozen, so the rest can change.
            Message::ApplyToSeries(id, pick) => {
                let mode = self.mode_of(id);
                let spread = self.queue_mut(mode).apply_to_series(id, pick.clone());
                self.report(id, pick, &spread);
            }
            Message::CopyToAudio(id) => {
                if let Some(path) = self.video.get(id).map(|item| item.path.clone()) {
                    self.notice = Some(Notice::AddedToAudio);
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
            Message::CloseRequested => {
                if self.running.is_none() {
                    return iced::exit();
                }
                if !self.closing {
                    self.dialog = Some(Dialog::ConfirmClose);
                }
            }
            Message::StopAndClose => {
                // Stop FFmpeg and remove temporary files before the window goes.
                let Some(run) = &self.running else {
                    return iced::exit();
                };
                run.cancel.cancel();
                self.closing = true;
                self.dialog = None;
                self.notice = Some(Notice::Closing);
            }
        }
        Task::none()
    }

    fn reset_video(&mut self) {
        self.video_quality = Quality::Best;
        self.video_tuning = Tuning::default();
        self.framing = Framing::Fit;
        self.subtitles = SubtitleMode::Default;
        self.subtitle_size = SubtitleSize::default();
        self.subtitle_font = SubtitleFont::default();
    }

    fn reset_audio(&mut self) {
        self.audio_quality = Quality::Best;
        self.audio_tuning = Tuning::default();
    }

    fn clear_notice(&mut self) {
        self.notice = None;
        self.refused.clear();
    }

    fn start_or_stop(&mut self) -> Task<Message> {
        let mode = self.mode;
        if let Some(run) = &self.running {
            // Only the queue on screen can be stopped from here.
            if run.mode == mode {
                run.cancel.cancel();
            }
            return Task::none();
        }
        let EngineState::Ready(encoder) = &self.engine else {
            return Task::none();
        };
        let engine = encoder.engine.clone();
        let reading = |item: &Item| item.state == State::Reading;
        if self.queue(mode).items.iter().any(reading) {
            return Task::none();
        }
        let Ok(settings) = self.settings(mode) else {
            return Task::none();
        };
        if let Target::Psp(psp) = &self.target
            && !self.psps.iter().any(|p| p.root == psp.root)
        {
            self.notice = Some(Notice::PspGone);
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
            worker::Event::Done { id, path, outcome } => self.done(mode, id, path, outcome),
            worker::Event::Failed(id, failure) => {
                if let Some(item) = self.queue_mut(mode).get_mut(id) {
                    item.state = State::Failed(failure);
                }
            }
            worker::Event::Finished => return self.finished(),
        }
        Task::none()
    }

    fn done(&mut self, mode: Mode, id: u64, path: PathBuf, outcome: Outcome) {
        let made = self
            .running
            .as_ref()
            .and_then(|run| run.rows.get(&id).cloned());
        if let (Some(item), Some(made)) = (self.queue_mut(mode).get_mut(id), made) {
            item.state = State::Done {
                result: path,
                outcome,
                made: Box::new(made),
            };
        }
    }

    fn finished(&mut self) -> Task<Message> {
        let Some(run) = self.running.take() else {
            return Task::none();
        };
        if self.closing {
            return iced::exit();
        }
        if self.dialog == Some(Dialog::ConfirmClose) {
            self.dialog = None;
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
        if run.cancel.is_cancelled() {
            self.notice = Some(Notice::Stopped);
        } else {
            self.notice = Some(Notice::Saved {
                saved,
                total: run.rows.len(),
                to_psp: matches!(self.target, Target::Psp(_)),
            });
            if self.open_when_done && saved > 0 {
                system::open_folder(self.target.root());
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    //! The workflow rules, driven by messages.

    use super::*;
    use portableshift_core::plan::{MusicFormat, Tune};
    use portableshift_core::tracks::{AudioTrack, SubtitleTrack, Tracks};

    fn app() -> App {
        let prefs = Prefs {
            folder: PathBuf::from("/out"),
            ..Prefs::default()
        };
        App::with_prefs(prefs, Lang::En)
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

    /// Puts a batch of the first video row in progress without FFmpeg.
    fn start_run(app: &mut App) {
        let made = app.made(Mode::Video, &app.video.items[0]).unwrap();
        app.running = Some(Run {
            mode: Mode::Video,
            cancel: CancelToken::new(),
            rows: HashMap::from([(app.video.items[0].id, made)]),
        });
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
        assert_eq!(app.notice, Some(Notice::NoVideo(1)));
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
        let video = app.settings(Mode::Video).unwrap();
        assert_eq!(video.quality(), Quality::Compact);
        assert_eq!(video.framing(), Framing::Fill);
        assert_eq!(app.settings(Mode::Audio).unwrap().quality(), Quality::Pcm);
    }

    #[test]
    fn sliders_replace_preset_values_until_a_preset_is_chosen() {
        let mut app = app();
        add(&mut app, Mode::Video, &[("a.mkv", true)]);
        let before = app.made(Mode::Video, &app.video.items[0]);
        let _ = app.update(Message::Tune(Knob::Peak(8000)));
        let settings = app.settings(Mode::Video).unwrap();
        assert_eq!(settings.tuning().peak_kbps, Some(8000));
        assert_ne!(app.made(Mode::Video, &app.video.items[0]), before);
        // The other queue keeps its own values.
        assert_eq!(
            app.settings(Mode::Audio).unwrap().tuning(),
            Tuning::default()
        );

        let _ = app.update(Message::SetQuality(Quality::High));
        assert_eq!(app.video_tuning, Tuning::default());
    }

    #[test]
    fn the_music_file_type_outlasts_a_preset_but_not_a_reset() {
        let mut app = app();
        let _ = app.update(Message::SetMode(Mode::Audio));
        let _ = app.update(Message::Tune(Knob::Format(MusicFormat::Aac)));
        let _ = app.update(Message::Tune(Knob::Music(192)));
        let _ = app.update(Message::SetQuality(Quality::Compact));
        assert_eq!(app.audio_tuning.music_format, MusicFormat::Aac);
        assert_eq!(app.audio_tuning.music_kbps, None);
        let _ = app.update(Message::Reset);
        assert_eq!(app.audio_tuning, Tuning::default());
    }

    #[test]
    fn a_tune_replaces_the_preset_until_reset() {
        let mut app = app();
        add(&mut app, Mode::Video, &[("a.mkv", true)]);
        let _ = app.update(Message::Tune(Knob::Tune(Tune::Film)));
        assert_eq!(app.video_tuning.tune, Tune::Film);
        assert_eq!(app.settings(Mode::Video).unwrap().tuning().tune, Tune::Film);
        assert!(app.video_tuning.replaces_preset());
        let _ = app.update(Message::Reset);
        assert_eq!(app.video_tuning.tune, Tune::None);
    }

    #[test]
    fn placing_a_subtitle_keeps_the_notice_about_refused_files() {
        let mut app = app();
        let paths = ["Film.mkv", "Film.srt", "song.flac"].map(PathBuf::from);
        let _ = app.update(Message::Added(Mode::Video, paths.to_vec()));
        let ids: Vec<u64> = app.video.items.iter().map(|item| item.id).collect();
        let _ = app.update(Message::Probed(Mode::Video, ids[1], Ok(info(false))));
        let _ = app.update(Message::Probed(Mode::Video, ids[0], Ok(info(true))));
        assert_eq!(app.notice, Some(Notice::NoVideo(1)));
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
        assert_eq!(
            app.notice,
            Some(Notice::Series {
                applied: 1,
                missed: 0
            })
        );

        let off = SubtitleValue::Choice(SubtitleChoice::Off);
        let _ = app.update(Message::PickSubtitle(2, off));
        assert_eq!(app.video.items[0].subtitle, Some(SubtitleChoice::Track(3)));
        let action = app.notice.as_ref().and_then(|n| n.action(Lang::En));
        let _ = app.update(action.expect("offers the series").1);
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

        let folder = Target::Folder(PathBuf::from("/out"));
        let mut chosen = app();
        let _ = chosen.update(Message::SetTarget(folder.clone()));
        let _ = chosen.update(Message::DevicesFound(vec![psp.clone()]));
        assert_eq!(chosen.target, folder);

        let mut turned_off = app();
        let _ = turned_off.update(Message::SetAutoPsp(false));
        let _ = turned_off.update(Message::DevicesFound(vec![psp]));
        assert_eq!(turned_off.target, folder);
    }

    #[test]
    fn finished_files_are_converted_again_only_after_a_change() {
        let mut app = app();
        add(&mut app, Mode::Audio, &[("song.flac", false)]);
        let made = app.made(Mode::Audio, &app.audio.items[0]).unwrap();
        app.audio.items[0].state = State::Done {
            result: PathBuf::from("/out/MUSIC/song.MP3"),
            outcome: Outcome {
                folder: "MUSIC",
                bytes: 1,
                preserved: false,
                subtitled: false,
            },
            made: Box::new(made),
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

    #[test]
    fn escape_closes_the_dialog_then_leaves_settings() {
        let mut app = app();
        let _ = app.update(Message::Key(Shortcut::Settings));
        let _ = app.update(Message::Key(Shortcut::Guide));
        assert_eq!(
            (app.screen, app.dialog),
            (Screen::Settings, Some(Dialog::Guide))
        );
        // Other shortcuts wait while a dialog is open.
        let _ = app.update(Message::Key(Shortcut::Audio));
        assert_eq!(app.mode, Mode::Video);
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert_eq!((app.screen, app.dialog), (Screen::Settings, None));
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert_eq!(app.screen, Screen::Queue);
        let _ = app.update(Message::Key(Shortcut::Settings));
        let _ = app.update(Message::Key(Shortcut::Audio));
        assert_eq!((app.screen, app.mode), (Screen::Queue, Mode::Audio));
    }

    #[test]
    fn closing_during_a_conversion_asks_first() {
        let mut app = app();
        add(&mut app, Mode::Video, &[("a.mkv", true)]);
        start_run(&mut app);
        let _ = app.update(Message::CloseRequested);
        assert_eq!(app.dialog, Some(Dialog::ConfirmClose));
        assert!(!app.running.as_ref().unwrap().cancel.is_cancelled());
        let _ = app.update(Message::Key(Shortcut::Escape));
        assert_eq!(app.dialog, None);
        let _ = app.update(Message::StopAndClose);
        assert!(app.running.as_ref().unwrap().cancel.is_cancelled());
    }

    #[test]
    fn a_shortcut_does_not_stop_the_other_queue() {
        let mut app = app();
        add(&mut app, Mode::Video, &[("a.mkv", true)]);
        start_run(&mut app);
        let _ = app.update(Message::Key(Shortcut::Audio));
        let _ = app.update(Message::Key(Shortcut::StartOrStop));
        assert!(!app.running.as_ref().unwrap().cancel.is_cancelled());
    }

    #[test]
    fn keys_map_to_shortcuts() {
        use keyboard::{Key, Modifiers};
        let character = |c: &str| Key::Character(c.into());
        assert_eq!(
            shortcut(&character("o"), Modifiers::COMMAND),
            Some(Shortcut::AddFiles)
        );
        assert_eq!(
            shortcut(&character("o"), Modifiers::COMMAND | Modifiers::SHIFT),
            Some(Shortcut::AddFolder)
        );
        assert_eq!(shortcut(&character("o"), Modifiers::empty()), None);
    }

    #[test]
    fn the_language_follows_the_system_until_chosen() {
        let mut app = app();
        assert_eq!(app.lang, Lang::En);
        let _ = app.update(Message::SetLanguage(Language::Fixed(Lang::Ja)));
        assert_eq!(app.lang, Lang::Ja);
        let _ = app.update(Message::RestoreDefaults);
        assert_eq!((app.language, app.lang), (Language::System, Lang::En));
    }
}
