"""Subtitles, thumbnails, cover art, two-pass, SPS checks and PSP device handling."""

import json
import subprocess
import tempfile
import threading
import unittest
import urllib.request
import zipfile
from io import BytesIO
from pathlib import Path
from unittest.mock import patch

import devices
import media
import pocketshift
from server import EncoderServer


def run(*args):
    return subprocess.check_output(
        ["ffmpeg", "-nostdin", "-loglevel", "error", "-xerror", "-y", *map(str, args)], timeout=60
    )


def gray(path, at=0.5):
    return run("-ss", at, "-i", path, "-frames:v", "1", "-pix_fmt", "gray", "-f", "rawvideo", "-")


class Bitstream(unittest.TestCase):
    def test_sps_from_avcc_and_annex_b(self):
        with tempfile.TemporaryDirectory() as tmp:
            mp4, raw = Path(tmp) / "a.mp4", Path(tmp) / "a.h264"
            src = ["-f", "lavfi", "-i", "testsrc2=s=320x240:r=25:d=0.4"]
            run(*src, "-c:v", "libx264", "-refs", "3", "-bf", "0", "-profile:v", "main", mp4)
            run(*src, "-c:v", "libx264", "-refs", "2", "-bf", "0", "-profile:v", "high", raw)
            for path, refs, profile in ((mp4, 3, 77), (raw, 2, 100)):
                video = media.probe(path)["streams"][0]
                sps = media.h264_sps(video)
                self.assertEqual((sps["refs"], sps["profile_idc"]), (refs, profile))
                self.assertEqual((sps["width_mbs"], sps["height_mbs"]), (20, 15))
                self.assertTrue(sps["frame_mbs_only"])

    def test_emulation_prevention_and_garbage(self):
        self.assertIsNone(media.h264_sps({"extradata": "00000000: 0102 0304"}))
        self.assertIsNone(media.h264_sps({}))
        dump = "\n00000000: 014d 4015 ffe1 0018 674d 4015 e880 f047  .M@.....gM@....G\n"
        self.assertEqual(media.hexdump_bytes(dump)[:4], b"\x01\x4d\x40\x15")

    def test_filter_escape(self):
        # Level 1 (option value) then level 2 (filtergraph), per ffmpeg-filters.
        self.assertEqual(media.filter_escape("C:/a'b"), r"C\\:/a\\\'b")
        self.assertEqual(media.filter_escape("x[1],y;z"), r"x\[1\]\,y\;z")


class Features(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        media.check_tools()
        cls.temp = tempfile.TemporaryDirectory()
        # Awkward characters exercise filtergraph escaping of the subtitle path.
        cls.work = Path(cls.temp.name) / "it's [a], test; dir"
        cls.work.mkdir()
        cls.srt = cls.work / "lines.srt"
        cls.srt.write_text(
            "1\n00:00:00,000 --> 00:00:02,000\nSUBTITLE TEXT HERE\n", encoding="utf-8"
        )
        cls.black = cls.work / "black.mp4"
        run(
            "-f", "lavfi", "-i", "color=black:s=640x360:r=25:d=2",
            "-f", "lavfi", "-i", "sine=d=2", "-c:v", "libx264", "-c:a", "aac", cls.black,
        )

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def convert(self, source, name, **kw):
        plan = media.plan_for(media.probe(source), source.name, media.Settings(**kw), source)
        out = self.work / (name + plan.extension)
        media.encode(source, out, plan)
        run("-i", out, "-f", "null", "-")
        return plan, out, media.probe(out)

    def bright_rows(self, path):
        pixels = gray(path)
        return sum(1 for y in range(272) if max(pixels[y * 480 : (y + 1) * 480]) > 128)

    def test_embedded_default_text_subtitles_are_burned(self):
        if "subtitles" not in media.capabilities()["filters"]:
            self.skipTest("Needs libass.")
        mkv = self.work / "movie.mkv"
        run(
            "-i", self.black, "-i", self.srt, "-map", "0", "-map", "1",
            "-c:v", "copy", "-c:a", "copy", "-c:s", "ass", "-disposition:s:0", "default", mkv,
        )
        plan, out, info = self.convert(mkv, "subbed")
        self.assertTrue(plan.subtitled and plan.subtitle_text)
        self.assertGreater(self.bright_rows(out), 5)
        plan, out, _ = self.convert(mkv, "plain", subtitles="off")
        self.assertFalse(plan.subtitled)
        self.assertEqual(self.bright_rows(out), 0)

    def test_sidecar_subtitle_thumbnail_and_color_tags(self):
        if "subtitles" not in media.capabilities()["filters"]:
            self.skipTest("Needs libass.")
        movie = self.work / "lines.mp4"
        movie.write_bytes(self.black.read_bytes())
        plan, out, info = self.convert(movie, "sidecar")
        self.assertEqual(plan.subtitle_file, str(self.srt))
        self.assertGreater(self.bright_rows(out), 5)
        self.assertEqual(info["streams"][0]["color_space"], "smpte170m")
        thumb = media.thumbnail_path(out)
        probe = ["ffprobe", "-v", "error", "-show_streams", "-of", "json", str(thumb)]
        (t,) = json.loads(subprocess.check_output(probe))["streams"]
        self.assertEqual((t["codec_name"], t["width"], t["height"]), ("mjpeg", 160, 120))
        self.assertEqual(thumb.read_bytes()[:2], b"\xff\xd8")

    def test_two_pass_presets(self):
        plan = media.plan_for(media.probe(self.black), "x.mp4", media.Settings(quality="compact"))
        self.assertTrue(plan.two_pass)
        first = media.command(self.black, Path("o.MP4"), plan, 1, "log")
        self.assertEqual(first[first.index("-pass") + 1], "1")
        self.assertIn("-an", first)
        progress = []
        out = self.work / "twopass.MP4"
        media.encode(self.black, out, plan, progress.append)
        self.assertEqual(progress[-1], 1.0)
        self.assertTrue(all(a <= b for a, b in zip(progress, progress[1:])))
        best = media.plan_for(media.probe(self.black), "x.mp4", media.Settings())
        self.assertFalse(best.two_pass)

    def test_fat32_rate_budget(self):
        info = {"streams": [dict(codec_type="video", index=0, duration=6 * 3600)]}
        plan = media.plan_for(info, "long.mkv", media.Settings())
        cmd = media.command(Path("long.mkv"), Path("o.MP4"), plan)
        ceiling = int(cmd[cmd.index("-maxrate:v") + 1].rstrip("k"))
        self.assertLess((ceiling + 192) * 6 * 3600 * 125, media.MAX_FILE)
        short = media.plan_for(
            {"streams": [dict(codec_type="video", index=0, duration=60)]}, "s", media.Settings()
        )
        cmd = media.command(Path("s"), Path("o.MP4"), short)
        self.assertEqual(cmd[cmd.index("-maxrate:v") + 1], "4000k")

    def test_sony_stream_structure_and_48k_audio(self):
        src = self.work / "48k.mkv"
        run(
            "-f", "lavfi", "-i", "testsrc2=s=854x480:r=30000/1001:d=2",
            "-f", "lavfi", "-i", "sine=d=2:sample_rate=48000",
            "-c:v", "libx264", "-c:a", "flac", src,
        )
        plan, out, info = self.convert(src, "structure")
        video, audio = info["streams"]
        sps = media.h264_sps(video)
        self.assertEqual((sps["refs"], video["has_b_frames"]), (media.REFS, 1))
        self.assertEqual((video["level"], audio["sample_rate"]), (30, "48000"))
        trace = subprocess.run(
            ["ffmpeg", "-hide_banner", "-i", str(out), "-c", "copy", "-bsf:v", "trace_headers",
             "-f", "null", "-"], capture_output=True, text=True, errors="replace",
        ).stderr
        self.assertIn("slice_type", trace)
        self.assertRegex(trace, r"slice_type\s+\S+ = [16]\b")  # B slices present
        self.assertNotRegex(trace, r"weighted_pred_flag\s+\S+ = 1")

    def test_cover_art_kept_small_in_mp3_and_m4a(self):
        for name, codec in (("song.flac", "flac"), ("song.m4a", "aac")):
            with self.subTest(name):
                src = self.work / name
                run(
                    "-f", "lavfi", "-i", "sine=d=1:sample_rate=44100", "-f", "lavfi",
                    "-i", "color=red:s=900x600:d=0.04", "-map", "0:a", "-map", "1:v",
                    "-ac", "2", "-c:a", codec, "-b:a", "160k", "-c:v", "mjpeg",
                    "-disposition:v", "attached_pic", src,
                )
                plan, out, info = self.convert(src, "art-" + codec)
                self.assertEqual(plan.preserve_aac, codec == "aac")
                art = [s for s in info["streams"] if s["codec_type"] == "video"]
                self.assertEqual(len(art), 1)
                self.assertEqual((art[0]["width"], art[0]["height"]), (320, 214))

    def test_device_detection_and_paired_publish(self):
        root = self.work / "stick"
        (root / "PSP" / "GAME").mkdir(parents=True)
        self.assertTrue(devices.looks_like_psp(root))
        self.assertFalse(devices.looks_like_psp(self.work))
        with patch("devices.candidates", return_value=[root, self.work]):
            (found,) = devices.find()
        self.assertEqual(found.root, root)
        video = root / "VIDEO"
        video.mkdir()
        (video / "Clip.THM").write_bytes(b"old thumbnail")
        staging = self.work / "staging"
        staging.mkdir()
        temp = staging / "pending.MP4"
        temp.write_bytes(b"movie")
        media.thumbnail_path(temp).write_bytes(b"thumb")
        result = pocketshift.publish(temp, video, "Clip.mkv", ".MP4")
        self.assertEqual(result.name, "Clip (2).MP4")
        self.assertEqual((video / "Clip (2).THM").read_bytes(), b"thumb")
        self.assertEqual((video / "Clip.THM").read_bytes(), b"old thumbnail")

    def test_http_zip_contains_thumbnail_and_send_to_device(self):
        root = self.work / "psp-go"
        (root / "PSP" / "SAVEDATA").mkdir(parents=True)
        with EncoderServer(("127.0.0.1", 0), self.work) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()

            def request(path, data=None, method=None):
                url = f"http://127.0.0.1:{server.server_port}/api/{path}"
                req = urllib.request.Request(url, data, {"X-PocketShift": "1"}, method=method)
                with urllib.request.urlopen(req, timeout=30) as result:
                    return result.read()

            try:
                data = self.black.read_bytes()
                options = dict(name="Film.mp4", size=len(data), mode="auto", quality="compact",
                               framing="fit", subtitles="off")
                key = json.loads(request("jobs", json.dumps(options).encode()))["id"]
                request(f"jobs/{key}?0", data)
                for _ in range(600):
                    status = json.loads(request("jobs/" + key))
                    if status["state"] in ("done", "error"):
                        break
                    threading.Event().wait(0.1)
                self.assertEqual(status["state"], "done", status)
                with zipfile.ZipFile(BytesIO(request("archive?" + key))) as z:
                    self.assertEqual(sorted(z.namelist()), ["VIDEO/Film.MP4", "VIDEO/Film.THM"])
                with patch("devices.candidates", return_value=[root]):
                    listed = json.loads(request("devices"))["devices"]
                    self.assertEqual(listed[0]["root"], str(root))
                    body = json.dumps({"root": str(root), "ids": [key]}).encode()
                    saved = json.loads(request("send", body))["saved"]
                self.assertEqual(saved, ["VIDEO/Film.MP4"])
                self.assertTrue((root / "VIDEO" / "Film.THM").is_file())
                self.assertEqual(len(list(root.rglob("pending*"))), 0)
            finally:
                server.shutdown()
                thread.join()


if __name__ == "__main__":
    unittest.main()
