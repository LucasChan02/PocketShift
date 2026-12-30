# PortableShift

PortableShift converts video and audio files for the PlayStation Portable. It runs on Windows, Linux and macOS, and includes FFmpeg and fonts for Chinese, Japanese and Korean subtitles.

![PortableShift with four videos in the Video queue](docs/screenshot.png)

## Features

- **Video** and **Audio** queues. Audio can also take the sound track out of a video.
- Subtitle and audio track choice for each file. One subtitle choice applies to the whole series.
- Burned-in subtitles in three sizes, in Noto Sans, IBM Plex Sans, a font on your computer or a font file.
- **Advanced** controls for bit rate, quality, encoder speed and tuning, and stream structure, plus MP3 or AAC music.
- Save to a folder or straight to a connected PSP, without replacing files.
- Interface in English, 繁體中文, 简体中文 and 日本語.

## Install

Get your package from the [latest release](https://github.com/LucasChan02/PortableShift/releases/latest).

| System | Package |
|---|---|
| Windows 10 or 11, x64 | Setup program, portable EXE or ZIP |
| Linux, x64 (glibc 2.35 or later) | `.deb`, `.rpm`, AppImage, Flatpak or `.tar.gz` |
| macOS 11 or later, Apple silicon (best effort) | `.dmg` |

On Linux, install or run the file you downloaded:

```sh
sudo apt install ./PortableShift-linux-x64.deb
sudo dnf install ./PortableShift-linux-x64.rpm
flatpak install --user ./PortableShift-linux-x64.flatpak
chmod +x PortableShift-linux-x64.AppImage && ./PortableShift-linux-x64.AppImage
```

The portable EXE and the AppImage run without installing. Each keeps its settings in `PortableShift.settings.json` beside it.

The programs are not signed. On Windows, select **More info**, then **Run anyway**. On macOS 15 and later, select **Open Anyway** under **System Settings → Privacy & Security**. On earlier versions, right-click the app and choose **Open**.

## Use

1. Select **Video** or **Audio**, then add files or folders.
2. Check the subtitle and audio track on each row.
3. Under **Save to**, select the PSP or a folder.
4. Select **Convert**.

For a folder, copy its `VIDEO` and `MUSIC` folders to the top level of the PSP storage.

## Output

- **Video:** MP4 (H.264 Main and AAC), up to 480 × 272 at the source aspect ratio, with a thumbnail. Best quality, or 1,400, 768 or 384 kbps.
- **Audio:** MP3, M4A or WAV. Compatible MP3 and AAC tracks can be copied without a new encode.
- **Limits:** under 4 GB for each file, and under 6 h 30 min for a video.

Settings are chosen for PSP system software 6.6x.

## Command line

```sh
portableshift-cli convert -m video "Movie.mkv" -o "PSP Export"
portableshift-cli convert -m audio "Concert.mkv"
portableshift-cli convert -m video --crf 18 --max-video-bitrate 6000 "Movie.mkv"
portableshift-cli convert -m video --tune animation "Anime.mkv"
portableshift-cli convert --help
```

In the AppImage, use `--cli` in place of `portableshift-cli`. In the Flatpak, use `flatpak run --command=portableshift-cli io.github.lucaschan02.PortableShift`.

## Build from source

You need Rust 1.92 or later, and FFmpeg with libx264 and libmp3lame (plus libass to burn in subtitles). On Ubuntu or Debian, run `bash packaging/linux/install-deps.sh` first.

```sh
bash packaging/fonts/fetch.sh
cargo run --release -p portableshift-gui
```

Licenses of the bundled parts are in each package's `LICENSES` folder and in [NOTICE.md](https://github.com/LucasChan02/PortableShift/blob/main/design/NOTICE.md).
