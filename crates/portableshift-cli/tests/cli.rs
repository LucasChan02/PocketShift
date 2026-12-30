//! Runs the built binary.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_portableshift-cli"))
        .args(args)
        .output()
        .expect("portableshift starts")
}

#[test]
fn help_lists_the_commands() {
    let output = run(&["--help"]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    for command in ["convert", "probe", "devices", "doctor"] {
        assert!(text.contains(command), "{command}");
    }
}

#[test]
fn convert_rejects_unknown_and_inconsistent_settings() {
    let output = run(&["convert", "-m", "video", "-q", "ultra", "x.mp4"]);
    assert_eq!(output.status.code(), Some(2));
    // The mode is a choice the person makes; there is no automatic one.
    assert_eq!(run(&["convert", "x.mp4"]).status.code(), Some(2));
    assert_eq!(
        run(&["convert", "-m", "auto", "x.mp4"]).status.code(),
        Some(2)
    );
    assert_eq!(run(&["convert"]).status.code(), Some(2));
}

#[test]
fn convert_scans_a_folder_and_reports_failures() {
    if !run(&["doctor"]).status.success() {
        eprintln!("skipped: FFmpeg with libx264 is not available");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in");
    std::fs::create_dir(&input).unwrap();
    let tools = portableshift_core::tools::Tools::locate().unwrap();
    let made = Command::new(tools.ffmpeg)
        .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=1"])
        .arg(input.join("tone.wav"))
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::write(input.join("broken.mp3"), b"not audio").unwrap();
    std::fs::write(input.join("notes.txt"), b"skipped by the scan").unwrap();

    let out = dir.path().join("out");
    let output = run(&[
        "convert",
        "-m",
        "audio",
        input.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "-q",
        "compact",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("Converted 1 of 2 files."), "{stdout}");
    assert!(stderr.contains("Error converting broken.mp3. "), "{stderr}");
    assert!(out.join("MUSIC").join("tone.MP3").is_file());
}

#[test]
fn devices_prints_a_json_array() {
    let output = run(&["devices", "--json"]);
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(value.is_array());
}

#[test]
fn probe_reports_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nothing.mp4");
    let output = run(&["probe", missing.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("The file does not exist."));
}

#[test]
fn one_subtitle_file_is_matched_across_a_series() {
    if !run(&["doctor"]).status.success() {
        eprintln!("skipped: FFmpeg with libx264 is not available");
        return;
    }
    let tools = portableshift_core::tools::Tools::locate().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (input, subs) = (dir.path().join("in"), dir.path().join("subs"));
    std::fs::create_dir(&input).unwrap();
    std::fs::create_dir(&subs).unwrap();
    for n in 1..=2 {
        let made = Command::new(&tools.ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=480x272:d=1",
            ])
            .args(["-c:v", "libx264", "-preset", "ultrafast"])
            .arg(input.join(format!("Show - {n:02}.mkv")))
            .status()
            .unwrap();
        assert!(made.success());
        std::fs::write(
            subs.join(format!("Show.{n:02}.sc.srt")),
            "1\n00:00:00,000 --> 00:00:01,000\nHello\n",
        )
        .unwrap();
    }
    let out = dir.path().join("out");
    let output = run(&[
        "convert",
        "-m",
        "video",
        input.join("Show - 01.mkv").to_str().unwrap(),
        input.join("Show - 02.mkv").to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "-q",
        "compact",
        "--subtitle-file",
        subs.join("Show.01.sc.srt").to_str().unwrap(),
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}{stderr}");
    assert_eq!(stdout.matches("with subtitles").count(), 2, "{stdout}");
    assert!(!stdout.contains("No matching subtitle file"), "{stdout}");
}
