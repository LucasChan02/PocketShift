"""PSP media profiles, probing, encoding, and structural checks."""

from __future__ import annotations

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
PRESETS = {
    # Video ABR, video VBV max rate, standalone MP3 CBR (kbit/s)
    "best": (0, 2000, 320),
    # ABR targets from the Media Manager video settings table.
    "high": (1400, 2000, 256),
    "balanced": (768, 1200, 192),
    "compact": (384, 900, 128),
    "pcm": (0, 0, 0),
}
MODES = ("auto", "video", "audio")
FRAMING = ("fit", "fill")
# No manifests, concat files, network streams, devices, or image sequences.
FORMATS = (
    "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,asf,flv,ogg,"
    "wav,flac,mp3,aac,aiff,ape,wv,tta,ac3,eac3,dts,amr,caf,au,dsf,mpc,"
    "mpc8,w64,opus,oma,rm,mxf,vob,ivf,h264,hevc,h263,m4v,vc1,nut,dv,yuv4mpegpipe,"
    "wtv,mjpeg,mjpeg_2000,asf_o,loas,aptx,aptx_hd,av1,obu,avs2,avs3,daud,dnxhd,dss,dsdiff,dtshd,"
    "dxa,flic,gif,h261,iff,ircam,live_flv,mlp,mmf,mpegvideo,nist_sphere,"
    "nsv,pvf,qcp,r3d,roq,sbc,shorten,smacker,sox,spdif,tak,truehd,vag,"
    "voc,vqf,vvc,wsaud,wve,xa,xmv,xwma,4xm,3dostr,ast,bink,binka,"
    "film_cpk,idcin,ipmovie,rl2,rpl,thp,vmd,vpk"
)
INPUT_FLAGS = ["-protocol_whitelist", "file", "-format_whitelist", FORMATS]
THREADS = str(min(6, os.cpu_count() or 2))


class MediaError(Exception):
    """A user-actionable input, encoder or validation problem."""


class Cancelled(MediaError):
    pass


@dataclass(frozen=True)
class Settings:
    mode: str = "auto"
    quality: str = "best"
    framing: str = "fit"

    def __post_init__(self):
        if self.quality == "pcm" and self.mode != "audio":
            raise MediaError("Select Audio to export PCM WAV.")
        if self.mode not in MODES or self.quality not in PRESETS or self.framing not in FRAMING:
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


def check_tools():
    for name in ("ffmpeg", "ffprobe"):
        if not shutil.which(name):
            raise MediaError(f"Install FFmpeg with ffprobe and add both to PATH. Missing {name}.")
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
    return (
        info.get("format", {}).get("tags", {}).get("major_brand") == "MSNV"
        and video.get("codec_name") == "h264"
        and video.get("profile") == "Main"
        and video.get("level") == 30
        and video.get("pix_fmt") == "yuv420p"
        and video.get("width") == 480
        and video.get("height") == 272
        and video.get("sample_aspect_ratio") == "1:1"
        and video.get("has_b_frames") == 0
        and video.get("field_order") == "progressive"
        and video.get("avg_frame_rate") == fps + ("" if "/" in fps else "/1")
        and audio.get("codec_name") == "aac"
        and audio.get("profile") == "LC"
        and audio.get("channels") == 2
        and audio.get("sample_rate") == "44100"
    )


def plan_for(info: dict, name: str, settings: Settings) -> Plan:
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
    # Never infer compatibility from the filename. Only skip compression for a
    # narrow subset of PSP-branded files with compatible track timings.
    preserve_video = bool(
        video
        and audio
        and settings.quality == "best"
        and settings.framing == "fit"
        and matches_video(info, fps)
        and not hdr
        and video.get("refs") == 1
        and not any(item.get("rotation") for item in video.get("side_data_list", []))
        and 0 < seconds(video.get("bit_rate")) <= 2_000_000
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
    )


def video_filter(plan: Plan) -> str:
    # Work from display aspect ratio, including anamorphic pixel sizes and autorotation.
    # Both dimensions must be even for 4:2:0. Round to the nearest pair of pixels.
    fit = plan.settings.framing == "fit"
    bound = "min" if fit else "max"
    width = f"max(2,2*round({bound}(480,272*dar)/2))"
    height = f"max(2,2*round({bound}(272,480/dar)/2))"
    finish = "pad=480:272:(ow-iw)/2:(oh-ih)/2:black" if fit else "crop=480:272"
    chain = [
        "bwdif=mode=send_frame:deint=interlaced",
        f"fps={plan.fps}:start_time=0",
        f"scale=w='{width}':h='{height}':flags=lanczos+accurate_rnd",
        "setsar=1",
    ]
    if plan.hdr:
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
                "zscale=t=bt709:p=bt709:m=bt709:r=limited:dither=error_diffusion",
            ]
        )
    chain.extend(["format=yuv420p", finish])
    return ",".join(chain)


def music_options(plan: Plan) -> list[str]:
    quality = plan.settings.quality
    if quality == "pcm":
        if plan.duration * 176400 > MAX_FILE - 65536:
            raise MediaError("PCM would exceed FAT32. Split the source or use MP3.")
        return [
            "-ac",
            "2",
            "-ar",
            "44100",
            "-c:a",
            "pcm_s16le",
            "-af",
            "aresample=44100:osf=s16:dither_method=triangular_hp",
            "-f",
            "wav",
        ]
    if plan.preserve_aac:
        return ["-c:a", "copy", "-movflags", "+faststart", "-f", "ipod"]
    options = ["-id3v2_version", "3", "-f", "mp3"]
    if plan.preserve_mp3:
        return [*options, "-c:a", "copy"]
    return [
        *options,
        "-c:a",
        "libmp3lame",
        "-b:a",
        f"{PRESETS[quality][2]}k",
        "-ac",
        "2",
        "-ar",
        "44100",
    ]


def video_options(plan: Plan) -> list[str]:
    if plan.preserve_video:
        return ["-c", "copy"]
    best = plan.settings.quality == "best"
    video_rate, ceiling, _ = PRESETS[plan.settings.quality]
    rate_control = ["-crf", "15"] if best else ["-b:v", f"{video_rate}k"]
    options = [
        "-vf",
        video_filter(plan),
        "-c:v",
        "libx264",
        "-threads:v",
        THREADS,
        "-preset",
        "slow" if best else "medium",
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
        "-g",
        "60",
        "-coder",
        "ac",
        *rate_control,
        "-maxrate:v",
        f"{ceiling}k",
        "-bufsize:v",
        "2000k",
    ]
    if plan.hdr:
        options += [
            "-colorspace",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_range",
            "tv",
        ]
    # Finite padding keeps audio aligned even if one track is much shorter.
    af = "aresample=44100:async=1:first_pts=0"
    if plan.duration and plan.audio is not None:
        af += f",apad=whole_dur={plan.duration:.6f},atrim=duration={plan.duration:.6f}"
    if plan.duration or plan.audio is None:
        options += ["-shortest"]
    return [
        *options,
        "-c:a",
        "aac",
        "-profile:a",
        "aac_low",
        "-b:a",
        "192k" if best else "128k",
        "-ac",
        "2",
        "-ar",
        "44100",
        "-af",
        af,
    ]


def command(source: Path, target: Path, plan: Plan) -> list[str]:
    cmd = [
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
    if plan.audio is None:
        silence = "anullsrc=r=44100:cl=stereo"
        if plan.duration:
            silence += f":d={plan.duration:.6f}"
        cmd += ["-f", "lavfi", "-i", silence]
    if plan.video is not None:
        # FFmpeg's PSP muxer requires video first and exactly one audio track.
        cmd += ["-map", f"0:{plan.video}"]
    cmd += [
        "-map",
        "1:a:0" if plan.audio is None else f"0:{plan.audio}",
        "-map_metadata",
        "-1" if plan.video is not None else "0",
        "-map_chapters",
        "-1",
        "-metadata",
        f"title={plan.title}",
    ]
    if plan.video is None:
        cmd += music_options(plan)
    else:
        cmd += [*video_options(plan), "-movflags", "+faststart", "-f", "psp"]
    return [*cmd, "-fs", str(MAX_FILE + 1), str(target.absolute())]


def validate(path: Path, plan: Plan) -> dict:
    """Reopen the result independently and check the actual encoded parameters."""
    if path.stat().st_size > MAX_FILE:
        raise MediaError("Output exceeds the FAT32 file limit. Split it or choose lower quality.")
    data = probe(path)
    streams = data["streams"]
    fmt = data["format"]
    if not streams:
        raise MediaError("The output has no readable tracks.")
    audio = streams[-1]
    valid = (
        audio["codec_type"] == "audio"
        and audio.get("channels") == 2
        and audio.get("sample_rate") == "44100"
        and seconds(fmt.get("duration")) > 0
    )
    if plan.video is not None:
        video = streams[0]
        if abs(seconds(audio.get("duration")) - seconds(video.get("duration"))) > 0.25:
            raise MediaError("Output track lengths differ. Check the source timestamps.")
        valid = valid and matches_video(data, plan.fps)
        if seconds(fmt["duration"]) > VIDEO_LIMIT:
            raise MediaError("Video exceeds 6 h 30 min. Split it into shorter parts.")
    elif plan.preserve_aac:
        valid = (
            valid
            and len(streams) == 1
            and "mp4" in fmt["format_name"].split(",")
            and audio.get("codec_name") == "aac"
            and audio.get("profile") == "LC"
        )
    elif plan.settings.quality == "pcm":
        valid = (
            valid
            and len(streams) == 1
            and fmt["format_name"] == "wav"
            and audio.get("codec_name") == "pcm_s16le"
        )
    else:
        valid = (
            valid
            and len(streams) == 1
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


def encode(
    source: Path,
    target: Path,
    plan: Plan,
    progress: Callable[[float], None] = lambda _: None,
    cancelled: threading.Event | None = None,
):
    """Write only to a temporary destination. Caller publishes it after validation."""
    if cancelled and cancelled.is_set():
        raise Cancelled()
    with tempfile.TemporaryFile() as errors:
        with subprocess.Popen(
            command(source, target, plan),
            stdout=subprocess.PIPE,
            stderr=errors,
            stdin=subprocess.DEVNULL,
        ) as process:

            def read_progress():
                for line in process.stdout:
                    if line.startswith(b"out_time_us=") and plan.duration:
                        elapsed = seconds(line.partition(b"=")[2]) / 1_000_000
                        progress(min(0.99, elapsed / plan.duration))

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
    validate(target, plan)
    progress(1.0)
