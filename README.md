# PocketShift for PSP 6.61

Convert videos, music and podcasts for the built-in players on a PlayStation Portable running **system software 6.61**. PocketShift is a native desktop app for Windows, macOS and Linux, written in Rust with the [Iced](https://iced.rs) toolkit and styled after IBM Carbon. Each package includes its own FFmpeg, so there is nothing else to install. **Auto** and **Best quality** are selected at first launch.

Playback on a physical PSP is still unverified. Start with a short test clip.

![PocketShift main window](docs/screenshot.png)

## Install

Download the package for your system from the latest successful run of the **Package** workflow on GitHub Actions (the artifacts section at the bottom of the run page).

| System | Package | Start |
|---|---|---|
| Windows 10/11 x64 | `PocketShift-windows-x64.zip` (and a setup program when available) | Extract the ZIP and run **PocketShift.exe**. |
| macOS 11+ (Apple silicon, best effort) | `PocketShift-macos-arm64.dmg` | Drag **PocketShift** to Applications. The app isn't notarized yet. On the first launch, macOS blocks it: open **System Settings → Privacy & Security** and select **Open Anyway** (on macOS 14 and earlier, Control-click the app and choose **Open**). |
| Linux x64 | `PocketShift-linux-x64.tar.gz` | Extract and run `./PocketShift`. `pocketshift.desktop` and an icon are included for menu integration. |

## Convert and transfer

1. Select **Browse files** or **Add folder**, or drop files and folders on the window. You can also open files with PocketShift from your file manager.
2. **Auto** handles mixed batches. **Video** adds Fit or Fill framing. **Audio** can also extract sound from a video. **Subtitles** burns in a track marked forced or default.
3. Leave **Best quality** selected for everyday use. Choose **Audio → PCM WAV** to avoid lossy compression when converting a lossless source.
4. Under **Save to**, choose the connected PSP or a folder on this computer. Connect the PSP with a USB data cable and choose **Settings → USB Connection**, or put a Memory Stick in a reader. A newly connected PSP is selected automatically. PocketShift encodes on the computer and then moves each finished file into place without overwriting anything.
5. Select **Start conversion**. When files are saved to a folder, merge its `VIDEO` and `MUSIC` folders into the top level of the PSP storage. Eject the drive safely, then open **Video** or **Music** on the PSP.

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

Settings and the chosen folder are remembered between launches.

## Quality and compatibility

| Preset | H.264 video target | Video sound | Music output | Approximate video size per hour |
|---|---|---|---|---|
| Best quality | CRF 15, veryslow preset, 4 Mbps peak | 192 kbps AAC-LC | Copy eligible MP3 or AAC, otherwise 320 kbps MP3 | Varies with content |
| High quality | 1,400 kbps, two-pass | 128 kbps AAC-LC | 256 kbps MP3 | 688 MB |
| Balanced | 768 kbps, two-pass | 128 kbps AAC-LC | 192 kbps MP3 | 403 MB |
| Compact | 384 kbps, two-pass | 128 kbps AAC-LC | 128 kbps MP3 | 230 MB |
| PCM WAV | Audio mode only | — | 16-bit linear PCM | 635 MB per hour of audio |

Rates apply when encoding. Size estimates use decimal MB and exclude container overhead. The stream structure matches what Sony's own PSP transcoder wrote. Compared with PocketShift's earlier settings, it scores about 4–10 VMAF points higher at the same bitrate. See [the references and recovery notes](REFERENCE.md) for evidence, measurements and limitations.

- **Picture** – 480 × 272 square pixels, progressive H.264 Main level 3.0 with CABAC, 8-bit 4:2:0. Two reference frames, two B-frames without a pyramid, no weighted P-prediction and keyframes at most 60 frames apart. The PSP muxer writes an MSNV-branded MP4. Common 23.976, 24, 25, 29.97 and 30 fps sources keep their cadence. Higher rates such as 50 and 60 are reduced to 25 and 30. Other rates fall back to 29.97 fps.
- **Framing and colour** – Fit preserves the picture with black bars as needed. Fill crops the center. Conversion takes rotation and anamorphic pixels into account, deinterlaces flagged frames and resizes with Lanczos. Output uses the BT.601 matrix that standard-definition decoders expect. Untagged HD sources are read as BT.709. Tagged PQ and HLG video is tone-mapped to SDR. Missing HDR colour primaries or matrix tags are assumed to be BT.2020.
- **Subtitles** – With **Burn in**, a subtitle track marked forced, or otherwise default, is drawn into the picture. Text formats (SRT, ASS/SSA, WebVTT, MP4 text) are rendered at PSP resolution for sharp glyphs. Bitmap formats (Blu-ray PGS, DVD, DVB) are drawn at their authored size and scaled with the picture. `Movie.srt`, `Movie.ass` or `Movie.en.srt` beside `Movie.mkv` is also picked up.
- **Sound** – Video soundtracks are stereo AAC-LC at 48 kHz, or 44.1 kHz for 44.1 kHz sources, so typical video audio is never resampled. Music is 44.1 kHz stereo. Resampling uses SoX. Multichannel input is downmixed. Silent video receives a silent track. The bundled FFmpeg includes the Fraunhofer FDK AAC encoder, which PocketShift prefers (AudioToolbox on macOS, then FDK, then FFmpeg's own).
- **Extras** – Each video gets a 160 × 120 `.THM` thumbnail from a representative frame. MP3 and M4A outputs keep embedded cover art, resized to at most 320 × 320 baseline JPEG, along with title, artist, album and track tags.
- **Copying** – Best quality keeps eligible MP3 or MP4-contained AAC-LC audio packets at 44.1 kHz stereo and 32–320 kbps, storing the latter in M4A. With Fit and no burned-in subtitles, it also remuxes a narrow subset of already compatible MSNV video files. Before remuxing, it checks the profile, level, SPS reference count, tracks, rates and timing. A **Copied** result has preserved media packets. The container, tags and file size can change. Choose one of the three fixed rates to force a fresh encode.
- **Inputs** – Examples include MP4, MKV, MOV, WebM, AVI, TS, MPEG, 3GP, WMV, HEVC, AV1, VP9, ProRes, MP3, M4A, ALAC, FLAC, WAV, AIFF, Opus, Vorbis, WMA and WavPack. Files you add directly are probed for content whatever their name. Folder scans first filter by filename extension.
- **Track selection** – PocketShift favors the default tracks and skips cover art and thumbnails when choosing the picture. It exports one video and one audio track at most. Chapters and alternate tracks are omitted. Use self-contained, unprotected local files. Streaming URLs, playlists and encrypted content are outside the workflow.
- **Limits** – Each output stays below 4 GiB for FAT32. Rates are lowered automatically when a long video would not fit. Videos must be under about 6 hours 30 minutes. Each result is checked with ffprobe before it is moved into place.

## Privacy

Everything runs locally. Files never leave the computer, and PocketShift makes no network connections.

## Command line

Each package also contains `pocketshift-cli` (inside `PocketShift.app/Contents/MacOS` on macOS).

```sh
pocketshift-cli convert "Movie.mkv" "Albums" -o "PSP Export"
pocketshift-cli convert --mode video --quality high --framing fill "Clip.mov"
pocketshift-cli convert --mode audio --quality pcm "Recording.flac"
pocketshift-cli convert --psp "Season 1"          # write straight to a connected PSP
pocketshift-cli convert --subtitles off "Movie.mkv"
pocketshift-cli devices
pocketshift-cli doctor                            # check the FFmpeg build
pocketshift-cli probe "Movie.mkv"
```

Folders are scanned recursively. The default destination is `./PSP Export`. Duplicate names receive a number, and a thumbnail always matches its video's name. The CLI continues after a failed input and returns a nonzero status if any file failed. Ctrl+C stops FFmpeg and removes temporary files.

## Development

The Cargo workspace has three crates:

| Crate | Contents |
|---|---|
| `crates/pocketshift-core` | Probing, planning, FFmpeg command building, encoding, validation, publishing, PSP detection |
| `crates/pocketshift-cli` | The `pocketshift-cli` command |
| `crates/pocketshift-gui` | The `PocketShift` desktop app (Iced, native Carbon Gray 100 styling) |

```sh
cargo run -p pocketshift-gui --release
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Development needs FFmpeg with ffprobe, libx264, libmp3lame, the PSP muxer and ideally libass, zimg and SoX on `PATH`, or in a `bin` folder beside the built executable. Packages and the bundled non-free FFmpeg are built by GitHub Actions; see [packaging/README.md](packaging/README.md).

For screenshots and visual checks, `POCKETSHIFT_SCREENSHOT=out.png` makes the app save a capture of its window after four seconds and quit. `POCKETSHIFT_OPEN_GUIDE=1` opens the transfer guide at launch.

See [design/NOTICE.md](design/NOTICE.md) for the Carbon, IBM Plex and FFmpeg notices, [docs/RUST_MIGRATION.md](docs/RUST_MIGRATION.md) for the toolkit decision, and [research/](research/) for the Sony software analysis and its helper script.
