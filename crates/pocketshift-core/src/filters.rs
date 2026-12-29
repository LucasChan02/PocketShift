//! FFmpeg filter graphs. Ports `filter_escape()`, `video_filter()` and
//! `audio_filter()`.

use std::ffi::OsString;
use std::path::Path;

use crate::caps::Capabilities;
use crate::fonts::face_name;
use crate::plan::{Framing, Plan, Subtitle};

/// Escapes a filter option value, then the filter graph, as FFmpeg documents.
pub fn filter_escape(value: &str) -> String {
    String::from_utf8_lossy(&escape_bytes(value.as_bytes())).into_owned()
}

// Only ASCII bytes are inserted, so UTF-8 input stays UTF-8.
fn escape_bytes(value: &[u8]) -> Vec<u8> {
    let pass = |input: &[u8], special: &[u8]| {
        let mut out = Vec::with_capacity(input.len());
        for &byte in input {
            if special.contains(&byte) {
                out.push(b'\\');
            }
            out.push(byte);
        }
        out
    };
    pass(&pass(value, b"\\':"), b"\\'[],;")
}

/// A path with `/` separators, escaped for use inside a filter graph.
fn escape_path(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        escape_bytes(path.as_os_str().as_bytes())
    }
    #[cfg(not(unix))]
    {
        let mut text = path.as_os_str().to_string_lossy().into_owned();
        if cfg!(windows) {
            text = text.replace('\\', "/");
        }
        escape_bytes(text.as_bytes())
    }
}

fn os_string(bytes: Vec<u8>) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(bytes)
    }
    #[cfg(not(unix))]
    {
        String::from_utf8_lossy(&bytes).into_owned().into()
    }
}

/// The video filter graph, ending in the output label `[v]`.
///
/// `source` is the absolute input path, needed to render its text subtitles,
/// and `fonts` the folder holding the bundled font.
/// Returns `None` for a plan without video.
pub fn video_filter(plan: &Plan, source: &Path, fonts: Option<&Path>) -> Option<OsString> {
    let index = plan.video?;
    let rate = plan.frame_rate?.as_ffmpeg();
    // Work from display aspect ratio, including anamorphic pixel sizes and
    // autorotation. Both dimensions must be even for 4:2:0.
    let fit = plan.settings.framing() == Framing::Fit;
    let bound = if fit { "min" } else { "max" };
    let width = format!("max(2,2*round({bound}(480,272*dar)/2))");
    let height = format!("max(2,2*round({bound}(272,480/dar)/2))");
    let finish = if fit {
        "pad=480:272:(ow-iw)/2:(oh-ih)/2:black"
    } else {
        "crop=480:272"
    };
    let head = format!("[0:{index}]bwdif=mode=send_frame:deint=interlaced");
    let mut chain = vec![head, format!("fps={rate}:start_time=0")];
    if plan.hdr {
        // Resize at the native depth before converting to floating-point RGB.
        chain.push(format!(
            "scale=w='{width}':h='{height}':flags=lanczos+accurate_rnd+full_chroma_int"
        ));
        // With incomplete PQ/HLG tags, assume the usual BT.2020 values.
        if plan.assume_matrix {
            chain.push("setparams=colorspace=bt2020nc".into());
        }
        if plan.assume_primaries {
            chain.push("setparams=color_primaries=bt2020".into());
        }
        chain.extend(
            [
                "zscale=t=linear:npl=100",
                "format=gbrpf32le",
                "zscale=p=bt709",
                "tonemap=tonemap=mobius:desat=2",
                "zscale=t=bt709:p=bt709:m=170m:r=limited:dither=error_diffusion",
            ]
            .map(String::from),
        );
    } else {
        // Standard-definition output uses the BT.601 matrix SD decoders assume.
        let matrix = if plan.bt709_source {
            "in_color_matrix=bt709:"
        } else {
            ""
        };
        chain.push(format!(
            "scale=w='{width}':h='{height}':flags=lanczos+accurate_rnd+full_chroma_int:\
             {matrix}out_color_matrix=bt601:out_range=tv"
        ));
    }
    chain.extend(["setsar=1", "format=yuv420p"].map(String::from));

    // Subtitles go on the finished 480x272 frame so that cropping can't cut
    // them and letterboxing can't shrink them. The exception is ASS with Fit,
    // drawn on the picture so that positioned signs stay where they belong.
    let text = match &plan.subtitle {
        Some(Subtitle::Text { order, .. }) => Some((source, Some(*order))),
        Some(Subtitle::File(file)) => Some((file.as_path(), None)),
        _ => None,
    };
    let on_picture = plan.styled_subtitle && fit;
    if !on_picture {
        chain.push(finish.to_owned());
    }
    let mut graph = chain.join(",").into_bytes();
    if let Some((file, track)) = text {
        graph.extend_from_slice(b",subtitles=filename=");
        graph.extend(escape_path(file));
        if let Some(order) = track {
            graph.extend(format!(":si={order}").bytes());
        }
        let (w, h) = plan.display_size;
        if on_picture && w != 0 && h != 0 {
            graph.extend(format!(":original_size={w}x{h}").bytes());
        }
        if let Some(fonts) = fonts {
            graph.extend_from_slice(b":fontsdir=");
            graph.extend(escape_path(fonts));
        }
        // Plain text takes its whole look from here. ASS carries its own, which
        // the engine adjusts in the script before this runs.
        if !plan.styled_subtitle {
            let mut style = fonts.map_or_else(String::new, |_| {
                format!("FontName={},", face_name(plan.settings.subtitle_font()))
            });
            let size = plan.settings.subtitle_size().points();
            style += &format!("Fontsize={size},Outline=1.2,MarginV=8");
            graph.extend(format!(":force_style={}", filter_escape(&style)).bytes());
        }
    }
    if on_picture {
        graph.extend(format!(",{finish}").bytes());
    }
    if let Some(Subtitle::Bitmap { stream, .. }) = plan.subtitle {
        let height = plan
            .picture_subtitle_height
            .map_or_else(|| "-2".to_owned(), |h| h.to_string());
        graph.extend(
            format!(
                "[base];[0:{stream}]scale=480:{height}:flags=lanczos[sub];\
                 [base][sub]overlay=x=(W-w)/2:y=H-h:eof_action=pass:repeatlast=0,format=yuv420p"
            )
            .bytes(),
        );
    }
    graph.extend_from_slice(b"[v]");
    Some(os_string(graph))
}

/// The resampling filter to `rate` Hz, using SoX when the build has it.
pub fn audio_filter(caps: &Capabilities, extra: &str, rate: u32) -> String {
    let resampler = if caps.soxr {
        ":resampler=soxr:precision=28"
    } else {
        ""
    };
    format!("aresample={rate}{resampler}{extra}")
}
