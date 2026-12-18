<div align="center">
  <img src="./assets/icon.png" alt="CueFloat Icon" width="96" height="96" />
  <h1>CueFloat</h1>
  <p>A pure-native, lightweight, zero-WebView desktop local audio player with a topmost click-through floating subtitle bar.</p>
  <p>
    <a href="https://github.com/pexijl/cuefloat/releases/latest"><img src="https://img.shields.io/github/v/release/pexijl/cuefloat?style=flat-square&color=38bdf8" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0f172a?style=flat-square" alt="Platform" />
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-22c55e?style=flat-square" alt="License" /></a>
  </p>
  <p><strong>English</strong> | <a href="./README_zh.md">简体中文</a></p>
</div>

---

Built in Rust and [GPUI](https://www.gpui.rs/), **CueFloat** is designed for language learning, podcasts, and audiobooks: keep synced lyrics or `.srt` subtitles floating cleanly above any application without a bulky main window.

---

## Download

Grab the latest prebuilt binary from [GitHub Releases](https://github.com/pexijl/cuefloat/releases/latest):

- **`cuefloat-<tag>-windows-x86_64.exe`**: Standalone portable single-file executable — double-click to run, no installation or external DLLs required.
- **`cuefloat-<tag>-windows-x86_64.zip`**: Portable archive including documentation and license.

> **Note**: Because the binary is not code-signed yet, Windows SmartScreen may show a warning on first launch — click **More info → Run anyway**.

---

## Features

- **Pure Native & Ultra-Light**: GPU-accelerated rendering via `gpui` (DirectX + DirectWrite on Windows), zero WebView, single-binary Rust build with no external runtime DLLs.
- **Single Floating Subtitle Bar**:
  - Borderless, transparent, always-on-top overlay (`WS_EX_TOPMOST` + `WS_EX_TOOLWINDOW`).
  - **Lock / Click-Through Mode**: Toggle `WS_EX_TRANSPARENT` so mouse clicks and scroll events pass directly through to underlying apps; auto-hides when no subtitle is active while locked.
  - **8-Direction Edge & Corner Resize** with native resize cursors and minimum size protection (`260×56`).
  - **Shrink-to-Fit Auto-Wrap**: Long subtitles automatically wrap and scale down to stay readable without clipping.
- **Minimalist Hover Controls** (unlocked state):
  - Left / Right symmetric icon buttons (`‹` / `›`) for previous / next subtitle cue.
  - Bottom micro play/pause toggle (`▶` / `⏸`) + draggable `3px` progress bar.
  - Native Windows cascading **Right-Click Context Menu** for all playback, offset, and style controls.
- **Audio & Subtitle Engine**:
  - **Audio Formats**: MP3, FLAC, WAV, OGG, M4A, AAC (`symphonia` + lock-free `ringbuf` + `cpal` WASAPI).
  - **Subtitle Formats**: SRT, WebVTT, LRC, ASS/SSA (`subtitler` with automatic encoding detection & auto-matching same-name subtitle files).
  - **Timeline Offset**: Fine-tune subtitle sync in `±100ms` / `±500ms` steps (with accurate cue-stepping).
  - **Device Hot-Plug Recovery**: Automatically detects output device disconnection or Windows default device switches (e.g., plugging in headphones / Bluetooth) and seamlessly rebuilds the audio stream without losing playback position.
- **Style & Persistence**:
  - Customize font size (`14–42px`), font family presets, text drop-shadow, and 5-level background opacity (`0%`–`95%`).
  - Automatically persists window bounds (with multi-monitor off-screen clamping), volume, style, offset, and last playback position to `%APPDATA%\cuefloat\config.toml`.
- **System Tray Integration**: Quick access to open audio, show/hide overlay, lock/unlock click-through, reset overlay position, and quit.

---

## Usage

1. Launch `cuefloat.exe`. The floating subtitle bar appears on screen.
2. **Right-click** the subtitle bar (or use the **System Tray** icon) → **Open Audio** (`打开音频`). If a subtitle file with the same filename exists in the same folder, it loads automatically.
3. **Drag** anywhere on the bar to move it; drag any of the **8 edges/corners** to resize.
4. **Hover** over the bar to reveal the previous/next cue buttons and the bottom draggable progress bar.
5. **Right-click** to adjust volume, subtitle timeline offset (`±100ms` / `±500ms`), font size/family, text shadow, background opacity, or **Lock Overlay** (click-through).
6. When locked, **left-click** the system tray icon (or use the tray menu) to unlock or bring the overlay back.

---

## Build from Source

### Prerequisites

- **OS**: Windows 10 / 11 (primary target; platform layer is modularized for future macOS/Linux support)
- **Toolchain**: Rust (Edition 2024)

### Commands

```bash
# Development build & run
cargo run

# Release build (single optimized binary, no console window)
cargo build --release
```

The compiled binary will be at `target/release/cuefloat.exe`.

---

## Architecture & Tech Stack

| Layer | Crate | Purpose |
| --- | --- | --- |
| Native UI | `gpui` (`0.3.0`) + `gpui_platform` | GPU-rendered transparent overlay |
| Audio Decoding | `symphonia` (`0.6`) | Pure-Rust multi-format audio decoding |
| Audio Output | `cpal` (`0.18`) + `ringbuf` (`0.4`) | Lock-free WASAPI playback + hot-plug supervisor |
| Subtitles | `subtitler` (`2.15`) | Multi-format parsing & encoding detection |
| Windows Native | `windows` + `raw-window-handle` | Topmost, click-through, native popup menu, multi-monitor DPI |
| Desktop Integration | `tray-icon` + `rfd` + `directories` | System tray, native file dialogs, TOML config |

```text
cuefloat/
├── assets/                    # Vector SVG source & multi-size Windows ICO/PNG icons
├── build.rs                   # Embeds Windows app icon via winresource
└── src/
    ├── main.rs                # App entry, overlay window creation, tray & main ticker
    ├── config.rs              # TOML config persistence & shared bounds/font constants
    ├── audio/
    │   ├── clock.rs           # Lock-free atomic playback clock (sample-rate aware)
    │   └── engine.rs          # Symphonia decoder thread + cpal WASAPI hot-plug supervisor
    ├── subtitle/
    │   ├── model.rs           # Unified SubtitleCue model
    │   ├── loader.rs          # Auto-matching, tag stripping & subtitler loading
    │   └── sync.rs            # Offset-aware O(1)/binary-search cue sync & stepping
    ├── platform/
    │   ├── mod.rs             # Cross-platform types (WindowHandle, LogicalRect) & stubs
    │   └── windows/
    │       ├── overlay.rs     # Win32 topmost, click-through, async drag/resize
    │       ├── context_menu.rs# Native cascading right-click popup menu
    │       └── monitor.rs     # DPI-aware bounds & multi-monitor clamping
    └── ui/
        ├── state.rs           # AppState, SubtitleStyle, OverlayWindowState
        └── overlay_window.rs  # Floating subtitle bar view, hover controls & 8-way handles
```

---

## License

[MIT](./LICENSE)
