use crate::config::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowHandle(isize);

impl WindowHandle {
    #[cfg(target_os = "windows")]
    pub(crate) fn from_raw(raw: isize) -> Self {
        Self(raw)
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn raw(self) -> isize {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl LogicalRect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: width.max(MIN_WINDOW_WIDTH),
            height: height.max(MIN_WINDOW_HEIGHT),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContextMenuAction {
    OpenAudio,
    OpenSubtitle,
    TogglePlay,
    ToggleLoop,
    PrevCue,
    NextCue,
    VolumeUp,
    VolumeDown,
    OffsetDelta(i64),
    OffsetReset,
    FontSizeDelta(f32),
    FontSizeReset,
    SetFontFamily(&'static str),
    ToggleTextShadow,
    SetBgOpacity(f32),
    LockOverlay,
    HideOverlay,
    Quit,
}

#[derive(Debug, Clone)]
pub struct ContextMenuSnapshot {
    pub has_audio: bool,
    pub is_playing: bool,
    pub is_ended: bool,
    pub loop_playback: bool,
    pub volume_pct: u32,
    pub subtitle_offset_ms: i64,
    pub font_size: f32,
    pub font_family: String,
    pub text_shadow: bool,
    pub bg_opacity: f32,
}

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(not(target_os = "windows"))]
pub fn extract_hwnd(_window: &gpui::Window) -> Option<WindowHandle> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn setup_overlay(_hwnd: WindowHandle) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_click_through(_hwnd: WindowHandle, _enabled: bool) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_overlay_visible(_hwnd: WindowHandle, _visible: bool) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn start_drag(_hwnd: WindowHandle) {}

#[cfg(not(target_os = "windows"))]
pub fn start_resize(_hwnd: WindowHandle, _edge: ResizeEdge) {}

#[cfg(not(target_os = "windows"))]
pub fn is_cursor_inside_window(_hwnd: WindowHandle) -> bool {
    true
}

#[cfg(not(target_os = "windows"))]
pub fn show_context_menu(
    _hwnd: WindowHandle,
    _snapshot: ContextMenuSnapshot,
) -> Option<ContextMenuAction> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn get_window_logical_bounds(_hwnd: WindowHandle) -> Option<LogicalRect> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn clamp_overlay_bounds(rect: LogicalRect) -> LogicalRect {
    LogicalRect::new(rect.x, rect.y, rect.width, rect.height)
}

#[cfg(not(target_os = "windows"))]
pub fn reset_overlay_position(_hwnd: WindowHandle) {}
