use anyhow::Result;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRENDERINGPOLICY, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GWL_EXSTYLE, GetCursorPos, GetWindowLongPtrW,
    GetWindowRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, HWND_TOPMOST, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    PostMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_NCLBUTTONDOWN, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use windows::core::PCWSTR;

use crate::platform::{ContextMenuAction, ContextMenuSnapshot, ResizeEdge};

pub fn extract_hwnd(window: &gpui::Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

fn to_hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

pub fn setup_overlay(raw_hwnd: isize) -> Result<()> {
    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_style = ex_style | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);

        let policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const DWMNCRENDERINGPOLICY as *const c_void,
            std::mem::size_of::<DWMNCRENDERINGPOLICY>() as u32,
        );

        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
    }
    Ok(())
}

pub fn set_click_through(raw_hwnd: isize, enabled: bool) -> Result<()> {
    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_style = if enabled {
            ex_style | (WS_EX_TRANSPARENT.0 as isize)
        } else {
            ex_style & !(WS_EX_TRANSPARENT.0 as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style);

        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )?;
    }
    Ok(())
}

pub fn set_overlay_visible(raw_hwnd: isize, visible: bool) -> Result<()> {
    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        let _ = ShowWindow(hwnd, cmd);
    }
    Ok(())
}

pub fn start_drag(raw_hwnd: isize) {
    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(
            Some(hwnd),
            WM_NCLBUTTONDOWN,
            WPARAM(HTCAPTION as usize),
            LPARAM(0),
        );
    }
}

pub fn start_resize(raw_hwnd: isize, edge: ResizeEdge) {
    let ht = match edge {
        ResizeEdge::Top => HTTOP,
        ResizeEdge::Bottom => HTBOTTOM,
        ResizeEdge::Left => HTLEFT,
        ResizeEdge::Right => HTRIGHT,
        ResizeEdge::TopLeft => HTTOPLEFT,
        ResizeEdge::TopRight => HTTOPRIGHT,
        ResizeEdge::BottomLeft => HTBOTTOMLEFT,
        ResizeEdge::BottomRight => HTBOTTOMRIGHT,
    };
    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(
            Some(hwnd),
            WM_NCLBUTTONDOWN,
            WPARAM(ht as usize),
            LPARAM(0),
        );
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Display a native Win32 popup context menu at the current cursor position.
/// IMPORTANT: Must be called on the UI thread OUTSIDE any GPUI `App` RefCell borrow!
pub fn show_context_menu(
    raw_hwnd: isize,
    snapshot: ContextMenuSnapshot,
) -> Option<ContextMenuAction> {
    const CMD_OPEN_AUDIO: usize = 1001;
    const CMD_OPEN_SUB: usize = 1002;
    const CMD_TOGGLE_PLAY: usize = 1003;
    const CMD_PREV_CUE: usize = 1004;
    const CMD_NEXT_CUE: usize = 1005;
    const CMD_VOL_UP: usize = 1006;
    const CMD_VOL_DOWN: usize = 1007;
    const CMD_LOCK: usize = 1009;
    const CMD_HIDE: usize = 1010;
    const CMD_QUIT: usize = 1011;

    // Offset submenu
    const CMD_OFFSET_M500: usize = 1101;
    const CMD_OFFSET_M100: usize = 1102;
    const CMD_OFFSET_P100: usize = 1103;
    const CMD_OFFSET_P500: usize = 1104;
    const CMD_OFFSET_RESET: usize = 1105;

    // Style submenu
    const CMD_FONT_UP: usize = 1201;
    const CMD_FONT_DOWN: usize = 1202;
    const CMD_FONT_RESET: usize = 1203;
    const CMD_FONT_DEFAULT: usize = 1210;
    const CMD_FONT_YAHEI: usize = 1211;
    const CMD_FONT_SIMHEI: usize = 1212;
    const CMD_FONT_KAITI: usize = 1213;
    const CMD_FONT_SEGOE: usize = 1214;
    const CMD_TOGGLE_SHADOW: usize = 1220;
    const CMD_OPACITY_0: usize = 1230;
    const CMD_OPACITY_35: usize = 1231;
    const CMD_OPACITY_60: usize = 1232;
    const CMD_OPACITY_80: usize = 1233;
    const CMD_OPACITY_95: usize = 1234;

    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return None;
        };
        let Ok(hmenu_offset) = CreatePopupMenu() else {
            let _ = DestroyMenu(hmenu);
            return None;
        };
        let Ok(hmenu_style) = CreatePopupMenu() else {
            let _ = DestroyMenu(hmenu_offset);
            let _ = DestroyMenu(hmenu);
            return None;
        };

        let add_item = |menu, id: usize, text: &str, enabled: bool, checked: bool| {
            let wide = to_wide(text);
            let mut flags = MF_STRING;
            if !enabled {
                flags |= MF_GRAYED;
            }
            if checked {
                flags |= MF_CHECKED;
            }
            let _ = AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr()));
        };
        let add_sep = |menu| {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        };
        let add_sub = |parent, sub: windows::Win32::UI::WindowsAndMessaging::HMENU, text: &str| {
            let wide = to_wide(text);
            let _ = AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(wide.as_ptr()));
        };

        // Build Offset submenu
        add_item(hmenu_offset, CMD_OFFSET_M500, "提前 500ms（-500ms）", true, false);
        add_item(hmenu_offset, CMD_OFFSET_M100, "提前 100ms（-100ms）", true, false);
        add_item(hmenu_offset, CMD_OFFSET_P100, "延迟 100ms（+100ms）", true, false);
        add_item(hmenu_offset, CMD_OFFSET_P500, "延迟 500ms（+500ms）", true, false);
        add_sep(hmenu_offset);
        add_item(
            hmenu_offset,
            CMD_OFFSET_RESET,
            "归零（0ms）",
            snapshot.subtitle_offset_ms != 0,
            false,
        );

        // Build Style submenu
        let fs = snapshot.font_size.round() as u32;
        add_item(hmenu_style, CMD_FONT_UP, &format!("字号 +2px（当前 {fs}px）"), true, false);
        add_item(hmenu_style, CMD_FONT_DOWN, "字号 -2px", true, false);
        add_item(hmenu_style, CMD_FONT_RESET, "重置字号（22px）", fs != 22, false);
        add_sep(hmenu_style);
        let cur_font = snapshot.font_family.as_str();
        add_item(hmenu_style, CMD_FONT_DEFAULT, "字体：系统默认", true, cur_font.is_empty());
        add_item(hmenu_style, CMD_FONT_YAHEI, "字体：微软雅黑 (Microsoft YaHei UI)", true, cur_font == "Microsoft YaHei UI");
        add_item(hmenu_style, CMD_FONT_SIMHEI, "字体：黑体 (SimHei)", true, cur_font == "SimHei");
        add_item(hmenu_style, CMD_FONT_KAITI, "字体：楷体 (KaiTi)", true, cur_font == "KaiTi");
        add_item(hmenu_style, CMD_FONT_SEGOE, "字体：Segoe UI", true, cur_font == "Segoe UI");
        add_sep(hmenu_style);
        add_item(hmenu_style, CMD_TOGGLE_SHADOW, "文字描边 / 阴影", true, snapshot.text_shadow);
        add_sep(hmenu_style);
        let op = (snapshot.bg_opacity * 100.0).round() as i32;
        add_item(hmenu_style, CMD_OPACITY_0, "背景透明度：0%（纯透明）", true, op <= 5);
        add_item(hmenu_style, CMD_OPACITY_35, "背景透明度：35%（轻透）", true, (20..=45).contains(&op));
        add_item(hmenu_style, CMD_OPACITY_60, "背景透明度：60%（柔和）", true, (46..=70).contains(&op));
        add_item(hmenu_style, CMD_OPACITY_80, "背景透明度：80%（默认胶囊）", true, (71..=88).contains(&op));
        add_item(hmenu_style, CMD_OPACITY_95, "背景透明度：95%（深色高对比）", true, op >= 89);

        // Build Root menu
        add_item(hmenu, CMD_OPEN_AUDIO, "打开音频（自动配对字幕）...", true, false);
        add_item(hmenu, CMD_OPEN_SUB, "打开 / 更换字幕文件...", true, false);
        add_sep(hmenu);
        add_item(
            hmenu,
            CMD_TOGGLE_PLAY,
            if snapshot.is_playing { "暂停播放" } else { "继续播放" },
            snapshot.has_audio,
            false,
        );
        add_item(hmenu, CMD_PREV_CUE, "上一句", snapshot.has_audio, false);
        add_item(hmenu, CMD_NEXT_CUE, "下一句", snapshot.has_audio, false);
        add_item(
            hmenu,
            CMD_VOL_UP,
            &format!("音量 +10%（当前 {}%）", snapshot.volume_pct),
            true,
            false,
        );
        add_item(hmenu, CMD_VOL_DOWN, "音量 -10%", true, false);
        add_sep(hmenu);
        let offset_label = if snapshot.subtitle_offset_ms >= 0 {
            format!("字幕时间偏移（+{}ms）", snapshot.subtitle_offset_ms)
        } else {
            format!("字幕时间偏移（{}ms）", snapshot.subtitle_offset_ms)
        };
        add_sub(hmenu, hmenu_offset, &offset_label);
        add_sub(hmenu, hmenu_style, "字幕样式（字号 / 字体 / 描边 / 透明度）");
        add_sep(hmenu);
        add_item(hmenu, CMD_LOCK, "锁定悬浮条（开启点击穿透）", true, false);
        add_item(hmenu, CMD_HIDE, "隐藏悬浮条", true, false);
        add_sep(hmenu);
        add_item(hmenu, CMD_QUIT, "退出 CueFloat", true, false);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);

        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        // Destroying root menu automatically destroys attached submenus
        let _ = DestroyMenu(hmenu);

        match cmd.0 as usize {
            CMD_OPEN_AUDIO => Some(ContextMenuAction::OpenAudio),
            CMD_OPEN_SUB => Some(ContextMenuAction::OpenSubtitle),
            CMD_TOGGLE_PLAY => Some(ContextMenuAction::TogglePlay),
            CMD_PREV_CUE => Some(ContextMenuAction::PrevCue),
            CMD_NEXT_CUE => Some(ContextMenuAction::NextCue),
            CMD_VOL_UP => Some(ContextMenuAction::VolumeUp),
            CMD_VOL_DOWN => Some(ContextMenuAction::VolumeDown),
            CMD_OFFSET_M500 => Some(ContextMenuAction::OffsetDelta(-500)),
            CMD_OFFSET_M100 => Some(ContextMenuAction::OffsetDelta(-100)),
            CMD_OFFSET_P100 => Some(ContextMenuAction::OffsetDelta(100)),
            CMD_OFFSET_P500 => Some(ContextMenuAction::OffsetDelta(500)),
            CMD_OFFSET_RESET => Some(ContextMenuAction::OffsetReset),
            CMD_FONT_UP => Some(ContextMenuAction::FontSizeDelta(2.0)),
            CMD_FONT_DOWN => Some(ContextMenuAction::FontSizeDelta(-2.0)),
            CMD_FONT_RESET => Some(ContextMenuAction::FontSizeReset),
            CMD_FONT_DEFAULT => Some(ContextMenuAction::SetFontFamily("")),
            CMD_FONT_YAHEI => Some(ContextMenuAction::SetFontFamily("Microsoft YaHei UI")),
            CMD_FONT_SIMHEI => Some(ContextMenuAction::SetFontFamily("SimHei")),
            CMD_FONT_KAITI => Some(ContextMenuAction::SetFontFamily("KaiTi")),
            CMD_FONT_SEGOE => Some(ContextMenuAction::SetFontFamily("Segoe UI")),
            CMD_TOGGLE_SHADOW => Some(ContextMenuAction::ToggleTextShadow),
            CMD_OPACITY_0 => Some(ContextMenuAction::SetBgOpacity(0.0)),
            CMD_OPACITY_35 => Some(ContextMenuAction::SetBgOpacity(0.35)),
            CMD_OPACITY_60 => Some(ContextMenuAction::SetBgOpacity(0.60)),
            CMD_OPACITY_80 => Some(ContextMenuAction::SetBgOpacity(0.80)),
            CMD_OPACITY_95 => Some(ContextMenuAction::SetBgOpacity(0.95)),
            CMD_LOCK => Some(ContextMenuAction::LockOverlay),
            CMD_HIDE => Some(ContextMenuAction::HideOverlay),
            CMD_QUIT => Some(ContextMenuAction::Quit),
            _ => None,
        }
    }
}

pub fn get_window_logical_bounds(raw_hwnd: isize) -> Option<(f32, f32, f32, f32)> {
    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let x = rect.left as f32 / scale;
        let y = rect.top as f32 / scale;
        let w = (rect.right - rect.left) as f32 / scale;
        let h = (rect.bottom - rect.top) as f32 / scale;
        Some((x, y, w.max(260.0), h.max(56.0)))
    }
}

fn primary_work_area_logical() -> (f32, f32, f32, f32) {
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
            return (
                r.left as f32 / scale,
                r.top as f32 / scale,
                (r.right - r.left) as f32 / scale,
                (r.bottom - r.top) as f32 / scale,
            );
        }
    }
    (0.0, 0.0, 1920.0, 1040.0)
}

/// Ensure saved overlay coordinates fall inside an active monitor; otherwise reset to
/// primary screen bottom-center safe area.
pub fn clamp_overlay_bounds(x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let w = w.max(260.0);
    let h = h.max(56.0);

    unsafe {
        let dpi = GetDpiForSystem();
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let phys_rect = RECT {
            left: (x * scale) as i32,
            top: (y * scale) as i32,
            right: ((x + w) * scale) as i32,
            bottom: ((y + h) * scale) as i32,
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
                // Keep at least 60px horizontally and 40px vertically inside work area
                let clamped_x = x.clamp(work_l - w + 60.0, work_r - 60.0);
                let clamped_y = y.clamp(work_t, (work_b - 40.0).max(work_t));
                return (clamped_x, clamped_y, w, h);
            }
        }
    }

    let (work_l, work_t, work_w, work_h) = primary_work_area_logical();
    let safe_w = w.min((work_w - 40.0).max(260.0));
    let safe_h = h.min((work_h - 40.0).max(56.0));
    let safe_x = work_l + (work_w - safe_w) * 0.5;
    let safe_y = work_t + (work_h - safe_h - 48.0).max(20.0);
    (safe_x, safe_y, safe_w, safe_h)
}

pub fn reset_overlay_position(raw_hwnd: isize) {
    let hwnd = to_hwnd(raw_hwnd);
    let (work_l, work_t, work_w, work_h) = primary_work_area_logical();
    let w = 860.0_f32.min((work_w - 40.0).max(260.0));
    let h = 92.0_f32;
    let x = work_l + (work_w - w) * 0.5;
    let y = work_t + (work_h - h - 48.0).max(20.0);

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
