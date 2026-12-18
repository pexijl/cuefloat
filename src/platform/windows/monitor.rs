use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SetWindowPos,
};

use super::to_hwnd;
use crate::config::{
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};
use crate::platform::{LogicalRect, WindowHandle};

pub fn get_window_logical_bounds(handle: WindowHandle) -> Option<LogicalRect> {
    let hwnd = to_hwnd(handle);
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        Some(LogicalRect::new(
            rect.left as f32 / scale,
            rect.top as f32 / scale,
            (rect.right - rect.left) as f32 / scale,
            (rect.bottom - rect.top) as f32 / scale,
        ))
    }
}

fn primary_work_area_logical() -> LogicalRect {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let dpi = GetDpiForSystem();
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcWork;
            return LogicalRect {
                x: r.left as f32 / scale,
                y: r.top as f32 / scale,
                width: (r.right - r.left) as f32 / scale,
                height: (r.bottom - r.top) as f32 / scale,
            };
        }
    }
    LogicalRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1040.0,
    }
}

/// Ensure saved overlay coordinates fall inside an active monitor; otherwise reset to
/// primary screen bottom-center safe area.
pub fn clamp_overlay_bounds(rect: LogicalRect) -> LogicalRect {
    let w = rect.width.max(MIN_WINDOW_WIDTH);
    let h = rect.height.max(MIN_WINDOW_HEIGHT);

    unsafe {
        let dpi = GetDpiForSystem();
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let phys_rect = RECT {
            left: (rect.x * scale) as i32,
            top: (rect.y * scale) as i32,
            right: ((rect.x + w) * scale) as i32,
            bottom: ((rect.y + h) * scale) as i32,
        };
        let hmon = MonitorFromRect(&phys_rect, MONITOR_DEFAULTTONULL);
        if !hmon.is_invalid() {
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                let r = info.rcWork;
                let work_l = r.left as f32 / scale;
                let work_t = r.top as f32 / scale;
                let work_r = r.right as f32 / scale;
                let work_b = r.bottom as f32 / scale;
                let clamped_x = rect.x.clamp(work_l - w + 60.0, work_r - 60.0);
                let clamped_y = rect.y.clamp(work_t, (work_b - 40.0).max(work_t));
                return LogicalRect::new(clamped_x, clamped_y, w, h);
            }
        }
    }

    let work = primary_work_area_logical();
    let safe_w = w.min((work.width - 40.0).max(MIN_WINDOW_WIDTH));
    let safe_h = h.min((work.height - 40.0).max(MIN_WINDOW_HEIGHT));
    let safe_x = work.x + (work.width - safe_w) * 0.5;
    let safe_y = work.y + (work.height - safe_h - 48.0).max(20.0);
    LogicalRect::new(safe_x, safe_y, safe_w, safe_h)
}

pub fn reset_overlay_position(handle: WindowHandle) {
    let hwnd = to_hwnd(handle);
    let work = primary_work_area_logical();
    let w = DEFAULT_WINDOW_WIDTH.min((work.width - 40.0).max(MIN_WINDOW_WIDTH));
    let h = DEFAULT_WINDOW_HEIGHT;
    let x = work.x + (work.width - w) * 0.5;
    let y = work.y + (work.height - h - 48.0).max(20.0);

    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            (x * scale) as i32,
            (y * scale) as i32,
            (w * scale) as i32,
            (h * scale) as i32,
            SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}
