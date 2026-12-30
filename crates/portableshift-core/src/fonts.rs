//! The bundled fonts, the fonts of this computer, and looking up the fonts a
//! subtitle script names.

use std::env;
use std::path::{Path, PathBuf};

use fontdb::{Database, ID};

use crate::plan::SubtitleFont;
use crate::{Error, Result};

/// Noto Sans CJK Medium (SIL OFL 1.1). One collection holds every regional face.
pub const BUNDLED_FILE: &str = "NotoSansCJK-Medium.ttc";

/// The IBM Plex Sans CJK files (SIL OFL 1.1) as (regular, semibold) pairs for
/// Traditional Chinese, Simplified Chinese and Japanese.
pub const PLEX_TC: [&str; 2] = ["IBMPlexSansTC-Regular.otf", "IBMPlexSansTC-SemiBold.otf"];
/// See [`PLEX_TC`].
pub const PLEX_SC: [&str; 2] = ["IBMPlexSansSC-Regular.otf", "IBMPlexSansSC-SemiBold.otf"];
/// See [`PLEX_TC`].
pub const PLEX_JP: [&str; 2] = ["IBMPlexSansJP-Regular.otf", "IBMPlexSansJP-SemiBold.otf"];

/// A subtitle font as libass is told about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// The name to select it by.
    pub name: String,
    /// The file that holds it, unless it is installed.
    pub file: Option<PathBuf>,
}

/// The file and full name of a bundled font.
fn bundled_face(font: &SubtitleFont) -> Option<(&'static str, &'static str)> {
    Some(match font {
        SubtitleFont::NotoTc => (BUNDLED_FILE, "Noto Sans CJK TC Medium"),
        SubtitleFont::NotoSc => (BUNDLED_FILE, "Noto Sans CJK SC Medium"),
        SubtitleFont::NotoJp => (BUNDLED_FILE, "Noto Sans CJK JP Medium"),
        SubtitleFont::PlexTc => (PLEX_TC[1], "IBM Plex Sans TC SmBld"),
        SubtitleFont::PlexSc => (PLEX_SC[1], "IBM Plex Sans SC SmBld"),
        SubtitleFont::PlexJp => (PLEX_JP[1], "IBM Plex Sans JP SmBld"),
        SubtitleFont::Installed(_) | SubtitleFont::File(_) => return None,
    })
}

/// The names a face has under one id of its name table, with their languages.
fn names(face: &ttf_parser::Face<'_>, id: u16) -> Vec<(u16, String)> {
    face.names()
        .into_iter()
        .filter(|record| record.name_id == id)
        .filter_map(|record| Some((record.language_id, record.to_string()?)))
        .collect()
}

/// The full name of a face, in English if it has one.
fn full_name(data: &[u8], index: u32) -> Option<String> {
    let face = ttf_parser::Face::parse(data, index).ok()?;
    let named = |id: u16| {
        let records = names(&face, id);
        let english = records.iter().position(|(language, _)| *language == 0x0409);
        records
            .into_iter()
            .nth(english.unwrap_or(0))
            .map(|(_, name)| name)
    };
    // Full name, else family.
    named(4)
        .or_else(|| named(1))
        .filter(|name| !name.contains(','))
}

/// The name libass finds an installed family by. Some families are only known
/// to it by the full name of one of their faces.
fn selectable_name(family: &str) -> String {
    let mut database = Database::new();
    database.load_system_fonts();
    // The face that is closest to an upright regular one.
    let regular = database
        .faces()
        .filter(|face| face.families.iter().any(|(name, _)| name == family))
        .min_by_key(|face| {
            (
                face.style != fontdb::Style::Normal,
                face.stretch != fontdb::Stretch::Normal,
                face.weight.0.abs_diff(400),
            )
        });
    regular
        .and_then(|face| {
            database.with_face_data(face.id, |data, index| {
                let parsed = ttf_parser::Face::parse(data, index).ok()?;
                let known = names(&parsed, 1).iter().any(|(_, name)| name == family);
                if known { None } else { full_name(data, index) }
            })?
        })
        .unwrap_or_else(|| family.to_owned())
}

/// Finds `font`. `None` means a bundled font that this installation lacks, so
/// the computer's default applies.
pub fn resolve(font: &SubtitleFont, bundled: Option<&Path>) -> Result<Option<Face>> {
    if let Some((file, name)) = bundled_face(font) {
        let file = bundled.map(|folder| folder.join(file));
        return Ok(file.filter(|file| file.is_file()).map(|file| Face {
            name: name.to_owned(),
            file: Some(file),
        }));
    }
    match font {
        SubtitleFont::Installed(family) => Ok(Some(Face {
            name: selectable_name(family),
            file: None,
        })),
        SubtitleFont::File(path) => {
            let unreadable = || Error::FontUnreadable(path.display().to_string());
            let data = std::fs::read(path).map_err(|_| unreadable())?;
            Ok(Some(Face {
                name: full_name(&data, 0).ok_or_else(unreadable)?,
                file: Some(std::path::absolute(path).map_err(|_| unreadable())?),
            }))
        }
        _ => Ok(None),
    }
}

/// The family names installed on this computer, in name order.
pub fn installed_families() -> Vec<String> {
    let mut database = Database::new();
    database.load_system_fonts();
    let mut names: Vec<String> = database
        .faces()
        // The first name is the English one.
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        // Vertical variants, and names FFmpeg's style list can't carry.
        .filter(|name| !name.starts_with(['@', '.']) && !name.contains(','))
        .collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names.dedup();
    names
}

/// The folder that holds [`BUNDLED_FILE`]: `PORTABLESHIFT_FONTS`, then `fonts`
/// beside the program, then the macOS bundle's `Resources/fonts`.
pub fn bundled_dir() -> Option<PathBuf> {
    let mut folders: Vec<PathBuf> = env::var_os("PORTABLESHIFT_FONTS")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    if let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        folders.push(dir.join("fonts"));
        if let Some(contents) = dir.parent() {
            folders.push(contents.join("Resources").join("fonts"));
        }
    }
    // A development build also finds the font that packaging/fonts/fetch.sh got.
    if cfg!(debug_assertions) {
        folders.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/fonts"));
    }
    folders
        .into_iter()
        .find(|folder| folder.join(BUNDLED_FILE).is_file())
        .and_then(|folder| std::path::absolute(folder).ok())
}

/// The fonts libass could find: the system's and those in extra folders.
pub struct FontSet(Database);

impl FontSet {
    /// Loads the installed fonts and every font file in `folders`.
    pub fn load(folders: &[&Path]) -> Self {
        let mut database = Database::new();
        database.load_system_fonts();
        for folder in folders {
            database.load_fonts_dir(folder);
        }
        Self(database)
    }

    /// Faces called `name`, by family, PostScript name or full name.
    fn find(&self, name: &str) -> Vec<ID> {
        // A leading @ asks for vertical text.
        let wanted = name.trim().trim_start_matches('@').to_lowercase();
        let same = |other: &str| other.to_lowercase() == wanted;
        let listed: Vec<ID> = self
            .0
            .faces()
            .filter(|face| {
                same(&face.post_script_name) || face.families.iter().any(|(family, _)| same(family))
            })
            .map(|face| face.id)
            .collect();
        if !listed.is_empty() {
            return listed;
        }
        // Full names ("Some Font Bold") are only in each file's name table.
        self.0
            .faces()
            .filter(|face| {
                self.0
                    .with_face_data(face.id, |data, index| {
                        let Ok(parsed) = ttf_parser::Face::parse(data, index) else {
                            return false;
                        };
                        parsed.names().into_iter().any(|record| {
                            matches!(record.name_id, 1 | 4)
                                && record.to_string().is_some_and(|value| same(&value))
                        })
                    })
                    .unwrap_or(false)
            })
            .map(|face| face.id)
            .collect()
    }

    /// Whether a font called `name` exists and has every one of `characters`.
    pub fn usable(&self, name: &str, characters: &str) -> bool {
        self.find(name).into_iter().any(|id| {
            self.0
                .with_face_data(id, |data, index| {
                    ttf_parser::Face::parse(data, index)
                        .is_ok_and(|face| characters.chars().all(|c| face.glyph_index(c).is_some()))
                })
                .unwrap_or(false)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_font_resolves_to_a_face_that_can_be_found() {
        let Some(folder) = bundled_dir() else {
            eprintln!("skipped: run packaging/fonts/fetch.sh for the bundled fonts");
            return;
        };
        let fonts = FontSet::load(&[&folder]);
        for font in SubtitleFont::BUNDLED {
            let face = resolve(&font, Some(&folder)).unwrap().expect("bundled");
            let file = face.file.expect("has a file");
            assert!(file.is_file(), "{font}");
            assert!(
                fonts.usable(&face.name, "字かなAbg"),
                "{font}: {}",
                face.name
            );
            // The same file chosen by hand is read under a name libass knows.
            let by_hand = resolve(&SubtitleFont::File(file), None).unwrap().unwrap();
            assert!(
                fonts.usable(&by_hand.name, "Abg"),
                "{font}: {}",
                by_hand.name
            );
        }
        assert!(!fonts.usable("No Such Font 7431", ""));
    }

    #[test]
    fn codes_families_and_files_round_trip() {
        for font in SubtitleFont::BUNDLED {
            assert_eq!(font.to_string().parse::<SubtitleFont>().unwrap(), font);
        }
        assert_eq!(
            "Segoe UI".parse::<SubtitleFont>().unwrap(),
            SubtitleFont::Installed("Segoe UI".into())
        );
        assert_eq!(
            "a/b.OTF".parse::<SubtitleFont>().unwrap(),
            SubtitleFont::File("a/b.OTF".into())
        );
        assert!("a, b".parse::<SubtitleFont>().is_err());
        assert!("".parse::<SubtitleFont>().is_err());
        let missing = SubtitleFont::File("no-such-font.ttf".into());
        assert!(matches!(
            resolve(&missing, None),
            Err(Error::FontUnreadable(_))
        ));
    }
}
