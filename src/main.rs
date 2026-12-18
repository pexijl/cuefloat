mod audio;
mod config;
mod platform;
mod subtitle;
mod ui;

use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, Entity, Point, Size, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions, px,
};

use crate::platform::ContextMenuAction;
use crate::ui::overlay_window::OverlayView;
use crate::ui::state::AppState;

#[cfg(target_os = "windows")]
struct TrayHandles {
    _tray_icon: tray_icon::TrayIcon,
    id_open_audio: tray_icon::menu::MenuId,
    id_toggle_overlay: tray_icon::menu::MenuId,
    id_toggle_lock: tray_icon::menu::MenuId,
    id_reset_pos: tray_icon::menu::MenuId,
    id_quit: tray_icon::menu::MenuId,
}

#[cfg(target_os = "windows")]
fn init_system_tray() -> anyhow::Result<TrayHandles> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    let item_open = MenuItem::new("打开音频（自动配对字幕）...", true, None);
    let item_overlay = MenuItem::new("显示 / 隐藏悬浮条", true, None);
    let item_lock = MenuItem::new("锁定 / 解锁悬浮条", true, None);
    let item_reset = MenuItem::new("重置悬浮条位置", true, None);
    let item_quit = MenuItem::new("退出 CueFloat", true, None);

    let id_open_audio = item_open.id().clone();
    let id_toggle_overlay = item_overlay.id().clone();
    let id_toggle_lock = item_lock.id().clone();
    let id_reset_pos = item_reset.id().clone();
    let id_quit = item_quit.id().clone();

    let menu = Menu::new();
    menu.append(&item_open)?;
    menu.append(&item_overlay)?;
    menu.append(&item_lock)?;
    menu.append(&item_reset)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&item_quit)?;

    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16 {
        for x in 0..16 {
            let border = x == 0 || x == 15 || y == 0 || y == 15;
            if border {
                rgba.extend_from_slice(&[0x1e, 0x3a, 0x8a, 0xff]);
            } else {
                rgba.extend_from_slice(&[0x38, 0xbd, 0xf8, 0xff]);
            }
        }
    }
    let icon = Icon::from_rgba(rgba, 16, 16)?;

    let tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("CueFloat")
        .with_icon(icon)
        .build()?;

    Ok(TrayHandles {
        _tray_icon: tray_icon,
        id_open_audio,
        id_toggle_overlay,
        id_toggle_lock,
        id_reset_pos,
        id_quit,
    })
}

fn spawn_open_audio_dialog(state: Entity<AppState>, cx: &mut App) {
    cx.spawn(async move |cx| {
        let file = rfd::AsyncFileDialog::new()
            .add_filter("Audio", &["mp3", "flac", "wav", "ogg", "m4a", "aac"])
            .pick_file()
            .await;
        if let Some(handle) = file {
            let path = handle.path().to_path_buf();
            cx.update(|cx| {
                state.update(cx, |s, cx| s.load_audio(&path, cx));
            });
        }
    })
    .detach();
}

fn spawn_open_subtitle_dialog(state: Entity<AppState>, cx: &mut App) {
    cx.spawn(async move |cx| {
        let file = rfd::AsyncFileDialog::new()
            .add_filter("Subtitles", &["srt", "vtt", "lrc", "ass", "ssa"])
            .pick_file()
            .await;
        if let Some(handle) = file {
            let path = handle.path().to_path_buf();
            cx.update(|cx| {
                state.update(cx, |s, cx| s.load_subtitle(&path, cx));
            });
        }
    })
    .detach();
}

fn main() {
    let initial_cfg = config::load_config();
    let (safe_x, safe_y, safe_w, safe_h) = platform::clamp_overlay_bounds(
        initial_cfg.window_x,
        initial_cfg.window_y,
        initial_cfg.window_width,
        initial_cfg.window_height,
    );

    gpui_platform::application().run(move |cx: &mut App| {
        let app_state = cx.new(|_| AppState::from_config(initial_cfg.clone()));

        #[cfg(target_os = "windows")]
        let tray_handles = match init_system_tray() {
            Ok(handles) => Some(handles),
            Err(err) => {
                eprintln!("Failed to initialize system tray: {err:#}");
                None
            }
        };

        // Single-window architecture: Transparent Topmost Floating Subtitle Overlay
        let overlay_bounds = Bounds::new(
            Point::new(px(safe_x), px(safe_y)),
            Size::new(px(safe_w), px(safe_h)),
        );
        let overlay_state = app_state.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(overlay_bounds)),
                window_min_size: Some(Size::new(px(260.0), px(56.0))),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: true,
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |window, cx| {
                if let Some(hwnd) = platform::extract_hwnd(window) {
                    overlay_state.update(cx, |s, cx| s.set_overlay_hwnd(hwnd, cx));
                }
                cx.new(|cx| OverlayView::new(overlay_state.clone(), cx))
            },
        )
        .detach();

        // Main loop ticker: poll tray + native context menu + sync subtitles + periodic config save
        let ticker_state = app_state.clone();
        cx.spawn(async move |cx| {
            let mut ticks: u32 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                ticks = ticks.wrapping_add(1);

                // 1. Native Win32 context menu (run OUTSIDE cx.update to avoid RefCell re-entrancy)
                let pending_menu = cx.update(|cx| {
                    ticker_state.update(cx, |s, _cx| s.take_pending_context_menu())
                });
                if let Some((hwnd, snapshot)) = pending_menu {
                    if let Some(action) = platform::show_context_menu(hwnd, snapshot) {
                        let should_quit = cx.update(|cx| match action {
                            ContextMenuAction::OpenAudio => {
                                spawn_open_audio_dialog(ticker_state.clone(), cx);
                                false
                            }
                            ContextMenuAction::OpenSubtitle => {
                                spawn_open_subtitle_dialog(ticker_state.clone(), cx);
                                false
                            }
                            ContextMenuAction::TogglePlay => {
                                ticker_state.update(cx, |s, cx| s.toggle_playing(cx));
                                false
                            }
                            ContextMenuAction::PrevCue => {
                                ticker_state.update(cx, |s, cx| s.prev_cue(cx));
                                false
                            }
                            ContextMenuAction::NextCue => {
                                ticker_state.update(cx, |s, cx| s.next_cue(cx));
                                false
                            }
                            ContextMenuAction::VolumeUp => {
                                ticker_state.update(cx, |s, cx| s.adjust_volume(0.1, cx));
                                false
                            }
                            ContextMenuAction::VolumeDown => {
                                ticker_state.update(cx, |s, cx| s.adjust_volume(-0.1, cx));
                                false
                            }
                            ContextMenuAction::OffsetDelta(delta) => {
                                ticker_state.update(cx, |s, cx| s.adjust_offset_ms(delta, cx));
                                false
                            }
                            ContextMenuAction::OffsetReset => {
                                ticker_state.update(cx, |s, cx| s.set_offset_ms(0, cx));
                                false
                            }
                            ContextMenuAction::FontSizeDelta(delta) => {
                                ticker_state.update(cx, |s, cx| s.adjust_font_size(delta, cx));
                                false
                            }
                            ContextMenuAction::FontSizeReset => {
                                ticker_state.update(cx, |s, cx| s.set_font_size(22.0, cx));
                                false
                            }
                            ContextMenuAction::SetFontFamily(family) => {
                                ticker_state.update(cx, |s, cx| s.set_font_family(family, cx));
                                false
                            }
                            ContextMenuAction::ToggleTextShadow => {
                                ticker_state.update(cx, |s, cx| s.toggle_text_shadow(cx));
                                false
                            }
                            ContextMenuAction::SetBgOpacity(opacity) => {
                                ticker_state.update(cx, |s, cx| s.set_bg_opacity(opacity, cx));
                                false
                            }
                            ContextMenuAction::LockOverlay => {
                                ticker_state.update(cx, |s, cx| s.set_locked(true, cx));
                                false
                            }
                            ContextMenuAction::HideOverlay => {
                                ticker_state.update(cx, |s, cx| s.set_overlay_visible(false, cx));
                                false
                            }
                            ContextMenuAction::Quit => {
                                ticker_state.update(cx, |s, _cx| s.persist_config(true));
                                cx.quit();
                                true
                            }
                        });
                        if should_quit {
                            return;
                        }
                    }
                }

                // 2. Poll system tray events
                #[cfg(target_os = "windows")]
                if let Some(ref tray) = tray_handles {
                    while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                        if event.id == tray.id_open_audio {
                            cx.update(|cx| {
                                spawn_open_audio_dialog(ticker_state.clone(), cx);
                            });
                        } else if event.id == tray.id_toggle_overlay {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| s.toggle_overlay_visible(cx));
                            });
                        } else if event.id == tray.id_toggle_lock {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| s.toggle_locked(cx));
                            });
                        } else if event.id == tray.id_reset_pos {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| s.reset_overlay_position(cx));
                            });
                        } else if event.id == tray.id_quit {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, _cx| s.persist_config(true));
                                cx.quit();
                            });
                            return;
                        }
                    }

                    while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                        if let tray_icon::TrayIconEvent::Click {
                            button: tray_icon::MouseButton::Left,
                            button_state: tray_icon::MouseButtonState::Up,
                            ..
                        } = event
                        {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| {
                                    s.set_overlay_visible(true, cx);
                                    if s.is_locked {
                                        s.set_locked(false, cx);
                                    }
                                });
                            });
                        }
                    }
                }

                // 3. Sync playback clock & subtitle
                cx.update(|cx| {
                    ticker_state.update(cx, |s, cx| s.sync_tick(cx));
                });

                // 4. Periodic config auto-save (~every 2 seconds, only writes if dirty)
                if ticks % 60 == 0 {
                    cx.update(|cx| {
                        ticker_state.update(cx, |s, _cx| s.persist_config(false));
                    });
                }
            }
        })
        .detach();
    });
}
