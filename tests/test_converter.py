"""Run from the project folder with python -m unittest discover -s tests -v."""

import json
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
import zipfile
from io import BytesIO
from pathlib import Path
from unittest.mock import patch

import media
from server import EncoderServer

ROOT = Path(__file__).resolve().parents[1]


def ffmpeg(*args):
    return subprocess.run(
        ["ffmpeg", "-hide_banner", "-loglevel", "error", "-xerror", "-nostdin", "-y", *args],
        check=True,
        stdout=subprocess.PIPE,
        timeout=40,
    ).stdout


class Rules(unittest.TestCase):
    def test_safe_names(self):
        self.assertEqual(media.output_stem("../CON.mp4"), "_CON")
        self.assertEqual(media.output_stem(r"C:\music\A?B*.m4a"), "A_B_")
        self.assertEqual(media.output_stem(". . .mp4"), "Media")
        self.assertLessEqual(len(media.output_stem("字" * 400).encode()), 160)
        self.assertEqual(media.unique_name("Hello", ".MP3", {"hello.mp3"}), "Hello (2).MP3")

    def test_frame_rates(self):
        for source, target in {
            "60000/1001": "30000/1001",
            "120": "30",
            "100": "25",
            "50": "25",
            "24000/1001": "24000/1001",
            "0/0": "30000/1001",
        }.items():
            self.assertEqual(media.frame_rate({"avg_frame_rate": source}), target)

    def test_limit(self):
        streams = [dict(index=0, codec_type="video", duration="23401")]
        with self.assertRaisesRegex(media.MediaError, "6 h"):
            media.plan_for({"streams": streams}, "too_long.mkv", media.Settings())


class Conversions(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        media.check_tools()
        cls.temp = tempfile.TemporaryDirectory()
        cls.work = Path(cls.temp.name)
        cls.movie = cls.work / "clip.mkv"
        cls.song = cls.work / "music.flac"
        ffmpeg(
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x480:r=60:d=2.4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            cls.movie,
        )
        ffmpeg(
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1:sample_rate=48000",
            "-metadata",
            "title=Channel test",
            "-metadata",
            "artist=Signal",
            cls.song,
        )

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def convert(self, file, **kwargs):
        plan = media.plan_for(media.probe(file), file.name, media.Settings(**kwargs))
        output = self.work / ("result" + plan.extension)
        history = []
        media.encode(file, output, plan, history.append)
        self.assertEqual(history[-1], 1)
        ffmpeg("-i", output, "-f", "null", "-")
        return output, media.probe(output)

    def test_video_header_dimensions_audio_timing_and_integrity(self):
        out, info = self.convert(self.movie)
        video, audio = info["streams"]
        self.assertIn(b"uuidPROF", out.read_bytes()[:256])
        self.assertEqual(info["format"]["tags"]["major_brand"], "MSNV")
        self.assertEqual(
            (video["profile"], video["level"], video["pix_fmt"]), ("Main", 30, "yuv420p")
        )
        self.assertEqual(
            (video["width"], video["height"], video["avg_frame_rate"]), (480, 272, "30/1")
        )
        self.assertEqual(
            (audio["profile"], audio["channels"], audio["sample_rate"]), ("LC", 2, "44100")
        )
        for stream in (video, audio):
            self.assertAlmostEqual(float(stream["duration"]), 2.4, delta=0.07)
        with patch("media.MAX_FILE", 100):
            with self.assertRaisesRegex(media.MediaError, "FAT32"):
                plan = media.plan_for(media.probe(self.movie), self.movie.name, media.Settings())
                media.validate(out, plan)

    def test_audio_extraction_and_tag_preservation(self):
        out, info = self.convert(self.song)
        self.assertEqual(info["format"]["tags"]["artist"], "Signal")
        self.assertEqual(out.read_bytes()[:4], b"ID3\x03")
        for source, quality, bitrate in (
            (self.movie, "compact", "128000"),
            (self.song, "high", "256000"),
        ):
            _, info = self.convert(source, mode="audio", quality=quality)
            self.assertEqual(len(info["streams"]), 1)
            self.assertEqual(info["streams"][0]["bit_rate"], bitrate)

    def test_audio_with_album_art(self):
        file = self.work / "cover.mp3"
        ffmpeg(
            "-i",
            self.song,
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=64x64:d=0.04",
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:v",
            "png",
            "-disposition:v",
            "attached_pic",
            "-c:a",
            "libmp3lame",
            file,
        )
        self.assertEqual(len(media.probe(file)["streams"]), 2)
        _, info = self.convert(file)
        self.assertEqual(info["format"]["format_name"], "mp3")

    def test_silent_anamorphic_fit_and_fill(self):
        file = self.work / "wide.mp4"
        ffmpeg(
            "-f",
            "lavfi",
            "-i",
            "color=white:s=320x240:r=24000/1001:d=1",
            "-vf",
            "setsar=2",
            "-c:v",
            "libx264",
            file,
        )
        for mode, letterbox in (("fit", True), ("fill", False)):
            out, info = self.convert(file, framing=mode)
            self.assertEqual(info["streams"][0]["avg_frame_rate"], "24000/1001")
            self.assertEqual(info["streams"][1]["codec_name"], "aac")
            pixels = ffmpeg("-i", out, "-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-")
            self.assertEqual(pixels[10 * 480 + 240] < 20, letterbox)
            self.assertGreater(pixels[130 * 480 + 240], 220)
        with self.assertRaisesRegex(media.MediaError, "No audio"):
            self.convert(file, mode="audio")

    def test_portrait_rotation(self):
        original = self.work / "original.mp4"
        file = self.work / "portrait.mov"
        ffmpeg("-f", "lavfi", "-i", "color=white:s=640x360:r=25:d=1", "-c:v", "libx264", original)
        ffmpeg("-display_rotation", "90", "-i", original, "-c", "copy", file)
        out, info = self.convert(file)
        self.assertEqual(info["streams"][0]["avg_frame_rate"], "25/1")
        pixels = ffmpeg("-i", out, "-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-")
        self.assertLess(pixels[130 * 480 + 120], 20)
        self.assertGreater(pixels[130 * 480 + 240], 220)

    def test_reject_invalid_inputs(self):
        bad = self.work / "bad.mp4"
        bad.write_bytes(b"not a video")
        with self.assertRaises(media.MediaError):
            self.convert(bad)
        with self.assertRaisesRegex(media.MediaError, "No video"):
            self.convert(self.song, mode="video")

    def test_cli_batch_continues_and_does_not_overwrite(self):
        source = self.work / "input"
        output = source / "PSP"
        source.mkdir()
        (source / "song.flac").write_bytes(self.song.read_bytes())
        (source / "bad.wav").write_bytes(b"broken")
        (output / "MUSIC").mkdir(parents=True)
        first = output / "MUSIC/song.MP3"
        first.write_bytes(b"original")
        result = subprocess.run(
            [sys.executable, ROOT / "pocketshift.py", source, "-o", output],
            capture_output=True,
            timeout=20,
        )
        self.assertEqual(result.returncode, 1)
        self.assertIn(b"Converted 1 of 2", result.stdout)
        self.assertEqual(first.read_bytes(), b"original")
        self.assertTrue((first.parent / "song (2).MP3").is_file())

    def test_http_chunks_download_archive_and_cleanup(self):
        with EncoderServer(("127.0.0.1", 0), self.work) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()

            def request(path, data=None, method=None):
                url = f"http://127.0.0.1:{server.server_port}/api/{path}"
                req = urllib.request.Request(url, data, {"X-PocketShift": "1"}, method=method)
                with urllib.request.urlopen(req, timeout=10) as result:
                    return result.read()

            try:
                keys = []
                for _ in range(2):
                    options = dict(
                        name="../../track.flac",
                        size=self.song.stat().st_size,
                        mode="auto",
                        quality="balanced",
                        framing="fit",
                    )
                    key = json.loads(request("jobs", json.dumps(options).encode()))["id"]
                    keys.append(key)
                    path = "jobs/" + key
                    data = self.song.read_bytes()
                    with self.assertRaises(urllib.error.HTTPError):
                        request(path + "?4", data[:4])
                    request(path + "?0", data[:20])
                    request(path + "?20", data[20:])
                    for i in range(100):
                        status = json.loads(request(path))
                        if status["state"] in ("done", "error"):
                            break
                        time.sleep(0.1)
                    self.assertEqual(status["state"], "done", status)
                with zipfile.ZipFile(BytesIO(request("archive?" + ",".join(keys)))) as z:
                    self.assertEqual(z.namelist(), ["MUSIC/track.MP3", "MUSIC/track (2).MP3"])
                    self.assertEqual(
                        z.read("MUSIC/track.MP3"), request("jobs/" + keys[0] + "/file")
                    )
                for key in keys:
                    request("jobs/" + key, method="DELETE")
                    self.assertFalse((self.work / key).exists())
            finally:
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    unittest.main()
