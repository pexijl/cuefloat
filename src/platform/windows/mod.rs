mod context_menu;
mod monitor;
mod overlay;

use std::ffi::c_void;
use windows::Win32::Foundation::HWND;

use crate::platform::WindowHandle;

pub use context_menu::show_context_menu;
pub use monitor::{clamp_overlay_bounds, get_window_logical_bounds, reset_overlay_position};
pub use overlay::{
    extract_hwnd, is_cursor_inside_window, set_click_through, set_overlay_visible, setup_overlay,
    start_drag, start_resize,
};

pub(super) fn to_hwnd(handle: WindowHandle) -> HWND {
    HWND(handle.raw() as *mut c_void)
}
