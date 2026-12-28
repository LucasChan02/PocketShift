# PocketShift for PSP 6.61

Convert videos, music and podcasts for the built-in players on a PlayStation Portable running **system software 6.61**. Drop a mixed batch into the IBM Carbon interface or convert a directory from the command line. **Auto** and **Best quality** are selected at launch.

The program has been tested on Linux with Python 3.12, FFmpeg 7.1.5 and Chromium. Playback on a physical PSP and the Windows and macOS launchers remain unverified. Start with a short test clip.

## Start the app

Install [Python 3.10 or newer](https://www.python.org/downloads/) and a full [FFmpeg](https://ffmpeg.org/download.html) build with ffprobe, libx264, AAC, libmp3lame and the PSP muxer. Use a current build with zscale and tonemap for HDR video. The browser interface includes its own fonts, styles and icons. No pip or Node installation is needed.

| System | Setup | Start after extracting the source ZIP |
|---|---|---|
| Windows | Install Python. Put ffmpeg.exe and ffprobe.exe on PATH or in a folder named `bin` beside pocketshift.py. | Double-click **Start.cmd** or run `py -3 pocketshift.py`. |
| macOS | With Homebrew, run `brew install python ffmpeg`. | In the extracted folder, run `python3 pocketshift.py` or `sh Start.command`. |
| Linux | On Debian or Ubuntu, use `sudo apt install python3 ffmpeg`. | Run `python3 pocketshift.py` in the extracted folder. |

**Single-file download** – If you have PocketShift-661.pyz, keep it intact and run `python3 PocketShift-661.pyz` or `py -3 PocketShift-661.pyz` on Windows. It needs the same Python and FFmpeg installation. The command-line options below also work with the pyz file.

The browser opens at [127.0.0.1:8765](http://127.0.0.1:8765/). Keep the terminal open and press **Ctrl+C** to stop. If that port is busy, add `--port 8766` to the launch command.

## Convert and transfer

1. Select **Browse files** or drop files on the queue. **Auto** handles mixed batches. **Video** adds the choice between Fit and Fill. **Audio** can also extract sound from a video.
2. Leave **Best quality** selected for everyday use. Choose **Audio → PCM WAV** to avoid lossy compression when converting a lossless source. Select **Start conversion**.
3. Use a row's download arrow or **Download ZIP**. Extract the ZIP before copying. Save results before refreshing the page, clearing the queue or changing settings and converting again.
4. Connect the PSP with a USB data cable and choose **Settings → USB Connection**, or put a Memory Stick in a reader. Merge the exported folders into the top level of the drive. Keep existing files when prompted.
5. Eject the drive safely. Open **Video** or **Music** on the PSP and select Memory Stick or System Storage.

```text
Memory Stick or system storage
├── VIDEO
│   └── Movie.MP4
└── MUSIC
    ├── Track.MP3
    ├── Podcast.M4A
    └── Recording.WAV
```

**Playback check** – The separate PSP-661-Playback-Test.zip includes an eight-second color chart, alternating left and right tones, and audio-only checks. Start at low volume with headphones. The first second should play on the left. The highlighted side changes each second. Check playback, seeking and the last second of the clip. If a video fails, try a short **Balanced** export and confirm the firmware and folder names.

## Quality and compatibility

| Preset | H.264 video target | Video sound | Music output | Approximate video size per hour |
|---|---|---|---|---|
| Best quality | CRF 15, slow preset, 2 Mbps VBV maximum rate | 192 kbps AAC-LC | Copy eligible MP3 or AAC, otherwise 320 kbps MP3 | Varies with content |
| High quality | 1,400 kbps | 128 kbps AAC-LC | 256 kbps MP3 | 688 MB |
| Balanced | 768 kbps | 128 kbps AAC-LC | 192 kbps MP3 | 403 MB |
| Compact | 384 kbps | 128 kbps AAC-LC | 128 kbps MP3 | 230 MB |
| PCM WAV | Audio mode only | — | 16-bit linear PCM | 635 MB per hour of audio |

Rates apply when encoding. Size estimates use decimal MB and exclude container overhead. Sony Media Manager's archived help supplied the three fixed video and accompanying audio targets. **Best quality** is a PocketShift profile. See [the investigation and recovery notes](REFERENCE.md) for evidence and limitations.

- **Picture** – 480 × 272 square pixels, progressive H.264 Main level 3.0 with CABAC, 8-bit 4:2:0, one reference frame, no B-frames and keyframes at most 60 frames apart. The PSP muxer writes an MSNV-branded MP4. Common 23.976, 24, 25, 29.97 and 30 fps sources keep their cadence. Higher rates such as 50 and 60 are reduced to 25 and 30. Other rates fall back to 29.97 fps.
- **Framing** – Fit preserves the picture with black bars as needed. Fill crops the center. Conversion takes rotation and anamorphic pixels into account, deinterlaces flagged frames, and resizes with Lanczos. Tagged PQ and HLG video is tone-mapped to BT.709 SDR. Missing HDR color primaries or matrix tags are assumed to be BT.2020.
- **Sound** – Stereo at 44.1 kHz. Multichannel input is downmixed. Silent video receives a silent AAC track. PCM can involve resampling, downmixing and bit-depth reduction. It cannot recover detail lost in a compressed recording.
- **Copying** – Best quality keeps eligible MP3 or MP4-contained AAC-LC audio packets at 44.1 kHz stereo and 32–320 kbps, storing the latter in M4A. With Fit, it also remuxes a narrow subset of already compatible MSNV video files after checking the profile, tracks, rates and timing. A **Copied** result has preserved media packets. The container, tags and file size can change. Choose one of the three fixed rates to force a fresh encode.
- **Inputs** – Examples include MP4, MKV, MOV, WebM, AVI, TS, MPEG, 3GP, WMV, HEVC, AV1, VP9, ProRes, MP3, M4A, ALAC, FLAC, WAV, AIFF, Opus, Vorbis, WMA and WavPack. Support depends on the installed FFmpeg decoders. Explicit paths and browser uploads are probed for content. Directory scans first filter by filename extension.
- **Track selection** – The app favors the default tracks and skips cover art and thumbnails. It exports one video and one audio track at most. Subtitles, chapters, alternate tracks and album art are omitted. Use self-contained, unprotected local files. Streaming URLs, playlists and encrypted content are outside the workflow.
- **Limits** – Keep each output below 4 GiB for FAT32 and videos below about 6 hours 30 minutes. Split long files before conversion. Allow space for the current upload and completed files. The encoder checks each result with ffprobe before making it available.

## Privacy and storage

The normal local app binds to loopback. Files stay on the machine that runs PocketShift. The private Cloud preview uploads selected files to your Cloud workspace when conversion starts. Its footer identifies that mode. Use the local app for private or large files. Process trusted files with up-to-date tools.

The web app processes one file at a time. It removes the temporary source after conversion. Removing a queue row discards its temporary result. Inactive jobs expire after about two hours. The terminal version writes files directly to your chosen destination.

## Command line

Run these commands in the extracted folder. On Windows substitute `py -3` for `python3`.

```sh
python3 pocketshift.py "Movie.mkv" "Albums" -o "PSP Export"
python3 pocketshift.py --mode video --quality high --framing fill "Clip.mov"
python3 pocketshift.py --mode audio --quality pcm "Recording.flac"
python3 pocketshift.py --mode audio --quality balanced "Lecture.mp4"
python3 pocketshift.py --help
```

Directories are scanned recursively. The default destination is `./PSP Export`. Duplicate names receive a number. The CLI continues after a failed input and returns a nonzero status if any file failed.

## Development

```sh
python3 -m unittest discover -s tests -v
python3 build.py -o dist
```

The test suite generates synthetic signals. The optional HEVC and AV1 fixture tests require libx265, libaom and libopus. The build produces the source ZIP and Python zip application. See [design/NOTICE.md](design/NOTICE.md) for the IBM Carbon Gray 100 theme, icons, Plex fonts and licenses. The optional [Sony reference utility](sony_reference.py) is separate from the converter.
