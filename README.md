# PocketShift

PocketShift converts video and audio files for the players on a PlayStation Portable (PSP). It is a desktop app for Windows, Linux and macOS. Each package includes FFmpeg and a font for Chinese, Japanese and Korean subtitles, so you do not install anything else.

![PocketShift with four videos in the Video queue](docs/screenshot.png)

## Install

Open the latest successful run of the **Build** workflow on GitHub Actions. Download the package for your computer from the **Artifacts** section.

| System | Package | How to start |
|---|---|---|
| Windows 10 or 11, x64 | `PocketShift-windows-x64.zip`, or the setup program | Extract the ZIP and open **PocketShift.exe**. |
| Linux, x64 | `PocketShift-linux-x64.tar.gz` | Extract the file and run `./PocketShift`. |
| macOS 11 or later, Apple silicon (best effort) | `PocketShift-macos-arm64.dmg` | Drag **PocketShift** to Applications. |

The macOS app is not notarized, so macOS blocks the first start. Open **System Settings → Privacy & Security** and select **Open Anyway**. On macOS 14 and earlier, Control-click the app and select **Open**.

## Convert files

PocketShift has two queues. Select the queue before you add files.

- **Video** makes PSP video. It accepts files that have a video track.
- **Audio** makes PSP music. It accepts audio files, and it can take the audio track out of a video file.

The conversion goes one way. A video can become music, but an audio file cannot become a video. If you add audio files to the Video queue, PocketShift offers to add them to the Audio queue.

1. Add files or folders. You can also drop them on the window, or open them with PocketShift.
2. Look at each row. It shows the length, the picture size, and the tracks that PocketShift will use.
3. Under **Save to**, select the PSP or a folder.
4. Select **Convert**.

Each queue keeps its own settings. PocketShift remembers them, and the folder, for the next start.

### Subtitles

PocketShift draws the subtitle into the picture. Each row in the Video queue has a **Subtitles** list with these entries:

- every subtitle track in the video that PocketShift can draw
- subtitle files that belong to the video (ASS, SSA, SRT or WebVTT)
- **Select a file…** for any other subtitle file
- **No subtitles**

PocketShift looks for subtitle files beside the video and in folders named `Subs`, `Subtitles`, `Sub` or `字幕`. If you do not choose, it uses a file first, then the forced track, then the default track.

**One choice covers a series.** Select a subtitle for one episode, and PocketShift selects the matching one for the other episodes. It matches the episode number in common names, such as `S01E03`, `EP03`, `[03]`, `- 03` and `第3話`. It keeps the language tag, so a choice of `.tc.ass` never gives you `.sc.ass`. A fixed difference in numbering also works: subtitle 13 can belong to episode S02E01.

A later change on one row stays on that row. Select **Apply to series** to copy it to all episodes. The **Audio** list, which appears when a video has more than one audio track, works in the same way.

PocketShift also reads subtitle files in GBK, Big5, Shift_JIS, EUC-KR and UTF-16. It can guess the encoding of a very short file wrongly, so check the first lines on the PSP.

### Subtitle size and font

**Subtitle size** is **Small**, **Normal** or **Large**. Normal makes Latin capitals about 12 pixels and Chinese characters about 15 pixels tall on the PSP screen.

**Subtitle font** selects a face of the bundled Noto Sans CJK font:

- **Noto Sans TC** (default): Traditional Chinese forms
- **Noto Sans SC**: Simplified Chinese forms
- **Noto Sans JP**: Japanese forms

Each face has the characters of all three languages, and Korean. They differ in the shape of some characters.

Plain subtitles (SRT, WebVTT, MP4 text) always use the selected size and font. ASS and SSA files design their own layout, so PocketShift changes less:

- It resizes the dialogue to your size. Text that the file places at a fixed point, such as a sign, keeps its size.
- It keeps a font that the file names, if your computer or the video has it and it has the characters. Otherwise it uses the selected Noto face.

Picture subtitles (PGS, DVD, DVB) do not change. [docs/SUBTITLE_FONTS.md](docs/SUBTITLE_FONTS.md) records the measurements behind these choices.

## Put the files on the PSP

Connect the PSP with a USB data cable and select **Settings → USB Connection** on the PSP. A Memory Stick in a card reader works too.

PocketShift selects a newly connected PSP automatically, unless you already chose a destination. It converts on the computer first. Then it moves each file to the PSP and does not replace existing files.

If you saved to a folder instead, copy its `VIDEO` and `MUSIC` folders to the top level of the PSP storage. Then eject the drive safely.

```text
Memory Stick or system storage
├── VIDEO
│   ├── Movie.MP4
│   └── Movie.THM      thumbnail, 160 × 120
└── MUSIC
    ├── Track.MP3
    ├── Podcast.M4A
    └── Recording.WAV
```

## Output

| Video quality | Video | Audio | Size for each hour |
|---|---|---|---|
| Best | CRF 15, at most 4 Mbps | 192 kbps AAC | Depends on the content |
| High | 1,400 kbps, two passes | 128 kbps AAC | 688 MB |
| Balanced | 768 kbps, two passes | 128 kbps AAC | 403 MB |
| Compact | 384 kbps, two passes | 128 kbps AAC | 230 MB |

| Audio format | Result |
|---|---|
| Best | Copies a compatible MP3 or AAC track. Otherwise makes MP3 at 320 kbps. |
| MP3 256, 192 or 128 kbps | Always makes a new MP3. |
| WAV | 16-bit, not compressed, about 635 MB for each hour. |

- **Picture:** 480 × 272, H.264 Main profile, two reference frames and two B-frames. The common frame rates from 23.976 to 30 fps stay the same. PocketShift halves 50 and 60 fps.
- **Framing:** **Fit** shows the full picture, with black bars if necessary. **Fill** covers the screen and cuts the edges. PocketShift also handles rotation, non-square pixels, interlacing and HDR color.
- **Sound:** stereo. Video files get 48 kHz audio, or 44.1 kHz for a 44.1 kHz source. Music is 44.1 kHz.
- **Extras:** videos get a thumbnail. MP3 and M4A files keep their title, artist, album, track number and cover art.
- **Inputs:** most formats that FFmpeg reads, such as MKV, MP4, AVI, WebM, TS, FLAC, ALAC, Opus and WMA. Protected files and network streams do not work.
- **Limits:** each file is smaller than 4 GB. A video is shorter than 6 h 30 min.

Some files in Best quality already match the PSP, and PocketShift copies them without a new encode. The row then says **Copied without re-encoding**.

Playback on a real PSP is not tested yet. Convert one short file first. [REFERENCE.md](REFERENCE.md) gives the evidence for the encoder settings.

## Command line

Each package also has `pocketshift-cli`. On macOS it is inside `PocketShift.app/Contents/MacOS`. You must give the mode, `video` or `audio`.

```sh
pocketshift-cli convert -m video "Movie.mkv" -o "PSP Export"
pocketshift-cli convert -m audio "Concert.mkv" "Albums"
pocketshift-cli convert -m video --subtitle-file "subs/Show 01.sc.ass" "Season 1"
pocketshift-cli convert -m video --subtitle-track 2 --audio-track 1 "Film.mkv"
pocketshift-cli convert -m video -q high --framing fill --subtitles off "Clip.mov"
pocketshift-cli convert -m video --subtitle-size large --subtitle-font sc "Film.mkv"
pocketshift-cli convert -m video --psp "Season 1"
pocketshift-cli devices
pocketshift-cli doctor
pocketshift-cli probe "Movie.mkv"
```

PocketShift searches folders, including their subfolders. In video mode it skips files that have no video. It continues after a failed file and then exits with an error. Ctrl+C stops the conversion and removes temporary files.

## Development

| Crate | Contents |
|---|---|
| `crates/pocketshift-core` | Reading files, planning, FFmpeg commands, checks, series matching, PSP detection |
| `crates/pocketshift-cli` | The command-line program |
| `crates/pocketshift-gui` | The desktop app, built with [Iced](https://iced.rs) in the style of IBM Carbon |

```sh
bash packaging/fonts/fetch.sh   # the bundled subtitle font, once
cargo run -p pocketshift-gui --release
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Development needs FFmpeg and ffprobe with libx264, libmp3lame and the `psp` muxer, on `PATH` or in a `bin` folder beside the program. libass, zimg and SoX are also useful. GitHub Actions builds the packages and their FFmpeg. See [packaging/README.md](packaging/README.md).

For a visual check, set `POCKETSHIFT_SCREENSHOT=out.png`. The app saves a picture of its window after four seconds and quits.

See [design/NOTICE.md](design/NOTICE.md) for the licenses of bundled parts, [docs/RUST_MIGRATION.md](docs/RUST_MIGRATION.md) for the toolkit decision, and [research/](research/) for the analysis of Sony's software.
