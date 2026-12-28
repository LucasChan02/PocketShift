//! Output file names. Ports `output_stem()` and `unique_name()` from `media.py`.

use std::collections::HashSet;

/// Longest stem in UTF-8 bytes.
const MAX_STEM_BYTES: usize = 160;
const FALLBACK_STEM: &str = "Media";

/// Makes a single short FAT-friendly component from a file name or path, also
/// safe inside a ZIP.
///
/// Both `/` and `\` separate components, on every platform.
pub fn output_stem(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = without_extension(name)
        .chars()
        .map(|c| match c {
            '\0'..='\x1f' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            other => other,
        })
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']);
    let cut = &cleaned[..cleaned.floor_char_boundary(MAX_STEM_BYTES)];
    let stem = match cut.trim_end_matches([' ', '.']) {
        "" => FALLBACK_STEM,
        stem => stem,
    };
    if is_reserved_device(stem) {
        format!("_{stem}")
    } else {
        stem.to_owned()
    }
}

/// Like Python's `Path.stem`: the dot starts an extension only if something
/// other than dots comes before it.
fn without_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if name[..dot].contains(|c| c != '.') => &name[..dot],
        _ => name,
    }
}

/// DOS device names are reserved on Windows, with or without an extension.
fn is_reserved_device(stem: &str) -> bool {
    let base = stem.split('.').next().unwrap_or(stem).to_ascii_lowercase();
    match base.as_bytes() {
        b"con" | b"prn" | b"aux" | b"nul" => true,
        [b'c', b'o', b'm', digit] | [b'l', b'p', b't', digit] => (b'1'..=b'9').contains(digit),
        _ => false,
    }
}

/// Case-folds a name for comparison on a case-insensitive filesystem.
///
/// Approximates Python's `str.casefold()` by upper- then lower-casing each
/// character, which also equates `ß` with `ss` and `ς` with `σ`.
fn fold(name: &str) -> String {
    name.chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect()
}

/// The names already used in one destination folder or archive.
#[derive(Clone, Debug, Default)]
pub struct NameSet(HashSet<String>);

impl NameSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks a name as taken.
    pub fn insert(&mut self, name: &str) {
        self.0.insert(fold(name));
    }

    /// Returns `stem + extension`, numbered if needed, and marks it as taken.
    pub fn unique(&mut self, stem: &str, extension: &str) -> String {
        let mut name = format!("{stem}{extension}");
        let mut number = 1_u32;
        while !self.0.insert(fold(&name)) {
            number += 1;
            name = format!("{stem} ({number}){extension}");
        }
        name
    }
}

impl<S: AsRef<str>> FromIterator<S> for NameSet {
    fn from_iter<I: IntoIterator<Item = S>>(names: I) -> Self {
        let mut set = Self::new();
        for name in names {
            set.insert(name.as_ref());
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_last_component_without_its_extension() {
        assert_eq!(output_stem("Movie.mkv"), "Movie");
        assert_eq!(output_stem("../../etc/passwd"), "passwd");
        assert_eq!(output_stem(r"C:\Videos\My.Clip.mp4"), "My.Clip");
        assert_eq!(output_stem(".hidden"), "hidden");
        assert_eq!(output_stem("..a"), "a");
        assert_eq!(output_stem("archive.tar.gz"), "archive.tar");
    }

    #[test]
    fn replaces_characters_fat_rejects() {
        assert_eq!(output_stem("a<b>c:d\"e|f?g*h\ti.mp3"), "a_b_c_d_e_f_g_h_i");
        assert_eq!(output_stem(" . spaced . .mp3"), "spaced");
    }

    #[test]
    fn never_returns_an_empty_name() {
        for name in ["", "/", "..", " . ", "folder/"] {
            assert_eq!(output_stem(name), "Media", "{name:?}");
        }
    }

    #[test]
    fn prefixes_reserved_device_names() {
        assert_eq!(output_stem("CON.mp4"), "_CON");
        assert_eq!(output_stem("lpt9"), "_lpt9");
        assert_eq!(output_stem("aux.backup.wav"), "_aux.backup");
        for fine in ["com0", "com10", "console", "my con"] {
            assert_eq!(output_stem(fine), fine);
        }
    }

    #[test]
    fn caps_the_stem_at_160_bytes_on_a_character_boundary() {
        assert_eq!(output_stem(&"a".repeat(500)).len(), 160);
        // Three bytes each: 53 fit, a 54th would end at byte 162.
        assert_eq!(output_stem(&"€".repeat(100)), "€".repeat(53));
        // Trimming happens again after the cut.
        let name = format!("{}. tail.mp4", "a".repeat(159));
        assert_eq!(output_stem(&name), "a".repeat(159));
    }

    #[test]
    fn numbers_duplicates_ignoring_case() {
        let mut names: NameSet = ["MOVIE.mp4", "Straße.MP3"].into_iter().collect();
        assert_eq!(names.unique("movie", ".MP4"), "movie (2).MP4");
        assert_eq!(names.unique("Movie", ".MP4"), "Movie (3).MP4");
        assert_eq!(names.unique("STRASSE", ".MP3"), "STRASSE (2).MP3");
        assert_eq!(names.unique("Other", ".MP4"), "Other.MP4");
    }
}
