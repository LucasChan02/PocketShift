//! End-to-end checks against a real FFmpeg. Each test is skipped, with a note,
//! when the tools are not installed.

use std::path::Path;
use std::process::Command;

use portableshift_core::framerate::FrameRate;
use portableshift_core::info::inspect;
use portableshift_core::probe::probe;
use portableshift_core::tools::Tools;
use portableshift_core::{Error, h264::Sps};

fn tools() -> Option<Tools> {
    let tools = Tools::locate().ok()?;
    if !tools.missing_features().ok()?.is_empty() {
        return None;
    }
    Some(tools)
}

macro_rules! require_ffmpeg {
    () => {
        match tools() {
            Some(tools) => tools,
            None => {
                eprintln!("skipped: FFmpeg with libx264 is not available");
                return;
            }
        }
    };
}

/// Encodes a few test-pattern frames with libx264.
fn encode(tools: &Tools, target: &Path, size: &str, rate: &str, options: &[&str]) {
    let source = format!("testsrc2=size={size}:rate={rate}:duration=0.4");
    let status = Command::new(&tools.ffmpeg)
        .args([
            "-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", &source,
        ])
        .args(["-c:v", "libx264", "-preset", "ultrafast"])
        .args(options)
        .arg(target)
        .status()
        .expect("ffmpeg starts");
    assert!(status.success(), "ffmpeg failed for {}", target.display());
}

fn sps_of(tools: &Tools, path: &Path) -> Sps {
    let info = inspect(tools, path).unwrap();
    let track = &info.video[0];
    assert_eq!(track.h264_sps_error, None);
    track.h264_sps.expect("an SPS")
}

#[test]
fn main_profile_psp_stream_from_mp4_and_transport_stream() {
    let tools = require_ffmpeg!();
    let dir = tempfile::tempdir().unwrap();
    let options = [
        // `ultrafast` turns CABAC off, which would yield Baseline, not Main.
        "-preset",
        "medium",
        "-profile:v",
        "main",
        "-level:v",
        "3.0",
        "-pix_fmt",
        "yuv420p",
        "-refs",
        "1",
        "-bf",
        "0",
    ];
    // MP4 carries avcC extradata, MPEG-TS carries Annex B.
    for name in ["psp.mp4", "psp.ts"] {
        let path = dir.path().join(name);
        encode(&tools, &path, "480x272", "30", &options);
        let sps = sps_of(&tools, &path);
        assert_eq!((sps.profile_idc, sps.level_idc), (77, 30), "{name}");
        let report = probe(&tools, &path).unwrap();
        assert_eq!(report.streams[0].profile.as_deref(), Some("Main"));
        assert_eq!(report.streams[0].level, Some(30));
        assert_eq!((sps.width, sps.height), (480, 272), "{name}");
        assert_eq!((sps.chroma_format_idc, sps.bit_depth_luma), (1, 8));
        assert_eq!(sps.max_num_ref_frames, 1);
        assert!(sps.frame_mbs_only && sps.vui_present);
    }
}

#[test]
fn cropped_high_bit_depth_and_chroma_formats() {
    let tools = require_ffmpeg!();
    let dir = tempfile::tempdir().unwrap();
    for (pix_fmt, chroma, depth) in [
        ("yuv420p", 1, 8),
        ("yuv420p10le", 1, 10),
        ("yuv422p", 2, 8),
        ("yuv444p", 3, 8),
    ] {
        let path = dir.path().join(format!("{pix_fmt}.mp4"));
        // Neither dimension is a multiple of 16, so both need cropping.
        encode(&tools, &path, "200x120", "25", &["-pix_fmt", pix_fmt]);
        let sps = sps_of(&tools, &path);
        assert_eq!((sps.width, sps.height), (200, 120), "{pix_fmt}");
        assert_eq!(
            (sps.chroma_format_idc, sps.bit_depth_luma),
            (chroma, depth),
            "{pix_fmt}"
        );
    }
}

#[test]
fn interlaced_coding_is_reported() {
    let tools = require_ffmpeg!();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("interlaced.mp4");
    encode(
        &tools,
        &path,
        "320x240",
        "25",
        &["-flags", "+ildct+ilme", "-pix_fmt", "yuv420p"],
    );
    let sps = sps_of(&tools, &path);
    assert!(!sps.frame_mbs_only);
    assert_eq!((sps.width, sps.height), (320, 240));
}

#[test]
fn summarizes_tracks_and_maps_the_frame_rate() {
    let tools = require_ffmpeg!();
    let dir = tempfile::tempdir().unwrap();
    // A non-ASCII name with spaces exercises argument passing.
    let path = dir.path().join("Été clip.mp4");
    encode(&tools, &path, "320x240", "50", &["-pix_fmt", "yuv420p"]);
    let info = inspect(&tools, &path).unwrap();
    assert_eq!(info.output_stem, "Été clip");
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    assert_eq!(info.video[0].output_frame_rate, FrameRate::FIFTY);
    assert!(info.duration > 0.0);
}

#[test]
fn refuses_playlists_and_unreadable_files() {
    let tools = require_ffmpeg!();
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip.ts");
    encode(&tools, &clip, "320x240", "25", &["-pix_fmt", "yuv420p"]);
    let playlist = dir.path().join("list.m3u8");
    std::fs::write(
        &playlist,
        "#EXTM3U\n#EXTINF:0.4,\nclip.ts\n#EXT-X-ENDLIST\n",
    )
    .unwrap();
    let text = dir.path().join("notes.mp4");
    std::fs::write(&text, "not media").unwrap();
    for path in [playlist, text, dir.path().join("missing.mp4")] {
        assert!(
            matches!(probe(&tools, &path), Err(Error::Unreadable { .. })),
            "{}",
            path.display()
        );
    }
}
