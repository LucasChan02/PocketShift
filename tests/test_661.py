import subprocess
import tempfile
import unittest
from pathlib import Path

import media


class Firmware661(unittest.TestCase):
    def test_audio_modes(self):
        with tempfile.TemporaryDirectory() as tmp:
            wav = Path(tmp) / "tone.wav"
            mp3 = Path(tmp) / "original.mp3"
            subprocess.run(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=600:duration=1",
                    "-ac",
                    "2",
                    "-ar",
                    "44100",
                    wav,
                ],
                check=True,
            )
            subprocess.run(
                ["ffmpeg", "-v", "error", "-i", wav, "-c:a", "libmp3lame", "-b:a", "192k", mp3],
                check=True,
            )
            for src, quality, expected in [
                (wav, "pcm", "pcm_s16le"),
                (mp3, "best", "mp3"),
                (wav, "best", "mp3"),
            ]:
                plan = media.plan_for(media.probe(src), src.name, media.Settings("audio", quality))
                dest = Path(tmp) / (src.stem + "-converted-" + quality + plan.extension)
                media.encode(src, dest, plan)
                audio = media.probe(dest)["streams"][0]
                self.assertEqual(audio["codec_name"], expected)
                if src == mp3:
                    self.assertTrue(plan.preserve_mp3)

                    def packets(path):
                        return subprocess.check_output(
                            [
                                "ffmpeg",
                                "-v",
                                "error",
                                "-i",
                                path,
                                "-map",
                                "0:a",
                                "-c:a",
                                "copy",
                                "-f",
                                "data",
                                "-",
                            ]
                        )

                    self.assertEqual(packets(src), packets(dest))
                elif quality == "best":
                    self.assertEqual(int(audio["bit_rate"]), 320000)
                else:
                    self.assertEqual(dest.suffix, ".WAV")

    def test_default_track_and_hdr(self):
        tracks = [
            dict(codec_type="audio", codec_name="aac", index=0),
            dict(
                codec_type="video",
                codec_name="hevc",
                width=3840,
                height=2160,
                index=1,
                color_transfer="smpte2084",
                avg_frame_rate="50/1",
            ),
            dict(codec_type="audio", codec_name="opus", index=2, disposition={"default": 1}),
        ]
        plan = media.plan_for({"streams": tracks}, "test.mkv", media.Settings())
        cmd = media.command(Path("test.mkv"), Path("out.MP4"), plan)
        self.assertEqual(plan.audio, 2)
        self.assertIn("tonemap=", cmd[cmd.index("-filter_complex") + 1])
        self.assertEqual(cmd[cmd.index("-crf") + 1], "15")
        self.assertIn("192k", cmd)
