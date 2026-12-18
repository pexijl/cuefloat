use anyhow::Result;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRENDERINGPOLICY, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GWL_EXSTYLE, GetCursorPos, GetWindowLongPtrW,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT,
    HTTOPRIGHT, HWND_TOPMOST, MF_GRAYED, MF_SEPARATOR, MF_STRING, PostMessageW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_NCLBUTTONDOWN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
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
    const CMD_TOGGLE_BG: usize = 1008;
    const CMD_LOCK: usize = 1009;
    const CMD_HIDE: usize = 1010;
    const CMD_QUIT: usize = 1011;

    let hwnd = to_hwnd(raw_hwnd);
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return None;
        };

        let add_item = |id: usize, text: &str, enabled: bool| {
            let wide = to_wide(text);
            let flags = if enabled {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            let _ = AppendMenuW(hmenu, flags, id, PCWSTR(wide.as_ptr()));
        };
        let add_sep = || {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        };

        add_item(CMD_OPEN_AUDIO, "打开音频（自动配对字幕）...", true);
        add_item(CMD_OPEN_SUB, "打开 / 更换字幕文件...", true);
        add_sep();
        add_item(
            CMD_TOGGLE_PLAY,
            if snapshot.is_playing {
                "暂停播放"
            } else {
                "继续播放"
            },
            snapshot.has_audio,
        );
        add_item(CMD_PREV_CUE, "上一句", snapshot.has_audio);
        add_item(CMD_NEXT_CUE, "下一句", snapshot.has_audio);
        add_item(
            CMD_VOL_UP,
            &format!("音量 +10%（当前 {}%）", snapshot.volume_pct),
            true,
        );
        add_item(CMD_VOL_DOWN, "音量 -10%", true);
        add_sep();
        add_item(
            CMD_TOGGLE_BG,
            if snapshot.use_capsule_bg {
                "切换为纯透明背景"
            } else {
                "切换为半透明胶囊背景"
            },
            true,
        );
        add_item(CMD_LOCK, "锁定悬浮条（开启点击穿透）", true);
        add_item(CMD_HIDE, "隐藏悬浮条", true);
        add_sep();
        add_item(CMD_QUIT, "退出 CueFloat", true);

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
        let _ = DestroyMenu(hmenu);

        match cmd.0 as usize {
            CMD_OPEN_AUDIO => Some(ContextMenuAction::OpenAudio),
            CMD_OPEN_SUB => Some(ContextMenuAction::OpenSubtitle),
            CMD_TOGGLE_PLAY => Some(ContextMenuAction::TogglePlay),
            CMD_PREV_CUE => Some(ContextMenuAction::PrevCue),
            CMD_NEXT_CUE => Some(ContextMenuAction::NextCue),
            CMD_VOL_UP => Some(ContextMenuAction::VolumeUp),
            CMD_VOL_DOWN => Some(ContextMenuAction::VolumeDown),
            CMD_TOGGLE_BG => Some(ContextMenuAction::ToggleCapsuleBg),
            CMD_LOCK => Some(ContextMenuAction::LockOverlay),
            CMD_HIDE => Some(ContextMenuAction::HideOverlay),
            CMD_QUIT => Some(ContextMenuAction::Quit),
            _ => None,
        }
    }
}
