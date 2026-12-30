//! Episode numbers and subtitle files.
//!
//! Finds the subtitle files that belong to a video, and repeats one choice of
//! file across a series: `Show - 03.mkv` with `Show.03.sc.ass` tells us that
//! `Show - 04.mkv` takes `Show.04.sc.ass`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::profile::SIDECAR_SUBTITLES;
use crate::scan;

/// The episode a file name points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Episode {
    /// Text before the number, lower case, punctuation folded to spaces.
    pub series: String,
    /// Season, when the name states one.
    pub season: Option<u32>,
    /// Episode number.
    pub number: u32,
    /// Byte offset in the name just after the number.
    end: usize,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("built-in pattern is valid")
}

/// Naming styles, most explicit first. `m` starts the marker, `n` is the
/// episode number and `s` the season.
static STYLES: LazyLock<[Regex; 7]> = LazyLock::new(|| {
    [
        // Show.S01E03
        regex(r"(?i)(?:^|[^a-z0-9])(?P<m>s(?P<s>\d{1,2})[ ._-]{0,2}ep?(?P<n>\d{1,4}))"),
        // 第3話
        regex(r"(?P<m>第\s*(?P<n>\d{1,4})\s*[话話集回])"),
        // Episode 3, EP03
        regex(r"(?i)(?:^|[^a-z0-9])(?P<m>(?:episode|ep)[ ._-]{0,2}(?P<n>\d{1,4}))"),
        // E03
        regex(r"(?:^|[ ._\-\[(])(?P<m>E(?P<n>\d{2,3}))(?:[^0-9a-zA-Z]|$)"),
        // 1x03
        regex(r"(?:^|[^0-9a-zA-Z])(?P<m>(?P<s>\d{1,2})x(?P<n>\d{2,3}))(?:[^0-9a-zA-Z]|$)"),
        // [03], 【03】
        regex(r"(?P<m>[\[【(（]\s*(?P<n>\d{1,3})(?:v\d)?\s*(?:END|end|完)?[\]】)）])"),
        // Show - 03
        regex(r"(?P<m>\s[-–]\s*(?P<n>\d{1,3}))(?:v\d)?(?:[\s\[(._]|$)"),
    ]
});

/// Parts of a name that hold digits but are never the episode.
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)\d{3,4}x\d{3,4}|\d{3,4}[pi]\b|\b[248]k\b|[xh]\.?26[45]|\b\d{1,2}[ -]?bit|[257]\.[01]|\b(?:19|20)\d\d\b|\[[0-9a-f]{8}\]|\bmp[34]\b",
    )
});

static DIGITS: LazyLock<Regex> = LazyLock::new(|| regex(r"\d+"));

/// Lower case, with runs of punctuation and spaces folded to one space.
fn fold(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Reads the episode number from a file name without its extension.
pub fn episode(stem: &str) -> Option<Episode> {
    for style in STYLES.iter() {
        // The rightmost marker wins: titles can hold numbers of their own.
        let Some(found) = style.captures_iter(stem).last() else {
            continue;
        };
        let (marker, number) = (found.name("m")?, found.name("n")?);
        return Some(Episode {
            series: fold(&stem[..marker.start()]),
            season: found.name("s").and_then(|s| s.as_str().parse().ok()),
            number: number.as_str().parse().ok()?,
            end: number.end(),
        });
    }
    // Otherwise the last free-standing number that isn't a resolution or codec.
    // Noise is blanked byte for byte so that offsets still match `stem`.
    let masked = NOISE.replace_all(stem, |found: &regex::Captures<'_>| {
        " ".repeat(found[0].len())
    });
    let free = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
    let number = DIGITS
        .find_iter(&masked)
        .filter(|found| {
            let after = &masked[found.end()..];
            let mut rest = after.chars();
            let versioned =
                rest.next() == Some('v') && rest.next().is_some_and(|c| c.is_ascii_digit());
            found.len() <= 3
                && free(masked[..found.start()].chars().next_back())
                && (free(after.chars().next()) || versioned)
        })
        .last()?;
    Some(Episode {
        series: fold(&stem[..number.start()]),
        season: None,
        number: number.as_str().parse().ok()?,
        end: number.end(),
    })
}

/// [`episode`] of a path's file name.
pub fn episode_in(path: &Path) -> Option<Episode> {
    episode(stem(path))
}

/// Language and variant marks, such as `sc`, `eng` or `繁日`.
static TAG: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?:chs|cht|sc|tc|gb|big5|zh|zh-?hans|zh-?hant|zh-?cn|zh-?tw|zh-?hk|chi|zho|en|eng|ja|jp|jpn|ko|kor|fr|fre|fra|de|ger|deu|es|spa|it|ita|pt|por|ru|rus|forced|sdh|cc|简|繁|简体|繁体|繁體|简中|繁中|中文|简日|繁日|简英|繁英|(?:chs|cht|sc|tc)&(?:jp|jpn|eng))$",
    )
});

fn tags(stem: &str) -> BTreeSet<String> {
    stem.split(['.', '[', ']', '(', ')', '【', '】', '_', ' '])
        .filter(|part| TAG.is_match(part))
        .map(str::to_lowercase)
        .collect()
}

fn stem(path: &Path) -> &str {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
}

/// Whether the extension is one of the subtitle formats PortableShift reads.
pub fn is_subtitle_file(path: &Path) -> bool {
    SIDECAR_SUBTITLES.contains(&extension(path).as_str())
}

/// The text of `name` after `base`, when `name` is `base` plus a tag such as
/// `.en` or ` [sc]`.
fn suffix_after<'a>(name: &'a str, base: &str) -> Option<&'a str> {
    let rest = name.strip_prefix(base)?;
    (rest.is_empty() || rest.starts_with(['.', ' ', '_', '-', '[', '('])).then_some(rest)
}

/// Whether what follows the video's name is a tag, as in `Movie.en` or
/// `Movie [sc]`, rather than another title such as `Movie 2`.
fn is_tag(rest: &str) -> bool {
    rest.starts_with('.')
        || rest
            .split(['.', '[', ']', '(', ')', '【', '】', '_', ' '])
            .map(|part| part.trim_matches('-'))
            .filter(|part| !part.is_empty())
            .all(|part| TAG.is_match(part))
}

/// Files and folders directly in `folder`, in name order.
fn listing(folder: &Path) -> Vec<PathBuf> {
    let readable = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let Ok(entries) = fs::read_dir(readable) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| folder.join(entry.file_name()))
        .collect();
    paths.sort();
    paths
}

fn subtitles_in(folder: &Path) -> impl Iterator<Item = PathBuf> {
    listing(folder)
        .into_iter()
        .filter(|path| is_subtitle_file(path) && path.is_file())
}

/// The subtitle files that belong to `video`, best first: the same name, the
/// same name with a tag, then the same episode of the same series.
///
/// Looks beside the video and in `Subs`, `Subtitles`, `Sub` or `字幕` folders.
pub fn external_subtitles(video: &Path) -> Vec<PathBuf> {
    let video = scan::tidy(video);
    let name = stem(&video);
    let parent = video.parent().unwrap_or(Path::new(""));
    let wanted = episode(name);

    let mut folders = vec![parent.to_path_buf()];
    for folder in listing(parent) {
        let folder_name = folder.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let named = ["subs", "subtitles", "sub", "字幕"]
            .iter()
            .any(|known| folder_name.eq_ignore_ascii_case(known));
        if named && folder.is_dir() {
            folders.push(folder.join(name));
            folders.push(folder);
        }
    }

    let mut found: Vec<(u8, PathBuf)> = Vec::new();
    for folder in folders {
        // A folder named after the video holds only its subtitles.
        let dedicated = folder.file_name().is_some_and(|n| n == name) && folder != parent;
        for path in subtitles_in(&folder) {
            let candidate = stem(&path);
            let rank = match suffix_after(candidate, name) {
                Some("") => 0,
                Some(rest) if is_tag(rest) => 1,
                _ if same_episode(wanted.as_ref(), episode(candidate).as_ref()) => 2,
                _ if dedicated => 3,
                _ => continue,
            };
            found.push((rank, path));
        }
    }
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

fn same_episode(a: Option<&Episode>, b: Option<&Episode>) -> bool {
    matches!((a, b), (Some(a), Some(b))
        if a.series == b.series && a.number == b.number && a.season == b.season)
}

/// Whether two videos are episodes of one series.
pub fn same_series(a: &Path, b: &Path) -> bool {
    match (episode(stem(a)), episode(stem(b))) {
        // With nothing but a number in the name, only the folder can tell.
        (Some(x), Some(y)) => {
            x.series == y.series
                && x.season == y.season
                && (!x.series.is_empty() || a.parent() == b.parent())
        }
        _ => false,
    }
}

/// The video that a subtitle file most likely belongs to: the one it is named
/// after, else the one with its episode number, else the first.
pub fn anchor_for<'a>(subtitle: &Path, videos: &'a [PathBuf]) -> Option<&'a PathBuf> {
    let name = stem(subtitle);
    let number = episode(name).map(|e| e.number);
    videos
        .iter()
        .find(|video| suffix_after(name, stem(video)).is_some())
        .or_else(|| {
            videos
                .iter()
                .find(|video| number.is_some() && episode(stem(video)).map(|e| e.number) == number)
        })
        .or_else(|| videos.first())
}

/// Given that `subtitle` belongs to `anchor`, finds the matching file for each
/// of `videos`. `None` means no single file matches.
pub fn match_series(anchor: &Path, subtitle: &Path, videos: &[PathBuf]) -> Vec<Option<PathBuf>> {
    let anchor_folder = anchor.parent().unwrap_or(Path::new(""));
    let subtitle_folder = subtitle.parent().unwrap_or(Path::new(""));
    // `Subs/` beside one video means `Subs/` beside each of them.
    let relative = subtitle_folder.strip_prefix(anchor_folder).ok();
    let extension = extension(subtitle);
    let subtitle_stem = stem(subtitle);
    let suffix = suffix_after(subtitle_stem, stem(anchor));
    let numbers = episode(stem(anchor)).zip(episode(subtitle_stem));
    let candidates: Vec<PathBuf> = subtitles_in(subtitle_folder)
        .filter(|path| self::extension(path) == extension)
        .collect();

    videos
        .iter()
        .map(|video| {
            if video == anchor {
                return Some(subtitle.to_owned());
            }
            // Same name plus the same tag.
            if let Some(suffix) = suffix {
                let folder = match relative {
                    Some(relative) => video.parent().unwrap_or(Path::new("")).join(relative),
                    None => subtitle_folder.to_owned(),
                };
                let named = folder.join(format!("{}{suffix}.{extension}", stem(video)));
                if named.is_file() {
                    return Some(named);
                }
            }
            // Same episode number. A fixed offset covers subtitles that count
            // across seasons.
            let (anchor_episode, subtitle_episode) = numbers.as_ref()?;
            if !same_series(anchor, video) {
                return None;
            }
            let this = episode(stem(video))?;
            let number = i64::from(this.number) + i64::from(subtitle_episode.number)
                - i64::from(anchor_episode.number);
            let tail = &subtitle_stem[subtitle_episode.end..];
            let wanted_tags = tags(subtitle_stem);
            let ranked: Vec<(u8, &PathBuf)> = candidates
                .iter()
                .filter_map(|path| {
                    let name = stem(path);
                    let other = episode(name)?;
                    if other.series != subtitle_episode.series
                        || other.season != subtitle_episode.season
                        || i64::from(other.number) != number
                    {
                        return None;
                    }
                    let found_tags = tags(name);
                    let rank = if &name[other.end..] == tail {
                        0
                    } else if found_tags == wanted_tags {
                        1
                    } else if found_tags.is_empty() || wanted_tags.is_empty() {
                        2
                    } else {
                        // Another language or variant.
                        return None;
                    };
                    Some((rank, path))
                })
                .collect();
            let best = ranked.iter().map(|(rank, _)| *rank).min()?;
            let mut at_best = ranked.iter().filter(|(rank, _)| *rank == best);
            let (_, path) = at_best.next()?;
            at_best.next().is_none().then(|| (*path).clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(stem: &str) -> Option<(String, Option<u32>, u32)> {
        episode(stem).map(|e| (e.series, e.season, e.number))
    }

    #[test]
    fn reads_common_naming_styles() {
        for (name, series, season, number) in [
            ("Show.S01E03.1080p.x265", "show", Some(1), 3),
            ("Show 1x07 Title", "show", Some(1), 7),
            ("[Group] Show - 03 [1080p][A1B2C3D4]", "group show", None, 3),
            ("[Group][Show][12v2][BIG5]", "group show", None, 12),
            ("动画 第5话", "动画", None, 5),
            ("Show EP11", "show", None, 11),
            ("Show_E08_HD", "show", None, 8),
            ("Show 04 (BD 1920x1080 HEVC 10bit)", "show", None, 4),
            ("03", "", None, 3),
            ("Studio 60 - 05", "studio 60", None, 5),
        ] {
            assert_eq!(
                read(name),
                Some((series.to_owned(), season, number)),
                "{name}"
            );
        }
        for name in ["Movie", "Movie (2019) 1080p x264", "Holiday 2024 4K"] {
            assert_eq!(read(name), None, "{name}");
        }
    }

    struct Folder(tempfile::TempDir);

    impl Folder {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }
        fn add(&self, name: &str) -> PathBuf {
            let path = self.0.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"").unwrap();
            path
        }
    }

    fn names(paths: Vec<Option<PathBuf>>) -> Vec<Option<String>> {
        paths
            .into_iter()
            .map(|p| p.map(|p| p.file_name().unwrap().to_string_lossy().into_owned()))
            .collect()
    }

    fn some(name: &str) -> Option<String> {
        Some(name.to_owned())
    }

    #[test]
    fn repeats_a_choice_across_a_series_and_keeps_the_language() {
        let dir = Folder::new();
        let videos: Vec<PathBuf> = (1..=3)
            .map(|n| dir.add(&format!("[Raw] Show - {n:02} [1080p].mkv")))
            .collect();
        let other = dir.add("[Raw] Another - 02.mkv");
        for n in 1..=3 {
            dir.add(&format!("fonts and subs/Show.S.{n:02}.sc.ass"));
        }
        for n in 1..=2 {
            dir.add(&format!("fonts and subs/Show.S.{n:02}.tc.ass"));
        }
        let chosen = dir.0.path().join("fonts and subs/Show.S.01.tc.ass");
        let mut all = videos.clone();
        all.push(other);
        assert_eq!(
            names(match_series(&videos[0], &chosen, &all)),
            [
                some("Show.S.01.tc.ass"),
                some("Show.S.02.tc.ass"),
                None,
                None
            ]
        );
    }

    #[test]
    fn follows_an_offset_in_numbering() {
        let dir = Folder::new();
        let videos = vec![dir.add("Show S02E01.mkv"), dir.add("Show S02E02.mkv")];
        dir.add("s/Show - 13.srt");
        dir.add("s/Show - 14.srt");
        let chosen = dir.0.path().join("s/Show - 13.srt");
        assert_eq!(
            names(match_series(&videos[0], &chosen, &videos)),
            [some("Show - 13.srt"), some("Show - 14.srt")]
        );
    }

    #[test]
    fn matches_names_without_numbers() {
        let dir = Folder::new();
        let videos = vec![dir.add("Pilot.mkv"), dir.add("Finale.mkv")];
        let chosen = dir.add("Subs/Pilot.en.srt");
        dir.add("Subs/Finale.en.srt");
        assert_eq!(
            names(match_series(&videos[0], &chosen, &videos)),
            [some("Pilot.en.srt"), some("Finale.en.srt")]
        );
    }

    #[test]
    fn lists_files_beside_the_video_best_first() {
        let dir = Folder::new();
        let video = dir.add("Show.S01E02.mkv");
        dir.add("Show.S01E01.srt");
        dir.add("Show - S01E02.chs.ass");
        dir.add("Show.S01E02.en.srt");
        dir.add("Show.S01E02.srt");
        dir.add("Subs/Show.S01E02/2_English.srt");
        let found = external_subtitles(&video);
        let found: Vec<_> = found
            .iter()
            .map(|p| {
                p.strip_prefix(dir.0.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            found,
            [
                "Show.S01E02.srt",
                "Show.S01E02.en.srt",
                "Show - S01E02.chs.ass",
                "Subs/Show.S01E02/2_English.srt",
            ]
        );
    }
}
