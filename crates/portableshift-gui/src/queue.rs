//! The files waiting in one queue, and the track choices made for them.
//!
//! No widgets here, so the rules for repeating a choice across a series can be
//! tested on their own.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use portableshift_core::caps::Capabilities;
use portableshift_core::plan::{Mode, Settings, SubtitleMode};
use portableshift_core::series;
use portableshift_core::tracks::{
    Choices, SubtitleChoice, SubtitleTrack, Tracks, default_subtitle, similar_subtitle,
};

/// What reading a file found.
#[derive(Clone, Debug)]
pub struct FileInfo {
    pub tracks: Tracks,
    /// Subtitle files that belong to the video, best first.
    pub external: Vec<PathBuf>,
}

/// Why a file failed. Shared, because the error itself can't be cloned, and
/// kept as an error so that it can be shown in the current language.
#[derive(Clone, Debug)]
pub struct Failure(pub Arc<portableshift_core::Error>);

impl From<portableshift_core::Error> for Failure {
    fn from(error: portableshift_core::Error) -> Self {
        Self(Arc::new(error))
    }
}

impl PartialEq for Failure {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What a finished conversion produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// `VIDEO` or `MUSIC`.
    pub folder: &'static str,
    pub bytes: u64,
    pub preserved: bool,
    pub subtitled: bool,
}

/// The settings and destination a finished result was made with.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub settings: Settings,
    pub root: PathBuf,
    pub choices: Choices,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Waiting for ffprobe.
    Reading,
    Queued,
    Active,
    Done {
        result: PathBuf,
        outcome: Outcome,
        made: Box<Made>,
    },
    Failed(Failure),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub info: Option<FileInfo>,
    /// Chosen audio stream; `None` is the file's main track.
    pub audio: Option<u32>,
    /// Chosen subtitle; `None` follows the queue's default.
    pub subtitle: Option<SubtitleChoice>,
    /// The person chose this row's subtitle or audio directly.
    picked: bool,
    pub progress: f32,
    pub state: State,
}

impl Item {
    pub fn new(id: u64, path: PathBuf) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        Self {
            id,
            size: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
            path,
            name,
            info: None,
            audio: None,
            subtitle: None,
            picked: false,
            progress: 0.0,
            state: State::Reading,
        }
    }

    pub fn is_done(&self) -> bool {
        matches!(self.state, State::Done { .. })
    }

    /// The subtitle that will be burned in, as the row shows it.
    pub fn effective_subtitle(&self, policy: SubtitleMode, caps: &Capabilities) -> SubtitleChoice {
        if let Some(choice) = &self.subtitle {
            return choice.clone();
        }
        match &self.info {
            Some(info) if policy == SubtitleMode::Default => {
                default_subtitle(&info.tracks.subtitles, info.external.first().cloned(), caps)
            }
            _ => SubtitleChoice::Off,
        }
    }

    /// The choices to convert with: exactly what the row shows.
    pub fn choices(&self, mode: Mode, policy: SubtitleMode, caps: &Capabilities) -> Choices {
        Choices {
            audio_track: self.audio,
            // A file that was never read, and has no choice of its own, is
            // left to the queue's default rather than forced to none.
            subtitle: (mode == Mode::Video && (self.info.is_some() || self.subtitle.is_some()))
                .then(|| self.effective_subtitle(policy, caps)),
        }
    }

    fn subtitle_track(&self, stream: u32) -> Option<&SubtitleTrack> {
        let tracks = &self.info.as_ref()?.tracks.subtitles;
        tracks.iter().find(|t| t.stream == stream)
    }

    /// Lists `file` among the row's subtitle files.
    fn offer(&mut self, file: &Path) {
        if let Some(info) = &mut self.info
            && !info.external.iter().any(|known| known == file)
        {
            info.external.push(file.to_owned());
        }
    }
}

/// A track choice made on one row.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Subtitle(SubtitleChoice),
    Audio(u32),
}

/// A choice to repeat on other episodes of a series. It keeps what it needs
/// from its source, so removing that row doesn't lose the rule.
#[derive(Clone, Debug)]
struct Rule {
    anchor: u64,
    path: PathBuf,
    pick: Pick,
    subtitle: Option<SubtitleTrack>,
    audio: Option<(Option<String>, Option<String>, usize)>,
}

impl Rule {
    fn same_kind(&self, pick: &Pick) -> bool {
        std::mem::discriminant(&self.pick) == std::mem::discriminant(pick)
    }

    fn covers(&self, path: &Path) -> bool {
        // A chosen file may match by name alone, without episode numbers.
        matches!(self.pick, Pick::Subtitle(SubtitleChoice::File(_)))
            || series::same_series(&self.path, path)
    }

    /// Whether a choice for `path` competes with this rule. A chosen file
    /// covers any name, but must not hold back another series.
    fn rivals(&self, path: &Path) -> bool {
        series::same_series(&self.path, path)
            || (series::episode_in(path).is_none() && self.covers(path))
    }

    /// Repeats the choice on `item`; `false` when it has nothing that matches.
    fn apply(&self, item: &mut Item) -> bool {
        match &self.pick {
            Pick::Subtitle(SubtitleChoice::Off) => item.subtitle = Some(SubtitleChoice::Off),
            Pick::Subtitle(SubtitleChoice::File(file)) => {
                let videos = [item.path.clone()];
                let Some(found) = series::match_series(&self.path, file, &videos)
                    .pop()
                    .flatten()
                else {
                    return false;
                };
                item.offer(&found);
                item.subtitle = Some(SubtitleChoice::File(found));
            }
            Pick::Subtitle(SubtitleChoice::Track(_)) => {
                let (Some(wanted), Some(info)) = (&self.subtitle, &item.info) else {
                    return false;
                };
                let Some(track) = similar_subtitle(&info.tracks.subtitles, wanted) else {
                    return false;
                };
                item.subtitle = Some(SubtitleChoice::Track(track.stream));
            }
            Pick::Audio(_) => {
                let (Some((language, title, position)), Some(info)) = (&self.audio, &item.info)
                else {
                    return false;
                };
                let audio = &info.tracks.audio;
                let Some(track) = audio
                    .iter()
                    .find(|t| &t.language == language && &t.title == title)
                    .or_else(|| {
                        language
                            .as_ref()
                            .and_then(|_| audio.iter().find(|t| &t.language == language))
                    })
                    .or_else(|| audio.get(*position).filter(|t| &t.language == language))
                else {
                    return false;
                };
                item.audio = Some(track.stream);
            }
        }
        true
    }
}

/// What happened when a choice was made.
#[derive(Debug, Default, PartialEq)]
pub struct Spread {
    /// Other episodes that now have the same choice.
    pub applied: usize,
    /// Other episodes with nothing that matches.
    pub missed: usize,
    /// Episodes the person can still choose to apply it to.
    pub available: usize,
}

#[derive(Default)]
pub struct Queue {
    pub items: Vec<Item>,
    rules: Vec<Rule>,
    /// Rows in a running batch, which no choice may change.
    pub frozen: HashSet<u64>,
}

impl Queue {
    pub fn get_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.items.iter().any(|item| item.path == path)
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.rules.clear();
    }

    /// Records what was read from a file and repeats earlier choices on it.
    pub fn read(&mut self, id: u64, info: FileInfo) {
        let Some(item) = self.items.iter_mut().find(|item| item.id == id) else {
            return;
        };
        item.info = Some(info);
        item.state = State::Queued;
        for rule in &self.rules {
            if rule.covers(&item.path) {
                rule.apply(item);
            }
        }
    }

    fn rule(&self, id: u64, pick: &Pick) -> Option<Rule> {
        let item = self.get(id)?;
        let audio = match pick {
            Pick::Audio(stream) => {
                let audio = &item.info.as_ref()?.tracks.audio;
                let position = audio.iter().position(|t| t.stream == *stream)?;
                let track = &audio[position];
                Some((track.language.clone(), track.title.clone(), position))
            }
            Pick::Subtitle(_) => None,
        };
        let subtitle = match pick {
            Pick::Subtitle(SubtitleChoice::Track(stream)) => item.subtitle_track(*stream).cloned(),
            _ => None,
        };
        Some(Rule {
            anchor: id,
            path: item.path.clone(),
            pick: pick.clone(),
            subtitle,
            audio,
        })
    }

    /// Sets a choice on one row. The first choice of its kind in a series (and
    /// any later one on that same row) repeats on the other episodes, except
    /// rows the person set by hand.
    pub fn pick(&mut self, id: u64, pick: Pick) -> Spread {
        let Some(rule) = self.rule(id, &pick) else {
            return Spread::default();
        };
        let Some(item) = self.get_mut(id) else {
            return Spread::default();
        };
        item.picked = true;
        match &pick {
            Pick::Subtitle(choice) => {
                if let SubtitleChoice::File(file) = choice {
                    item.offer(file);
                }
                item.subtitle = Some(choice.clone());
            }
            Pick::Audio(stream) => item.audio = Some(*stream),
        }
        let earlier = self
            .rules
            .iter()
            .position(|r| r.same_kind(&pick) && (r.anchor == id || r.rivals(&rule.path)));
        match earlier {
            Some(index) if self.rules[index].anchor != id => Spread {
                available: self
                    .items
                    .iter()
                    .filter(|item| {
                        item.id != id
                            && !self.frozen.contains(&item.id)
                            && series::same_series(&rule.path, &item.path)
                    })
                    .count(),
                ..Spread::default()
            },
            _ => {
                if let Some(index) = earlier {
                    self.rules.remove(index);
                }
                self.spread(rule, false)
            }
        }
    }

    /// Applies a row's choice to every episode, including hand-picked rows.
    pub fn apply_to_series(&mut self, id: u64, pick: Pick) -> Spread {
        let Some(rule) = self.rule(id, &pick) else {
            return Spread::default();
        };
        self.rules
            .retain(|r| !(r.same_kind(&pick) && r.rivals(&rule.path)));
        self.spread(rule, true)
    }

    fn spread(&mut self, rule: Rule, overwrite: bool) -> Spread {
        let mut spread = Spread::default();
        let mut related = false;
        for item in &mut self.items {
            let locked = item.id == rule.anchor
                || item.info.is_none()
                || self.frozen.contains(&item.id)
                || (item.picked && !overwrite);
            if locked || !rule.covers(&item.path) {
                continue;
            }
            if rule.apply(item) {
                spread.applied += 1;
                related = true;
            } else if series::same_series(&rule.path, &item.path) {
                spread.missed += 1;
                related = true;
            }
        }
        // Remember it for episodes added later.
        if related || series::episode_in(&rule.path).is_some() {
            self.rules.push(rule);
        }
        spread
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps() -> Capabilities {
        Capabilities {
            subtitles: true,
            overlay: true,
            ..Capabilities::default()
        }
    }

    fn track(order: u32, language: &str) -> SubtitleTrack {
        SubtitleTrack {
            stream: order + 2,
            order,
            language: Some(language.to_owned()),
            title: None,
            codec: "ass".into(),
            forced: false,
            default: order == 0,
            picture: false,
        }
    }

    fn queue(names: &[&str]) -> Queue {
        let mut queue = Queue::default();
        for (id, name) in (1..).zip(names) {
            queue
                .items
                .push(Item::new(id, Path::new("/videos").join(name)));
            queue.read(id, info());
        }
        queue
    }

    fn info() -> FileInfo {
        FileInfo {
            tracks: Tracks {
                subtitles: vec![track(0, "eng"), track(1, "chi")],
                ..Tracks::default()
            },
            external: Vec::new(),
        }
    }

    fn shown(queue: &Queue, id: u64) -> SubtitleChoice {
        queue
            .get(id)
            .unwrap()
            .effective_subtitle(SubtitleMode::Default, &caps())
    }

    #[test]
    fn a_file_chosen_for_one_series_does_not_hold_back_another() {
        let mut queue = queue(&["Show - 01.mkv", "Other - 01.mkv", "Other - 02.mkv"]);
        let file = SubtitleChoice::File("/videos/Show - 01.srt".into());
        queue.pick(1, Pick::Subtitle(file));
        let chinese = SubtitleChoice::Track(3);
        let spread = queue.pick(2, Pick::Subtitle(chinese.clone()));
        assert_eq!((spread.applied, spread.available), (1, 0));
        assert_eq!(shown(&queue, 3), chinese);
    }

    #[test]
    fn a_file_that_was_never_read_follows_the_queue_default() {
        let item = Item::new(1, "/videos/a.mkv".into());
        let choices = item.choices(Mode::Video, SubtitleMode::Default, &caps());
        assert_eq!(choices.subtitle, None);
    }

    #[test]
    fn the_first_choice_in_a_series_repeats_and_later_ones_do_not() {
        let mut queue = queue(&[
            "Show - 01.mkv",
            "Show - 02.mkv",
            "Show - 03.mkv",
            "Film.mkv",
        ]);
        let chinese = SubtitleChoice::Track(3);
        let english = SubtitleChoice::Track(2);
        let spread = queue.pick(1, Pick::Subtitle(chinese.clone()));
        assert_eq!((spread.applied, spread.available), (2, 0));
        assert_eq!(shown(&queue, 3), chinese);
        assert_eq!(shown(&queue, 4), english, "another title keeps its default");

        // A different choice for one episode stays on that episode.
        let spread = queue.pick(2, Pick::Subtitle(SubtitleChoice::Off));
        assert_eq!((spread.applied, spread.available), (0, 2));
        assert_eq!(shown(&queue, 3), chinese);

        // Changing the first row again moves the series, not the hand-picked row.
        let spread = queue.pick(1, Pick::Subtitle(english.clone()));
        assert_eq!(spread.applied, 1);
        assert_eq!(shown(&queue, 2), SubtitleChoice::Off);
        assert_eq!(shown(&queue, 3), english);

        let spread = queue.apply_to_series(2, Pick::Subtitle(SubtitleChoice::Off));
        assert_eq!(spread.applied, 2);
        assert_eq!(shown(&queue, 3), SubtitleChoice::Off);
    }

    #[test]
    fn episodes_added_later_get_the_series_choice() {
        let mut queue = queue(&["Show - 01.mkv"]);
        queue.pick(1, Pick::Subtitle(SubtitleChoice::Track(3)));
        queue
            .items
            .push(Item::new(9, PathBuf::from("/videos/Show - 02.mkv")));
        queue.read(9, info());
        assert_eq!(shown(&queue, 9), SubtitleChoice::Track(3));
    }

    #[test]
    fn the_default_follows_the_queue_setting_until_a_row_is_chosen() {
        let queue = queue(&["Film.mkv"]);
        let item = queue.get(1).unwrap();
        assert_eq!(
            item.effective_subtitle(SubtitleMode::Off, &caps()),
            SubtitleChoice::Off
        );
        assert_eq!(shown(&queue, 1), SubtitleChoice::Track(2));
        assert_eq!(
            item.choices(Mode::Audio, SubtitleMode::Default, &caps())
                .subtitle,
            None
        );
    }
}
