//! Regression tests against `fixtures/golden.json`. When behaviour changes on
//! purpose, update the affected fixture entries in the same commit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use portableshift_core::caps::Capabilities;
use portableshift_core::command::{BuildContext, Stage, command, thumbnail_command};
use portableshift_core::filters::filter_escape;
use portableshift_core::framerate::FrameRate;
use portableshift_core::h264::sps_from_dump;
use portableshift_core::naming::output_stem;
use portableshift_core::plan::{Plan, Settings, Subtitle, Tune, plan_for, sidecar_subtitle};
use portableshift_core::probe::{FORMAT_WHITELIST, ProbeReport};
use portableshift_core::profile::{AUDIO_RATES, BFRAMES, REFS};
use portableshift_core::tracks::Choices;
use portableshift_core::tuning::Tuning;
use portableshift_core::validate::validate_report;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Golden {
    threads: u32,
    refs: u32,
    bframes: u32,
    formats: String,
    audio_rates: Vec<String>,
    caps: HashMap<String, Capabilities>,
    cases: Vec<Case>,
    validations: Vec<Validation>,
    names: Vec<(String, String)>,
    rates: Vec<(String, String)>,
    escapes: Vec<(String, String)>,
    sps: Vec<(String, String, Option<Value>)>,
    sidecars: Vec<(String, Vec<String>, Option<String>)>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    probe: ProbeReport,
    settings: [String; 4],
    caps: String,
    sidecar: Option<PathBuf>,
    filename: String,
    source: PathBuf,
    expected: Value,
}

#[derive(Deserialize)]
struct Validation {
    name: String,
    plan: String,
    probe: ProbeReport,
    size: u64,
    error: Option<String>,
}

fn golden() -> Golden {
    serde_json::from_str(include_str!("fixtures/golden.json")).expect("golden.json parses")
}

impl Golden {
    fn plan(&self, case: &Case) -> portableshift_core::Result<Plan> {
        let [mode, quality, framing, subtitles] = &case.settings;
        let settings = Settings::new(
            mode.parse()?,
            quality.parse()?,
            framing.parse()?,
            subtitles.parse()?,
        )?;
        plan_for(
            &case.probe,
            &case.filename,
            &settings,
            &self.caps[&case.caps],
            case.sidecar.clone(),
            &Choices::default(),
        )
    }

    fn context(&self, case: &Case) -> BuildContext {
        BuildContext {
            caps: self.caps[&case.caps],
            threads: self.threads,
            fonts: None,
            font: None,
        }
    }
}

/// The plan in the shape the fixtures store.
fn fixture_shape(plan: &Plan) -> Value {
    let (subtitle, order, text, file) = match &plan.subtitle {
        Some(Subtitle::Text { stream, order }) => (Some(*stream), *order, true, None),
        Some(Subtitle::Bitmap { stream, order }) => (Some(*stream), *order, false, None),
        Some(Subtitle::File(path)) => (None, 0, false, path.to_str()),
        None => (None, 0, false, None),
    };
    json!({
        "video": plan.video,
        "audio": plan.audio,
        "duration": plan.duration,
        "fps": plan.frame_rate.map_or_else(String::new, FrameRate::as_ffmpeg),
        "output_size": plan.video.map(|_| {
            let (width, height) = plan.output_size();
            [width, height]
        }),
        "title": plan.title,
        "preserve_mp3": plan.preserve_mp3,
        "preserve_aac": plan.preserve_aac,
        "preserve_video": plan.preserve_video,
        "hdr": plan.hdr,
        "bt2020": plan.bt2020,
        "assume_matrix": plan.assume_matrix,
        "assume_primaries": plan.assume_primaries,
        "assume_transfer": plan.assume_transfer,
        "subtitle": subtitle,
        "subtitle_order": order,
        "subtitle_text": text,
        "subtitle_file": file,
        "source_size": [plan.display_size.0, plan.display_size.1],
        "source_matrix": if plan.bt709_source { "bt709" } else { "" },
        "cover": plan.cover,
        "audio_rate": plan.audio_rate,
        "folder": plan.folder(),
        "extension": plan.extension(),
        "two_pass": plan.two_pass(),
        "preserved": plan.preserved(),
    })
}

fn strings(args: Vec<std::ffi::OsString>) -> Vec<String> {
    args.into_iter()
        .map(|arg| arg.into_string().expect("UTF-8 argument"))
        .collect()
}

/// The fixtures were generated on Windows, where `\` in a file name is a path
/// separator and so becomes `/`. Elsewhere it is an ordinary character, which
/// the filtergraph escaping doubles twice. Map the Windows form to that.
fn for_this_platform(wanted: &Value) -> Value {
    if cfg!(windows) {
        return wanted.clone();
    }
    match wanted {
        Value::String(text) => Value::String(text.replace("back/slash", r"back\\\\slash")),
        Value::Array(items) => Value::Array(items.iter().map(for_this_platform).collect()),
        other => other.clone(),
    }
}

fn commands(context: &BuildContext, case: &Case, plan: &Plan) -> Value {
    let target = PathBuf::from(format!("/out/pending{}", plan.extension()));
    let log = Path::new("/tmp/pass/x264");
    let stages = if plan.two_pass() {
        vec![Stage::First(log), Stage::Second(log)]
    } else {
        vec![Stage::Single]
    };
    let built: portableshift_core::Result<Vec<_>> = stages
        .into_iter()
        .map(|stage| command(context, &case.source, &target, plan, stage).map(strings))
        .collect();
    match built {
        Ok(lists) => json!(lists),
        Err(error) => json!({ "error": error.to_string() }),
    }
}

#[test]
fn constants_match_fixtures() {
    let golden = golden();
    assert_eq!((REFS, BFRAMES), (golden.refs, golden.bframes));
    assert_eq!(FORMAT_WHITELIST, golden.formats);
    assert_eq!(AUDIO_RATES.as_slice(), golden.audio_rates);
}

#[test]
fn tuning_values_reach_the_command_line() {
    let golden = golden();
    let case = golden
        .cases
        .iter()
        .find(|case| case.name == "reencode_high")
        .unwrap();
    let [mode, quality, framing, subtitles] = &case.settings;
    let base = Settings::new(
        mode.parse().unwrap(),
        quality.parse().unwrap(),
        framing.parse().unwrap(),
        subtitles.parse().unwrap(),
    )
    .unwrap();
    for tune in [Tune::Film, Tune::Animation] {
        let settings = base
            .clone()
            .with_tuning(Tuning {
                tune,
                ..Tuning::default()
            })
            .unwrap();
        let plan = plan_for(
            &case.probe,
            &case.filename,
            &settings,
            &golden.caps[&case.caps],
            case.sidecar.clone(),
            &Choices::default(),
        )
        .unwrap();
        let target = PathBuf::from(format!("/out/pending{}", plan.extension()));
        let args = strings(
            command(
                &golden.context(case),
                &case.source,
                &target,
                &plan,
                Stage::Single,
            )
            .unwrap(),
        );
        let at = args.iter().position(|arg| arg == "-tune").expect("-tune");
        assert_eq!(args[at + 1], tune.as_str());
        assert!(!args.iter().any(|arg| arg == "-level:v"));
    }
}

#[test]
fn plans_and_argument_lists_match_fixtures() {
    let golden = golden();
    assert!(golden.cases.len() >= 80, "fixtures went missing");
    for case in &golden.cases {
        let name = &case.name;
        let expected = &case.expected;
        let plan = match golden.plan(case) {
            Ok(plan) => plan,
            Err(error) => {
                assert_eq!(expected["error"], json!(error.to_string()), "{name}");
                continue;
            }
        };
        assert_eq!(expected.get("error"), None, "{name}: expected an error");

        let mut actual = fixture_shape(&plan);
        let mut wanted = expected["plan"].clone();
        // A missing duration is stored as the integer 0.
        let seconds = |plan: &mut Value| plan["duration"].take().as_f64().unwrap();
        assert!(
            (seconds(&mut actual) - seconds(&mut wanted)).abs() < 1e-9,
            "{name}: duration"
        );
        assert_eq!(actual, wanted, "{name}: plan");

        let context = golden.context(case);
        let built = commands(&context, case, &plan);
        match (built.as_array(), expected["commands"].as_array()) {
            (Some(built), Some(wanted)) => {
                assert_eq!(built.len(), wanted.len(), "{name}: passes");
                for (built, wanted) in built.iter().zip(wanted) {
                    assert_eq!(built, &for_this_platform(wanted), "{name}: arguments");
                }
            }
            _ => assert_eq!(built, expected["commands"], "{name}"),
        }

        if plan.video.is_some() {
            let target = PathBuf::from(format!("/out/pending{}", plan.extension()));
            let thumbnail = target.with_extension("THM");
            let args = thumbnail_command(&target, &thumbnail, plan.duration, (0, 0)).unwrap();
            assert_eq!(json!(strings(args)), expected["thumbnail"], "{name}");
        }
    }
}

#[test]
fn output_validation_matches_fixtures() {
    let golden = golden();
    for check in &golden.validations {
        let case = golden.cases.iter().find(|c| c.name == check.plan).unwrap();
        let plan = golden.plan(case).unwrap();
        let error = validate_report(&check.probe, &plan, check.size)
            .err()
            .map(|error| error.to_string());
        assert_eq!(error, check.error, "{}", check.name);
    }
}

#[test]
fn helpers_match_fixtures() {
    let golden = golden();
    for (input, wanted) in &golden.names {
        assert_eq!(&output_stem(input), wanted, "{input:?}");
    }
    for (input, wanted) in &golden.rates {
        let rate = FrameRate::from_rates(Some(input), None);
        assert_eq!(&rate.as_ffmpeg(), wanted, "{input:?}");
    }
    for (input, wanted) in &golden.escapes {
        assert_eq!(&filter_escape(input), wanted, "{input:?}");
    }
}

#[test]
fn sps_parsing_matches_fixtures() {
    for (name, dump, wanted) in golden().sps {
        let parsed = sps_from_dump(&dump);
        assert_eq!(parsed.is_some(), wanted.is_some(), "{name}");
        if let (Some(sps), Some(wanted)) = (parsed, wanted) {
            assert_eq!(wanted["profile_idc"], sps.profile_idc, "{name}");
            assert_eq!(wanted["level_idc"], sps.level_idc, "{name}");
            assert_eq!(wanted["constraint_flags"], sps.constraint_flags, "{name}");
            assert_eq!(wanted["refs"], sps.max_num_ref_frames, "{name}");
            assert_eq!(wanted["frame_mbs_only"], sps.frame_mbs_only, "{name}");
            assert_eq!(wanted["chroma_format_idc"], sps.chroma_format_idc, "{name}");
            assert_eq!(wanted["bit_depth"], sps.bit_depth_luma, "{name}");
        }
    }
}

#[test]
fn sidecar_choice_matches_fixtures() {
    for (source, files, wanted) in golden().sidecars {
        let dir = tempfile::tempdir().unwrap();
        for file in &files {
            std::fs::write(dir.path().join(file), b"").unwrap();
        }
        let found = sidecar_subtitle(&dir.path().join(&source))
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(found, wanted, "{source} among {files:?}");
    }
}
