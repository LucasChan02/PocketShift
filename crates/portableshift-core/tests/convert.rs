//! Whole conversions with a real FFmpeg. Skipped, with a note, without one.
//!
//! Sources are a second or two long so that the slow presets stay quick.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use portableshift_core::convert::{Converted, Destination};
use portableshift_core::encode::{CancelToken, Engine, thumbnail_path};
use portableshift_core::info::inspect;
use portableshift_core::plan::{
    Effort, Framing, Mode, MusicFormat, Quality, Settings, Subtitle, SubtitleFont, SubtitleMode,
    SubtitleSize, Tune,
};
use portableshift_core::tools::Tools;
use portableshift_core::tracks::{Choices, SubtitleChoice};
use portableshift_core::tuning::{RateControl, Tuning};
use portableshift_core::{Error, fonts};

fn engine() -> Option<Engine> {
    let tools = Tools::locate().ok()?;
    tools.check_features().ok()?;
    Some(Engine::new(tools))
}

macro_rules! require_engine {
    () => {
        match engine() {
            Some(engine) => engine,
            None => {
                eprintln!("skipped: FFmpeg with libx264 is not available");
                return;
            }
        }
    };
}

fn ffmpeg(engine: &Engine, target: &Path, args: &[&str]) {
    let status = Command::new(&engine.tools.ffmpeg)
        .args(["-nostdin", "-v", "error", "-y"])
        .args(args)
        .arg(target)
        .status()
        .expect("ffmpeg starts");
    assert!(status.success(), "ffmpeg failed for {}", target.display());
}

/// Picture and tone, one second long.
fn clip(engine: &Engine, path: &Path, size: &str, extra: &[&str]) {
    let picture = format!("testsrc2=size={size}:rate=30:duration=1");
    let mut args = vec!["-f", "lavfi", "-i", &picture];
    args.extend(["-f", "lavfi", "-i", "sine=sample_rate=48000:duration=1"]);
    args.extend(["-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac"]);
    args.extend(extra);
    ffmpeg(engine, path, &args);
}

fn settings(mode: Mode, quality: Quality) -> Settings {
    Settings::new(mode, quality, Framing::Fit, SubtitleMode::Default).unwrap()
}

struct Output {
    done: Converted,
    progress: Vec<f64>,
}

fn convert(engine: &Engine, file: &Path, settings: Settings, root: &Path) -> Output {
    let destination = Destination {
        root: root.to_owned(),
        stage_locally: false,
    };
    let mut progress = Vec::new();
    let done = engine
        .convert(
            file,
            settings,
            &Choices::default(),
            &destination,
            &mut |fraction| progress.push(fraction),
            &CancelToken::new(),
        )
        .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    assert_eq!(progress.last(), Some(&1.0));
    assert!(progress.windows(2).all(|p| p[0] <= p[1]), "{progress:?}");
    Output { done, progress }
}

fn entries(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

const SRT: &str = "1\n00:00:00,000 --> 00:00:01,000\nHello\n";

#[test]
fn two_pass_video_with_subtitles_then_a_remux_of_the_result() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    // Characters that must survive both levels of filter escaping.
    let stem = "O'Brien [1], a;b é";
    let source = dir.path().join(format!("{stem}.mkv"));
    clip(&engine, &source, "640x360", &[]);
    fs::write(dir.path().join(format!("{stem}.en.srt")), SRT).unwrap();

    let first = convert(
        &engine,
        &source,
        settings(Mode::Video, Quality::Balanced),
        &out,
    );
    assert!(first.done.plan.two_pass());
    if engine.context.caps.subtitles {
        assert!(matches!(first.done.plan.subtitle, Some(Subtitle::File(_))));
    }
    assert_eq!(
        first.done.path,
        out.join("VIDEO").join(format!("{stem}.MP4"))
    );
    assert!(thumbnail_path(&first.done.path).is_file());
    assert!(first.progress.len() > 1);
    // Nothing but the pair is left behind.
    assert_eq!(
        entries(&out.join("VIDEO")),
        [format!("{stem}.MP4"), format!("{stem}.THM")]
    );

    let thumbnail = inspect(&engine.tools, &first.done.path).unwrap();
    assert_eq!(thumbnail.major_brand.as_deref(), Some("MSNV"));

    // Our own export is PSP-compatible, so Best quality copies it.
    let again = convert(
        &engine,
        &first.done.path,
        settings(Mode::Video, Quality::Best),
        &out,
    );
    assert!(again.done.plan.preserve_video);
    assert_eq!(
        again.done.path,
        out.join("VIDEO").join(format!("{stem} (2).MP4"))
    );
    assert!(thumbnail_path(&again.done.path).is_file());
}

#[test]
fn embedded_text_subtitles_and_a_silent_source() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let srt = dir.path().join("text.srt");
    fs::write(&srt, SRT).unwrap();
    let source = dir.path().join("it's [subbed].mkv");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=25:duration=1",
            "-i",
            srt.to_str().unwrap(),
            "-map",
            "0:v",
            "-map",
            "1:s",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:s",
            "srt",
            "-disposition:s:0",
            "forced",
        ],
    );
    fs::remove_file(&srt).unwrap();
    let result = convert(
        &engine,
        &source,
        settings(Mode::Video, Quality::Compact),
        &out,
    );
    let plan = &result.done.plan;
    assert_eq!(plan.audio, None);
    if engine.context.caps.subtitles {
        assert!(matches!(
            plan.subtitle,
            Some(Subtitle::Text { order: 0, .. })
        ));
    }
    let info = inspect(&engine.tools, &result.done.path).unwrap();
    assert_eq!(info.audio.len(), 1, "a silent track is added");
}

#[test]
fn hdr_video_is_tone_mapped() {
    let engine = require_engine!();
    if !(engine.context.caps.zscale && engine.context.caps.tonemap) {
        eprintln!("skipped: no zscale/tonemap");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("hdr.mkv");
    clip(
        &engine,
        &source,
        "640x360",
        &["-vf", "format=yuv420p10le,setparams=color_trc=smpte2084"],
    );
    let result = convert(
        &engine,
        &source,
        settings(Mode::Video, Quality::Best),
        dir.path(),
    );
    assert!(result.done.plan.hdr);
    let info = inspect(&engine.tools, &result.done.path).unwrap();
    assert_eq!(info.video[0].color_primaries.as_deref(), Some("bt709"));
    assert_eq!(info.video[0].color_transfer.as_deref(), Some("bt709"));
}

#[test]
fn music_with_cover_art_copying_and_pcm() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let cover = dir.path().join("cover.png");
    ffmpeg(
        &engine,
        &cover,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=500x400",
            "-frames:v",
            "1",
        ],
    );
    let source = dir.path().join("Song.flac");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=sample_rate=48000:duration=2",
            "-i",
            cover.to_str().unwrap(),
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:v",
            "copy",
            "-disposition:v",
            "attached_pic",
            "-metadata",
            "title=A Song",
        ],
    );

    let mp3 = convert(&engine, &source, settings(Mode::Audio, Quality::Best), &out);
    assert!(mp3.done.plan.cover.is_some() && !mp3.done.plan.preserved());
    assert_eq!(mp3.done.path, out.join("MUSIC").join("Song.MP3"));
    let info = inspect(&engine.tools, &mp3.done.path).unwrap();
    assert_eq!(info.title.as_deref(), Some("A Song"));
    assert!(info.video.iter().any(|v| v.artwork));

    // The exported MP3 is eligible for copying.
    let copy = convert(
        &engine,
        &mp3.done.path,
        settings(Mode::Audio, Quality::Best),
        &out,
    );
    assert!(copy.done.plan.preserve_mp3);

    let m4a_source = dir.path().join("tone.m4a");
    ffmpeg(
        &engine,
        &m4a_source,
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=sample_rate=44100:duration=2",
            "-ac",
            "2",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
        ],
    );
    let m4a = convert(
        &engine,
        &m4a_source,
        settings(Mode::Audio, Quality::Best),
        &out,
    );
    assert!(m4a.done.plan.preserve_aac);
    assert_eq!(m4a.done.path, out.join("MUSIC").join("tone.M4A"));

    let wav = convert(&engine, &source, settings(Mode::Audio, Quality::Pcm), &out);
    assert_eq!(wav.done.path, out.join("MUSIC").join("Song.WAV"));
}

#[test]
fn cancelling_stops_ffmpeg_and_leaves_nothing_behind() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let source = dir.path().join("long.mkv");
    // Long enough that the veryslow preset cannot finish first.
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=30:duration=60",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
        ],
    );
    let destination = Destination {
        root: out.clone(),
        stage_locally: false,
    };
    let cancel = CancelToken::new();
    let mut calls = 0;
    let result = engine.convert(
        &source,
        settings(Mode::Video, Quality::Best),
        &Choices::default(),
        &destination,
        &mut |_| {
            calls += 1;
            cancel.cancel();
        },
        &cancel,
    );
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(calls >= 1);
    assert_eq!(entries(&out.join("VIDEO")), Vec::<String>::new());
}

#[test]
fn staging_locally_moves_the_pair_and_failures_are_reported() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("clip.mp4");
    clip(&engine, &source, "320x240", &[]);
    let destination = Destination {
        root: dir.path().join("stick"),
        stage_locally: true,
    };
    let settings = settings(Mode::Video, Quality::Best);
    let cancel = CancelToken::new();
    let done = engine
        .convert(
            &source,
            settings.clone(),
            &Choices::default(),
            &destination,
            &mut |_| {},
            &cancel,
        )
        .unwrap();
    assert!(done.path.is_file() && thumbnail_path(&done.path).is_file());
    assert_eq!(entries(&destination.root.join("VIDEO")).len(), 2);

    let missing: PathBuf = dir.path().join("missing.mp4");
    let result = engine.convert(
        &missing,
        settings,
        &Choices::default(),
        &destination,
        &mut |_| {},
        &cancel,
    );
    assert!(matches!(result, Err(Error::FileNotFound)));
}

/// The frame half a second in, as grey levels.
fn frame(engine: &Engine, video: &Path) -> Vec<u8> {
    let info = inspect(&engine.tools, video).unwrap();
    let track = &info.video[0];
    let (width, height) = (track.width.unwrap(), track.height.unwrap());
    let output = Command::new(&engine.tools.ffmpeg)
        .args(["-nostdin", "-v", "error", "-ss", "0.5", "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-"])
        .output()
        .expect("ffmpeg starts");
    assert_eq!(output.stdout.len(), (width * height) as usize);
    output.stdout
}

/// Bright pixels in that frame: subtitle text on black.
fn lit_pixels(engine: &Engine, video: &Path) -> usize {
    frame(engine, video)
        .iter()
        .filter(|&&level| level > 180)
        .count()
}

#[test]
fn bundled_installed_and_chosen_fonts_are_the_ones_drawn() {
    let engine = require_engine!();
    let Some(folder) = fonts::bundled_dir() else {
        eprintln!("skipped: needs the bundled fonts (packaging/fonts/fetch.sh)");
        return;
    };
    if !engine.context.caps.subtitles {
        eprintln!("skipped: FFmpeg has no libass");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("clip.mkv");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=black:s=640x360:r=30:d=1",
            "-c:v",
            "libx264",
        ],
    );
    fs::write(
        dir.path().join("clip.srt"),
        "1\n00:00:00,000 --> 00:00:01,000\nQuick brown fox 123 繁體中文\n",
    )
    .unwrap();
    let render = |name: &str, font: SubtitleFont| {
        let settings =
            settings(Mode::Video, Quality::Best).with_subtitle_style(SubtitleSize::Large, font);
        let output = convert(&engine, &source, settings, &dir.path().join(name));
        assert!(lit_pixels(&engine, &output.done.path) > 100, "{name}");
        frame(&engine, &output.done.path)
    };
    let differing = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .filter(|(a, b)| a.abs_diff(**b) > 96)
            .count()
    };

    let noto = render("noto", SubtitleFont::NotoTc);
    let plex = render("plex", SubtitleFont::PlexTc);
    assert!(differing(&noto, &plex) > 100);

    // A copy of the same font, picked as a file, from an awkward path.
    let chosen = dir.path().join("my fonts [1], a;b").join("chosen.otf");
    fs::create_dir(chosen.parent().unwrap()).unwrap();
    fs::copy(folder.join(fonts::PLEX_TC[1]), &chosen).unwrap();
    let from_file = render("file", SubtitleFont::File(chosen));
    assert!(differing(&plex, &from_file) < 20);

    let installed = fonts::installed_families();
    let Some(family) = ["Courier New", "DejaVu Sans Mono", "Courier"]
        .into_iter()
        .find(|name| installed.iter().any(|family| family == name))
    else {
        eprintln!("skipped the installed font: no known family on this computer");
        return;
    };
    let system = render("installed", SubtitleFont::Installed(family.into()));
    assert!(differing(&noto, &system) > 100);
    assert!(differing(&plex, &system) > 100);
}

#[test]
fn legacy_encoded_subtitles_stay_visible_in_fit_and_fill() {
    let engine = require_engine!();
    if !engine.context.caps.subtitles {
        eprintln!("skipped: FFmpeg has no libass");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // 4:3, where cropping to fill the screen removes the bottom of the frame.
    let source = dir.path().join("Old show - 01.mkv");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=black:s=640x480:r=30:d=1",
            "-c:v",
            "libx264",
        ],
    );
    let srt = "1\n00:00:00,000 --> 00:00:01,000\n这是一个中文字幕 SUBTITLE\n";
    let gbk = encoding_rs::GBK.encode(srt).0.into_owned();
    assert!(std::str::from_utf8(&gbk).is_err());
    fs::write(dir.path().join("Old show - 01.srt"), &gbk).unwrap();

    for framing in [Framing::Fit, Framing::Fill] {
        let out = dir.path().join(format!("{framing:?}"));
        let settings =
            Settings::new(Mode::Video, Quality::Best, framing, SubtitleMode::Default).unwrap();
        let output = convert(&engine, &source, settings, &out);
        assert!(output.done.plan.subtitled());
        assert!(lit_pixels(&engine, &output.done.path) > 60, "{framing:?}");
    }
}

#[test]
fn a_chosen_audio_track_and_subtitle_track_are_used() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let subtitle = dir.path().join("lines.srt");
    fs::write(&subtitle, SRT).unwrap();
    let source = dir.path().join("two.mkv");
    let subtitle_path = subtitle.to_str().unwrap();
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=black:s=640x360:r=30:d=1",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=300:duration=1",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=cl=stereo:d=1",
            "-i",
            subtitle_path,
            "-i",
            subtitle_path,
            "-map",
            "0",
            "-map",
            "1",
            "-map",
            "2",
            "-map",
            "3",
            "-map",
            "4",
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
            "-c:s",
            "srt",
            "-t",
            "1",
        ],
    );
    let tracks = engine.tracks(&source).unwrap();
    assert_eq!((tracks.audio.len(), tracks.subtitles.len()), (2, 2));
    let choices = Choices {
        audio_track: Some(tracks.audio[1].stream),
        subtitle: Some(SubtitleChoice::Track(tracks.subtitles[1].stream)),
    };
    let destination = Destination {
        root: dir.path().join("out"),
        stage_locally: false,
    };
    let done = engine
        .convert(
            &source,
            settings(Mode::Video, Quality::Compact),
            &choices,
            &destination,
            &mut |_| {},
            &CancelToken::new(),
        )
        .unwrap();
    assert_eq!(done.plan.audio, choices.audio_track);
    assert!(matches!(
        done.plan.subtitle,
        Some(Subtitle::Text { order: 1, .. })
    ));
}

#[test]
fn the_size_setting_changes_plain_and_styled_subtitles() {
    let engine = require_engine!();
    if !engine.context.caps.subtitles || engine.context.fonts.is_none() {
        eprintln!("skipped: needs libass and the bundled font (packaging/fonts/fetch.sh)");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let black = ["-f", "lavfi", "-i", "color=black:s=1280x720:r=30:d=1"];
    let plain = dir.path().join("plain.mkv");
    ffmpeg(
        &engine,
        &plain,
        &[&black[..], &["-c:v", "libx264"]].concat(),
    );
    fs::write(
        dir.path().join("plain.srt"),
        "1\n00:00:00,000 --> 00:00:01,000\n繁體中文字幕測試\n",
    )
    .unwrap();

    // A 1080-line script with tiny dialogue in a font nobody has, stored in an
    // MKV with an attached file, so the track and fonts must be extracted.
    let script = dir.path().join("track.ass");
    fs::write(
        &script,
        "[Script Info]\nPlayResX: 1920\nPlayResY: 1080\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, Alignment, MarginV\n\
         Style: Default,No Such Font 7431,24,&H00FFFFFF,2,30\n\n[Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
         Dialogue: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,繁體中文字幕測試\n",
    )
    .unwrap();
    let attached = dir.path().join("attached.bin");
    fs::write(&attached, b"not really a font").unwrap();
    let styled = dir.path().join("styled.mkv");
    let script_path = script.to_str().unwrap().to_owned();
    let attached_path = attached.to_str().unwrap().to_owned();
    ffmpeg(
        &engine,
        &styled,
        &[
            &black[..],
            &[
                "-i",
                &script_path,
                "-map",
                "0",
                "-map",
                "1",
                "-c:v",
                "libx264",
                "-c:s",
                "ass",
            ],
            &["-disposition:s:0", "default", "-attach", &attached_path],
            &["-metadata:s:t", "mimetype=application/x-truetype-font"],
        ]
        .concat(),
    );

    for source in [&plain, &styled] {
        let lit = [SubtitleSize::Small, SubtitleSize::Large].map(|size| {
            let settings = settings(Mode::Video, Quality::Best)
                .with_subtitle_style(size, SubtitleFont::NotoSc);
            let out = dir.path().join(size.as_str());
            let output = convert(&engine, source, settings, &out);
            assert!(output.done.plan.subtitled());
            lit_pixels(&engine, &output.done.path)
        });
        assert!(lit[0] > 100, "{}: {lit:?}", source.display());
        assert!(lit[1] > lit[0] * 13 / 10, "{}: {lit:?}", source.display());
    }
}

#[test]
fn the_ends_of_every_tuning_range_give_files_that_pass_the_checks() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("clip.mp4");
    clip(&engine, &source, "640x360", &[]);
    let least = Tuning {
        rate: Some(RateControl::Quality(32)),
        peak_kbps: Some(768),
        sound_kbps: Some(64),
        effort: Some(Effort::Fast),
        keyframe: Some(30),
        refs: Some(1),
        bframes: Some(0),
        ..Tuning::default()
    };
    let most = Tuning {
        rate: Some(RateControl::Quality(12)),
        peak_kbps: Some(10_000),
        sound_kbps: Some(256),
        effort: Some(Effort::VerySlow),
        keyframe: Some(300),
        refs: Some(3),
        bframes: Some(16),
        ..Tuning::default()
    };
    // B-frames make x264 declare two reference frames even when asked for one.
    let average = Tuning {
        rate: Some(RateControl::Average(8000)),
        refs: Some(1),
        bframes: Some(3),
        ..Tuning::default()
    };
    for (name, tuning) in [("least", least), ("most", most), ("average", average)] {
        let settings = settings(Mode::Video, Quality::Best)
            .with_tuning(tuning)
            .unwrap();
        let output = convert(&engine, &source, settings, &dir.path().join(name));
        let two_pass = matches!(tuning.rate, Some(RateControl::Average(_)));
        assert_eq!(output.done.plan.two_pass(), two_pass, "{name}");
        assert!(!output.done.plan.preserved(), "{name}");
    }
}

#[test]
fn a_tuned_video_is_encoded_again_instead_of_copied() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("clip.mp4");
    clip(&engine, &source, "480x272", &[]);
    let best = settings(Mode::Video, Quality::Best);
    let first = convert(&engine, &source, best.clone(), &dir.path().join("first"));
    let second = convert(
        &engine,
        &first.done.path,
        best.clone(),
        &dir.path().join("second"),
    );
    assert!(second.done.plan.preserve_video);
    let tuned = best
        .with_tuning(Tuning {
            keyframe: Some(90),
            ..Tuning::default()
        })
        .unwrap();
    let third = convert(&engine, &first.done.path, tuned, &dir.path().join("third"));
    assert!(!third.done.plan.preserved());
}

#[test]
fn a_compatible_video_smaller_than_the_screen_is_copied_at_its_own_size() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("small.mp4");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=30:duration=1",
            "-f",
            "lavfi",
            "-i",
            "sine=sample_rate=48000:duration=1",
            "-c:v",
            "libx264",
            "-profile:v",
            "main",
            "-pix_fmt",
            "yuv420p",
            "-refs",
            "3",
            "-bf",
            "1",
            "-x264-params",
            "b-pyramid=none",
            "-c:a",
            "aac",
            "-ac",
            "2",
            "-f",
            "psp",
        ],
    );
    let output = convert(
        &engine,
        &source,
        settings(Mode::Video, Quality::Best),
        &dir.path().join("out"),
    );
    assert!(output.done.plan.preserve_video);
    let info = inspect(&engine.tools, &output.done.path).unwrap();
    assert_eq!(
        (info.video[0].width, info.video[0].height),
        (Some(320), Some(240))
    );
}

#[test]
fn music_as_aac_and_at_a_chosen_bit_rate() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let cover = dir.path().join("cover.png");
    ffmpeg(
        &engine,
        &cover,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=500x400",
            "-frames:v",
            "1",
        ],
    );
    let source = dir.path().join("Song.flac");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=sample_rate=48000:duration=2",
            "-i",
            cover.to_str().unwrap(),
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:v",
            "copy",
            "-disposition:v",
            "attached_pic",
        ],
    );
    let tuned = |quality, music_kbps, music_format| {
        settings(Mode::Audio, quality)
            .with_tuning(Tuning {
                music_kbps,
                music_format,
                ..Tuning::default()
            })
            .unwrap()
    };

    let aac = convert(
        &engine,
        &source,
        tuned(Quality::Best, Some(320), MusicFormat::Aac),
        &out,
    );
    assert_eq!(aac.done.path, out.join("MUSIC").join("Song.M4A"));
    assert!(
        inspect(&engine.tools, &aac.done.path)
            .unwrap()
            .video
            .iter()
            .any(|v| v.artwork)
    );

    // Best copies a compatible file of the chosen type, and no other.
    let best_aac = tuned(Quality::Best, None, MusicFormat::Aac);
    let copy = convert(&engine, &aac.done.path, best_aac.clone(), &out);
    assert!(copy.done.plan.preserve_aac);
    let mp3 = convert(&engine, &source, settings(Mode::Audio, Quality::Best), &out);
    let converted = convert(&engine, &mp3.done.path, best_aac, &out);
    assert!(!converted.done.plan.preserved());
    assert_eq!(converted.done.path.extension().unwrap(), "M4A");

    // A chosen bit rate is always encoded, and is checked exactly for MP3.
    let smaller = convert(
        &engine,
        &mp3.done.path,
        tuned(Quality::Best, Some(96), MusicFormat::Mp3),
        &out,
    );
    assert!(!smaller.done.plan.preserved());
}

#[test]
fn the_reference_video_shape_is_unpadded_main_with_three_refs_and_one_b_frame() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    for (size, expected) in [
        ("1280x720", (480, 270)),
        ("640x480", (362, 272)),
        ("1920x1080", (480, 270)),
    ] {
        let source = dir.path().join(format!("{size}.mkv"));
        clip(&engine, &source, size, &[]);
        let output = convert(
            &engine,
            &source,
            settings(Mode::Video, Quality::Best),
            &dir.path().join(format!("out-{size}")),
        );
        let info = inspect(&engine.tools, &output.done.path).unwrap();
        let video = &info.video[0];
        assert_eq!(
            (video.width, video.height),
            (Some(expected.0), Some(expected.1)),
            "{size}"
        );
        assert_eq!(video.profile.as_deref(), Some("Main"));
        assert_eq!(video.level, Some(21), "{size}: auto level");
        assert_eq!(video.h264_sps.as_ref().unwrap().max_num_ref_frames, 3);
        assert_eq!(video.has_b_frames, Some(1));
        assert_eq!(video.color_primaries.as_deref(), Some("bt709"));
        assert_eq!(video.color_transfer.as_deref(), Some("bt709"));
    }
}

#[test]
fn tune_is_applied_and_the_source_frame_rate_is_kept() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    for (rate, tune) in [("60", Tune::Film), ("30", Tune::Animation)] {
        let source = dir.path().join(format!("{rate}.mkv"));
        let picture = format!("testsrc2=size=640x360:rate={rate}:duration=0.5");
        ffmpeg(
            &engine,
            &source,
            &[
                "-f",
                "lavfi",
                "-i",
                &picture,
                "-f",
                "lavfi",
                "-i",
                "sine=sample_rate=48000:duration=0.5",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
            ],
        );
        let output = convert(
            &engine,
            &source,
            settings(Mode::Video, Quality::Best)
                .with_tuning(Tuning {
                    tune,
                    ..Tuning::default()
                })
                .unwrap(),
            &dir.path().join(format!("out-{rate}")),
        );
        assert_eq!(output.done.plan.encoding().tune, tune);
        let info = inspect(&engine.tools, &output.done.path).unwrap();
        let expected = format!("{rate}/1");
        assert_eq!(
            info.video[0].avg_frame_rate.as_deref(),
            Some(expected.as_str())
        );
    }
}

#[test]
fn audio_sample_rates_the_psp_accepts_are_kept() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    for rate in ["16000", "22050", "24000", "32000", "44100", "48000"] {
        let source = dir.path().join(format!("{rate}.mkv"));
        ffmpeg(
            &engine,
            &source,
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=0.4",
                "-f",
                "lavfi",
                "-i",
                &format!("sine=sample_rate={rate}:duration=0.4"),
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
            ],
        );
        let output = convert(
            &engine,
            &source,
            settings(Mode::Video, Quality::Best)
                .with_tuning(Tuning {
                    effort: Some(Effort::Fast),
                    ..Tuning::default()
                })
                .unwrap(),
            &dir.path().join(format!("out-{rate}")),
        );
        let info = inspect(&engine.tools, &output.done.path).unwrap();
        assert_eq!(
            info.audio[0].sample_rate,
            rate.parse::<u32>().ok(),
            "{rate}"
        );
    }
}

#[test]
fn sdr_bt2020_video_is_converted_to_bt709() {
    let engine = require_engine!();
    if !engine.context.caps.zscale {
        eprintln!("skipped: no zscale");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("bt2020.mkv");
    ffmpeg(
        &engine,
        &source,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30:duration=0.5",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt2020nc",
        ],
    );
    let result = convert(
        &engine,
        &source,
        settings(Mode::Video, Quality::Best),
        &dir.path().join("out"),
    );
    assert!(result.done.plan.bt2020);
    let info = inspect(&engine.tools, &result.done.path).unwrap();
    let video = &info.video[0];
    assert_eq!(video.color_primaries.as_deref(), Some("bt709"));
    assert_eq!(video.color_transfer.as_deref(), Some("bt709"));
    assert_eq!(video.color_space.as_deref(), Some("smpte170m"));
}

#[test]
fn thumbnails_show_picture_to_every_edge() {
    let engine = require_engine!();
    let dir = tempfile::tempdir().unwrap();
    // Grey pictures, so that anything dark in a thumbnail is a bar.
    for (name, size, pad) in [
        ("wide", "640x360", None),
        ("narrow", "640x480", None),
        ("letterboxed", "640x270", Some("pad=640:360:0:45:black")),
        ("pillarboxed", "480x360", Some("pad=640:360:80:0:black")),
    ] {
        let source = dir.path().join(format!("{name}.mkv"));
        let picture = format!("color=c=0x808080:s={size}:r=30:d=1");
        let mut args = vec!["-f", "lavfi", "-i", &picture];
        if let Some(pad) = pad {
            args.extend(["-vf", pad]);
        }
        args.extend(["-c:v", "libx264", "-pix_fmt", "yuv420p"]);
        ffmpeg(&engine, &source, &args);
        let output = convert(
            &engine,
            &source,
            settings(Mode::Video, Quality::Compact),
            &dir.path().join(format!("out-{name}")),
        );
        let pixels = Command::new(&engine.tools.ffmpeg)
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(thumbnail_path(&output.done.path))
            .args(["-pix_fmt", "gray", "-f", "rawvideo", "-"])
            .output()
            .expect("ffmpeg starts")
            .stdout;
        assert_eq!(pixels.len(), 160 * 120, "{name}");
        let darkest = pixels.iter().min().unwrap();
        assert!(*darkest > 60, "{name}: {darkest}");
    }
}
