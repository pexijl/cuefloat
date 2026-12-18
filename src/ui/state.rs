use std::path::{Path, PathBuf};

use gpui::{Context, SharedString};

use crate::audio::AudioEngine;
use crate::config::{AppConfig, save_config};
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
    pub last_audio_path: Option<PathBuf>,
    pub last_subtitle_path: Option<PathBuf>,
    last_saved_config: AppConfig,
}

impl AppState {
    pub fn from_config(cfg: AppConfig) -> Self {
        let audio = match AudioEngine::new() {
            Ok(engine) => {
                engine.set_volume(cfg.volume);
                Some(engine)
            }
            Err(err) => {
                eprintln!("Audio engine init failed: {err:#}");
                None
            }
        };

        let mut state = Self {
            audio,
            sync: SyncCoordinator::new(),
            has_audio: false,
            is_playing: false,
            is_locked: false,
            is_overlay_visible: true,
            use_capsule_bg: cfg.use_capsule_bg,
            position_ms: cfg.last_position_ms,
            duration_ms: 0,
            volume: cfg.volume,
            active_cue_idx: None,
            active_subtitle: SharedString::from(""),
            overlay_hwnd: None,
            pending_context_menu: false,
            last_audio_path: None,
            last_subtitle_path: None,
            last_saved_config: cfg.clone(),
        };

        // Resume previous audio & subtitle at last saved timestamp (paused on startup)
        if let Some(ref audio_path) = cfg.last_audio_path {
            if audio_path.is_file() {
                if let Some(ref engine) = state.audio {
                    if engine
                        .load_paused_at(audio_path, cfg.last_position_ms)
                        .is_ok()
                    {
                        state.has_audio = true;
                        state.last_audio_path = Some(audio_path.clone());
                        state.position_ms = cfg.last_position_ms;

                        let sub_to_load = cfg
                            .last_subtitle_path
                            .as_ref()
                            .filter(|p| p.is_file())
                            .cloned()
                            .or_else(|| find_matching_subtitle(audio_path));

                        if let Some(sub_path) = sub_to_load {
                            if let Ok(cues) = load_subtitle_file(&sub_path) {
                                state.sync.set_cues(cues);
                                state.last_subtitle_path = Some(sub_path);
                                let (idx, text) = state.sync.query(state.position_ms);
                                state.active_cue_idx = idx;
                                state.active_subtitle =
                                    SharedString::from(text.unwrap_or_default());
                            }
                        }
                    }
                }
            }
        }

        state
    }

    pub fn build_config_snapshot(&self) -> AppConfig {
        let (x, y, w, h) = self
            .overlay_hwnd
            .and_then(platform::get_window_logical_bounds)
            .unwrap_or((
                self.last_saved_config.window_x,
                self.last_saved_config.window_y,
                self.last_saved_config.window_width,
                self.last_saved_config.window_height,
            ));

        AppConfig {
            window_x: x.round(),
            window_y: y.round(),
            window_width: w.round().max(260.0),
            window_height: h.round().max(56.0),
            volume: (self.volume * 100.0).round() / 100.0,
            use_capsule_bg: self.use_capsule_bg,
            last_audio_path: self.last_audio_path.clone(),
            last_subtitle_path: self.last_subtitle_path.clone(),
            last_position_ms: self.position_ms,
        }
    }

    /// Persist config if anything meaningful changed (or force-save on quit).
    pub fn persist_config(&mut self, force: bool) {
        let current = self.build_config_snapshot();
        if force || current != self.last_saved_config {
            if let Err(err) = save_config(&current) {
                eprintln!("Failed to save config.toml: {err:#}");
            } else {
                self.last_saved_config = current;
            }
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
                    self.last_audio_path = Some(path.to_path_buf());
                    self.last_subtitle_path = None;
                    self.sync.set_cues(Vec::new());
                    self.active_cue_idx = None;
                    self.active_subtitle = SharedString::from("");

                    if let Some(sub_path) = find_matching_subtitle(path) {
                        self.load_subtitle(&sub_path, cx);
                        return;
                    }
                    self.persist_config(false);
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
                self.last_subtitle_path = Some(path.to_path_buf());
                let (idx, text) = self.sync.query(self.position_ms);
                self.active_cue_idx = idx;
                self.active_subtitle = SharedString::from(text.unwrap_or_default());
                self.persist_config(false);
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
        self.persist_config(false);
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

    pub fn reset_overlay_position(&mut self, cx: &mut Context<Self>) {
        if let Some(hwnd) = self.overlay_hwnd {
            platform::reset_overlay_position(hwnd);
            self.set_overlay_visible(true, cx);
            self.persist_config(false);
        }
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
        self.persist_config(false);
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
