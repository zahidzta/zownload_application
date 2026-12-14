# @zahidzta/zownload

Minimal command-line video and audio downloader powered by Zownload.

## Install

```sh
npm install -g @zahidzta/zownload
```

## Usage

```sh
zownload
zownload "https://example.com/watch?v=..."
zownload "https://example.com/watch?v=..." audio
zownload "https://example.com/playlist?list=..." video -o ./downloads
```

On first run, `zownload` downloads and verifies its local `yt-dlp`, `ffmpeg`, and `quickjs` binaries (or reuses an existing Zownload Desktop installation read-only).
