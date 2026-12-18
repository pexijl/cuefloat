<div align="center">
  <img src="./assets/icon.png" alt="CueFloat Icon" width="96" height="96" />
  <h1>CueFloat</h1>
  <p>纯原生、低内存、零 WebView 的桌面本地音频播放器与置顶点击穿透悬浮字幕条。</p>
  <p>
    <a href="https://github.com/pexijl/cuefloat/releases/latest"><img src="https://img.shields.io/github/v/release/pexijl/cuefloat?style=flat-square&color=38bdf8" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0f172a?style=flat-square" alt="Platform" />
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-22c55e?style=flat-square" alt="License" /></a>
  </p>
  <p><a href="./README.md">English</a> | <strong>简体中文</strong></p>
</div>

---

基于 Rust 与 [GPUI](https://www.gpui.rs/) 构建，**CueFloat** 专为外语精听、播客与有声书场景设计：无需臃肿主窗口，让同步歌词或 `.srt` 字幕干净地悬浮在任意应用之上。

---

## 下载使用

前往 [GitHub Releases](https://github.com/pexijl/cuefloat/releases/latest) 下载最新版本：

- **`cuefloat-<tag>-windows-x86_64.exe`**：绿色单文件可执行程序，下载后直接双击运行，无需安装或任何外部运行库。
- **`cuefloat-<tag>-windows-x86_64.zip`**：便携压缩包，附带说明文档与开源协议。

> **提示**：由于独立可执行文件暂未购买商业代码签名，首次运行时 Windows SmartScreen 可能会提示“未知发布者”，点击 **更多信息 → 仍要运行** 即可。

---

## 核心特性

- **纯原生 & 极致轻量**：基于 `gpui`（Windows 下 DirectX + DirectWrite）纯 GPU 渲染，无 WebView，纯 Rust 单文件编译，零外部运行时依赖。
- **单悬浮字幕条交互**：
  - 无边框、透明背景、始终置顶（`WS_EX_TOPMOST` + `WS_EX_TOOLWINDOW`，不占任务栏与 Alt+Tab）。
  - **锁定 / 点击穿透模式**：切换 `WS_EX_TRANSPARENT`，鼠标点击与滚轮直接穿透至底层应用；锁定态无字幕时自动完全隐身。
  - **8 方向全边角缩放**：四边与四角均带原生缩放光标，内置最小尺寸保护（`260×56`）。
  - **长句自动换行 + 自适应缩字**：文本超出窗口时自动折行并动态缩小字号，避免字幕被遮挡。
- **极简悬停播控**（解锁态）：
  - 左右对称切句按钮（`‹` / `›`），不引起字幕排版抖动。
  - 底部微缩播放/暂停按钮（`▶` / `⏸`）+ 可拖拽 `3px` 极细进度条。
  - **Windows 原生级联右键菜单**承载全部播控、时间偏移与样式配置。
- **音频与字幕引擎**：
  - **音频格式**：MP3、FLAC、WAV、OGG、M4A、AAC（`symphonia` + 无锁 `ringbuf` + `cpal` WASAPI）。
  - **字幕格式**：SRT、WebVTT、LRC、ASS/SSA（`subtitler` 自动编码识别 + 同名目录字幕自动配对）。
  - **时间轴偏移微调**：支持 `±100ms` / `±500ms` 步进微调与归零，切句自动同步偏移。
  - **音频设备热插拔自动恢复**：后台自动感知设备拔出报错与系统默认输出设备切换（如插拔耳机、连接蓝牙），无感重建音频流并保持原播放进度与播放/暂停状态。
- **样式自定义与本地持久化**：
  - 支持字号（`14–42px`）、常见中英文字体预设、文字阴影/描边开关、5 档背景透明度（`0%`–`95%`）。
  - 自动持久化窗口坐标与宽高（含多屏越界保护）、音量、样式、偏移与断点续播位置至 `%APPDATA%\cuefloat\config.toml`。
- **系统托盘集成**：支持快捷打开音频、显示/隐藏悬浮条、锁定/解锁穿透、重置悬浮条位置与退出程序。

---

## 使用说明

1. 启动 `cuefloat.exe`，桌面将弹出悬浮字幕条。
2. **右键点击**悬浮条（或点击**系统托盘**菜单）→ **打开音频（自动配对字幕）**；若同目录存在同名 `.srt/.vtt/.lrc/.ass` 文件将自动加载。
3. **左键按住**悬浮条主体可自由拖动位置，拖动**四边或四角**可调整大小。
4. **鼠标悬停**在解锁态悬浮条上，自动浮现左右切句按钮与底部可拖拽进度条。
5. **右键菜单**可调节音量、字幕时间偏移（`±100ms`/`±500ms`）、字号/字体/描边/背景透明度，或点击**锁定悬浮条**开启点击穿透。
6. 锁定后，**左键点击**系统托盘图标（或通过托盘右键菜单）即可解锁或重新显示悬浮条。

---

## 从源码构建

### 环境要求

- **操作系统**：Windows 10 / 11（当前主力支持；平台层已模块化，便于后续扩展 macOS / Linux）
- **工具链**：Rust（Edition 2024）

### 编译命令

```bash
# 开发模式构建并运行
cargo run

# 发布模式构建（单可执行文件，无黑框控制台）
cargo build --release
```

编译产物位于 `target/release/cuefloat.exe`。

---

## 项目架构与技术栈

| 层级 | 核心依赖 | 职责 |
| --- | --- | --- |
| 原生 UI | `gpui` (`0.3.0`) + `gpui_platform` | GPU 加速透明悬浮窗渲染 |
| 音频解码 | `symphonia` (`0.6`) | 纯 Rust 多格式本地音频解码 |
| 音频输出 | `cpal` (`0.18`) + `ringbuf` (`0.4`) | 无锁 WASAPI 播放 + 设备热插拔守护 |
| 字幕解析 | `subtitler` (`2.15`) | 多格式解析与编码自动探测 |
| Windows 增强 | `windows` + `raw-window-handle` | 置顶、点击穿透、原生右键菜单、多屏 DPI |
| 桌面集成 | `tray-icon` + `rfd` + `directories` | 系统托盘、原生文件弹窗、TOML 配置 |

```text
cuefloat/
├── assets/                    # 矢量 SVG 源图与多尺寸 Windows ICO/PNG 图标
├── build.rs                   # 通过 winresource 嵌入 Windows 应用图标
└── src/
    ├── main.rs                # 应用入口、悬浮窗创建、系统托盘与主循环
    ├── config.rs              # TOML 配置持久化与共享窗口/字号常量
    ├── audio/
    │   ├── clock.rs           # 无锁原子播放时钟（支持采样率切换锚定）
    │   └── engine.rs          # Symphonia 解码线程 + cpal WASAPI 热插拔守护
    ├── subtitle/
    │   ├── model.rs           # 统一 SubtitleCue 数据模型
    │   ├── loader.rs          # 同名配对、标签清洗与 subtitler 解析
    │   └── sync.rs            # 支持偏移的 O(1)/二分字幕同步与上下句跳转
    ├── platform/
    │   ├── mod.rs             # 跨平台抽象类型（WindowHandle / LogicalRect）与桩实现
    │   └── windows/
    │       ├── overlay.rs     # Win32 置顶、点击穿透、异步拖拽与缩放
    │       ├── context_menu.rs# 原生级联右键弹出菜单
    │       └── monitor.rs     # DPI 感知边界获取与多屏越界保护
    └── ui/
        ├── state.rs           # AppState、SubtitleStyle、OverlayWindowState
        └── overlay_window.rs  # 悬浮字幕条视图、悬停播控与 8 方向缩放热区
```

---

## License

[MIT](./LICENSE)
