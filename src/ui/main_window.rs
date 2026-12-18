use gpui::{
    Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px, rgb, rgba, white,
};

use crate::ui::state::{AppState, format_time_ms};

const PROGRESS_BAR_WIDTH: f32 = 520.0;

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
        label: impl Into<gpui::SharedString>,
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
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(bg)
            .hover(move |style| style.bg(hover_bg))
            .text_color(white())
            .text_size(px(13.0))
            .cursor_pointer()
            .on_click(move |_event, _window, cx| {
                state.update(cx, |s, cx| on_click(s, cx));
            })
            .child(label.into())
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state_ref = self.state.read(cx);
        let is_playing = state_ref.is_playing;
        let is_locked = state_ref.is_locked;
        let is_visible = state_ref.is_overlay_visible;
        let use_capsule = state_ref.use_capsule_bg;
        let audio_name = state_ref.audio_name.clone();
        let subtitle_name = state_ref.subtitle_name.clone();
        let status_msg = state_ref.status_message.clone();
        let active_sub = state_ref.active_subtitle.clone();
        let pos_ms = state_ref.position_ms;
        let dur_ms = state_ref.duration_ms;
        let vol_pct = (state_ref.volume * 100.0).round() as u32;

        let progress_ratio = if dur_ms > 0 {
            (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let filled_width = progress_ratio * PROGRESS_BAR_WIDTH;

        let open_audio_state = self.state.clone();
        let open_sub_state = self.state.clone();
        let seek_state = self.state.clone();

        div()
            .size_full()
            .bg(rgb(0x0f172a))
            .text_color(white())
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            // Header & file status
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(div().text_size(px(20.0)).child("CueFloat"))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgba(0x94a3b8ff))
                            .child(format!("音频: {audio_name}  |  字幕: {subtitle_name}")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(rgba(0x38bdf8ff))
                            .child(status_msg),
                    ),
            )
            // File pickers
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("btn-open-audio")
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x0284c7))
                            .hover(|s| s.bg(rgb(0x0369a1)))
                            .text_size(px(13.0))
                            .cursor_pointer()
                            .on_click(move |_event, _window, cx| {
                                let st = open_audio_state.clone();
                                cx.spawn(async move |cx| {
                                    let file = rfd::AsyncFileDialog::new()
                                        .add_filter(
                                            "Audio",
                                            &["mp3", "flac", "wav", "ogg", "m4a", "aac"],
                                        )
                                        .pick_file()
                                        .await;
                                    if let Some(handle) = file {
                                        let path = handle.path().to_path_buf();
                                        cx.update(|cx| {
                                            st.update(cx, |s, cx| s.load_audio(&path, cx));
                                        });
                                    }
                                })
                                .detach();
                            })
                            .child("打开音频（自动配对字幕）"),
                    )
                    .child(
                        div()
                            .id("btn-open-sub")
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(rgb(0x334155))
                            .hover(|s| s.bg(rgb(0x475569)))
                            .text_size(px(13.0))
                            .cursor_pointer()
                            .on_click(move |_event, _window, cx| {
                                let st = open_sub_state.clone();
                                cx.spawn(async move |cx| {
                                    let file = rfd::AsyncFileDialog::new()
                                        .add_filter(
                                            "Subtitles",
                                            &["srt", "vtt", "lrc", "ass", "ssa"],
                                        )
                                        .pick_file()
                                        .await;
                                    if let Some(handle) = file {
                                        let path = handle.path().to_path_buf();
                                        cx.update(|cx| {
                                            st.update(cx, |s, cx| s.load_subtitle(&path, cx));
                                        });
                                    }
                                })
                                .detach();
                            })
                            .child("打开字幕文件"),
                    ),
            )
            // Progress bar & time
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("progress-bar")
                            .w(px(PROGRESS_BAR_WIDTH))
                            .h(px(12.0))
                            .rounded(px(6.0))
                            .bg(rgb(0x1e293b))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                                if dur_ms > 0 {
                                    // MainView has 20px left padding
                                    let local_x = (f32::from(event.position.x) - 20.0)
                                        .clamp(0.0, PROGRESS_BAR_WIDTH);
                                    let ratio = local_x / PROGRESS_BAR_WIDTH;
                                    let target_ms = (ratio as f64 * dur_ms as f64) as u64;
                                    seek_state.update(cx, |s, cx| s.seek_to(target_ms, cx));
                                }
                            })
                            .child(
                                div()
                                    .h_full()
                                    .w(px(filled_width))
                                    .rounded(px(6.0))
                                    .bg(rgb(0x38bdf8)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(PROGRESS_BAR_WIDTH))
                            .flex()
                            .justify_between()
                            .text_size(px(11.0))
                            .text_color(rgba(0x94a3b8ff))
                            .child(format_time_ms(pos_ms))
                            .child(format_time_ms(dur_ms)),
                    ),
            )
            // Playback + cue navigation + volume
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(Self::action_button(
                        "btn-prev-cue",
                        "上一句",
                        false,
                        |s, cx| s.prev_cue(cx),
                        self.state.clone(),
                    ))
                    .child(Self::action_button(
                        "btn-play",
                        if is_playing { "暂停" } else { "播放" },
                        is_playing,
                        |s, cx| s.toggle_playing(cx),
                        self.state.clone(),
                    ))
                    .child(Self::action_button(
                        "btn-next-cue",
                        "下一句",
                        false,
                        |s, cx| s.next_cue(cx),
                        self.state.clone(),
                    ))
                    .child(Self::action_button(
                        "btn-vol-down",
                        "音量 -",
                        false,
                        |s, cx| s.adjust_volume(-0.1, cx),
                        self.state.clone(),
                    ))
                    .child(
                        div()
                            .px(px(8.0))
                            .text_size(px(12.0))
                            .text_color(rgba(0xcbd5e1ff))
                            .child(format!("{vol_pct}%")),
                    )
                    .child(Self::action_button(
                        "btn-vol-up",
                        "音量 +",
                        false,
                        |s, cx| s.adjust_volume(0.1, cx),
                        self.state.clone(),
                    )),
            )
            // Current subtitle preview
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(rgb(0x1e293b))
                    .min_h(px(46.0))
                    .flex()
                    .items_center()
                    .child(div().text_size(px(13.0)).child(if active_sub.is_empty() {
                        gpui::SharedString::from("（当前时间点无字幕）")
                    } else {
                        active_sub
                    })),
            )
            // Overlay controls
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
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
                            "切换纯透明背景"
                        } else {
                            "切换胶囊背景"
                        },
                        use_capsule,
                        |s, cx| s.toggle_capsule_bg(cx),
                        self.state.clone(),
                    )),
            )
    }
}
