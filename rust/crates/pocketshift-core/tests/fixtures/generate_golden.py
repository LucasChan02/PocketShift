"""Regenerate golden.json from media.py, the reference implementation.

Run from anywhere; writes next to this file:

    py -3 -B rust/crates/pocketshift-core/tests/fixtures/generate_golden.py

The probe reports below are written by hand. Everything under "expected" comes
from media.py, with its thread count, FFmpeg capabilities, sidecar lookup and
output probe pinned so that the result does not depend on this machine.
"""

import dataclasses
import json
import sys
from pathlib import Path, PurePosixPath
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[4]))

import media  # noqa: E402

THREADS = 4
media.THREADS = str(THREADS)


class FakePath(PurePosixPath):
    """An absolute path that looks the same on every platform."""

    size = 1000

    def absolute(self):
        return self

    def stat(self):
        return SimpleNamespace(st_size=self.size)


def caps(encoders=(), filters=("subtitles", "zscale", "tonemap", "overlay", "thumbnail"), soxr=False):
    names = {"libx264", "aac", "libmp3lame", "mjpeg", *encoders}
    return {"encoders": names, "filters": set(filters), "soxr": soxr}


CAPS = {
    "full": caps(),
    "soxr": caps(soxr=True),
    "aac_at": caps(encoders=("aac_at", "libfdk_aac"), soxr=True),
    "fdk": caps(encoders=("libfdk_aac",)),
    "bare": caps(filters=()),
}

# ffprobe -show_data dumps of the codec configuration of real libx264 output.
SPS = {
    "refs1": "\n00000000: 014d 401e ffe1 0015 674d 401e da07 823b  .M@.....gM@....;\n00000010: 0110 0000 3e90 000e a600 f162 ea01 0005  ....>......b....\n00000020: 68ef 0f2c 80                             h..,.\n",
    "refs2": "\n00000000: 014d 401e ffe1 0016 674d 401e e983 c11d  .M@.....gM@.....\n00000010: 8088 0000 1f48 0007 5300 78b1 69c0 0100  .....H..S.x.i...\n00000020: 0568 eaa3 cb20                           .h... \n",
    "refs4": "\n00000000: 014d 401e ffe1 0016 674d 401e d941 e08e  .M@.....gM@..A..\n00000010: c044 0000 0fa4 0003 a980 3c58 b960 0100  .D........<X.`..\n00000020: 0568 e930 f2c8                           .h.0..\n",
    "interlaced": "\n00000000: 014d 401e ffe1 0016 674d 401e f40f 097e  .M@.....gM@....~\n00000010: 5c04 4000 00fa 4000 3a98 07c5 0aa8 0100  \\.@...@.:.......\n00000020: 0568 fe0f 2c80                           .h..,.\n",
    "annexb": "\n00000000: 0000 0001 674d 401e da07 823b 0110 0000  ....gM@....;....\n00000010: 3e90 000e a600 f162 ea00 0000 0001 68ef  >......b......h.\n00000020: 0f2c 80                                  .,.\n",
    "garbage": "\n00000000: 0102 0304                                ....\n",
}


def video(index=0, width=1920, height=1080, **extra):
    stream = {
        "index": index,
        "codec_type": "video",
        "codec_name": "h264",
        "width": width,
        "height": height,
        "avg_frame_rate": "24000/1001",
        "r_frame_rate": "24000/1001",
        "disposition": {"default": 1},
    }
    stream.update(extra)
    return {k: v for k, v in stream.items() if v is not None}


def audio(index=1, **extra):
    stream = {
        "index": index,
        "codec_type": "audio",
        "codec_name": "aac",
        "profile": "LC",
        "sample_rate": "48000",
        "channels": 6,
        "bit_rate": "384000",
        "disposition": {"default": 1},
    }
    stream.update(extra)
    return {k: v for k, v in stream.items() if v is not None}


def subtitle(index, codec="subrip", **disposition):
    return {"index": index, "codec_type": "subtitle", "codec_name": codec, "disposition": disposition}


def art(index, **extra):
    stream = {
        "index": index,
        "codec_type": "video",
        "codec_name": "mjpeg",
        "width": 600,
        "height": 600,
        "disposition": {"attached_pic": 1},
    }
    stream.update(extra)
    return stream


def report(*streams, duration="120.000000", format_name="matroska,webm", **tags):
    container = {"format_name": format_name, "tags": tags}
    if duration is not None:
        container["duration"] = duration
    return {"streams": list(streams), "format": container}


def psp_video(sps="refs1", **extra):
    fields = dict(
        width=480,
        height=272,
        profile="Main",
        level=30,
        pix_fmt="yuv420p",
        sample_aspect_ratio="1:1",
        has_b_frames=0,
        field_order="progressive",
        avg_frame_rate="30000/1001",
        r_frame_rate="30000/1001",
        bit_rate="900000",
        duration="10.010000",
        extradata=SPS[sps],
    )
    fields.update(extra)
    return video(**fields)


def psp_audio(**extra):
    fields = dict(sample_rate="44100", channels=2, bit_rate="128000", duration="10.000000")
    fields.update(extra)
    return audio(**fields)


def psp_report(video_stream=None, audio_stream=None, *more, brand="MSNV"):
    return report(
        video_stream or psp_video(),
        audio_stream or psp_audio(),
        *more,
        duration="10.010000",
        format_name="mov,mp4,m4a,3gp,3g2,mj2",
        major_brand=brand,
    )


def music(codec="flac", **extra):
    fields = dict(codec_name=codec, profile=None, sample_rate="44100", channels=2, bit_rate="900000", duration="200.5")
    fields.update(extra)
    return audio(0, **fields)


def mp3(**extra):
    fields = dict(codec="mp3", bit_rate="192000")
    fields.update(extra)
    return music(**fields)


def m4a(**extra):
    fields = dict(codec="aac", profile="LC", bit_rate="256000", codec_tag_string="mp4a")
    fields.update(extra)
    return music(**fields)


CASES = []


def case(name, probe, settings=("auto", "best", "fit", "auto"), caps="full", sidecar=None,
         filename="Movie.mkv", source="/in/Movie.mkv"):
    CASES.append(dict(name=name, probe=probe, settings=list(settings), caps=caps,
                      sidecar=sidecar, filename=filename, source=source))


def q(quality="best", mode="auto", framing="fit", subtitles="auto"):
    return (mode, quality, framing, subtitles)


# --- Video ---------------------------------------------------------------------

hdr = video(color_transfer="smpte2084", sample_aspect_ratio="4:3", pix_fmt="yuv420p10le", duration="7200.040000")
case("hdr10_missing_tags", report(hdr, audio(), audio(2), title="Film"))
case("hdr10_missing_tags_balanced_fill", report(hdr, audio()), q("balanced", framing="fill"))
case("hlg_tagged", report(video(color_transfer="arib-std-b67", color_space="bt2020nc", color_primaries="bt2020"), audio()), q("high"))
case("hdr_unknown_strings", report(video(color_transfer="smpte2084", color_space="unknown", color_primaries="unspecified"), audio()))

hd60 = video(width=1280, height=720, avg_frame_rate="60/1")
case("hd_untagged_60fps_high", report(hd60, audio()), q("high"))
case("hd_tagged_compact", report(video(color_space="bt709"), audio()), q("compact"))
case("sd_no_audio", report(video(width=640, height=480, avg_frame_rate="25/1", duration="33.333333")), q("balanced"))
case("sd_no_audio_no_duration", report(video(width=640, height=480), duration=None))
case("no_duration_with_audio_high", report(video(width=640, height=480), audio(), duration="N/A"), q("high"))
case("odd_rates", report(video(avg_frame_rate="0/0", r_frame_rate="50/1"), audio()))
case("stream_duration_beats_container", report(video(duration="61.5"), audio(), duration="9999"))
case("soxr_and_aac_at", report(video(), audio()), caps="aac_at")
case("fdk_two_pass", report(video(), audio()), q("high"), caps="fdk")
case("soxr_native_aac", report(video(), audio()), q("compact"), caps="soxr")

case("track_choice", report(
    video(0, 320, 240, disposition={}),
    video(1, 1920, 1080, disposition={"comment": 1}),
    video(2, 640, 360, disposition={}),
    video(3, 640, 360, disposition={}),
    video(4, 4000, 4000, codec_name="unknown"),
    video(5, 4000, 4000, disposition={"still_image": 1}),
    video(6, 4000, 4000, disposition={"timed_thumbnails": 1}),
    video(7, 0, 4000),
    art(8),
    audio(9, disposition={"comment": 1}),
    audio(10, disposition={}),
    audio(11, disposition={}),
))
case("video_without_size_fields", report(video(width=None, height=None), audio()))
case("title_is_cleaned_and_cut", report(video(), audio(), title="A\nB\tC\x01" + "é" * 120))
case("title_from_filename", report(video(), audio(), title=""), filename="We:ird?.name.mkv")

# FAT32 budget: rate and ceiling shrink as the video gets longer.
case("budget_high_long", report(video(duration="21000"), audio()), q("high"))
case("budget_best_long", report(video(duration="21000"), audio()))
case("budget_balanced_6h", report(video(duration="23000"), audio()), q("balanced"))
case("budget_fraction", report(video(duration="17012.345678"), audio()), q("high"))
case("budget_compact_limit", report(video(duration="23399.9"), audio()), q("compact"))
case("too_long_for_psp", report(video(duration="23401"), audio()))

# --- Subtitles -----------------------------------------------------------------

special = "/in/O'Brien [1], a:b; back\\slash.mkv"
text = report(video(), audio(), subtitle(2, default=1), subtitle(3, "ass", forced=1), subtitle(4, forced=1))
case("forced_text_subtitle", text, source=special)
case("default_text_subtitle_fill", report(video(width=720, height=404), audio(), subtitle(2), subtitle(3, "mov_text", default=1)), q("compact", framing="fill"))
case("text_subtitle_without_size", report(video(width=None, height=None), audio(), subtitle(2, default=1)))
case("bitmap_default_subtitle", report(video(), audio(), subtitle(2, "hdmv_pgs_subtitle", default=1)), q("high"))
case("bitmap_hdr_subtitle", report(hdr, audio(), subtitle(2, "dvd_subtitle", forced=1)))
case("unrenderable_then_bitmap", report(video(), audio(), subtitle(2, "eia_608", forced=1), subtitle(3, "xsub", default=1)))
case("subtitle_without_flags", report(video(), audio(), subtitle(2)))
case("subtitles_off", text, q(subtitles="off"), sidecar="/in/Movie.srt")
case("sidecar", report(video(), audio()), sidecar="/in/Movie.en.srt")
case("sidecar_special_chars", report(video(), audio()), q("balanced"), sidecar="/in/It's, [ok]; a:b.ass")
case("embedded_beats_sidecar", report(video(), audio(), subtitle(2, default=1)), sidecar="/in/Movie.srt")
case("no_subtitle_filters", report(video(), audio(), subtitle(2, forced=1), subtitle(3, "dvb_subtitle", forced=1)), caps="bare", sidecar="/in/Movie.srt")
case("subtitle_ignored_in_audio_mode", text, q(mode="audio"), sidecar="/in/Movie.srt")

# --- Remuxing an already compatible video --------------------------------------

case("preserve_video", psp_report(), filename="Clip.mp4", source="/in/Clip.mp4")
case("preserve_video_annexb", psp_report(psp_video("annexb")))
case("reencode_fill", psp_report(), q(framing="fill"))
case("reencode_high", psp_report(), q("high"))
case("preserve_refs2", psp_report(psp_video("refs2", has_b_frames=1)))
case("reencode_refs4", psp_report(psp_video("refs4")))
for level in (9, 10, 21, 30, 31, None):
    case(f"level_{level}", psp_report(psp_video(level=level)))
for rate in ("32000", "44100", "48000", "96000"):
    case(f"remux_audio_{rate}", psp_report(audio_stream=psp_audio(sample_rate=rate)))
case("video_keeps_44100", report(video(), audio(sample_rate="44100")), q("high"))
case("video_resamples_96000", report(video(), audio(sample_rate="96000")))
case("video_unknown_sample_rate", report(video(), audio(sample_rate=None)))
case("reencode_interlaced_sps", psp_report(psp_video("interlaced")))
case("reencode_bad_sps", psp_report(psp_video("garbage")))
case("reencode_no_sps", psp_report(psp_video(extradata=None)))
case("preserve_one_b_frame", psp_report(psp_video(has_b_frames=1)))
case("reencode_two_b_frames", psp_report(psp_video(has_b_frames=2)))
case("reencode_brand", psp_report(brand="isom"))
case("reencode_rotation", psp_report(psp_video(side_data_list=[{"side_data_type": "Display Matrix", "rotation": -90}])))
case("preserve_zero_rotation", psp_report(psp_video(side_data_list=[{"rotation": 0}])))
case("reencode_video_rate", psp_report(psp_video(bit_rate="2000001")))
case("preserve_video_rate_edge", psp_report(psp_video(bit_rate="2000000")))
case("reencode_audio_rate", psp_report(audio_stream=psp_audio(bit_rate="256001")))
case("reencode_drift", psp_report(audio_stream=psp_audio(duration="10.2")))
case("reencode_extra_track", psp_report(None, None, audio(2)))
case("reencode_subtitled", psp_report(), sidecar="/in/Movie.srt")
case("reencode_hdr", psp_report(psp_video(color_transfer="smpte2084")))
case("preserve_cinema_rate", psp_report(psp_video(avg_frame_rate="24/1", r_frame_rate="24/1")))

# --- Music ---------------------------------------------------------------------

tags = dict(format_name="flac", duration="200.5", title="Song")
case("flac_to_mp3", report(music(), **tags), filename="Song.flac", source="/in/Song.flac")
case("flac_to_mp3_cover_soxr", report(music(), art(1), art(2), **tags), q("high"), caps="soxr")
case("flac_pcm", report(music(), art(1), **tags), q("pcm", mode="audio"))
case("pcm_soxr", report(music(), **tags), q("pcm", mode="audio"), caps="soxr")
case("cover_without_width", report(music(), art(1, width=0), **tags))
case("mp3_copy_cover", report(mp3(), art(1), format_name="mp3", duration="200.5"), filename="a.mp3")
case("mp3_reencode_balanced", report(mp3(), format_name="mp3"), q("balanced"))
case("mp3_reencode_low_rate", report(mp3(bit_rate="24000"), format_name="mp3"))
case("mp3_reencode_48k", report(mp3(sample_rate="48000"), format_name="mp3"))
case("mp3_reencode_mono", report(mp3(channels=1), format_name="mp3"))
case("aac_copy_cover", report(m4a(), art(1), format_name="mov,mp4,m4a,3gp,3g2,mj2"), filename="a.m4a")
case("aac_in_adts", report(m4a(), format_name="aac"))
case("he_aac", report(m4a(profile="HE-AAC"), format_name="mov,mp4,m4a,3gp,3g2,mj2"))
case("audio_from_video_compact", report(video(), audio(), audio(2, disposition={"default": 1}), art(3)), q("compact", mode="audio"))
case("audio_from_video_best_copy", psp_report(), q(mode="audio"))
case("auto_audio_with_art_only", report(art(0), audio(1, codec_name="vorbis", profile=None)))

# --- Errors --------------------------------------------------------------------

case("error_video_mode_without_video", report(music()), q(mode="video"))
case("error_no_audio", report(video()), q(mode="audio"))
case("error_nothing", report(art(0)))
case("error_video_too_long", report(video(duration="30000"), audio()), q("high"))
case("error_pcm_too_long", report(music(duration="30000")), q("pcm", mode="audio"))
case("error_mp3_too_long", report(music(duration="110000")))
case("error_mp3_copy_long_is_fine", report(mp3(duration="200000")))


# --- Output validation ---------------------------------------------------------

def output(*streams, duration="10.010000", format_name="mp3", **tags):
    return report(*streams, duration=duration, format_name=format_name, **tags)


def out_mp3(**extra):
    return mp3(**{"bit_rate": "320000", **extra})


VALIDATIONS = []


def check(name, plan_case, probe, size=1000):
    VALIDATIONS.append(dict(name=name, plan=plan_case, probe=probe, size=size))


good = psp_report()
check("video_ok", "hd_untagged_60fps_high",
      psp_report(psp_video(avg_frame_rate="30/1"), psp_audio(sample_rate="48000")))
check("video_wrong_sample_rate", "hd_untagged_60fps_high", psp_report(psp_video(avg_frame_rate="30/1")))
check("video_48k_from_44k_source", "preserve_video", psp_report(audio_stream=psp_audio(sample_rate="48000")))
check("video_level_31", "preserve_video", psp_report(psp_video(level=31)))
check("video_two_b_frames", "preserve_video", psp_report(psp_video(has_b_frames=2)))
check("mp3_48k", "flac_to_mp3", output(out_mp3(sample_rate="48000")))
check("video_wrong_rate", "hd_untagged_60fps_high", good)
check("video_ok_ntsc", "preserve_video", good)
check("video_oversize", "preserve_video", good, 2**32)
check("video_max_size", "preserve_video", good, 2**32 - 1)
check("video_drift", "preserve_video", psp_report(audio_stream=psp_audio(duration="10.5")))
check("video_refs4", "preserve_video", psp_report(psp_video("refs4")))
check("video_too_long", "preserve_video", report(psp_video(), psp_audio(), duration="23401", major_brand="MSNV"))
check("video_no_audio", "preserve_video", report(psp_video(), duration="10", major_brand="MSNV"))
check("video_two_audio", "preserve_video", psp_report(None, None, psp_audio(index=2)))
check("mp3_ok", "flac_to_mp3", output(out_mp3()))
check("mp3_wrong_rate", "flac_to_mp3", output(out_mp3(bit_rate="256000")))
check("mp3_with_cover", "flac_to_mp3", output(out_mp3(), art(1)))
check("mp3_two_covers", "flac_to_mp3", output(out_mp3(), art(1), art(2)))
check("mp3_extra_video", "flac_to_mp3", output(out_mp3(), video(1)))
check("mp3_mono", "flac_to_mp3", output(out_mp3(channels=1)))
check("mp3_copy_any_rate", "mp3_copy_cover", output(mp3(bit_rate="96000")))
check("m4a_ok", "aac_copy_cover", output(m4a(), art(1), format_name="mov,mp4,m4a,3gp,3g2,mj2"))
check("m4a_wrong_container", "aac_copy_cover", output(m4a(), format_name="aac"))
check("wav_ok", "flac_pcm", output(music(codec="pcm_s16le"), format_name="wav"))
check("wav_wrong_codec", "flac_pcm", output(music(codec="pcm_s24le"), format_name="wav"))


# --- Expected results ----------------------------------------------------------


def attempt(action):
    try:
        return action()
    except media.MediaError as error:
        return {"error": str(error)}


def plan_case(c):
    media.capabilities = lambda: CAPS[c["caps"]]
    media.sidecar_subtitle = lambda source: FakePath(c["sidecar"]) if c["sidecar"] else None
    settings = media.Settings(*c["settings"])
    source = FakePath(c["source"])
    return media.plan_for(c["probe"], c["filename"], settings, source), source


def expected(c):
    try:
        plan, source = plan_case(c)
    except media.MediaError as error:
        return {"error": str(error)}
    fields = dataclasses.asdict(plan)
    del fields["settings"]
    fields.update(folder=plan.folder, extension=plan.extension, two_pass=plan.two_pass, preserved=plan.preserved)
    result = {"plan": fields}
    target = FakePath("/out/pending" + plan.extension)
    stages = (1, 2) if plan.two_pass else (0,)
    result["commands"] = attempt(
        lambda: [media.command(source, target, plan, s, "/tmp/pass/x264" if s else "")[1:] for s in stages]
    )
    if plan.video is not None:
        result["thumbnail"] = media.thumbnail_command(target, media.thumbnail_path(target), plan.duration)[1:]
    return result


def validation(v):
    plan, _ = plan_case(next(c for c in CASES if c["name"] == v["plan"]))
    media.probe = lambda path: v["probe"]
    path = FakePath("/out/result")
    FakePath.size = v["size"]
    try:
        media.validate(path, plan)
        return None
    except media.MediaError as error:
        return str(error)
    finally:
        FakePath.size = 1000


NAMES = ["Movie.mkv", "a<b>c:d\"e|f?g*h\ti.mp3", " . spaced . .mp3", "..", "..a", "foo.", ".hidden",
         "CON.mp4", "aux.backup.wav", "com10", "lpt9", "archive.tar.gz", "x" * 500, "€" * 100,
         "a" * 159 + ". tail.mp4", "folder/", "C:\\v\\My.Clip.mp4", ""]
RATES = ["24000/1001", "24", "25", "30000/1001", "30", "50", "60", "60000/1001", "48000/1001", "120",
         "100", "240000/1001", "15", "0/0", "1/0", "23.976", "2997/100", "59.94", "47.952", "90000/1", "61"]
ESCAPES = ["plain", "C:/a b/x.srt", "O'Brien", "a\\b", "[1],2;3", "'\\:[],;", "é ü"]
SIDECARS = [
    ["Movie.mkv", ["Movie.srt", "Movie.ass", "Movie.en.srt"]],
    ["Movie.mkv", ["Movie.fr.vtt", "Movie.de.srt", "Movie 2.srt"]],
    ["Movie.mkv", ["movie.srt", "Movie.txt", "Movie.en.hi.srt", ".srt"]],
    ["My.Show.S01.mkv", ["My.Show.S01.en.SSA", "My.Show.srt"]],
]


def sidecar_cases():
    import importlib
    import tempfile

    fresh = importlib.reload(media)  # undo the patched lookup
    results = []
    for source, files in SIDECARS:
        with tempfile.TemporaryDirectory() as folder:
            for name in files:
                Path(folder, name).touch()
            found = fresh.sidecar_subtitle(Path(folder, source))
            results.append([source, files, found.name if found else None])
    return results


def main():
    assert len({c["name"] for c in CASES}) == len(CASES), "duplicate case name"
    golden = {
        "note": "Generated by generate_golden.py from media.py; do not edit.",
        "threads": THREADS,
        "refs": media.REFS,
        "bframes": media.BFRAMES,
        "formats": media.FORMATS,
        "audio_rates": list(media.AUDIO_RATES),
        "caps": {
            name: {
                **{n: n in c["encoders"] for n in ("aac_at", "libfdk_aac", "mjpeg")},
                **{n: n in c["filters"] for n in ("subtitles", "zscale", "tonemap", "overlay", "thumbnail")},
                "soxr": c["soxr"],
            }
            for name, c in CAPS.items()
        },
        "cases": [{**c, "expected": expected(c)} for c in CASES],
        "validations": [{**v, "error": validation(v)} for v in VALIDATIONS],
        "names": [[n, media.output_stem(n)] for n in NAMES],
        "rates": [[r, media.frame_rate({"avg_frame_rate": r})] for r in RATES],
        "escapes": [[e, media.filter_escape(e)] for e in ESCAPES],
        "sps": [[name, dump, media.h264_sps({"extradata": dump})] for name, dump in SPS.items()],
        "sidecars": sidecar_cases(),
    }
    text = json.dumps(golden, indent=1, ensure_ascii=False) + "\n"
    (HERE / "golden.json").write_text(text, encoding="utf-8", newline="\n")
    errors = sum("error" in c["expected"] for c in golden["cases"])
    print(f"{len(CASES)} cases ({errors} planning errors), {len(VALIDATIONS)} validations")


if __name__ == "__main__":
    main()
