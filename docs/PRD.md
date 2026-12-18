# CueFloat 产品需求与技术设计文档（PRD & Tech Spec）

> **文档状态**：基线定稿（v1.0）  
> **目标平台**：Windows 10/11 优先（架构预留 macOS / Linux 跨平台适配层）  
> **技术栈**：Rust (Edition 2024) · GPUI (`0.3.0`) · `gpui-component` · `symphonia` · `cpal` · `subtitler`

---

## 1. 产品概述与定位

### 1.1 核心目标

构建一款**纯原生、极低内存占用、无 WebView、跨平台可扩展**的桌面本地音频播放器 **CueFloat**。核心能力聚焦于：

1. **多格式本地音频高质量解码与低延迟播放**；
2. **智能防乱码字幕解析**（以 `.srt` 为首发核心，原生兼容多字幕格式扩展）；
3. **可始终置顶、支持一键点击穿透的桌面悬浮字幕条**，让用户在工作、浏览、阅读或全屏/窗口化应用中无干扰地同步看词。

### 1.2 典型使用场景

- **外语精听 / 播客 / 有声书**：后台播放音频，桌面底部或顶部悬浮双语/单语字幕，随时快捷键回退上一句跟读。
- **台词 / 演讲稿 / 歌词伴听**：无需切换窗口，悬浮条轻量展示当前句，点击穿透不打断当前键盘与鼠标操作。
- **本地音频快查定位**：通过主窗口字幕列表直接点击某一句，毫秒级跳转到对应音频位置。

### 1.3 非目标（明确边界，防止范围蔓延）

- **不做**在线流媒体账号登录、歌词云端爬虫或网络音频库管理；
- **不做**视频解码与视频画面渲染；
- **不做**字幕时间轴编辑器或音频剪辑/转码工具；
- **不做**任何基于 Electron / Tauri / WebView 的前端方案。

### 1.4 非功能性指标（NFR）

| 指标项 | 目标值 | 说明 |
| --- | --- | --- |
| **冷启动时间** | `< 500 ms` | 从双击 `.exe` 到主窗口/悬浮窗首帧渲染完成 |
| **内存占用（RSS）** | 静默 `< 40 MB`；播放中 `< 80 MB` | 显著优于 Electron 类应用 |
| **CPU 占用（稳态播放）** | `< 2%`（现代桌面 CPU） | 字幕未切换时 UI 线程零重绘 |
| **字幕同步误差** | `< 30 ms` | 以音频硬件消费采样数为唯一时钟源 |
| **Seek 响应延迟** | `< 100 ms` | 拖动进度条或点击字幕跳转无爆音、无旧缓存残留 |
| **发布体积（纯 Rust 路线）** | 单文件 `< 15 MB`（Release + LTO） | 零外部运行时 DLL 依赖 |

---

## 2. 功能需求规格（Functional Requirements）

优先级定义：**P0 = MVP 必选**｜**P1 = V1 日常可用**｜**P2 = V2 进阶扩展**。

### 2.1 音频播放与媒体控制

| ID | 需求项 | 优先级 | 详细说明 |
| --- | --- | --- | --- |
| FR-A01 | 本地音频加载 | P0 | 支持原生文件对话框（`rfd`）打开、窗口拖拽加载（V1）、命令行参数传入文件路径（V1）。 |
| FR-A02 | 音频格式支持 | P0 | MVP 通过 `symphonia` 支持 MP3、FLAC、WAV、OGG/Vorbis、AAC/M4A；预留 FFmpeg 后端扩展冷门格式（WMA/APE 等）。 |
| FR-A03 | 基础播控 | P0 | 播放 / 暂停、停止、进度条拖动 Seek、当前时间 / 总时长显示。 |
| FR-A04 | 精准步进与按句跳转 | P1 | 支持快进/快退（如 ±5s）、上一句 / 下一句字幕跳转（跳转可带可配置提前量，如 `-50ms` 防吞字）。 |
| FR-A05 | 音量与静音控制 | P1 | 线性/对数平滑音量调节（0%–100%）、一键静音切换，且不产生爆音（平滑增益过渡）。 |
| FR-A06 | 播放队列与循环模式 | P1 | 支持多文件拖入形成基础播放列表，支持顺序播放、单曲循环、列表循环。 |
| FR-A07 | 倍速不变调 | P2 | 支持 `0.5x – 2.0x` 变速播放且保持音高不变（纯 Rust 可选 `signalsmith-stretch`，或 FFmpeg `atempo`）。 |

### 2.2 字幕加载、清洗与同步

| ID | 需求项 | 优先级 | 详细说明 |
| --- | --- | --- | --- |
| FR-S01 | SRT 解析与内部统一模型 | P0 | 解析 `.srt` 为统一 `Vec<SubtitleCue>`，按 `start_ms` 稳定排序。 |
| FR-S02 | 编码自动探测与防乱码 | P0 | 优先级：`UTF-8 BOM / UTF-16 BOM` → `UTF-8` 严格校验 → `chardetng` 探测 → `encoding_rs` 转码为 UTF-8，解决 GBK / Shift-JIS / Big5 乱码。 |
| FR-S03 | 文本与样式标签清洗 | P0 | 统一换行符（`\r\n` → `\n`），剥离 SRT 的 `<i>`/`<b>`/`<font>` 及 ASS 的 `{\...}` 特效标签，保留语义换行。 |
| FR-S04 | 同名字幕自动配对 | P1 | 加载 `audio.mp3` 时自动扫描同目录 `audio.srt`（以及 `audio.zh.srt`、`audio.en.srt` 等常见后缀），匹配成功自动挂载。 |
| FR-S05 | 时间轴偏移微调（Offset） | P1 | 支持实时增减偏移量（步进 `±100ms` / `±500ms` 及手动输入、一键归零），即时生效无需重新加载文件。 |
| FR-S06 | 重叠字幕与空档处理 | P0 | 无命中字幕时清空文本（悬浮窗隐藏背景底框）；多条字幕时间重叠时按 `start_ms` 升序分行展示（最多保留前 2 条防遮挡）。 |
| FR-S07 | 多格式与双语扩展 | P2 | 开放 `.vtt`、`.lrc`（自动补齐缺失 `end_ms` 为下一句 `start_ms` 或音频总时长）、`.ass/.ssa`；支持双语主副行独立字号与颜色。 |

### 2.3 桌面悬浮字幕条（Overlay Window）

| ID | 需求项 | 优先级 | 详细说明 |
| --- | --- | --- | --- |
| FR-O01 | 透明无边框置顶窗口 | P0 | 始终置顶于普通应用之上，不出现在 Windows 任务栏与 `Alt+Tab` 切换列表中，且默认不抢占前台焦点（`WS_EX_NOACTIVATE`）。 |
| FR-O02 | 解锁态交互 | P0 | 鼠标悬停时浮现半透明底框与轻量操作条（上一句 / 播放暂停 / 下一句 / 锁定 / 唤起主窗），支持鼠标左键拖拽位置与边缘缩放宽度（V1）。 |
| FR-O03 | 锁定态全穿透 | P0 | 开启锁定后所有鼠标点击、悬停、滚轮事件穿透至下层应用；仅保留字幕文字与必要描边/胶囊背景，不拦截用户操作。 |
| FR-O04 | 外观自定义 | P1 | 支持配置字体族、字号、文字颜色、文字描边/阴影（保障浅色/深色桌面背景下均清晰可读）、背景透明度、最大显示行数与对齐方式。 |
| FR-O05 | 多显示器与 DPI 保护 | P1 | 记住悬浮窗坐标与缩放；启动或显示器拓扑变更时校验边界，若坐标落出可见屏幕范围则自动重置到主屏底部居中安全区。 |

### 2.4 主控窗口（Main Window）

| ID | 需求项 | 优先级 | 详细说明 |
| --- | --- | --- | --- |
| FR-M01 | 极简播放控制区 | P0 | 展示当前文件名、进度条（可拖拽）、时间戳、播放/暂停、打开音频/字幕按钮、悬浮窗锁定状态切换。 |
| FR-M02 | 字幕列表联动视图 | P1 | 虚拟滚动列表展示全部字幕，自动平滑定位并高亮当前句；双击或单击某行直接 Seek 到该句开始时间。 |
| FR-M03 | 样式与偏好设置面板 | P1 | 集中调整悬浮条外观、字幕 Offset、全局快捷键、关闭行为（最小化到托盘 vs 直接退出），修改实时反映到悬浮窗。 |
| FR-M04 | 字幕全文搜索 | P2 | 在主窗口字幕列表内按关键词过滤与快速定位。 |

### 2.5 系统集成与配置持久化

| ID | 需求项 | 优先级 | 详细说明 |
| --- | --- | --- | --- |
| FR-I01 | 系统托盘 | P1 | 托盘图标与右键菜单：显示/隐藏主窗、显示/隐藏悬浮条、锁定/解锁悬浮条、播放/暂停、退出程序。 |
| FR-I02 | 全局快捷键 | P1 | 默认绑定（可自定义）：锁定/解锁悬浮条（如 `Ctrl+Alt+L`）、播放/暂停（`Ctrl+Alt+Space`）、上一句/下一句（`Ctrl+Alt+Left/Right`）、显隐悬浮条（`Ctrl+Alt+H`）；注册冲突时给予非阻塞提示。 |
| FR-I03 | 本地配置持久化 | P1 | 使用 `TOML` 保存于系统标准配置目录（Windows: `%APPDATA%\cuefloat\config.toml`），原子写入防损坏；记住窗口坐标、音量、样式配置与上次播放进度（断点续播）。 |

---

## 3. 技术选型与架构决策

### 3.1 技术栈基线（2026-12）

| 层级 | 选型 | 角色与选型依据 |
| --- | --- | --- |
| **原生 UI 框架** | `gpui` (`0.3.0`) | Zed 独立发布的纯 GPU 渲染框架（Windows 走 DirectX + DirectWrite），零 WebView，内存与帧率表现优异。 |
| **桌面组件库** | `gpui-component` (`longbridge/gpui-kit`) | 提供按钮、滑块、虚拟列表、弹窗、主题等桌面控件；**需与 `gpui 0.3.0` 严格锁定同一兼容版本或 git revision**。 |
| **音频解码** | **默认：`symphonia`**<br>可选扩展：`ffmpeg-next` / `rsmpeg` | **MVP/V1 采用纯 Rust `symphonia`**：零 C/vcpkg 依赖、单文件编译发布极快、覆盖 MP3/FLAC/WAV/OGG/AAC/M4A。<br>通过 `AudioDecoder` trait 隔离，V2 按需以 Cargo feature (`--features ffmpeg`) 扩展冷门格式。 |
| **重采样与混音** | `rubato`（或轻量线性/Sinc 重采样） | 音频文件采样率（44.1k/48k/96k 等）与声道数常与 WASAPI 输出设备不一致，必须统一重采样并混音为输出设备格式的交错 `f32` PCM。 |
| **音频输出** | `cpal` + `ringbuf` | Windows 默认走 WASAPI；通过无锁 SPSC `ringbuf` 连接解码线程与音频回调，掌控精准硬件时钟与零卡顿 Seek。 |
| **字幕解析与编码** | `subtitler` + `chardetng` + `encoding_rs` | `subtitler` 原生支持 17 种字幕格式并自动识别；前置编码探测与转码彻底消除老旧本地字幕乱码。 |
| **Windows 悬浮增强** | `windows` (`windows-rs`) + `raw-window-handle` | 获取 `HWND` 补齐 `HWND_TOPMOST`、`WS_EX_TRANSPARENT`、`WS_EX_TOOLWINDOW`、`WS_EX_NOACTIVATE` 与 DWM 阴影控制。 |
| **桌面集成** | `tray-icon` + `global-hotkey` + `rfd` | 系统托盘、全局快捷键、原生文件选择弹窗。 |
| **配置与日志** | `serde` + `toml` + `directories` + `tracing` | 标准配置目录管理、结构化本地文件日志（Windows GUI 子系统下关闭控制台黑框仍可排错）。 |

### 3.2 系统整体架构与数据流

```mermaid
flowchart LR
    subgraph AudioPipeline["音频后台管线（独立线程，无 UI 依赖）"]
        File["本地音频文件"] --> Decoder["Decoder Thread\n(symphonia)"]
        Decoder --> Resampler["Resampler & Mixer\n(统一设备采样率 / Stereo f32)"]
        Resampler --> RingBuf["Lock-Free SPSC\nringbuf"]
        RingBuf --> Output["cpal WASAPI Callback\n(实时音频线程)"]
        Output --> Clock["PlaybackClock\n(AtomicU64 已播放帧数 + seek_epoch)"]
    end

    subgraph SubtitleCore["字幕核心层"]
        SubFile["字幕文件 (.srt 等)"] --> Loader["Encoding Detect + subtitler\n+ 标签清洗"]
        Loader --> Cues["Vec<SubtitleCue>"]
        Cues --> Sync["SyncCoordinator\n(O(1) 顺序预判 + 二分回退)"]
    end

    subgraph GPUI["GPUI 主线程 (GPU 渲染)"]
        Ticker["轻量定时器\n(30–50ms cx.spawn)"] --> Sync
        Clock -->|"Acquire 读取时间戳"| Ticker
        Sync -->|"仅当 active_cues 变化时 notify"| State["AppState Entity"]
        State --> MainWin["MainWindow\n(gpui-component)"]
        State --> OverlayWin["OverlayWindow\n(透明悬浮条)"]
    end

    subgraph OS["OS 集成层"]
        Win32["platform::windows\n(HWND 置顶/穿透/无焦点)"] --> OverlayWin
        Tray["tray-icon"] --> State
        Hotkey["global-hotkey"] --> State
    end
```

### 3.3 悬浮窗双态状态机

```mermaid
stateDiagram-v2
    [*] --> Unlocked: 启动默认（或按上次配置恢复）
    Unlocked --> Locked: 点击锁定按钮 / 全局快捷键 / 托盘菜单
    Locked --> Unlocked: 全局快捷键 (Ctrl+Alt+L) / 托盘菜单 / 主窗按钮

    state Unlocked {
        [*] --> Idle: 鼠标未悬停（仅显示文字）
        Idle --> HoverControls: 鼠标移入（显示半透明底框与微型控制条）
        HoverControls --> Dragging: 左键按下拖拽
        Dragging --> HoverControls: 左键释放（持久化坐标）
        HoverControls --> Idle: 鼠标移出
    }

    state Locked {
        [*] --> ClickThrough: WS_EX_TRANSPARENT + WS_EX_NOACTIVATE\n所有鼠标与滚轮事件穿透
    }
```

---

## 4. 核心工程难点与最佳实践解法

### 4.1 Windows 透明悬浮条、无焦点与点击穿透

GPUI 的 `WindowOptions` 可配置透明背景与无边框窗口，但 Windows 悬浮字幕条要达到工业级体验，必须通过 `raw-window-handle` 拿到 `HWND`，调用 `windows-rs` 补齐以下细节：

1. **初始化窗口扩展样式（`GWL_EXSTYLE`）**：
   - `WS_EX_TOOLWINDOW`：隐藏任务栏图标并从 `Alt+Tab` 移除；
   - `WS_EX_NOACTIVATE`：显示或点击悬浮条时不抢占前台应用（如全屏游戏、文档编辑器）的输入焦点；
   - 通过 `SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED)` 置顶。
2. **锁定 / 解锁无闪烁切换**：
   - **避免**在运行时反复增删 `WS_EX_LAYERED`，否则极易触发 Windows DWM 合成闪烁或透明区域变黑；
   - 初始化时固定透明合成路径，锁定态仅切换 `WS_EX_TRANSPARENT`（必要时结合窗口子类化在 `WM_NCHITTEST` 返回 `HTTRANSPARENT`），修改后调用 `SetWindowPos(..., SWP_FRAMECHANGED | SWP_NOACTIVATE)` 生效。
3. **去除无边框残留阴影/圆角伪影**：
   - 按需调用 `DwmSetWindowAttribute` 控制 `DWMWA_NCRENDERING_POLICY` 与 `DWMWA_WINDOW_CORNER_PREFERENCE`，防止 Windows 11 自动给透明窗口套上灰色边框或阴影。

### 4.2 音频线程与 UI 线程彻底解耦（零爆音、零卡顿同步）

1. **实时回调铁律**：`cpal` 音频回调线程内**禁止**加互斥锁（`Mutex`）、内存分配（`Vec`/`String` 扩容）、文件 I/O 或日志打印。仅从无锁 `ringbuf` 弹出 `f32` 样本并应用平滑音量增益；若缓冲区欠载（underrun），填静音 `0.0` 避免爆音。
2. **重采样与声道对齐**：在解码线程内完成声道混音（单声道复制 / 多声道下混至立体声）与采样率转换（对齐 `cpal` 设备采样率），保证写入 `ringbuf` 的数据格式恒定。
3. **唯一时钟源 + Seek 代际隔离（`seek_epoch`）**：
   - 维护 `base_pts_ms: AtomicU64`、`played_frames: AtomicU64` 与 `seek_epoch: AtomicU64`；
   - 真实播放时间戳：
     $$\text{position\_ms} = \text{base\_pts\_ms} + \left\lfloor \frac{\text{played\_frames} \times 1000}{\text{output\_sample\_rate}} \right\rfloor$$
   - 发起 Seek 时：UI 线程通过无阻塞命令通道（`crossbeam-channel`）发送 `Seek(target_ms, new_epoch)` 并递增 `seek_epoch`；输出回调检测到 `epoch` 变化时立即丢弃旧缓冲样本，解码线程跳转到目标位置并重置 `base_pts_ms` 与 `played_frames`，彻底杜绝快速拖动进度条时的时间回跳与旧音频残留。
4. **按需重绘**：GPUI 中通过 `cx.spawn` 以 `33ms`（~30Hz）间隔读取 `position_ms`：
   - 悬浮窗仅当**命中字幕索引集合发生变化**时触发 `cx.notify()`；
   - 主窗口进度条可按 `200ms` 节流刷新（或仅在主窗口可见且未最小化时刷新），稳态下 CPU/GPU 接近零负载。

### 4.3 字幕编码探测、清洗与高效查找

1. **解码管线**：`Raw Bytes` → 检测 UTF-8/UTF-16 BOM → 尝试零拷贝 `std::str::from_utf8` → 失败则送 `chardetng::EncodingDetector` 推断编码 → `encoding_rs` 解码（带 lossy 兜底，绝不 panic）。
2. **统一清洗规则**：
   - 剥离 `<[^>]+>`（如 SRT 的 `<i>`、`<b>`、`<font color=...>`）与 `\{[^}]*\}`（如 ASS 的 `{\an8}`、`{\pos(...)}`）；
   - 规范化换行符，去除首尾多余空白与空字幕条目；
   - 对缺省 `end_ms` 的格式（如 `.lrc`），自动将 `end_ms` 设为下一条 `start_ms`（最后一条设为音频总时长或 `start_ms + 5000ms`）。
3. **查找算法**：`SyncCoordinator` 缓存 `last_idx`：
   - 正常顺序播放时 $O(1)$ 检查 `cues[last_idx]` 及相邻后续条目；
   - Seek 或修改 Offset 后回退到二分查找（`partition_point`），耗时 $O(\log N)$；
   - 计算有效查询时间：`effective_ms = (position_ms as i64 + offset_ms).max(0) as u64`。

### 4.4 音频设备热插拔与异常恢复

- Windows 下用户插拔蓝牙耳机/USB 声卡会导致现有 WASAPI stream 报设备失效错误。
- `AudioOutput` 捕获 `cpal` 错误回调后，发送 `DeviceLost` 事件，自动重建默认输出设备流并从当前 `position_ms` 无缝续播（若无可用输出设备则自动暂停并提示）。

---

## 5. 目录结构与核心接口契约

### 5.1 推荐目录结构

初期采用单 crate 清晰模块化（后续若需要独立 CLI/测试工具可平滑拆为 Cargo Workspace）：

```text
cuefloat/
├── Cargo.toml
├── docs/
│   └── PRD.md                      # 本文档（唯一需求与架构真源）
└── src/
    ├── main.rs                     # 入口：日志初始化、配置加载、GPUI 启动、窗口/托盘/快捷键注册
    ├── config.rs                   # AppConfig 模型、TOML 读写与默认值、多屏坐标边界校验
    ├── audio/
    │   ├── mod.rs                  # AudioEngine trait、AudioCommand / AudioEvent 定义
    │   ├── clock.rs                # PlaybackClock（AtomicU64 帧计数 + seek_epoch）
    │   ├── decoder.rs              # symphonia 解码线程（预留 ffmpeg feature 适配）
    │   ├── resampler.rs            # 采样率转换与声道统一（输出设备兼容 f32 stereo）
    │   └── output.rs               # cpal WASAPI 输出回调、平滑音量与设备重连
    ├── subtitle/
    │   ├── mod.rs                  # 字幕模块导出
    │   ├── model.rs                # SubtitleCue / SubtitleTrack 数据模型
    │   ├── loader.rs               # BOM/chardetng/encoding_rs 转码 + subtitler 解析 + 标签清洗 + 自动配对
    │   └── sync.rs                 # SyncCoordinator（O(1) 预判 + 二分查找 + 重叠处理）
    ├── platform/
    │   ├── mod.rs                  # PlatformOverlayExt trait（屏蔽 OS 差异）
    │   └── windows.rs              # Win32 HWND 控制（置顶、穿透、无焦点、DWM 阴影）
    └── ui/
        ├── mod.rs
        ├── state.rs                # GPUI Global/Entity 状态（播放状态、字幕状态、配置同步）
        ├── main_window.rs          # 主控窗口（gpui-component：播控、进度条、字幕列表、设置）
        ├── overlay_window.rs       # 独立透明悬浮字幕条（解锁态悬停控制/拖拽，锁定态全穿透）
        └── system_tray.rs          # tray-icon 与 global-hotkey 事件桥接至 GPUI 主循环
```

### 5.2 核心数据结构与 Trait 契约

```rust
/// 统一字幕条目模型
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleCue {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String, // 已清洗标签并统一为 '\n' 换行
}

/// 播放状态快照
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Stopped,
    Playing,
    Paused,
}

/// 音频引擎抽象（隔离 symphonia / ffmpeg 后端）
pub trait AudioEngine: Send + Sync {
    fn load(&self, path: &std::path::Path) -> anyhow::Result<MediaInfo>;
    fn play(&self) -> anyhow::Result<()>;
    fn pause(&self) -> anyhow::Result<()>;
    fn seek(&self, position_ms: u64) -> anyhow::Result<()>;
    fn set_volume(&self, volume: f32); // 0.0..=1.0
    fn status(&self) -> PlaybackStatus;
    fn position_ms(&self) -> u64;
    fn duration_ms(&self) -> u64;
}

/// 平台悬浮窗能力抽象（Windows 优先，预留 macOS / Linux）
pub trait PlatformOverlayExt {
    fn setup_overlay(&self) -> anyhow::Result<()>;
    fn set_click_through(&self, enabled: bool) -> anyhow::Result<()>;
    fn set_topmost(&self, enabled: bool) -> anyhow::Result<()>;
}
```

---

## 6. 分阶段落地路线与验收标准

### 阶段一：MVP（技术高风险验证与核心闭环）

**目标**：验证 `gpui 0.3.0` + Windows 透明穿透悬浮条 + 纯 Rust 音频字幕同步三大核心风险点。

- [ ] 搭建 `gpui 0.3.0` 工程，同时拉起 `MainWindow` 与无边框透明置顶 `OverlayWindow`。
- [ ] 完成 `platform/windows.rs`，在 Windows 11 浅色/深色主题下验证：透明渲染无黑框、任务栏隐藏、不抢焦点、锁定/解锁点击穿透无闪烁切换。
- [ ] 完成 `symphonia` + 重采样 + `ringbuf` + `cpal` 音频管线，支持加载本地 MP3/FLAC/WAV 播放、暂停、Seek。
- [ ] 完成 `chardetng` + `encoding_rs` + `subtitler` 字幕加载器，支持 UTF-8 与 GBK 编码 `.srt` 解析清洗。
- [ ] 跑通 `PlaybackClock` → `SyncCoordinator` → `OverlayWindow` 实时换词闭环。

**MVP 验收标准（DoD）**：
1. 打开本地音频与 GBK/UTF-8 `.srt` 字幕，悬浮条实时同步显示，肉眼与听觉无明显延迟；
2. 切换锁定态后，可正常点击悬浮条背后的浏览器/编辑器按钮；
3. 拖动进度条 10 次无崩溃、无爆音、无旧字幕残留。

### 阶段二：V1（日常可用版）

**目标**：打磨交互体验、桌面系统集成与持久化配置，达到日常主力工具水准。

- [ ] 接入 `gpui-component`，完善主控窗口（拖拽音频/字幕加载、进度条、音量/静音、字幕列表点击跳转）。
- [ ] 实现同名 `.srt` 自动配对与 `±100ms` 字幕时间偏移实时微调。
- [ ] 实现解锁态悬停半透明底框、微型播控条与鼠标拖拽定位。
- [ ] 接入 `tray-icon` 系统托盘与 `global-hotkey` 全局快捷键（锁定/解锁、播控、切句、显隐）。
- [ ] 接入 `config.toml` 持久化（窗口位置与多屏边界校验、字体/字号/描边/透明度、音量、断点续播）。
- [ ] 补齐 WASAPI 输出设备热插拔自动恢复与 `tracing` 本地日志。

**V1 验收标准（DoD）**：
1. 重启软件后自动恢复悬浮条位置、样式配置与音量；
2. 主窗口关闭最小化至托盘，全程通过全局快捷键即可完成解锁/锁定、暂停与切句；
3. 稳态播放 30 分钟内存无持续增长，CPU 占用 `< 2%`。

### 阶段三：V2（按需扩展）

- [ ] 开放 `.vtt` / `.lrc` / `.ass` 全格式支持与双语主副行独立排版。
- [ ] 倍速不变调播放（`0.5x – 2.0x`）。
- [ ] 主窗口字幕全文搜索与基础播放列表管理增强。
- [ ] 可选 `--features ffmpeg` 解码后端支持冷门格式。
- [ ] 补齐 `platform/macos.rs`（`NSWindow` 置顶与 `ignoresMouseEvents`）与 `platform/linux.rs`（X11/Wayland 适配）。

---

## 7. 风险与应对矩阵

| 风险项 | 影响 | 应对策略 |
| --- | --- | --- |
| **`gpui 0.3.0` 与 `gpui-component` 版本不匹配** | 编译失败或 API 冲突 | MVP 先仅用 `gpui 0.3.0` 验证底层渲染与悬浮窗；接入 `gpui-component` 时在 `Cargo.toml` 锁定兼容版本或同一 git revision，必要时使用 `[patch.crates-io]`。 |
| **Windows DWM 透明窗口闪烁/黑底** | 悬浮条观感受损 | 初始化固定透明合成属性，运行时仅切换 `WS_EX_TRANSPARENT`，避免动态增删 `WS_EX_LAYERED`；在不同 DPI（100%/125%/150%）下提前回归测试。 |
| **非 48kHz 音频或单声道音频播放变调/加速** | 播放不可用 | 解码后强制经过 `resampler` 统一转换为输出设备声道数与采样率，再写入 `ringbuf`。 |
| **全局快捷键与其他软件冲突** | 快捷键注册失败 | 启动注册失败时不 panic，记录日志并在主窗口/托盘提示用户修改快捷键。 |
| **多显示器断开后悬浮窗不可见** | 用户找不到悬浮窗 | 启动与窗口恢复时校验坐标是否在当前任意活跃显示器工作区内，越界则自动重置到主屏底部居中；托盘菜单提供「重置悬浮窗位置」入口。 |
