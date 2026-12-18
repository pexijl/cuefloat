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
pub fn set_main_visible(_hwnd: isize, _visible: bool) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn start_drag(_hwnd: isize) {}
