//! Collecting input files. Ports `EXTENSIONS` and `inputs()` from
//! `pocketshift.py`.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Extensions that directory scans pick up. Explicit file arguments are probed
/// whatever they are called.
pub const EXTENSIONS: &str = "\
.264 .265 .266 .3g2 .3ga .3gp .3gpp .3gpp2 .aa3 .aac .ac3 .adts .aif .aifc
.aiff .alac .amr .amv .ape .asf .at3 .au .av1 .avi .awb .bik .caf .dff
.adx .apv .dav .divx .dnxhd .dsf .dts .dtshd .dv .dvr-ms .eac3 .ec3 .f4v .flac .flv .gif .h263
.h264 .h265 .h266 .hevc .ivf .latm .loas .m1p .m1v .m2a .m2p .m2t .m2ts .m2v
.hca .m4a .m4b .m4r .m4v .mj2 .mjpeg .mjpg .mk3d .mka .mkv .mlp .mmv .mod .mov .mp1 .mp2
.mp3 .mp4 .mp4v .mpa .mpc .mpe .mpeg .mpeg1 .mpeg2 .mpg .mpv .mts .mxf .nut
.obu .oga .ogg .ogm .ogv .oma .opus .qoa .qt .r3d .ra .rm .rmvb .roq .sbc
.shn .smk .spdif .sph .spx .tak .thd .thp .tod .trp .truehd .ts .tta .vag
.vc1 .vob .voc .vro .vvc .w64 .wav .wave .wavpack .weba .webm .wma .wmv .wtv .wv
.wve .xvid .y4m";

fn has_media_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            let dotted = format!(".{}", extension.to_lowercase());
            EXTENSIONS.split_whitespace().any(|known| known == dotted)
        })
}

/// Drops `.` components, as Python's `Path` does when it parses a string.
pub(crate) fn tidy(path: &Path) -> PathBuf {
    let tidied: PathBuf = path
        .components()
        .filter(|part| *part != Component::CurDir)
        .collect();
    if tidied.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        tidied
    }
}

/// Like Python's `Path.resolve()`: follows links as far as the path exists and
/// keeps the rest.
pub fn resolve(path: &Path) -> std::io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    for existing in absolute.ancestors() {
        if let Ok(real) = existing.canonicalize() {
            let mut resolved = without_verbatim_prefix(real);
            if let Ok(rest) = absolute.strip_prefix(existing)
                && !rest.as_os_str().is_empty()
            {
                resolved.push(rest);
            }
            return Ok(resolved);
        }
    }
    Ok(absolute)
}

/// Windows canonicalization returns `\\?\C:\…`; show and compare `C:\…`.
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// A comparison key that ignores case where the filesystem usually does.
fn key(path: &Path) -> Vec<String> {
    path.components()
        .map(|part| {
            let text = part.as_os_str().to_string_lossy();
            if cfg!(windows) {
                text.to_lowercase()
            } else {
                text.into_owned()
            }
        })
        .collect()
}

/// Expands directories recursively and removes duplicates.
///
/// Files already inside the output folder `root` (which must be resolved) are
/// skipped, so earlier exports aren't converted again.
pub fn inputs(paths: &[PathBuf], root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for path in paths {
        let path = tidy(path);
        let files = if path.is_dir() {
            // Allow `-o .` and folders nested under the destination.
            let (resolved, root_key) = (key(&resolve(&path)?), key(root));
            let exclude = if resolved.starts_with(&root_key) {
                vec![key(&root.join("MUSIC")), key(&root.join("VIDEO"))]
            } else {
                vec![root_key]
            };
            let mut files = Vec::new();
            walk(&path, &mut files);
            let mut kept = Vec::new();
            for file in files {
                let resolved = key(&resolve(&file)?);
                let excluded = exclude
                    .iter()
                    .any(|folder| resolved.len() > folder.len() && resolved.starts_with(folder));
                if has_media_extension(&file) && !excluded {
                    kept.push(file);
                }
            }
            kept.sort_by_cached_key(|file| key(file));
            kept
        } else {
            vec![path]
        };
        for file in files {
            if seen.insert(key(&resolve(&file)?)) {
                found.push(file);
            }
        }
    }
    Ok(found)
}

/// Collects files below `directory` without following directory links.
/// Unreadable folders are skipped.
fn walk(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = if directory == Path::new(".") {
            PathBuf::from(entry.file_name())
        } else {
            entry.path()
        };
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(&path, files);
        } else if path.is_file() {
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        dir
    }

    fn names(found: &[PathBuf], base: &Path) -> Vec<String> {
        found
            .iter()
            .map(|path| {
                let relative = path.strip_prefix(base).unwrap_or(path);
                relative.to_string_lossy().replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn scans_recursively_by_extension_in_order_without_duplicates() {
        let dir = tree(&["b.MP4", "a.txt", "sub/c.flac", "A2.mkv", "out/done.mp4"]);
        let base = dir.path().to_owned();
        let root = resolve(&base.join("out")).unwrap();
        let explicit = base.join("a.txt");
        let found = inputs(&[base.clone(), explicit.clone(), base.join("b.MP4")], &root).unwrap();
        assert_eq!(
            names(&found, &base),
            ["A2.mkv", "b.MP4", "sub/c.flac", "a.txt"]
        );
    }

    #[test]
    fn writing_into_the_scanned_folder_skips_only_the_export_folders() {
        let dir = tree(&[
            "keep.mp4",
            "VIDEO/done.mp4",
            "MUSIC/done.mp3",
            "x/VIDEO/y.mp4",
        ]);
        let root = resolve(dir.path()).unwrap();
        let found = inputs(&[dir.path().to_owned()], &root).unwrap();
        assert_eq!(names(&found, dir.path()), ["keep.mp4", "x/VIDEO/y.mp4"]);
    }

    #[test]
    fn resolves_paths_that_do_not_exist_yet() {
        let dir = tempfile::tempdir().unwrap();
        let real = resolve(dir.path()).unwrap();
        assert!(!real.to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(
            resolve(&dir.path().join("new").join("folder")).unwrap(),
            real.join("new").join("folder")
        );
    }

    #[test]
    fn tidies_dot_components() {
        assert_eq!(tidy(Path::new("./a/./b")), Path::new("a/b"));
        assert_eq!(tidy(Path::new(".")), Path::new("."));
    }
}
