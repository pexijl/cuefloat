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
pub fn extract_hwnd(_window: &gpui::Window) -> Option<isize> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn setup_overlay(_hwnd: isize) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_click_through(_hwnd: isize, _enabled: bool) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn set_overlay_visible(_hwnd: isize, _visible: bool) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn start_drag(_hwnd: isize) {}

#[cfg(not(target_os = "windows"))]
pub fn start_resize(_hwnd: isize, _edge: ResizeEdge) {}

#[cfg(not(target_os = "windows"))]
pub fn show_context_menu(_hwnd: isize, _snapshot: ContextMenuSnapshot) -> Option<ContextMenuAction> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn get_window_logical_bounds(_hwnd: isize) -> Option<(f32, f32, f32, f32)> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn clamp_overlay_bounds(x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    (x, y, w.max(260.0), h.max(56.0))
}

#[cfg(not(target_os = "windows"))]
pub fn reset_overlay_position(_hwnd: isize) {}
