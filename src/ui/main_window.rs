use gpui::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, div, px, rgb, rgba, white,
};

use crate::ui::state::AppState;

pub struct MainView {
    state: Entity<AppState>,
}

impl MainView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        Self { state }
    }

    fn action_button(
        id: &'static str,
        label: &'static str,
        active: bool,
        on_click: impl Fn(&mut AppState, &mut Context<AppState>) + 'static,
        state: Entity<AppState>,
    ) -> impl IntoElement {
        let bg = if active {
            rgb(0x2563eb)
        } else {
            rgb(0x334155)
        };
        let hover_bg = if active {
            rgb(0x1d4ed8)
        } else {
            rgb(0x475569)
        };

        div()
            .id(id)
            .px(px(14.0))
            .py(px(10.0))
            .rounded(px(8.0))
            .bg(bg)
            .hover(move |style| style.bg(hover_bg))
            .text_color(white())
            .text_size(px(13.0))
            .cursor_pointer()
            .on_click(move |_event, _window, cx| {
                state.update(cx, |s, cx| on_click(s, cx));
            })
            .child(label)
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state_ref = self.state.read(cx);
        let is_playing = state_ref.is_playing;
        let is_locked = state_ref.is_locked;
        let is_visible = state_ref.is_overlay_visible;
        let use_capsule = state_ref.use_capsule_bg;
        let subtitle = state_ref.current_subtitle();
        let hwnd_ready = state_ref.overlay_hwnd.is_some();

        div()
            .size_full()
            .bg(rgb(0x0f172a))
            .text_color(white())
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().text_size(px(20.0)).child("CueFloat · 最小骨架验证面板"))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgba(0x94a3b8ff))
                            .child(if hwnd_ready {
                                "Win32 HWND 已挂载（置顶 / 无任务栏 / 无焦点）"
                            } else {
                                "等待悬浮窗 HWND 初始化..."
                            }),
                    ),
            )
            .child(
                div()
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .bg(rgb(0x1e293b))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgba(0x94a3b8ff))
                            .child("当前模拟字幕预览"),
                    )
                    .child(div().text_size(px(14.0)).child(subtitle)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .child(Self::action_button(
                        "btn-play",
                        if is_playing {
                            "暂停模拟字幕"
                        } else {
                            "继续模拟字幕"
                        },
                        is_playing,
                        |s, cx| s.toggle_playing(cx),
                        self.state.clone(),
                    ))
                    .child(Self::action_button(
                        "btn-lock",
                        if is_locked {
                            "解锁悬浮条（当前穿透）"
                        } else {
                            "锁定悬浮条（开启穿透）"
                        },
                        is_locked,
                        |s, cx| s.toggle_locked(cx),
                        self.state.clone(),
                    ))
                    .child(Self::action_button(
                        "btn-visible",
                        if is_visible {
                            "隐藏悬浮条"
                        } else {
                            "显示悬浮条"
                        },
                        is_visible,
                        |s, cx| s.toggle_overlay_visible(cx),
                        self.state.clone(),
                    ))
                    .child(Self::action_button(
                        "btn-bg",
                        if use_capsule {
                            "切换为纯透明背景"
                        } else {
                            "切换为半透明胶囊背景"
                        },
                        use_capsule,
                        |s, cx| s.toggle_capsule_bg(cx),
                        self.state.clone(),
                    )),
            )
    }
}
