use gpui::{
    Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    SharedString, Styled, Window, div, prelude::FluentBuilder, px, rgba, transparent_black, white,
};

use crate::ui::state::AppState;

pub struct OverlayView {
    state: Entity<AppState>,
}

impl OverlayView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self { state }
    }
}

impl Render for OverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let is_locked = state.is_locked;
        let use_capsule_bg = state.use_capsule_bg;
        let active_sub = state.active_subtitle.clone();
        let has_text = !active_sub.is_empty();

        // When locked and no subtitle at current timestamp, render completely invisible
        if is_locked && !has_text {
            return div().size_full().bg(transparent_black());
        }

        let display_text = if has_text {
            active_sub
        } else {
            SharedString::from("CueFloat · 等待字幕（解锁态按住拖拽）")
        };

        let capsule_bg = if use_capsule_bg {
            rgba(0x0f172acc)
        } else {
            rgba(0x00000000)
        };

        let border_color = if !is_locked && use_capsule_bg {
            rgba(0xffffff33)
        } else if !is_locked {
            rgba(0x38bdf866)
        } else {
            rgba(0x00000000)
        };

        let hwnd = state.overlay_hwnd;

        div()
            .size_full()
            .bg(transparent_black())
            .flex()
            .items_center()
            .justify_center()
            .p(px(8.0))
            .child(
                div()
                    .id("overlay-drag-area")
                    .w_full()
                    .px(px(22.0))
                    .py(px(12.0))
                    .rounded(px(14.0))
                    .bg(capsule_bg)
                    .border_1()
                    .border_color(border_color)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .when(!is_locked, |el| {
                        el.on_mouse_down(MouseButton::Left, move |_event, window, _cx| {
                            if let Some(hwnd) = hwnd {
                                crate::platform::start_drag(hwnd);
                            } else {
                                window.start_window_move();
                            }
                        })
                    })
                    .child(
                        div()
                            .text_size(px(22.0))
                            .text_color(white())
                            .child(display_text),
                    )
                    .when(!is_locked && has_text, |el| {
                        el.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(rgba(0x94a3b8dd))
                                .child("解锁态 · 按住拖拽定位"),
                        )
                    }),
            )
    }
}
