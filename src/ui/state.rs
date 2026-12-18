use std::path::Path;

use gpui::{Context, SharedString};

use crate::audio::AudioEngine;
use crate::platform::{self, ContextMenuSnapshot};
use crate::subtitle::loader::{find_matching_subtitle, load_subtitle_file};
use crate::subtitle::sync::SyncCoordinator;

pub struct AppState {
    pub audio: Option<AudioEngine>,
    pub sync: SyncCoordinator,
    pub has_audio: bool,
    pub is_playing: bool,
    pub is_locked: bool,
    pub is_overlay_visible: bool,
    pub use_capsule_bg: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub active_cue_idx: Option<usize>,
    pub active_subtitle: SharedString,
    pub overlay_hwnd: Option<isize>,
    pub pending_context_menu: bool,
}

impl AppState {
    pub fn new() -> Self {
        let audio = match AudioEngine::new() {
            Ok(engine) => Some(engine),
            Err(err) => {
                eprintln!("Audio engine init failed: {err:#}");
                None
            }
        };

        Self {
            audio,
            sync: SyncCoordinator::new(),
            has_audio: false,
            is_playing: false,
            is_locked: false,
            is_overlay_visible: true,
            use_capsule_bg: true,
            position_ms: 0,
            duration_ms: 0,
            volume: 0.8,
            active_cue_idx: None,
            active_subtitle: SharedString::from(""),
            overlay_hwnd: None,
            pending_context_menu: false,
        }
    }

    pub fn load_audio(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(ref engine) = self.audio {
            match engine.load(path) {
                Ok(()) => {
                    self.has_audio = true;
                    self.is_playing = true;
                    self.position_ms = 0;
                    self.duration_ms = engine.duration_ms();

                    if let Some(sub_path) = find_matching_subtitle(path) {
                        self.load_subtitle(&sub_path, cx);
                        return;
                    }
                }
                Err(err) => {
                    eprintln!("Audio load error: {err:#}");
                }
            }
        }
        cx.notify();
    }

    pub fn load_subtitle(&mut self, path: &Path, cx: &mut Context<Self>) {
        match load_subtitle_file(path) {
            Ok(cues) => {
                self.sync.set_cues(cues);
                let (idx, text) = self.sync.query(self.position_ms);
                self.active_cue_idx = idx;
                self.active_subtitle = SharedString::from(text.unwrap_or_default());
            }
            Err(err) => {
                eprintln!("Subtitle load error: {err:#}");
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

        if cue_changed || (time_changed && !self.is_locked) {
            cx.notify();
        }
    }

    pub fn set_overlay_hwnd(&mut self, hwnd: isize, cx: &mut Context<Self>) {
        self.overlay_hwnd = Some(hwnd);
        if let Err(err) = platform::setup_overlay(hwnd) {
            eprintln!("Failed to setup Windows overlay styles: {err:#}");
        }
        cx.notify();
    }

    pub fn set_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.is_locked = locked;
        if let Some(hwnd) = self.overlay_hwnd {
            if let Err(err) = platform::set_click_through(hwnd, self.is_locked) {
                eprintln!("Failed to toggle click-through: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_locked(&mut self, cx: &mut Context<Self>) {
        self.set_locked(!self.is_locked, cx);
    }

    pub fn set_overlay_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.is_overlay_visible = visible;
        if let Some(hwnd) = self.overlay_hwnd {
            if let Err(err) = platform::set_overlay_visible(hwnd, self.is_overlay_visible) {
                eprintln!("Failed to toggle overlay visibility: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_overlay_visible(&mut self, cx: &mut Context<Self>) {
        self.set_overlay_visible(!self.is_overlay_visible, cx);
    }

    pub fn toggle_capsule_bg(&mut self, cx: &mut Context<Self>) {
        self.use_capsule_bg = !self.use_capsule_bg;
        cx.notify();
    }

    pub fn request_context_menu(&mut self) {
        self.pending_context_menu = true;
    }

    pub fn take_pending_context_menu(&mut self) -> Option<(isize, ContextMenuSnapshot)> {
        if !self.pending_context_menu {
            return None;
        }
        self.pending_context_menu = false;
        let hwnd = self.overlay_hwnd?;
        Some((
            hwnd,
            ContextMenuSnapshot {
                has_audio: self.has_audio,
                is_playing: self.is_playing,
                volume_pct: (self.volume * 100.0).round() as u32,
                use_capsule_bg: self.use_capsule_bg,
            },
        ))
    }
}
