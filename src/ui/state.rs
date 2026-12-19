use std::path::{Path, PathBuf};

use gpui::{Context, SharedString};

use crate::audio::AudioEngine;
use crate::config::{
    AppConfig, DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MIN_FONT_SIZE, MIN_WINDOW_HEIGHT,
    MIN_WINDOW_WIDTH, save_config,
};
use crate::platform::{self, ContextMenuAction, ContextMenuSnapshot, LogicalRect, WindowHandle};
use crate::subtitle::loader::{find_matching_subtitle, load_subtitle_file};
use crate::subtitle::sync::SyncCoordinator;

#[derive(Debug, Clone)]
pub struct SubtitleStyle {
    pub bg_opacity: f32,
    pub font_size: f32,
    pub font_family: SharedString,
    pub text_shadow: bool,
}

#[derive(Debug, Clone)]
pub struct OverlayWindowState {
    pub hwnd: Option<WindowHandle>,
    pub is_locked: bool,
    pub is_overlay_visible: bool,
    pub pending_context_menu: bool,
}

pub struct AppState {
    pub audio: Option<AudioEngine>,
    pub sync: SyncCoordinator,
    pub style: SubtitleStyle,
    pub overlay: OverlayWindowState,
    pub has_audio: bool,
    pub is_playing: bool,
    pub is_ended: bool,
    pub loop_playback: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub active_cue_idx: Option<usize>,
    pub active_subtitle: SharedString,
    pub last_audio_path: Option<PathBuf>,
    pub last_subtitle_path: Option<PathBuf>,
    last_saved_config: AppConfig,
}

impl AppState {
    pub fn from_config(cfg: AppConfig) -> Self {
        let audio = match AudioEngine::new() {
            Ok(engine) => {
                engine.set_volume(cfg.volume);
                engine.set_looping(cfg.loop_playback);
                Some(engine)
            }
            Err(err) => {
                eprintln!("Audio engine init failed: {err:#}");
                None
            }
        };

        let mut sync = SyncCoordinator::new();
        sync.set_offset_ms(cfg.subtitle_offset_ms);

        let bg_opacity = if cfg.use_capsule_bg {
            cfg.bg_opacity
        } else {
            0.0
        };

        let mut state = Self {
            audio,
            sync,
            style: SubtitleStyle {
                bg_opacity,
                font_size: cfg.font_size,
                font_family: SharedString::from(cfg.font_family.clone()),
                text_shadow: cfg.text_shadow,
            },
            overlay: OverlayWindowState {
                hwnd: None,
                is_locked: false,
                is_overlay_visible: true,
                pending_context_menu: false,
            },
            has_audio: false,
            is_playing: false,
            is_ended: false,
            loop_playback: cfg.loop_playback,
            position_ms: cfg.last_position_ms,
            duration_ms: 0,
            volume: cfg.volume,
            active_cue_idx: None,
            active_subtitle: SharedString::from(""),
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
                                state.refresh_active_subtitle();
                            }
                        }
                    }
                }
            }
        }

        state
    }

    fn refresh_active_subtitle(&mut self) {
        let (idx, text) = self.sync.query(self.position_ms);
        self.active_cue_idx = idx;
        self.active_subtitle = SharedString::from(text.unwrap_or_default());
    }

    pub fn build_config_snapshot(&self) -> AppConfig {
        let rect = self
            .overlay
            .hwnd
            .and_then(platform::get_window_logical_bounds)
            .unwrap_or_else(|| {
                LogicalRect::new(
                    self.last_saved_config.window_x,
                    self.last_saved_config.window_y,
                    self.last_saved_config.window_width,
                    self.last_saved_config.window_height,
                )
            });

        AppConfig {
            window_x: rect.x.round(),
            window_y: rect.y.round(),
            window_width: rect.width.round().max(MIN_WINDOW_WIDTH),
            window_height: rect.height.round().max(MIN_WINDOW_HEIGHT),
            volume: (self.volume * 100.0).round() / 100.0,
            use_capsule_bg: self.style.bg_opacity > 0.01,
            bg_opacity: (self.style.bg_opacity * 100.0).round() / 100.0,
            font_size: self.style.font_size.round().clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            font_family: self.style.font_family.to_string(),
            text_shadow: self.style.text_shadow,
            subtitle_offset_ms: self.sync.offset_ms(),
            loop_playback: self.loop_playback,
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
                    self.is_ended = false;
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
                self.refresh_active_subtitle();
                self.persist_config(false);
            }
            Err(err) => {
                eprintln!("Subtitle load error: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        let mut restarted = false;
        if let Some(ref engine) = self.audio {
            if engine.is_playing() {
                engine.pause();
                self.is_playing = false;
            } else {
                let at_end = engine.is_ended()
                    || (self.duration_ms > 0 && self.position_ms >= self.duration_ms);
                if at_end {
                    engine.seek(0);
                    self.position_ms = 0;
                    self.is_ended = false;
                    restarted = true;
                }
                engine.play();
                self.is_playing = true;
            }
        }
        if restarted {
            self.refresh_active_subtitle();
        }
        cx.notify();
    }

    pub fn toggle_loop_playback(&mut self, cx: &mut Context<Self>) {
        self.loop_playback = !self.loop_playback;
        if let Some(ref engine) = self.audio {
            engine.set_looping(self.loop_playback);
        }
        self.persist_config(false);
        cx.notify();
    }

    pub fn seek_to(&mut self, target_ms: u64, cx: &mut Context<Self>) {
        if let Some(ref engine) = self.audio {
            engine.seek(target_ms);
            self.position_ms = target_ms;
            self.is_ended = false;
            self.refresh_active_subtitle();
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
        let ended = engine.is_ended();

        let (idx, text_opt) = self.sync.query(pos);
        let new_text = text_opt.unwrap_or_default();

        let cue_changed = idx != self.active_cue_idx || new_text != self.active_subtitle.as_ref();
        let time_changed = (pos / 200) != (self.position_ms / 200)
            || dur != self.duration_ms
            || playing != self.is_playing
            || ended != self.is_ended;

        self.position_ms = pos;
        self.duration_ms = dur;
        self.is_playing = playing;
        self.is_ended = ended;

        if cue_changed {
            self.active_cue_idx = idx;
            self.active_subtitle = SharedString::from(new_text);
        }

        if cue_changed || (time_changed && !self.overlay.is_locked) {
            cx.notify();
        }
    }

    pub fn set_overlay_hwnd(&mut self, hwnd: WindowHandle, cx: &mut Context<Self>) {
        self.overlay.hwnd = Some(hwnd);
        if let Err(err) = platform::setup_overlay(hwnd) {
            eprintln!("Failed to setup Windows overlay styles: {err:#}");
        }
        cx.notify();
    }

    pub fn reset_overlay_position(&mut self, cx: &mut Context<Self>) {
        if let Some(hwnd) = self.overlay.hwnd {
            platform::reset_overlay_position(hwnd);
            self.set_overlay_visible(true, cx);
            self.persist_config(false);
        }
    }

    pub fn set_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.overlay.is_locked = locked;
        if let Some(hwnd) = self.overlay.hwnd {
            if let Err(err) = platform::set_click_through(hwnd, self.overlay.is_locked) {
                eprintln!("Failed to toggle click-through: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_locked(&mut self, cx: &mut Context<Self>) {
        self.set_locked(!self.overlay.is_locked, cx);
    }

    pub fn set_overlay_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.overlay.is_overlay_visible = visible;
        if let Some(hwnd) = self.overlay.hwnd {
            if let Err(err) = platform::set_overlay_visible(hwnd, self.overlay.is_overlay_visible) {
                eprintln!("Failed to toggle overlay visibility: {err:#}");
            }
        }
        cx.notify();
    }

    pub fn toggle_overlay_visible(&mut self, cx: &mut Context<Self>) {
        self.set_overlay_visible(!self.overlay.is_overlay_visible, cx);
    }

    pub fn adjust_offset_ms(&mut self, delta_ms: i64, cx: &mut Context<Self>) {
        let next = self.sync.offset_ms().saturating_add(delta_ms);
        self.set_offset_ms(next, cx);
    }

    pub fn set_offset_ms(&mut self, offset_ms: i64, cx: &mut Context<Self>) {
        self.sync.set_offset_ms(offset_ms);
        self.refresh_active_subtitle();
        self.persist_config(false);
        cx.notify();
    }

    pub fn adjust_font_size(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.style.font_size = (self.style.font_size + delta).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.persist_config(false);
        cx.notify();
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        self.style.font_size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        self.persist_config(false);
        cx.notify();
    }

    pub fn set_font_family(&mut self, family: &'static str, cx: &mut Context<Self>) {
        self.style.font_family = SharedString::from(family);
        self.persist_config(false);
        cx.notify();
    }

    pub fn toggle_text_shadow(&mut self, cx: &mut Context<Self>) {
        self.style.text_shadow = !self.style.text_shadow;
        self.persist_config(false);
        cx.notify();
    }

    pub fn set_bg_opacity(&mut self, opacity: f32, cx: &mut Context<Self>) {
        self.style.bg_opacity = opacity.clamp(0.0, 1.0);
        self.persist_config(false);
        cx.notify();
    }

    pub fn apply_context_menu_action(&mut self, action: ContextMenuAction, cx: &mut Context<Self>) {
        match action {
            ContextMenuAction::TogglePlay => self.toggle_playing(cx),
            ContextMenuAction::ToggleLoop => self.toggle_loop_playback(cx),
            ContextMenuAction::PrevCue => self.prev_cue(cx),
            ContextMenuAction::NextCue => self.next_cue(cx),
            ContextMenuAction::VolumeUp => self.adjust_volume(0.1, cx),
            ContextMenuAction::VolumeDown => self.adjust_volume(-0.1, cx),
            ContextMenuAction::OffsetDelta(delta) => self.adjust_offset_ms(delta, cx),
            ContextMenuAction::OffsetReset => self.set_offset_ms(0, cx),
            ContextMenuAction::FontSizeDelta(delta) => self.adjust_font_size(delta, cx),
            ContextMenuAction::FontSizeReset => self.set_font_size(DEFAULT_FONT_SIZE, cx),
            ContextMenuAction::SetFontFamily(family) => self.set_font_family(family, cx),
            ContextMenuAction::ToggleTextShadow => self.toggle_text_shadow(cx),
            ContextMenuAction::SetBgOpacity(opacity) => self.set_bg_opacity(opacity, cx),
            ContextMenuAction::LockOverlay => self.set_locked(true, cx),
            ContextMenuAction::HideOverlay => self.set_overlay_visible(false, cx),
            ContextMenuAction::OpenAudio
            | ContextMenuAction::OpenSubtitle
            | ContextMenuAction::Quit => {}
        }
    }

    pub fn request_context_menu(&mut self) {
        self.overlay.pending_context_menu = true;
    }

    pub fn take_pending_context_menu(&mut self) -> Option<(WindowHandle, ContextMenuSnapshot)> {
        if !self.overlay.pending_context_menu {
            return None;
        }
        self.overlay.pending_context_menu = false;
        let hwnd = self.overlay.hwnd?;
        Some((
            hwnd,
            ContextMenuSnapshot {
                has_audio: self.has_audio,
                is_playing: self.is_playing,
                is_ended: self.is_ended,
                loop_playback: self.loop_playback,
                volume_pct: (self.volume * 100.0).round() as u32,
                subtitle_offset_ms: self.sync.offset_ms(),
                font_size: self.style.font_size,
                font_family: self.style.font_family.to_string(),
                text_shadow: self.style.text_shadow,
                bg_opacity: self.style.bg_opacity,
            },
        ))
    }
}
