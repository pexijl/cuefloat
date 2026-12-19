use std::time::Duration;

use gpui::{
    Context, CursorStyle, Entity, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, relative, rgba, transparent_black, white,
};

use crate::config::MAX_FONT_SIZE;
use crate::platform::{self, ResizeEdge, WindowHandle};
use crate::ui::state::AppState;

// Left offset (10) + play button (16) + gap (8) = 34px left, 10px right
const BAR_LEFT_OFFSET: f32 = 34.0;
const BAR_RIGHT_OFFSET: f32 = 10.0;

pub struct OverlayView {
    state: Entity<AppState>,
    is_hovered: bool,
    is_seeking: bool,
    hover_watch_active: bool,
}

impl OverlayView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self {
            state,
            is_hovered: false,
            is_seeking: false,
            hover_watch_active: false,
        }
    }

    fn ensure_hover_watch(&mut self, cx: &mut Context<Self>) {
        if self.hover_watch_active {
            return;
        }
        self.hover_watch_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let keep_watching = this
                    .update(cx, |this, cx| {
                        if !this.is_hovered {
                            this.hover_watch_active = false;
                            return false;
                        }
                        if this.is_seeking {
                            return true;
                        }
                        if let Some(hwnd) = this.state.read(cx).overlay.hwnd {
                            if !platform::is_cursor_inside_window(hwnd) {
                                this.is_hovered = false;
                                this.hover_watch_active = false;
                                cx.notify();
                                return false;
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_watching {
                    break;
                }
            }
        })
        .detach();
    }

    fn seek_bar_width(viewport_w: f32) -> f32 {
        (viewport_w - BAR_LEFT_OFFSET - BAR_RIGHT_OFFSET).max(40.0)
    }

    fn seek_from_x(&self, x: f32, viewport_w: f32, dur_ms: u64, cx: &mut Context<Self>) {
        if dur_ms == 0 {
            return;
        }
        let bar_width = Self::seek_bar_width(viewport_w);
        let local_x = (x - BAR_LEFT_OFFSET).clamp(0.0, bar_width);
        let ratio = local_x / bar_width;
        let target_ms = (ratio as f64 * dur_ms as f64) as u64;
        self.state.update(cx, |s, cx| s.seek_to(target_ms, cx));
    }

    fn compute_fit_font_size(text: &str, max_size: f32, avail_w: f32, avail_h: f32) -> f32 {
        const MIN_SIZE: f32 = 13.0;
        const LINE_HEIGHT_RATIO: f32 = 1.32;
        let max_size = max_size.clamp(MIN_SIZE, MAX_FONT_SIZE);

        if text.trim().is_empty() {
            return max_size;
        }

        let para_units: Vec<f32> = text
            .lines()
            .map(|line| {
                let units: f32 = line
                    .chars()
                    .map(|c| if c.is_ascii() { 0.56 } else { 1.0 })
                    .sum();
                units.max(1.0)
            })
            .collect();

        let mut size = max_size;
        while size > MIN_SIZE {
            let total_lines: f32 = para_units
                .iter()
                .map(|&units| ((units * size) / avail_w).ceil().max(1.0))
                .sum();
            if total_lines * (size * LINE_HEIGHT_RATIO) <= avail_h {
                return size;
            }
            size -= 1.0;
        }
        MIN_SIZE
    }

    fn resize_handle(
        id: &'static str,
        cursor: CursorStyle,
        edge: ResizeEdge,
        hwnd: Option<WindowHandle>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .absolute()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_event, _window, cx| {
                cx.stop_propagation();
                if let Some(h) = hwnd {
                    platform::start_resize(h, edge);
                }
            })
    }

    fn side_nav_button(
        id: &'static str,
        label: &'static str,
        is_left: bool,
        state: Entity<AppState>,
        is_prev: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let outer = div()
            .id(id)
            .absolute()
            .top_0()
            .bottom_0()
            .flex()
            .items_center();
        let outer = if is_left {
            outer.left(px(10.0))
        } else {
            outer.right(px(10.0))
        };
        outer.child(
            div()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(8.0))
                .bg(rgba(0xffffff14))
                .hover(|s| s.bg(rgba(0xffffff33)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(18.0))
                .text_color(rgba(0xf8fafcee))
                .on_mouse_down(MouseButton::Left, move |_event, _window, cx| {
                    cx.stop_propagation();
                    state.update(cx, |s, cx| {
                        if is_prev {
                            s.prev_cue(cx);
                        } else {
                            s.next_cue(cx);
                        }
                    });
                })
                .child(label),
        )
    }
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let is_locked = state.overlay.is_locked;
        let is_playing = state.is_playing;
        let is_ended = state.is_ended;
        let bg_opacity = state.style.bg_opacity;
        let target_font_size = state.style.font_size;
        let font_family = state.style.font_family.clone();
        let text_shadow = state.style.text_shadow;
        let has_audio = state.has_audio;
        let active_sub = state.active_subtitle.clone();
        let has_text = !active_sub.is_empty();
        let pos_ms = state.position_ms;
        let dur_ms = state.duration_ms;
        let hwnd = state.overlay.hwnd;

        // When locked and no subtitle at current timestamp, render completely invisible
        if is_locked && !has_text {
            return div().id("overlay-root").size_full().bg(transparent_black());
        }

        let display_text = if !is_locked && is_ended {
            SharedString::from("播放已结束 · 点击 ↻ 重新播放")
        } else if has_text {
            active_sub
        } else if !has_audio {
            SharedString::from("CueFloat · 右键选择音频开始播放")
        } else {
            SharedString::from(" ")
        };

        let effective_opacity = if bg_opacity > 0.01 {
            bg_opacity
        } else if !is_locked && self.is_hovered {
            0.35
        } else {
            0.0
        };
        let alpha_byte = (effective_opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        let capsule_bg = rgba(0x0f172a00 | alpha_byte);

        let border_color = if !is_locked && self.is_hovered {
            rgba(0x38bdf899)
        } else if !is_locked && bg_opacity > 0.01 {
            rgba(0xffffff26)
        } else {
            rgba(0x00000000)
        };

        let progress_ratio = if dur_ms > 0 {
            (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let viewport_size = window.viewport_size();
        let viewport_w = f32::from(viewport_size.width).max(160.0);
        let viewport_h = f32::from(viewport_size.height).max(48.0);
        // Safe text area accounting for capsule padding + left/right side nav buttons + bottom bar
        let text_avail_w = (viewport_w - 116.0).max(100.0);
        let text_avail_h = (viewport_h - 32.0).max(20.0);
        let font_size = Self::compute_fit_font_size(
            display_text.as_ref(),
            target_font_size,
            text_avail_w,
            text_avail_h,
        );
        let bar_width = Self::seek_bar_width(viewport_w);
        let filled_width = progress_ratio * bar_width;

        let show_seek_bar =
            !is_locked && (self.is_hovered || self.is_seeking) && has_audio && dur_ms > 0;
        let show_side_nav = !is_locked && self.is_hovered && has_audio;
        let menu_state = self.state.clone();
        let play_state = self.state.clone();
        let prev_state = self.state.clone();
        let next_state = self.state.clone();

        div()
            .id("overlay-root")
            .relative()
            .size_full()
            .bg(transparent_black())
            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                if *hovered {
                    this.ensure_hover_watch(cx);
                }
                if this.is_hovered != *hovered {
                    this.is_hovered = *hovered;
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if !this.is_hovered {
                    this.is_hovered = true;
                    this.ensure_hover_watch(cx);
                    cx.notify();
                }
                if this.is_seeking {
                    if event.pressed_button == Some(MouseButton::Left) {
                        let vw = f32::from(window.viewport_size().width).max(160.0);
                        let dur = this.state.read(cx).duration_ms;
                        this.seek_from_x(f32::from(event.position.x), vw, dur, cx);
                    } else {
                        this.is_seeking = false;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    if this.is_seeking {
                        this.is_seeking = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    if this.is_seeking {
                        this.is_seeking = false;
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .id("overlay-capsule")
                    .relative()
                    .size_full()
                    .px(px(20.0))
                    .py(px(10.0))
                    .rounded(px(14.0))
                    .bg(capsule_bg)
                    .border_1()
                    .border_color(border_color)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .when(!is_locked, |el| {
                        el.on_mouse_down(MouseButton::Left, move |_event, window, _cx| {
                            if let Some(h) = hwnd {
                                platform::start_drag(h);
                            } else {
                                window.start_window_move();
                            }
                        })
                        .on_mouse_down(
                            MouseButton::Right,
                            move |_event, _window, cx| {
                                menu_state.update(cx, |s, _cx| s.request_context_menu());
                            },
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .px(px(32.0))
                            .overflow_hidden()
                            .text_center()
                            .line_height(relative(1.3))
                            .text_size(px(font_size))
                            .when(!font_family.is_empty(), |el| {
                                el.font_family(font_family.clone())
                            })
                            .when(text_shadow, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top(px(1.5))
                                        .left(px(33.5))
                                        .right(px(30.5))
                                        .text_color(rgba(0x000000d8))
                                        .child(display_text.clone()),
                                )
                            })
                            .child(div().relative().text_color(white()).child(display_text)),
                    )
                    // Left/Right symmetric hover icon buttons for Prev / Next cue (no layout shift)
                    .when(show_side_nav, |el| {
                        el.child(Self::side_nav_button(
                            "overlay-prev-cue",
                            "‹",
                            true,
                            prev_state,
                            true,
                        ))
                        .child(Self::side_nav_button(
                            "overlay-next-cue",
                            "›",
                            false,
                            next_state,
                            false,
                        ))
                    })
                    // Bottom hover bar: micro Play/Pause icon + ultra-thin clickable progress bar
                    .when(show_seek_bar, |el| {
                        let fill_color = if is_playing {
                            rgba(0x38bdf8ff)
                        } else {
                            rgba(0x94a3b8cc)
                        };
                        el.child(
                            div()
                                .id("overlay-bottom-bar")
                                .absolute()
                                .bottom(px(2.0))
                                .left(px(10.0))
                                .right(px(10.0))
                                .h(px(16.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .id("overlay-play-toggle")
                                        .w(px(16.0))
                                        .h(px(16.0))
                                        .rounded(px(4.0))
                                        .hover(|s| s.bg(rgba(0xffffff26)))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_size(px(11.0))
                                        .text_color(rgba(0xf8fafcee))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            move |_event, _window, cx| {
                                                cx.stop_propagation();
                                                play_state
                                                    .update(cx, |s, cx| s.toggle_playing(cx));
                                            },
                                        )
                                        .child(if is_playing {
                                            "⏸"
                                        } else if is_ended {
                                            "↻"
                                        } else {
                                            "▶"
                                        }),
                                )
                                .child(
                                    div()
                                        .id("overlay-seek-hit")
                                        .flex_1()
                                        .h(px(14.0))
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                                                cx.stop_propagation();
                                                this.is_seeking = true;
                                                let vw = f32::from(window.viewport_size().width)
                                                    .max(160.0);
                                                let dur = this.state.read(cx).duration_ms;
                                                this.seek_from_x(
                                                    f32::from(event.position.x),
                                                    vw,
                                                    dur,
                                                    cx,
                                                );
                                            }),
                                        )
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(px(3.0))
                                                .rounded(px(2.0))
                                                .bg(rgba(0xffffff33))
                                                .child(
                                                    div()
                                                        .h_full()
                                                        .w(px(filled_width))
                                                        .rounded(px(2.0))
                                                        .bg(fill_color),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .top(px(-2.5))
                                                        .left(px((filled_width - 4.0).max(0.0)))
                                                        .w(px(8.0))
                                                        .h(px(8.0))
                                                        .rounded(px(4.0))
                                                        .bg(white()),
                                                ),
                                        ),
                                ),
                        )
                    }),
            )
            // 8-direction resize handles flush with the visible capsule edge (unlocked only)
            .when(!is_locked, |el| {
                el.child(
                    Self::resize_handle(
                        "resize-top",
                        CursorStyle::ResizeUpDown,
                        ResizeEdge::Top,
                        hwnd,
                    )
                    .top_0()
                    .left(px(12.0))
                    .right(px(12.0))
                    .h(px(6.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-bottom",
                        CursorStyle::ResizeUpDown,
                        ResizeEdge::Bottom,
                        hwnd,
                    )
                    .bottom_0()
                    .left(px(12.0))
                    .right(px(12.0))
                    .h(px(6.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-left",
                        CursorStyle::ResizeLeftRight,
                        ResizeEdge::Left,
                        hwnd,
                    )
                    .left_0()
                    .top(px(12.0))
                    .bottom(px(12.0))
                    .w(px(6.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-right",
                        CursorStyle::ResizeLeftRight,
                        ResizeEdge::Right,
                        hwnd,
                    )
                    .right_0()
                    .top(px(12.0))
                    .bottom(px(12.0))
                    .w(px(6.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-tl",
                        CursorStyle::ResizeUpLeftDownRight,
                        ResizeEdge::TopLeft,
                        hwnd,
                    )
                    .top_0()
                    .left_0()
                    .w(px(12.0))
                    .h(px(12.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-tr",
                        CursorStyle::ResizeUpRightDownLeft,
                        ResizeEdge::TopRight,
                        hwnd,
                    )
                    .top_0()
                    .right_0()
                    .w(px(12.0))
                    .h(px(12.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-bl",
                        CursorStyle::ResizeUpRightDownLeft,
                        ResizeEdge::BottomLeft,
                        hwnd,
                    )
                    .bottom_0()
                    .left_0()
                    .w(px(12.0))
                    .h(px(12.0)),
                )
                .child(
                    Self::resize_handle(
                        "resize-br",
                        CursorStyle::ResizeUpLeftDownRight,
                        ResizeEdge::BottomRight,
                        hwnd,
                    )
                    .bottom_0()
                    .right_0()
                    .w(px(12.0))
                    .h(px(12.0)),
                )
            })
    }
}
