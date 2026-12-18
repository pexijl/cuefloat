use std::path::Path;

use gpui::{Context, SharedString};

use crate::audio::AudioEngine;
use crate::platform;
use crate::subtitle::loader::{find_matching_subtitle, load_subtitle_file};
use crate::subtitle::sync::SyncCoordinator;

pub struct AppState {
    pub audio: Option<AudioEngine>,
    pub sync: SyncCoordinator,
    pub audio_name: SharedString,
    pub subtitle_name: SharedString,
    pub status_message: SharedString,
    pub is_playing: bool,
    pub is_locked: bool,
    pub is_overlay_visible: bool,
    pub is_main_visible: bool,
    pub use_capsule_bg: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub active_cue_idx: Option<usize>,
    pub active_subtitle: SharedString,
    pub main_hwnd: Option<isize>,
    pub overlay_hwnd: Option<isize>,
}

impl AppState {
    pub fn new() -> Self {
        let (audio, status_message) = match AudioEngine::new() {
            Ok(engine) => (Some(engine), SharedString::from("音频引擎就绪 · 请选择本地音频文件")),
            Err(err) => (
                None,
                SharedString::from(format!("音频引擎初始化失败: {err}")),
            ),
        };

        Self {
            audio,
            sync: SyncCoordinator::new(),
            audio_name: SharedString::from("未加载音频"),
            subtitle_name: SharedString::from("未加载字幕"),
            status_message,
            is_playing: false,
            is_locked: false,
            is_overlay_visible: true,
            is_main_visible: true,
            use_capsule_bg: true,
            position_ms: 0,
            duration_ms: 0,
            volume: 0.8,
            active_cue_idx: None,
            active_subtitle: SharedString::from(""),
            main_hwnd: None,
            overlay_hwnd: None,
        }
    }

    pub fn load_audio(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(ref engine) = self.audio {
            match engine.load(path) {
                Ok(()) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    self.audio_name = SharedString::from(name);
                    self.is_playing = true;
                    self.position_ms = 0;
                    self.duration_ms = engine.duration_ms();
                    self.status_message = SharedString::from("已加载音频并开始播放");

                    // Auto-pair matching subtitle alongside audio
                    if let Some(sub_path) = find_matching_subtitle(path) {
                        self.load_subtitle(&sub_path, cx);
                        return;
                    }
                }
                Err(err) => {
                    self.status_message = SharedString::from(format!("加载音频失败: {err}"));
                }
            }
        }
        cx.notify();
    }

    pub fn load_subtitle(&mut self, path: &Path, cx: &mut Context<Self>) {
        match load_subtitle_file(path) {
            Ok(cues) => {
                let count = cues.len();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.sync.set_cues(cues);
                self.subtitle_name = SharedString::from(format!("{name} ({count} 条)"));
                self.status_message = SharedString::from(format!("已加载字幕: {name}"));
                let (idx, text) = self.sync.query(self.position_ms);
                self.active_cue_idx = idx;
                self.active_subtitle = SharedString::from(text.unwrap_or_default());
            }
            Err(err) => {
                self.status_message = SharedString::from(format!("加载字幕失败: {err}"));
            }
        }
        cx.notify();
    }

    pub fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        if let Some(ref engine) = self.audio {
            if engine.is_playing() {
                engine.pause();
                self.is_playing = false;
            } else {
                engine.play();
                self.is_playing = true;
            }
        }
        cx.notify();
    }

    pub fn seek_to(&mut self, target_ms: u64, cx: &mut Context<Self>) {
        if let Some(ref engine) = self.audio {
            engine.seek(target_ms);
            self.position_ms = target_ms;
            let (idx, text) = self.sync.query(target_ms);
            self.active_cue_idx = idx;
            self.active_subtitle = SharedString::from(text.unwrap_or_default());
        }
        cx.notify();
    }

    pub fn prev_cue(&mut self, cx: &mut Context<Self>) {
        if let Some(target_ms) = self.sync.prev_cue_start_ms(self.position_ms) {
            self.seek_to(target_ms, cx);
        }
    }

    pub fn next_cue(&mut self, cx: &mut Context<Self>) {
        if let Some(target_ms) = self.sync.next_cue_start_ms(self.position_ms) {
            self.seek_to(target_ms, cx);
        }
    }

    pub fn adjust_volume(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.volume = (self.volume + delta).clamp(0.0, 1.0);
        if let Some(ref engine) = self.audio {
            engine.set_volume(self.volume);
        }
        cx.notify();
    }

    pub fn sync_tick(&mut self, cx: &mut Context<Self>) {
        let Some(ref engine) = self.audio else {
            return;
        };

        let pos = engine.position_ms();
        let dur = engine.duration_ms();
        let playing = engine.is_playing();

        let (idx, text_opt) = self.sync.query(pos);
        let new_text = text_opt.unwrap_or_default();

        let cue_changed = idx != self.active_cue_idx || new_text != self.active_subtitle.as_ref();
        let time_changed = (pos / 200) != (self.position_ms / 200)
            || dur != self.duration_ms
            || playing != self.is_playing;

        self.position_ms = pos;
        self.duration_ms = dur;
        self.is_playing = playing;

        if cue_changed {
            self.active_cue_idx = idx;
            self.active_subtitle = SharedString::from(new_text);
        }

        if cue_changed || (time_changed && self.is_main_visible) {
            cx.notify();
        }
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
}

pub fn format_time_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}
