use gpui::{Context, SharedString};

use crate::platform;

const MOCK_SUBTITLES: &[&str] = &[
    "CueFloat 悬浮字幕骨架已启动 · Transparent Topmost Ready",
    "当前为模拟字幕循环播放，用于验证 DirectWrite 清晰度",
    "解锁态：鼠标按住悬浮条可自由拖动位置",
    "锁定态：点击穿透（WS_EX_TRANSPARENT），可直接操作下层窗口",
    "支持切换「半透明圆角胶囊」与「纯透明背景」对比 DWM 渲染效果",
];

pub struct AppState {
    pub is_playing: bool,
    pub is_locked: bool,
    pub is_overlay_visible: bool,
    pub is_main_visible: bool,
    pub use_capsule_bg: bool,
    pub cue_index: usize,
    pub main_hwnd: Option<isize>,
    pub overlay_hwnd: Option<isize>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            is_playing: true,
            is_locked: false,
            is_overlay_visible: true,
            is_main_visible: true,
            use_capsule_bg: true,
            cue_index: 0,
            main_hwnd: None,
            overlay_hwnd: None,
        }
    }

    pub fn current_subtitle(&self) -> SharedString {
        SharedString::from(MOCK_SUBTITLES[self.cue_index % MOCK_SUBTITLES.len()])
    }

    pub fn set_main_hwnd(&mut self, hwnd: isize, cx: &mut Context<Self>) {
        self.main_hwnd = Some(hwnd);
        cx.notify();
    }

    pub fn set_main_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.is_main_visible = visible;
        if let Some(hwnd) = self.main_hwnd {
            if let Err(err) = platform::set_main_visible(hwnd, visible) {
                eprintln!("Failed to set main window visibility: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_main_visible(&mut self, cx: &mut Context<Self>) {
        self.set_main_visible(!self.is_main_visible, cx);
    }

    pub fn set_overlay_hwnd(&mut self, hwnd: isize, cx: &mut Context<Self>) {
        self.overlay_hwnd = Some(hwnd);
        if let Err(err) = platform::setup_overlay(hwnd) {
            eprintln!("Failed to setup Windows overlay styles: {err:#}");
        }
        cx.notify();
    }

    pub fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        self.is_playing = !self.is_playing;
        cx.notify();
    }

    pub fn toggle_locked(&mut self, cx: &mut Context<Self>) {
        self.is_locked = !self.is_locked;
        if let Some(hwnd) = self.overlay_hwnd {
            if let Err(err) = platform::set_click_through(hwnd, self.is_locked) {
                eprintln!("Failed to toggle click-through: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_overlay_visible(&mut self, cx: &mut Context<Self>) {
        self.is_overlay_visible = !self.is_overlay_visible;
        if let Some(hwnd) = self.overlay_hwnd {
            if let Err(err) = platform::set_overlay_visible(hwnd, self.is_overlay_visible) {
                eprintln!("Failed to toggle overlay visibility: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_capsule_bg(&mut self, cx: &mut Context<Self>) {
        self.use_capsule_bg = !self.use_capsule_bg;
        cx.notify();
    }

    pub fn advance_cue(&mut self, cx: &mut Context<Self>) {
        if self.is_playing {
            self.cue_index = (self.cue_index + 1) % MOCK_SUBTITLES.len();
            cx.notify();
        }
    }
}
