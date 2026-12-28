# PocketShift for PSP 6.61

Convert videos, music and podcasts for the built-in players on a PlayStation Portable running **system software 6.61**. Drop a mixed batch into the IBM Carbon interface or convert a directory from the command line. **Auto** and **Best quality** are selected at launch.

The program has been tested on Linux with Python 3.12, FFmpeg 7.1.5 and Chromium, and on Windows 11 with Python 3.14, FFmpeg 9.1 and Edge. Playback on a physical PSP and the macOS launcher remain unverified. Start with a short test clip.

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

1. Select **Browse files** or drop files on the queue. **Auto** handles mixed batches. **Video** adds the choice between Fit and Fill. **Audio** can also extract sound from a video. **Subtitles** burns in a track marked forced or default.
2. Leave **Best quality** selected for everyday use. Choose **Audio → PCM WAV** to avoid lossy compression when converting a lossless source. Select **Start conversion**.
3. Connect the PSP with a USB data cable and choose **Settings → USB Connection**, or put a Memory Stick in a reader. When exactly one PSP drive is detected, **Send to PSP** copies every finished file into place without overwriting anything.
4. Without a connected PSP, use a row's download arrow or **Download ZIP**, extract it and merge the folders into the top level of the drive. Keep existing files when prompted. Save results before refreshing the page, clearing the queue or converting again.
5. Eject the drive safely. Open **Video** or **Music** on the PSP and select Memory Stick or System Storage.

```text
Memory Stick or system storage
├── VIDEO
│   ├── Movie.MP4
│   └── Movie.THM      160×120 thumbnail
└── MUSIC
    ├── Track.MP3
    ├── Podcast.M4A
    └── Recording.WAV
```

**Playback check** – The separate PSP-661-Playback-Test.zip includes an eight-second color chart, alternating left and right tones, and audio-only checks. Start at low volume with headphones. The first second should play on the left. The highlighted side changes each second. Check playback, seeking and the last second of the clip. If a video fails, try a short **Balanced** export and confirm the firmware and folder names.

## Quality and compatibility

| Preset | H.264 video target | Video sound | Music output | Approximate video size per hour |
|---|---|---|---|---|
| Best quality | CRF 15, veryslow preset, 4 Mbps peak | 192 kbps AAC-LC | Copy eligible MP3 or AAC, otherwise 320 kbps MP3 | Varies with content |
| High quality | 1,400 kbps, two-pass | 128 kbps AAC-LC | 256 kbps MP3 | 688 MB |
| Balanced | 768 kbps, two-pass | 128 kbps AAC-LC | 192 kbps MP3 | 403 MB |
| Compact | 384 kbps, two-pass | 128 kbps AAC-LC | 128 kbps MP3 | 230 MB |
| PCM WAV | Audio mode only | — | 16-bit linear PCM | 635 MB per hour of audio |

Rates apply when encoding. Size estimates use decimal MB and exclude container overhead. The stream structure matches what Sony's own PSP transcoder wrote. Compared with the previous release, it scores about 4–10 VMAF points higher at the same bitrate. See [the references and recovery notes](REFERENCE.md) for evidence, measurements and limitations.

- **Picture** – 480 × 272 square pixels, progressive H.264 Main level 3.0 with CABAC, 8-bit 4:2:0. Two reference frames, two B-frames without a pyramid, no weighted P-prediction and keyframes at most 60 frames apart. The PSP muxer writes an MSNV-branded MP4. Common 23.976, 24, 25, 29.97 and 30 fps sources keep their cadence. Higher rates such as 50 and 60 are reduced to 25 and 30. Other rates fall back to 29.97 fps.
- **Framing and colour** – Fit preserves the picture with black bars as needed. Fill crops the center. Conversion takes rotation and anamorphic pixels into account, deinterlaces flagged frames and resizes with Lanczos. Output uses the BT.601 matrix that standard-definition decoders expect. Untagged HD sources are read as BT.709. Tagged PQ and HLG video is tone-mapped to SDR. Missing HDR colour primaries or matrix tags are assumed to be BT.2020.
- **Subtitles** – With **Burn in**, a subtitle track marked forced, or otherwise default, is drawn into the picture. Text formats (SRT, ASS/SSA, WebVTT, MP4 text) are rendered at PSP resolution for sharp glyphs. Bitmap formats (Blu-ray PGS, DVD, DVB) are drawn at their authored size and scaled with the picture. The command line also picks up `Movie.srt`, `Movie.ass` or `Movie.en.srt` beside `Movie.mkv`.
- **Sound** – Video soundtracks are stereo AAC-LC at 48 kHz, or 44.1 kHz for 44.1 kHz sources, so typical video audio is never resampled. Music is 44.1 kHz stereo. Resampling uses SoX when the FFmpeg build includes it. Multichannel input is downmixed. Silent video receives a silent track. PocketShift uses the best AAC encoder in the FFmpeg build (AudioToolbox, then FDK, then FFmpeg's own).
- **Extras** – Each video gets a 160 × 120 `.THM` thumbnail from a representative frame. MP3 and M4A outputs keep embedded cover art, resized to at most 320 × 320 baseline JPEG, along with title, artist, album and track tags.
- **Copying** – Best quality keeps eligible MP3 or MP4-contained AAC-LC audio packets at 44.1 kHz stereo and 32–320 kbps, storing the latter in M4A. With Fit and no burned-in subtitles, it also remuxes a narrow subset of already compatible MSNV video files. Before remuxing, it checks the profile, level, SPS reference count, tracks, rates and timing. A **Copied** result has preserved media packets. The container, tags and file size can change. Choose one of the three fixed rates to force a fresh encode.
- **Inputs** – Examples include MP4, MKV, MOV, WebM, AVI, TS, MPEG, 3GP, WMV, HEVC, AV1, VP9, ProRes, MP3, M4A, ALAC, FLAC, WAV, AIFF, Opus, Vorbis, WMA and WavPack. Support depends on the installed FFmpeg decoders. Explicit paths and browser uploads are probed for content. Directory scans first filter by filename extension.
- **Track selection** – The app favors the default tracks and skips cover art and thumbnails when choosing the picture. It exports one video and one audio track at most. Chapters and alternate tracks are omitted. Use self-contained, unprotected local files. Streaming URLs, playlists and encrypted content are outside the workflow.
- **Limits** – Each output stays below 4 GiB for FAT32. Rates are lowered automatically when a long video would not fit. Videos must be under about 6 hours 30 minutes. Allow space for the current upload and completed files. The encoder checks each result with ffprobe before making it available.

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
python3 pocketshift.py --psp "Season 1"              # write straight to a connected PSP
python3 pocketshift.py --subtitles off "Movie.mkv"
python3 pocketshift.py --list-devices
python3 pocketshift.py --help
```

Directories are scanned recursively. The default destination is `./PSP Export`. With `--psp`, encoding happens on the computer and finished files are moved onto the PSP. Duplicate names receive a number, and a thumbnail always matches its video's name. The CLI continues after a failed input and returns a nonzero status if any file failed.

## Development

```sh
python3 -m unittest discover -s tests -v
python3 build.py -o dist
```

The test suite generates synthetic signals. The optional HEVC and AV1 fixture tests require libx265, libaom and libopus. Subtitle tests need libass. The build produces the source ZIP and Python zip application. See [design/NOTICE.md](design/NOTICE.md) for the IBM Carbon Gray 100 theme, icons, Plex fonts and licenses. The optional [Sony reference utility](sony_reference.py) is separate from the converter.

A cross-platform Rust desktop app is planned. See [docs/RUST_MIGRATION.md](docs/RUST_MIGRATION.md) for the framework comparison (recommendation: Tauri 2 with bundled FFmpeg executables). The `rust/` workspace holds the framework-independent core and CLI.
