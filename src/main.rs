mod platform;
mod ui;

use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, Point, Size, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, px,
};

use crate::ui::main_window::MainView;
use crate::ui::overlay_window::OverlayView;
use crate::ui::state::AppState;

#[cfg(target_os = "windows")]
struct TrayHandles {
    _tray_icon: tray_icon::TrayIcon,
    id_toggle_main: tray_icon::menu::MenuId,
    id_toggle_overlay: tray_icon::menu::MenuId,
    id_toggle_lock: tray_icon::menu::MenuId,
    id_quit: tray_icon::menu::MenuId,
}

#[cfg(target_os = "windows")]
fn init_system_tray() -> anyhow::Result<TrayHandles> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    let item_main = MenuItem::new("显示 / 隐藏主窗口", true, None);
    let item_overlay = MenuItem::new("显示 / 隐藏悬浮条", true, None);
    let item_lock = MenuItem::new("锁定 / 解锁悬浮条", true, None);
    let item_quit = MenuItem::new("退出 CueFloat", true, None);

    let id_toggle_main = item_main.id().clone();
    let id_toggle_overlay = item_overlay.id().clone();
    let id_toggle_lock = item_lock.id().clone();
    let id_quit = item_quit.id().clone();

    let menu = Menu::new();
    menu.append(&item_main)?;
    menu.append(&item_overlay)?;
    menu.append(&item_lock)?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&item_quit)?;

    // Generate a crisp 16x16 blue-accent rounded-feel RGBA icon in memory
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
        id_toggle_main,
        id_toggle_overlay,
        id_toggle_lock,
        id_quit,
    })
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let app_state = cx.new(|_| AppState::new());

        #[cfg(target_os = "windows")]
        let tray_handles = match init_system_tray() {
            Ok(handles) => Some(handles),
            Err(err) => {
                eprintln!("Failed to initialize system tray: {err:#}");
                None
            }
        };

        // 1. Open Main Control Window (hide to tray on close)
        let main_bounds = Bounds::centered(None, Size::new(px(560.0), px(300.0)), cx);
        let main_state = app_state.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(main_bounds)),
                ..Default::default()
            },
            move |window, cx| {
                if let Some(hwnd) = platform::extract_hwnd(window) {
                    main_state.update(cx, |s, cx| s.set_main_hwnd(hwnd, cx));
                }

                let close_state = main_state.clone();
                window.on_window_should_close(cx, move |_window, cx| {
                    close_state.update(cx, |s, cx| s.set_main_visible(false, cx));
                    false
                });

                cx.new(|cx| MainView::new(main_state.clone(), cx))
            },
        )
        .detach();

        // 2. Open Transparent Topmost Floating Subtitle Overlay
        let overlay_bounds = Bounds::new(
            Point::new(px(260.0), px(680.0)),
            Size::new(px(860.0), px(96.0)),
        );
        let overlay_state = app_state.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(overlay_bounds)),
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

        // 3. Background ticker: poll system tray every 50ms + advance mock subtitle every 2.5s
        let ticker_state = app_state.clone();
        cx.spawn(async move |cx| {
            let mut ticks: u32 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                ticks = ticks.wrapping_add(1);

                #[cfg(target_os = "windows")]
                if let Some(ref tray) = tray_handles {
                    while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                        if event.id == tray.id_toggle_main {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| s.toggle_main_visible(cx));
                            });
                        } else if event.id == tray.id_toggle_overlay {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| s.toggle_overlay_visible(cx));
                            });
                        } else if event.id == tray.id_toggle_lock {
                            cx.update(|cx| {
                                ticker_state.update(cx, |s, cx| s.toggle_locked(cx));
                            });
                        } else if event.id == tray.id_quit {
                            cx.update(|cx| cx.quit());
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
                                ticker_state.update(cx, |s, cx| s.set_main_visible(true, cx));
                            });
                        }
                    }
                }

                if ticks % 50 == 0 {
                    cx.update(|cx| {
                        ticker_state.update(cx, |s, cx| s.advance_cue(cx));
                    });
                }
            }
        })
        .detach();

        cx.activate(true);
    });
}
