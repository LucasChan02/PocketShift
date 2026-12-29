//! The bundled Chinese, Japanese and Korean font, and looking up the fonts a
//! subtitle script names.

use std::env;
use std::path::{Path, PathBuf};

use fontdb::{Database, ID};

use crate::plan::SubtitleFont;

/// Noto Sans CJK Medium (SIL OFL 1.1). One collection holds every regional face.
pub const BUNDLED_FILE: &str = "NotoSansCJK-Medium.ttc";

/// The full name libass selects a bundled face by.
pub fn face_name(font: SubtitleFont) -> &'static str {
    match font {
        SubtitleFont::Tc => "Noto Sans CJK TC Medium",
        SubtitleFont::Sc => "Noto Sans CJK SC Medium",
        SubtitleFont::Jp => "Noto Sans CJK JP Medium",
    }
}

/// The folder that holds [`BUNDLED_FILE`]: `POCKETSHIFT_FONTS`, then `fonts`
/// beside the program, then the macOS bundle's `Resources/fonts`.
pub fn bundled_dir() -> Option<PathBuf> {
    let mut folders: Vec<PathBuf> = env::var_os("POCKETSHIFT_FONTS")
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
    fn finds_each_bundled_face_by_its_full_name() {
        let Some(folder) = bundled_dir() else {
            eprintln!("skipped: run packaging/fonts/fetch.sh for the bundled font");
            return;
        };
        let fonts = FontSet::load(&[&folder]);
        for font in [SubtitleFont::Tc, SubtitleFont::Sc, SubtitleFont::Jp] {
            assert!(
                fonts.usable(face_name(font), "繁體简体かな한글"),
                "{font:?}"
            );
        }
        assert!(!fonts.usable("No Such Font 7431", ""));
    }
}
