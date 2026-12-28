#!/usr/bin/env python3
"""Launch PocketShift or convert individual files and folders from the terminal."""

from __future__ import annotations

import argparse
import os
import sys
import tempfile
from pathlib import Path

import media

EXTENSIONS = frozenset(
    """
.264 .265 .266 .3g2 .3ga .3gp .3gpp .3gpp2 .aa3 .aac .ac3 .adts .aif .aifc
.aiff .alac .amr .amv .ape .asf .at3 .au .av1 .avi .awb .bik .caf .dff
.divx .dnxhd .dsf .dts .dtshd .dv .dvr-ms .eac3 .ec3 .f4v .flac .flv .gif .h263
.h264 .h265 .h266 .hevc .ivf .latm .loas .m1p .m1v .m2a .m2p .m2t .m2ts .m2v
.m4a .m4b .m4r .m4v .mj2 .mjpeg .mjpg .mka .mkv .mlp .mmv .mov .mp1 .mp2
.mp3 .mp4 .mp4v .mpa .mpc .mpe .mpeg .mpeg1 .mpeg2 .mpg .mpv .mts .mxf .nut
.obu .oga .ogg .ogm .ogv .oma .opus .qt .r3d .ra .rm .rmvb .roq .sbc
.shn .smk .spdif .sph .spx .tak .thd .thp .tod .trp .truehd .ts .tta .vag
.vc1 .vob .voc .vro .vvc .w64 .wav .wave .wavpack .webm .wma .wmv .wtv .wv
.wve .xvid .y4m
""".split()
)


def inputs(paths, root: Path):
    seen = set()
    for path in paths:
        if path.is_dir():
            # Allow -o . and folders nested under the destination. Skip our exports.
            exclude = (
                {root / "MUSIC", root / "VIDEO"}
                if (root == path.resolve() or root in path.resolve().parents)
                else {root}
            )
            files = sorted(
                p
                for p in path.rglob("*")
                if p.is_file()
                and p.suffix.lower() in EXTENSIONS
                and exclude.isdisjoint(p.resolve().parents)
            )
        else:
            files = [path]
        for file in files:
            if file.resolve() not in seen:
                seen.add(file.resolve())
                yield file


def publish(temp: Path, folder: Path, name: str, extension: str) -> Path:
    # Reserve an unused name even on filesystems without hard-link support.
    taken = {p.name.casefold() for p in folder.iterdir()}
    while True:
        result = folder / media.unique_name(media.output_stem(name), extension, taken)
        try:
            result.touch(exist_ok=False)
        except FileExistsError:
            continue
        try:
            os.replace(temp, result)
        except OSError:
            result.unlink(missing_ok=True)
            raise
        return result


def batch(args):
    settings = media.Settings(args.mode, args.quality, args.framing)
    root = args.output.resolve()
    files = list(inputs(args.inputs, root))
    if not files:
        raise media.MediaError("No input files found outside the output folder.")
    failed = 0
    for index, file in enumerate(files, 1):
        print(f"[{index}/{len(files)}] {file}", flush=True)
        try:
            if not file.is_file():
                raise media.MediaError("File not found.")
            plan = media.plan_for(media.probe(file), file.name, settings)
            folder = root / plan.folder
            folder.mkdir(parents=True, exist_ok=True)
            with tempfile.TemporaryDirectory(dir=folder) as work:
                temp = Path(work) / ("pending" + plan.extension)

                def progress(fraction):
                    if sys.stderr.isatty():
                        print(f"\r  {fraction:4.0%}", end="", file=sys.stderr, flush=True)

                media.encode(file, temp, plan, progress)
                result = publish(temp, folder, file.name, plan.extension)
                print(f"\r  Saved {result}", flush=True)
        except (media.MediaError, OSError) as exc:
            failed += 1
            print(f"\r  Error converting {file.name}. {exc}", file=sys.stderr)
    print(f"Converted {len(files) - failed} of {len(files)} files.")
    return int(bool(failed))


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Without input paths, opens a local web interface. Press Ctrl+C to quit.",
    )
    parser.add_argument(
        "inputs", nargs="*", type=Path, help="Files or folders to convert recursively"
    )
    parser.add_argument(
        "-o",
        "--output",
        type=Path,
        default=Path("PSP Export"),
        help="Destination for VIDEO and MUSIC (default is ./PSP Export)",
    )
    parser.add_argument(
        "-m",
        "--mode",
        choices=media.MODES,
        default="auto",
        help="Auto detects content. Audio extracts sound from video.",
    )
    parser.add_argument("-q", "--quality", choices=media.PRESETS, default="best")
    parser.add_argument(
        "--framing",
        choices=media.FRAMING,
        default="fit",
        help="Preserve the full frame or crop centrally to fill the PSP screen",
    )
    parser.add_argument("--port", type=int, default=8765, help="Web interface port")
    parser.add_argument("--no-browser", action="store_true", help="Start without opening a tab")
    try:
        args = parser.parse_args()
        local_bin = Path(sys.argv[0]).resolve().parent / "bin"
        if local_bin.is_dir():
            os.environ["PATH"] = str(local_bin) + os.pathsep + os.environ.get("PATH", "")
        media.check_tools()
        if args.inputs:
            return batch(args)
        from server import serve

        serve(args.port, not args.no_browser)
    except (media.MediaError, OSError) as exc:
        print(f"PocketShift could not continue. {exc}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("\nStopped.")
        return 130


def launch():
    sys.exit(main())


if __name__ == "__main__":
    launch()
