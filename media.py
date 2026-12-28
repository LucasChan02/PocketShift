"""PSP media profiles, probing, encoding, and structural checks."""

from __future__ import annotations

import functools
import json
import math
import os
import re
import shutil
import subprocess
import tempfile
import threading
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path
from typing import Callable

MAX_FILE = 2**32 - 1
VIDEO_LIMIT = 6.5 * 3600
# Keep a margin below FAT32 for container overhead and rate-control overshoot.
FAT32_BUDGET = 0.96
PRESETS = {
    # Video ABR, video VBV max rate, standalone MP3 CBR (kbit/s)
    # Sony's own PSP encoder capped peaks at 4 Mbps (level 2.1 HRD limit).
    "best": (0, 4000, 320),
    # ABR targets from the Media Manager video settings table, encoded in two passes.
    "high": (1400, 2000, 256),
    "balanced": (768, 1200, 192),
    "compact": (384, 900, 128),
    "pcm": (0, 0, 0),
}
# H.264 structure written for the PSP, matching the structure Sony's own PSP
# transcoder used: two reference frames, two consecutive B-frames, no B-pyramid.
# See research/sony_packages.md. Set BFRAMES = 0 and REFS = 1 for the most
# conservative stream if a device ever rejects these files.
REFS = 2
BFRAMES = 2
AUDIO_RATES = ("44100", "48000")
MODES = ("auto", "video", "audio")
FRAMING = ("fit", "fill")
SUBTITLES = ("auto", "off")
TEXT_SUBTITLES = frozenset(
    "subrip srt ass ssa mov_text webvtt text microdvd subviewer subviewer1 sami "
    "realtext pjs mpl2 jacosub vplayer stl".split()
)
BITMAP_SUBTITLES = frozenset("hdmv_pgs_subtitle dvd_subtitle dvb_subtitle xsub".split())
SIDECAR_SUBTITLES = (".ass", ".ssa", ".srt", ".vtt")
# No manifests, concat files, network streams, devices, or image sequences.
FORMATS = (
    "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,asf,flv,ogg,"
    "wav,flac,mp3,aac,aiff,ape,wv,tta,ac3,eac3,dts,amr,caf,au,dsf,mpc,"
    "mpc8,w64,opus,oma,rm,mxf,vob,ivf,h264,hevc,h263,m4v,vc1,nut,dv,yuv4mpegpipe,"
    "wtv,mjpeg,mjpeg_2000,asf_o,loas,aptx,aptx_hd,av1,obu,avs2,avs3,daud,dnxhd,dss,dsdiff,dtshd,"
    "dxa,flic,gif,h261,iff,ircam,live_flv,mlp,mmf,mpegvideo,nist_sphere,"
    "nsv,pvf,qcp,r3d,roq,sbc,shorten,smacker,sox,spdif,tak,truehd,vag,"
    "voc,vqf,vvc,wsaud,wve,xa,xmv,xwma,4xm,3dostr,ast,bink,binka,"
    "film_cpk,idcin,ipmovie,rl2,rpl,thp,vmd,vpk,"
    "apv,evc,iamf,lc3,osq,qoa,dhav,hca,adx,wsd,s337m,srt,ass,webvtt"
)
INPUT_FLAGS = ["-protocol_whitelist", "file", "-format_whitelist", FORMATS]
THREADS = str(min(6, os.cpu_count() or 2))
THUMBNAIL = (160, 120)
COVER_SIZE = 320


class MediaError(Exception):
    """A user-actionable input, encoder or validation problem."""


class Cancelled(MediaError):
    pass


@dataclass(frozen=True)
class Settings:
    mode: str = "auto"
    quality: str = "best"
    framing: str = "fit"
    subtitles: str = "auto"

    def __post_init__(self):
        if self.quality == "pcm" and self.mode != "audio":
            raise MediaError("Select Audio to export PCM WAV.")
        if (
            self.mode not in MODES
            or self.quality not in PRESETS
            or self.framing not in FRAMING
            or self.subtitles not in SUBTITLES
        ):
            raise MediaError("Unknown output setting.")


@dataclass(frozen=True)
class Plan:
    video: int | None
    audio: int | None
    duration: float
    fps: str
    settings: Settings
    title: str
    preserve_mp3: bool = False
    preserve_aac: bool = False
    preserve_video: bool = False
    hdr: bool = False
    assume_matrix: bool = False
    assume_primaries: bool = False
    # Burned-in subtitles: a stream index in the source, or a sidecar file.
    subtitle: int | None = None
    subtitle_order: int = 0
    subtitle_text: bool = False
    subtitle_file: str | None = None
    source_size: tuple[int, int] = (0, 0)
    # Matrix to read an untagged source with; HD video is normally BT.709.
    source_matrix: str = ""
    cover: int | None = None
    # Video soundtracks keep 44.1 kHz sources; everything else uses 48 kHz like Sony's
    # PSP transcoder, so typical 48 kHz video audio is never resampled.
    audio_rate: int = 48000

    @property
    def folder(self):
        return "VIDEO" if self.video is not None else "MUSIC"

    @property
    def preserved(self):
        return self.preserve_mp3 or self.preserve_aac or self.preserve_video

    @property
    def extension(self):
        if self.preserve_aac:
            return ".M4A"
        if self.settings.quality == "pcm":
            return ".WAV"
        return ".MP4" if self.video is not None else ".MP3"

    @property
    def subtitled(self):
        return self.subtitle is not None or self.subtitle_file is not None

    @property
    def two_pass(self):
        return self.video is not None and not self.preserve_video and self.settings.quality != "best"

    @property
    def audio_kbps(self):
        return 192 if self.settings.quality == "best" else 128

    @property
    def vbv_buffer(self):
        return 4000 if self.settings.quality == "best" else 2000


def output_stem(name: str) -> str:
    """Make a single short FAT-friendly component, also safe inside a ZIP."""
    name = name.replace("\\", "/").rsplit("/", 1)[-1]
    stem = re.sub(r'[\x00-\x1f<>:"/\\|?*]', "_", Path(name).stem).strip(" .")
    stem = stem.encode("utf-8")[:160].decode("utf-8", "ignore").rstrip(" .") or "Media"
    if re.match(r"^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)", stem, re.I):
        stem = "_" + stem
    return stem


def unique_name(stem: str, extension: str, taken: set[str]) -> str:
    name = stem + extension
    number = 1
    while name.casefold() in taken:
        number += 1
        name = f"{stem} ({number}){extension}"
    taken.add(name.casefold())
    return name


def thumbnail_path(path: Path) -> Path:
    """The PSP pairs a video with a same-named JPEG thumbnail ending in .THM."""
    return path.with_suffix(".THM")


@functools.cache
def capabilities() -> dict:
    """Optional FFmpeg features that improve quality when the build has them."""

    def listing(flag):
        try:
            result = subprocess.run(
                ["ffmpeg", "-hide_banner", flag], capture_output=True, timeout=15
            )
            return result.stdout
        except (OSError, subprocess.SubprocessError):
            return b""

    def has(text, name):
        return re.search(rb"\s" + re.escape(name.encode()) + rb"\s", text) is not None

    encoders, filters = listing("-encoders"), listing("-filters")
    version = listing("-version")
    return {
        "encoders": {n for n in ("libx264", "aac", "aac_at", "libfdk_aac", "libmp3lame", "mjpeg") if has(encoders, n)},
        "filters": {n for n in ("subtitles", "zscale", "tonemap", "overlay", "thumbnail") if has(filters, n)},
        "soxr": b"--enable-libsoxr" in version,
    }


def check_tools():
    for name in ("ffmpeg", "ffprobe"):
        if not shutil.which(name):
            raise MediaError(f"Install FFmpeg with ffprobe and add both to PATH. Missing {name}.")
    capabilities.cache_clear()
    for flag, needed in (("-encoders", ("libx264", "aac", "libmp3lame")), ("-muxers", ("psp",))):
        result = subprocess.run(["ffmpeg", "-hide_banner", flag], capture_output=True, timeout=15)
        for feature in needed:
            if not re.search(rb"\s" + feature.encode() + rb"\s", result.stdout):
                raise MediaError(f"Your FFmpeg build lacks {feature}. Install a full build.")


def probe(path: Path) -> dict:
    try:
        p = subprocess.run(
            [
                "ffprobe",
                "-v",
                "error",
                *INPUT_FLAGS,
                "-show_streams",
                "-show_format",
                # Extradata carries the H.264 SPS. Newer ffprobe no longer reports refs.
                "-show_data",
                "-of",
                "json",
                "-i",
                str(path.absolute()),
            ],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        if p.returncode == 0:
            return json.loads(p.stdout)
    except subprocess.TimeoutExpired:
        raise MediaError("Reading the media timed out. Check the source file.") from None
    except (ValueError, UnicodeError):
        pass
    raise MediaError("Can't read this file. Choose a valid, supported audio or video file.")


def seconds(value) -> float:
    try:
        value = float(value)
        return value if math.isfinite(value) and value > 0 else 0
    except (TypeError, ValueError):
        return 0


# --- H.264 sequence parameter set -------------------------------------------------


def hexdump_bytes(text: str) -> bytes:
    """Decode ffprobe's -show_data hexdump ("00000000: 014d 4015 ...  ascii")."""
    data = bytearray()
    for line in text.splitlines():
        if re.match(r"^[0-9a-f]{8}: ", line):
            data += bytes.fromhex(line[10:50].replace(" ", ""))
    return bytes(data)


class _Bits:
    def __init__(self, data: bytes):
        self.data, self.pos = data, 0

    def bit(self) -> int:
        if self.pos >= len(self.data) * 8:
            raise ValueError("SPS truncated")
        value = (self.data[self.pos >> 3] >> (7 - (self.pos & 7))) & 1
        self.pos += 1
        return value

    def bits(self, count: int) -> int:
        value = 0
        for _ in range(count):
            value = value << 1 | self.bit()
        return value

    def ue(self) -> int:
        zeros = 0
        while not self.bit():
            zeros += 1
            if zeros > 31:
                raise ValueError("Invalid Exp-Golomb code")
        return (1 << zeros) - 1 + self.bits(zeros)

    def se(self) -> int:
        k = self.ue()
        return (k + 1) // 2 if k & 1 else -(k // 2)


def parse_sps(nal: bytes) -> dict:
    """Parse the fields of an H.264 SPS NAL unit that decide PSP compatibility."""
    if not nal or nal[0] & 0x1F != 7:
        raise ValueError("Not an SPS")
    rbsp = bytearray()
    zeros = 0
    for byte in nal[1:]:
        if zeros >= 2 and byte == 3:
            zeros = 0
            continue
        rbsp.append(byte)
        zeros = zeros + 1 if byte == 0 else 0
    r = _Bits(bytes(rbsp))
    profile, constraints, level = r.bits(8), r.bits(8), r.bits(8)
    r.ue()
    chroma, depth = 1, 8
    if profile in (100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135):
        chroma = r.ue()
        if chroma == 3:
            r.bit()
        depth = 8 + r.ue()
        r.ue()
        r.bit()
        if r.bit():
            for i in range(12 if chroma == 3 else 8):
                if r.bit():
                    last = following = 8
                    for _ in range(16 if i < 6 else 64):
                        if following:
                            following = (last + r.se() + 256) % 256
                        last = following or last
    r.ue()
    poc_type = r.ue()
    if poc_type == 0:
        r.ue()
    elif poc_type == 1:
        r.bit()
        r.se()
        r.se()
        for _ in range(r.ue()):
            r.se()
    refs = r.ue()
    r.bit()
    width_mbs, height_units = r.ue() + 1, r.ue() + 1
    frame_mbs_only = r.bit()
    return {
        "profile_idc": profile,
        "constraint_flags": constraints,
        "level_idc": level,
        "chroma_format_idc": chroma,
        "bit_depth": depth,
        "refs": refs,
        "frame_mbs_only": bool(frame_mbs_only),
        "width_mbs": width_mbs,
        "height_mbs": height_units * (2 - frame_mbs_only),
    }


def h264_sps(stream: dict) -> dict | None:
    """Read the first SPS from avcC or Annex B extradata reported by ffprobe."""
    data = hexdump_bytes(stream.get("extradata") or "")
    try:
        if data[:1] == b"\x01" and len(data) > 8 and data[5] & 0x1F:
            size = int.from_bytes(data[6:8], "big")
            return parse_sps(data[8 : 8 + size])
        for match in re.finditer(rb"\x00\x00\x01", data):
            start = match.end()
            if start < len(data) and data[start] & 0x1F == 7:
                end = data.find(b"\x00\x00\x01", start)
                nal = data[start : end if end > 0 else None].rstrip(b"\x00")
                return parse_sps(nal)
    except (ValueError, IndexError):
        pass
    return None


# --- Planning -------------------------------------------------------------------


def frame_rate(stream: dict) -> str:
    """Retain common film and TV cadences and halve 48/50/60 fps sources."""
    for key in ("avg_frame_rate", "r_frame_rate"):
        try:
            fps = float(Fraction(stream.get(key, "0/0")))
        except (ValueError, ZeroDivisionError):
            continue
        if fps > 0:
            break
    else:
        return "30000/1001"
    while fps > 60.1:
        fps /= 2
    if 47.8 <= fps <= 60.1:
        fps /= 2
    for rate in ("24000/1001", "24", "25", "30000/1001", "30"):
        if abs(fps - float(Fraction(rate))) < 0.01:
            return rate
    return "30000/1001"


def matches_video(info: dict, fps: str) -> bool:
    """Common PSP profile checks for exports and quality-preserving remuxes."""
    streams = info.get("streams", [])
    if len(streams) != 2:
        return False
    video, audio = streams
    sps = h264_sps(video)
    return (
        info.get("format", {}).get("tags", {}).get("major_brand") == "MSNV"
        and video.get("codec_name") == "h264"
        and video.get("profile") == "Main"
        and 10 <= (video.get("level") or 0) <= 30
        and video.get("pix_fmt") == "yuv420p"
        and video.get("width") == 480
        and video.get("height") == 272
        and video.get("sample_aspect_ratio") == "1:1"
        and video.get("has_b_frames", 0) <= (1 if BFRAMES else 0)
        and video.get("field_order") == "progressive"
        and video.get("avg_frame_rate") == fps + ("" if "/" in fps else "/1")
        and sps is not None
        and 1 <= sps["refs"] <= REFS
        and sps["frame_mbs_only"]
        and audio.get("codec_name") == "aac"
        and audio.get("profile") == "LC"
        and audio.get("channels") == 2
        and audio.get("sample_rate") in AUDIO_RATES
    )


def sidecar_subtitle(source: Path | None) -> Path | None:
    """Find Movie.srt or Movie.en.ass next to Movie.mkv (command line only)."""
    if not source:
        return None
    try:
        candidates = sorted(
            p
            for p in source.parent.iterdir()
            if p.suffix.lower() in SIDECAR_SUBTITLES
            and p.is_file()
            and (p.stem == source.stem or p.stem.rsplit(".", 1)[0] == source.stem)
        )
    except OSError:
        return None
    return min(candidates, key=lambda p: (p.stem != source.stem, str(p)), default=None)


def plan_for(info: dict, name: str, settings: Settings, source: Path | None = None) -> Plan:
    streams = info.get("streams", [])

    def first(kind):
        tracks = []
        for st in streams:
            disp = st.get("disposition", {})
            if st.get("codec_type") != kind or st.get("codec_name") == "unknown":
                continue
            if any(disp.get(k) for k in ("attached_pic", "timed_thumbnails", "still_image")):
                continue
            if kind == "video" and (st.get("width", 1) == 0 or st.get("height", 1) == 0):
                continue
            tracks.append(st)
        return max(
            tracks,
            key=lambda st: (
                bool(st.get("disposition", {}).get("default")),
                not st.get("disposition", {}).get("comment"),
                st.get("width", 0) * st.get("height", 0),
            ),
            default=None,
        )

    video, audio = first("video"), first("audio")
    if settings.mode == "audio":
        video = None
    if settings.mode == "video" and not video:
        raise MediaError("No video track found. Choose Auto or Audio for this file.")
    if not video and not audio:
        raise MediaError(
            "No audio track found."
            if settings.mode == "audio"
            else "No playable media tracks found."
        )
    container = info.get("format", {})
    duration = seconds((video or audio).get("duration")) or seconds(container.get("duration"))
    if video and duration > VIDEO_LIMIT:
        raise MediaError("Video exceeds the PSP's approximate 6 h 30 min limit. Split it first.")
    title = str(container.get("tags", {}).get("title") or output_stem(name))
    title = re.sub(r"[\x00-\x1f]", " ", title)[:100]
    fps = frame_rate(video) if video else ""
    hdr = (video or {}).get("color_transfer") in ("smpte2084", "arib-std-b67")

    # Subtitles: burn the track a desktop player would show by default.
    subtitle = subtitle_file = None
    subtitle_order, subtitle_text = 0, False
    if video and settings.subtitles == "auto":
        caps = capabilities()["filters"]
        order = 0
        chosen = None
        for st in streams:
            if st.get("codec_type") != "subtitle":
                continue
            codec = st.get("codec_name")
            disp = st.get("disposition", {})
            usable = (codec in TEXT_SUBTITLES and "subtitles" in caps) or (
                codec in BITMAP_SUBTITLES and "overlay" in caps
            )
            rank = 2 if disp.get("forced") else 1 if disp.get("default") else 0
            if usable and rank and (chosen is None or rank > chosen[0]):
                chosen = (rank, st, order)
            order += 1
        if chosen:
            _, st, subtitle_order = chosen
            subtitle = st["index"]
            subtitle_text = st.get("codec_name") in TEXT_SUBTITLES
        elif "subtitles" in caps and (sidecar := sidecar_subtitle(source)):
            subtitle_file = str(sidecar)

    # Never infer compatibility from the filename. Only skip compression for a
    # narrow subset of PSP-branded files with compatible track timings.
    preserve_video = bool(
        video
        and audio
        and settings.quality == "best"
        and settings.framing == "fit"
        and subtitle is None
        and subtitle_file is None
        and matches_video(info, fps)
        and not hdr
        and not any(item.get("rotation") for item in video.get("side_data_list", []))
        and 0 < seconds(video.get("bit_rate")) <= PRESETS["best"][1] * 1000
        and 0 < seconds(audio.get("bit_rate")) <= 256_000
        and seconds(video.get("duration")) > 0
        and abs(seconds(audio.get("duration")) - seconds(video.get("duration"))) <= 0.1
    )
    copy_music = bool(
        not video
        and settings.quality == "best"
        and audio.get("sample_rate") == "44100"
        and audio.get("channels") == 2
        and 32000 <= seconds(audio.get("bit_rate")) <= 320000
    )
    cover = None
    if not video and settings.quality != "pcm":
        cover = next(
            (
                st["index"]
                for st in streams
                if st.get("codec_type") == "video"
                and st.get("disposition", {}).get("attached_pic")
                and st.get("width", 0) > 0
            ),
            None,
        )
    return Plan(
        video["index"] if video else None,
        audio["index"] if audio else None,
        duration,
        fps,
        settings,
        title,
        preserve_mp3=copy_music and audio.get("codec_name") == "mp3",
        preserve_aac=copy_music
        and audio.get("codec_name") == "aac"
        and audio.get("profile") == "LC"
        and audio.get("codec_tag_string") == "mp4a"
        and "mp4" in container.get("format_name", "").split(","),
        preserve_video=preserve_video,
        hdr=hdr,
        assume_matrix=hdr and video.get("color_space") in (None, "unknown", "unspecified"),
        assume_primaries=hdr and video.get("color_primaries") in (None, "unknown", "unspecified"),
        subtitle=subtitle,
        subtitle_order=subtitle_order,
        subtitle_text=subtitle_text,
        subtitle_file=subtitle_file,
        source_size=(int((video or {}).get("width") or 0), int((video or {}).get("height") or 0)),
        source_matrix="bt709"
        if video
        and not hdr
        and video.get("color_space") in (None, "unknown", "unspecified")
        and int(video.get("height") or 0) >= 600
        else "",
        cover=cover,
        audio_rate=int(audio.get("sample_rate")) if audio and audio.get("sample_rate") == "44100" else 48000,
    )


# --- Command construction -------------------------------------------------------


def filter_escape(value: str) -> str:
    """Escape a filter option value, then the filtergraph, as FFmpeg documents."""
    value = re.sub(r"([\\':])", r"\\\1", value)
    return re.sub(r"([\\'\[\],;])", r"\\\1", value)


def rate_budget(plan: Plan) -> int | None:
    """Highest average video kbit/s that keeps the MP4 inside a FAT32 file."""
    if not plan.duration:
        return None
    total = MAX_FILE * FAT32_BUDGET * 8 / plan.duration / 1000
    return int(total - plan.audio_kbps - 24)


def video_rates(plan: Plan) -> tuple[int, int]:
    rate, ceiling, _ = PRESETS[plan.settings.quality]
    budget = rate_budget(plan)
    if budget is not None:
        if budget < 150:
            raise MediaError("This video is too long to fit in one PSP file. Split it first.")
        ceiling = min(ceiling, budget)
        rate = min(rate, budget) if rate else 0
    return rate, ceiling


def video_filter(plan: Plan, source: Path | None = None) -> str:
    """Build the filtergraph that ends with the output label [v]."""
    # Work from display aspect ratio, including anamorphic pixel sizes and autorotation.
    # Both dimensions must be even for 4:2:0. Round to the nearest pair of pixels.
    fit = plan.settings.framing == "fit"
    bound = "min" if fit else "max"
    width = f"max(2,2*round({bound}(480,272*dar)/2))"
    height = f"max(2,2*round({bound}(272,480/dar)/2))"
    finish = "pad=480:272:(ow-iw)/2:(oh-ih)/2:black" if fit else "crop=480:272"
    head = f"[0:{plan.video}]bwdif=mode=send_frame:deint=interlaced"
    if plan.subtitle is not None and not plan.subtitle_text:
        # Bitmap subtitles are drawn at their authored size, then scaled with the picture.
        head += (
            f"[deint];[deint][0:{plan.subtitle}]overlay=x=(W-w)/2:y=H-h:"
            "eof_action=pass:repeatlast=0"
        )
    chain = [
        head,
        f"fps={plan.fps}:start_time=0",
    ]
    if plan.hdr:
        chain.append(
            f"scale=w='{width}':h='{height}':flags=lanczos+accurate_rnd+full_chroma_int"
        )
        # Resize at the native depth before converting to floating-point RGB.
        # With incomplete PQ/HLG tags, assume the usual BT.2020 primaries/matrix.
        if plan.assume_matrix:
            chain.append("setparams=colorspace=bt2020nc")
        if plan.assume_primaries:
            chain.append("setparams=color_primaries=bt2020")
        chain.extend(
            [
                "zscale=t=linear:npl=100",
                "format=gbrpf32le",
                "zscale=p=bt709",
                "tonemap=tonemap=mobius:desat=2",
                "zscale=t=bt709:p=bt709:m=170m:r=limited:dither=error_diffusion",
            ]
        )
    else:
        # Standard-definition output uses the BT.601 matrix that SD decoders assume.
        matrix = f"in_color_matrix={plan.source_matrix}:" if plan.source_matrix else ""
        chain.append(
            f"scale=w='{width}':h='{height}':flags=lanczos+accurate_rnd+full_chroma_int:"
            f"{matrix}out_color_matrix=bt601:out_range=tv"
        )
    chain.extend(["setsar=1", "format=yuv420p"])
    if (plan.subtitle is not None and plan.subtitle_text) or plan.subtitle_file:
        # Text is rendered at PSP resolution so glyphs stay sharp on the small screen.
        name = plan.subtitle_file or str((source or Path("source")).absolute())
        option = f"subtitles=filename={filter_escape(Path(name).as_posix())}"
        if plan.subtitle_file is None:
            option += f":si={plan.subtitle_order}"
        w, h = plan.source_size
        if w and h:
            option += f":original_size={w}x{h}"
        chain.append(option)
    chain.append(finish)
    return ",".join(chain) + "[v]"


def audio_filter(plan: Plan, extra: str = "", rate: int = 44100) -> str:
    resampler = ":resampler=soxr:precision=28" if capabilities()["soxr"] else ""
    return f"aresample={rate}{resampler}{extra}"


def aac_options(kbps: int) -> list[str]:
    """Prefer the strongest AAC-LC encoder in this FFmpeg build."""
    encoders = capabilities()["encoders"]
    if "aac_at" in encoders:
        return ["-c:a", "aac_at", "-profile:a", "0", "-b:a", f"{kbps}k"]
    if "libfdk_aac" in encoders:
        return ["-c:a", "libfdk_aac", "-profile:a", "aac_low", "-b:a", f"{kbps}k"]
    return ["-c:a", "aac", "-profile:a", "aac_low", "-b:a", f"{kbps}k"]


def cover_options(plan: Plan) -> list[str]:
    """Embed front cover art as a small baseline JPEG."""
    if plan.cover is None:
        return []
    size = COVER_SIZE
    return [
        "-map",
        f"0:{plan.cover}",
        "-c:v",
        "mjpeg",
        "-q:v",
        "3",
        "-vf",
        f"scale='min({size},iw)':'min({size},ih)':force_original_aspect_ratio=decrease:"
        "force_divisible_by=2:flags=lanczos,format=yuvj420p",
        "-disposition:v",
        "attached_pic",
    ]


def music_options(plan: Plan) -> list[str]:
    quality = plan.settings.quality
    if quality == "pcm":
        if plan.duration * 176400 > MAX_FILE - 65536:
            raise MediaError("PCM would exceed FAT32. Split the source or use MP3.")
        return [
            "-ac",
            "2",
            "-c:a",
            "pcm_s16le",
            "-af",
            audio_filter(plan, ":osf=s16:dither_method=triangular_hp"),
            "-f",
            "wav",
        ]
    if plan.preserve_aac:
        return ["-c:a", "copy", *cover_options(plan), "-movflags", "+faststart", "-f", "ipod"]
    kbps = PRESETS[quality][2]
    if not plan.preserve_mp3 and plan.duration * kbps * 125 > MAX_FILE * FAT32_BUDGET:
        raise MediaError("This recording is too long for one MP3 file. Split it first.")
    options = ["-id3v2_version", "3", *cover_options(plan), "-f", "mp3"]
    if plan.preserve_mp3:
        return [*options, "-c:a", "copy"]
    return [
        *options,
        "-c:a",
        "libmp3lame",
        "-b:a",
        f"{kbps}k",
        "-compression_level",
        "0",
        "-ac",
        "2",
        "-af",
        audio_filter(plan),
    ]


def video_options(
    plan: Plan, stage: int = 0, passlog: str = "", source: Path | None = None
) -> list[str]:
    if plan.preserve_video:
        return ["-map", f"0:{plan.video}", "-c", "copy"]
    best = plan.settings.quality == "best"
    rate, ceiling = video_rates(plan)
    rate_control = ["-crf", "15"] if best else ["-b:v", f"{rate}k"]
    if stage:
        rate_control += ["-pass", str(stage), "-passlogfile", passlog]
    x264 = ["aq-mode=3"]
    if BFRAMES:
        x264 += ["b-pyramid=none", "weightp=0"]
    options = [
        "-filter_complex",
        video_filter(plan, source),
        "-map",
        "[v]",
        "-c:v",
        "libx264",
        "-threads:v",
        THREADS,
        "-preset",
        "veryslow" if best else "slower",
        "-profile:v",
        "main",
        "-level:v",
        "3.0",
        "-pix_fmt",
        "yuv420p",
        "-refs",
        str(REFS),
        "-bf",
        str(BFRAMES),
        "-g",
        "60",
        "-coder",
        "ac",
        "-x264-params",
        ":".join(x264),
        *rate_control,
        "-maxrate:v",
        f"{ceiling}k",
        "-bufsize:v",
        f"{plan.vbv_buffer}k",
        "-colorspace",
        "smpte170m",
        "-color_range",
        "tv",
    ]
    if plan.hdr:
        options += ["-color_trc", "bt709", "-color_primaries", "bt709"]
    return options


def audio_track_options(plan: Plan) -> list[str]:
    # Finite padding keeps audio aligned even if one track is much shorter.
    extra = ":async=1:first_pts=0"
    af = audio_filter(plan, extra, plan.audio_rate)
    if plan.duration and plan.audio is not None:
        af += f",apad=whole_dur={plan.duration:.6f},atrim=duration={plan.duration:.6f}"
    options = ["-shortest"] if plan.duration or plan.audio is None else []
    if plan.preserve_video:
        # Copied tracks already have matching lengths; -shortest would drop a packet.
        return ["-map", f"0:{plan.audio}"]
    return [
        *options,
        "-map",
        "1:a:0" if plan.audio is None else f"0:{plan.audio}",
        *aac_options(plan.audio_kbps),
        "-ac",
        "2",
        "-af",
        af,
    ]


def _base(source: Path) -> list[str]:
    return [
        "ffmpeg",
        "-nostdin",
        "-hide_banner",
        "-v",
        "error",
        "-y",
        "-xerror",
        "-abort_on",
        "empty_output_stream",
        "-progress",
        "pipe:1",
        "-nostats",
        "-filter_threads",
        THREADS,
        "-threads",
        THREADS,
        *INPUT_FLAGS,
        "-i",
        str(source.absolute()),
    ]


def command(source: Path, target: Path, plan: Plan, stage: int = 0, passlog: str = "") -> list[str]:
    """One FFmpeg invocation. Stage 1 is the analysis pass of a two-pass encode."""
    cmd = _base(source)
    if plan.video is None:
        cmd += [
            "-map",
            f"0:{plan.audio}",
            "-map_metadata",
            "0",
            "-map_chapters",
            "-1",
            "-metadata",
            f"title={plan.title}",
            *music_options(plan),
        ]
        return [*cmd, "-fs", str(MAX_FILE + 1), str(target.absolute())]
    if stage == 1:
        return [
            *cmd,
            *video_options(plan, 1, passlog, source),
            "-an",
            "-f",
            "null",
            "-",
        ]
    if plan.audio is None:
        silence = f"anullsrc=r={plan.audio_rate}:cl=stereo"
        if plan.duration:
            silence += f":d={plan.duration:.6f}"
        cmd += ["-f", "lavfi", "-i", silence]
    # FFmpeg's PSP muxer requires video first and exactly one audio track.
    cmd += [
        *video_options(plan, stage, passlog, source),
        *audio_track_options(plan),
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-metadata",
        f"title={plan.title}",
        "-movflags",
        "+faststart",
        "-f",
        "psp",
    ]
    return [*cmd, "-fs", str(MAX_FILE + 1), str(target.absolute())]


def thumbnail_command(video: Path, target: Path, duration: float) -> list[str]:
    """A 160x120 baseline JPEG from a representative frame near the start."""
    width, height = THUMBNAIL
    start = min(duration * 0.1, 60) if duration else 0
    return [
        "ffmpeg",
        "-nostdin",
        "-hide_banner",
        "-v",
        "error",
        "-y",
        "-ss",
        f"{start:.3f}",
        "-i",
        str(video.absolute()),
        "-an",
        "-frames:v",
        "1",
        "-vf",
        # Fitted inside the frame with black bars, as Sony's PSP software did.
        f"thumbnail=48,scale={width}:{height}:force_original_aspect_ratio=decrease:"
        f"flags=lanczos,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:black,format=yuvj420p",
        "-c:v",
        "mjpeg",
        "-q:v",
        "2",
        "-f",
        "image2",
        str(target.absolute()),
    ]


# --- Validation -----------------------------------------------------------------


def validate(path: Path, plan: Plan) -> dict:
    """Reopen the result independently and check the actual encoded parameters."""
    if path.stat().st_size > MAX_FILE:
        raise MediaError("Output exceeds the FAT32 file limit. Split it or choose lower quality.")
    data = probe(path)
    streams = data["streams"]
    fmt = data["format"]
    sound = [s for s in streams if s.get("codec_type") == "audio"]
    art = [s for s in streams if s.get("disposition", {}).get("attached_pic")]
    if not sound:
        raise MediaError("The output has no readable audio track.")
    audio = sound[0]
    valid = (
        len(sound) == 1
        and audio.get("channels") == 2
        and audio.get("sample_rate") == str(plan.audio_rate if plan.video is not None else 44100)
        and seconds(fmt.get("duration")) > 0
    )
    if plan.video is not None:
        video = streams[0]
        if abs(seconds(audio.get("duration")) - seconds(video.get("duration"))) > 0.25:
            raise MediaError("Output track lengths differ. Check the source timestamps.")
        valid = valid and matches_video(data, plan.fps)
        if seconds(fmt.get("duration")) > VIDEO_LIMIT:
            raise MediaError("Video exceeds 6 h 30 min. Split it into shorter parts.")
    else:
        valid = valid and len(streams) == 1 + len(art) and len(art) <= 1
        if plan.preserve_aac:
            valid = (
                valid
                and "mp4" in fmt["format_name"].split(",")
                and audio.get("codec_name") == "aac"
                and audio.get("profile") == "LC"
            )
        elif plan.settings.quality == "pcm":
            valid = valid and fmt["format_name"] == "wav" and audio.get("codec_name") == "pcm_s16le"
        else:
            valid = (
                valid
                and fmt["format_name"] == "mp3"
                and audio.get("codec_name") == "mp3"
                and (
                    plan.preserve_mp3
                    or int(audio.get("bit_rate", 0)) == PRESETS[plan.settings.quality][2] * 1000
                )
            )
    if not valid:
        raise MediaError("The encoded file did not pass the PSP profile checks.")
    return data


# --- Execution ------------------------------------------------------------------


def _run(cmd, plan, progress, cancelled, offset=0.0, scale=1.0):
    with tempfile.TemporaryFile() as errors:
        with subprocess.Popen(
            cmd, stdout=subprocess.PIPE, stderr=errors, stdin=subprocess.DEVNULL
        ) as process:

            def read_progress():
                for line in process.stdout:
                    if line.startswith(b"out_time_us=") and plan.duration:
                        elapsed = seconds(line.partition(b"=")[2]) / 1_000_000
                        progress(min(0.99, offset + scale * min(1, elapsed / plan.duration)))

            reader = threading.Thread(target=read_progress, daemon=True)
            reader.start()
            try:
                while process.poll() is None:
                    if cancelled and cancelled.is_set():
                        raise Cancelled()
                    try:
                        process.wait(timeout=0.25)
                    except subprocess.TimeoutExpired:
                        pass
            finally:
                if process.poll() is None:
                    process.kill()
                process.wait()
                reader.join()
            if process.returncode:
                errors.seek(0)
                log = errors.read(4096).decode("utf-8", "replace").strip()
                if plan.hdr and "No such filter" in log:
                    raise MediaError(
                        "Install a full FFmpeg build with zscale and tonemap for HDR video."
                    )
                detail = next((line for line in log.splitlines() if line), "Check the input.")
                raise MediaError(f"Encoding failed. {detail[:250]}")


def encode(
    source: Path,
    target: Path,
    plan: Plan,
    progress: Callable[[float], None] = lambda _: None,
    cancelled: threading.Event | None = None,
):
    """Write only to temporary destinations. Caller publishes them after validation.

    Videos also receive a thumbnail at thumbnail_path(target).
    """
    if cancelled and cancelled.is_set():
        raise Cancelled()
    if plan.two_pass:
        with tempfile.TemporaryDirectory(prefix="pocketshift-pass-") as work:
            log = str(Path(work) / "x264")
            _run(command(source, target, plan, 1, log), plan, progress, cancelled, 0, 0.45)
            _run(command(source, target, plan, 2, log), plan, progress, cancelled, 0.45, 0.55)
    else:
        _run(command(source, target, plan), plan, progress, cancelled)
    validate(target, plan)
    if plan.video is not None:
        thumb = thumbnail_path(target)
        try:
            subprocess.run(
                thumbnail_command(target, thumb, plan.duration),
                stdin=subprocess.DEVNULL,
                capture_output=True,
                timeout=120,
                check=True,
            )
        except (OSError, subprocess.SubprocessError):
            # A missing thumbnail never blocks playback.
            thumb.unlink(missing_ok=True)
    progress(1.0)
