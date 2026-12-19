use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, HMENU, MF_CHECKED, MF_GRAYED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::PCWSTR;

use super::to_hwnd;
use crate::config::DEFAULT_FONT_SIZE;
use crate::platform::{ContextMenuAction, ContextMenuSnapshot, WindowHandle};

const CMD_OPEN_AUDIO: usize = 1001;
const CMD_OPEN_SUB: usize = 1002;
const CMD_TOGGLE_PLAY: usize = 1003;
const CMD_PREV_CUE: usize = 1004;
const CMD_NEXT_CUE: usize = 1005;
const CMD_VOL_UP: usize = 1006;
const CMD_VOL_DOWN: usize = 1007;
const CMD_TOGGLE_LOOP: usize = 1008;
const CMD_LOCK: usize = 1009;
const CMD_HIDE: usize = 1010;
const CMD_QUIT: usize = 1011;

const CMD_OFFSET_M500: usize = 1101;
const CMD_OFFSET_M100: usize = 1102;
const CMD_OFFSET_P100: usize = 1103;
const CMD_OFFSET_P500: usize = 1104;
const CMD_OFFSET_RESET: usize = 1105;

const CMD_FONT_UP: usize = 1201;
const CMD_FONT_DOWN: usize = 1202;
const CMD_FONT_RESET: usize = 1203;
const CMD_TOGGLE_SHADOW: usize = 1220;

const FONT_PRESETS: &[(usize, &str, &str)] = &[
    (1210, "字体：系统默认", ""),
    (1211, "字体：微软雅黑 (Microsoft YaHei UI)", "Microsoft YaHei UI"),
    (1212, "字体：黑体 (SimHei)", "SimHei"),
    (1213, "字体：楷体 (KaiTi)", "KaiTi"),
    (1214, "字体：Segoe UI", "Segoe UI"),
];

const OPACITY_PRESETS: &[(usize, &str, f32, i32, i32)] = &[
    (1230, "背景透明度：0%（纯透明）", 0.0, 0, 5),
    (1231, "背景透明度：35%（轻透）", 0.35, 20, 45),
    (1232, "背景透明度：60%（柔和）", 0.60, 46, 70),
    (1233, "背景透明度：80%（默认胶囊）", 0.80, 71, 88),
    (1234, "背景透明度：95%（深色高对比）", 0.95, 89, 100),
];

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn add_item(menu: HMENU, id: usize, text: &str, enabled: bool, checked: bool) {
    let wide = to_wide(text);
    let mut flags = MF_STRING;
    if !enabled {
        flags |= MF_GRAYED;
    }
    if checked {
        flags |= MF_CHECKED;
    }
    let _ = unsafe { AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr())) };
}

unsafe fn add_sep(menu: HMENU) {
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
}

unsafe fn add_sub(parent: HMENU, sub: HMENU, text: &str) {
    let wide = to_wide(text);
    let _ = unsafe { AppendMenuW(parent, MF_POPUP, sub.0 as usize, PCWSTR(wide.as_ptr())) };
}

/// Display a native Win32 popup context menu at the current cursor position.
/// IMPORTANT: Must be called on the UI thread OUTSIDE any GPUI `App` RefCell borrow!
pub fn show_context_menu(
    handle: WindowHandle,
    snapshot: ContextMenuSnapshot,
) -> Option<ContextMenuAction> {
    let hwnd = to_hwnd(handle);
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

        // Offset submenu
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

        // Style submenu
        let fs = snapshot.font_size.round() as u32;
        let default_fs = DEFAULT_FONT_SIZE.round() as u32;
        add_item(hmenu_style, CMD_FONT_UP, &format!("字号 +2px（当前 {fs}px）"), true, false);
        add_item(hmenu_style, CMD_FONT_DOWN, "字号 -2px", true, false);
        add_item(
            hmenu_style,
            CMD_FONT_RESET,
            &format!("重置字号（{default_fs}px）"),
            fs != default_fs,
            false,
        );
        add_sep(hmenu_style);
        let cur_font = snapshot.font_family.as_str();
        for &(id, label, family) in FONT_PRESETS {
            add_item(hmenu_style, id, label, true, cur_font == family);
        }
        add_sep(hmenu_style);
        add_item(hmenu_style, CMD_TOGGLE_SHADOW, "文字描边 / 阴影", true, snapshot.text_shadow);
        add_sep(hmenu_style);
        let op = (snapshot.bg_opacity * 100.0).round() as i32;
        for &(id, label, _, lo, hi) in OPACITY_PRESETS {
            add_item(hmenu_style, id, label, true, (lo..=hi).contains(&op));
        }

        // Root menu
        add_item(hmenu, CMD_OPEN_AUDIO, "打开音频（自动配对字幕）...", true, false);
        add_item(hmenu, CMD_OPEN_SUB, "打开 / 更换字幕文件...", true, false);
        add_sep(hmenu);
        add_item(
            hmenu,
            CMD_TOGGLE_PLAY,
            if snapshot.is_playing {
                "暂停播放"
            } else if snapshot.is_ended {
                "重新播放"
            } else {
                "继续播放"
            },
            snapshot.has_audio,
            false,
        );
        add_item(
            hmenu,
            CMD_TOGGLE_LOOP,
            "单曲循环",
            true,
            snapshot.loop_playback,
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
        let _ = DestroyMenu(hmenu);

        let cmd_id = cmd.0 as usize;
        if let Some(&(_, _, family)) = FONT_PRESETS.iter().find(|&&(id, _, _)| id == cmd_id) {
            return Some(ContextMenuAction::SetFontFamily(family));
        }
        if let Some(&(_, _, opacity, _, _)) =
            OPACITY_PRESETS.iter().find(|&&(id, _, _, _, _)| id == cmd_id)
        {
            return Some(ContextMenuAction::SetBgOpacity(opacity));
        }

        match cmd_id {
            CMD_OPEN_AUDIO => Some(ContextMenuAction::OpenAudio),
            CMD_OPEN_SUB => Some(ContextMenuAction::OpenSubtitle),
            CMD_TOGGLE_PLAY => Some(ContextMenuAction::TogglePlay),
            CMD_TOGGLE_LOOP => Some(ContextMenuAction::ToggleLoop),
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
            CMD_TOGGLE_SHADOW => Some(ContextMenuAction::ToggleTextShadow),
            CMD_LOCK => Some(ContextMenuAction::LockOverlay),
            CMD_HIDE => Some(ContextMenuAction::HideOverlay),
            CMD_QUIT => Some(ContextMenuAction::Quit),
            _ => None,
        }
    }
}
