"""End-to-end checks using small synthetic signals and optional FFmpeg encoders."""

import subprocess
import tempfile
import unittest
from pathlib import Path

import media


def run(*args):
    return subprocess.check_output(
        ["ffmpeg", "-nostdin", "-loglevel", "error", "-xerror", *args], timeout=40
    )


class Profiles(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.encoders = run("-hide_banner", "-encoders")

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def convert(self, source, output, **kw):
        plan = media.plan_for(media.probe(source), source.name, media.Settings(**kw))
        result = self.root / (output + plan.extension)
        media.encode(source, result, plan)
        run("-i", result, "-f", "null", "-")
        return plan, result, media.probe(result)["streams"]

    def test_sony_targets(self):
        for quality, target in (("compact", 384), ("balanced", 768), ("high", 1400)):
            info = {"streams": [{"codec_type": "video", "index": 0}]}
            plan = media.plan_for(info, "x.mov", media.Settings(quality=quality))
            args = media.command(Path("x.mov"), Path("x.MP4"), plan)
            self.assertEqual(args[args.index("-b:v") + 1], str(target) + "k")
            self.assertEqual(args[args.index("-b:a") + 1], "128k")

    def test_psp_round_trip_preserves_both_tracks(self):
        source = self.root / "original.mkv"
        run(
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=30:duration=2",
            "-f",
            "lavfi",
            "-i",
            "sine=duration=2",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
            source,
        )
        original, one, _ = self.convert(source, "first", quality="balanced")
        self.assertFalse(original.preserve_video)
        copy, two, _ = self.convert(one, "second")
        self.assertTrue(copy.preserve_video)
        for track in ("0:a", "0:v"):

            def packets(path):
                return run("-i", path, "-map", track, "-c", "copy", "-f", "data", "-")

            self.assertEqual(packets(one), packets(two))
        for settings in (media.Settings(quality="high"), media.Settings(framing="fill")):
            self.assertFalse(media.plan_for(media.probe(one), one.name, settings).preserve_video)
        info = media.probe(one)
        info["streams"][0]["level"] = 41
        self.assertFalse(media.plan_for(info, one.name, media.Settings()).preserve_video)

    def test_av1_opus_surround_unknown_suffix(self):
        if b"libaom-av1" not in self.encoders or b"libopus" not in self.encoders:
            self.skipTest("Needs libaom and libopus to generate the fixture.")
        src = self.root / "clip.data"
        run(
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x90:rate=24:duration=0.7",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=cl=5.1:r=48000:d=0.7",
            "-c:v",
            "libaom-av1",
            "-cpu-used",
            "8",
            "-threads",
            "2",
            "-c:a",
            "libopus",
            "-f",
            "webm",
            src,
        )
        plan, _, (v, a) = self.convert(src, "AV1")
        self.assertEqual(plan.fps, "24")
        self.assertEqual((v["height"], a["channels"]), (272, 2))

    def test_ten_bit_hevc_tone_mapping(self):
        if b"libx265" not in self.encoders or b"zscale" not in run("-hide_banner", "-filters"):
            self.skipTest("Needs libx265 and zscale.")
        for trc in ("smpte2084", "arib-std-b67"):
            with self.subTest(transfer=trc):
                src = self.root / (trc + ".mkv")
                tags = (
                    ":transfer=16:colorprim=9:colormatrix=9"
                    if trc == "smpte2084"
                    else ":transfer=18"
                )
                run(
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x360:rate=50:duration=0.6,format=yuv420p10le",
                    "-c:v",
                    "libx265",
                    "-preset",
                    "ultrafast",
                    "-threads",
                    "1",
                    "-x265-params",
                    "pools=none:frame-threads=1:log-level=error" + tags,
                    src,
                )
                plan, result, (v, _) = self.convert(src, trc)
                self.assertTrue(plan.hdr)
                self.assertEqual(
                    (v["color_transfer"], v["color_space"], v["color_primaries"]),
                    ("bt709", "smpte170m", "bt709"),
                )
                self.assertEqual(v["avg_frame_rate"], "25/1")
                frame = run(
                    "-i", result, "-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-"
                )
                self.assertGreater(max(frame) - min(frame), 100)

    def test_raw_h264_silent_unknown_duration(self):
        src = self.root / "raw.h264"
        run(
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=256x144:rate=25:duration=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            src,
        )
        plan, _, (v, a) = self.convert(src, "output")
        self.assertEqual(plan.duration, 0)
        self.assertAlmostEqual(float(a["duration"]), float(v["duration"]), delta=0.1)

    def test_reject_playlists(self):
        for name, content in (
            ("a.m3u8", "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nclip.ts\n#EXT-X-ENDLIST\n"),
            ("a.ffconcat", "ffconcat version 1.0\nfile 'clip.mov'\n"),
        ):
            source = self.root / name
            source.write_text(content)
            with self.assertRaises(media.MediaError):
                media.probe(source)

    def test_pcm_file_limit(self):
        src = {"streams": [dict(codec_type="audio", index=0, duration=25000)]}
        plan = media.plan_for(src, "long.wav", media.Settings("audio", "pcm"))
        with self.assertRaisesRegex(media.MediaError, "FAT32"):
            media.command(Path("src"), Path("dest"), plan)

    def test_compatible_m4a_preserves_audio_packets(self):
        src = self.root / "voice.m4a"
        run(
            "-f",
            "lavfi",
            "-i",
            "sine=duration=1",
            "-ac",
            "2",
            "-ar",
            "44100",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            src,
        )
        plan, result, (audio,) = self.convert(src, "copy")
        self.assertTrue(plan.preserve_aac)
        self.assertEqual(result.suffix, ".M4A")
        self.assertEqual(audio["profile"], "LC")

        def packets(path):
            return run("-i", path, "-map", "0:a", "-c", "copy", "-f", "data", "-")

        self.assertEqual(packets(src), packets(result))
        self.assertFalse(
            media.plan_for(media.probe(src), src.name, media.Settings(quality="balanced")).preserved
        )
