//! Figma 3.0 启动界面（对接真实 ServerManager / RpcManager / AppSettings / Preset）

use crate::config::settings::AppSettings;
use crate::engine::rpc::RpcManager;
use crate::engine::server::{ServerManager, ServerState};
use crate::i18n::{self, Language};
use crate::icons::{
    paint_chevron, paint_llama_logo, paint_official_wordmark, paint_play_triangle, ChevronDir,
    IconCache,
};
use crate::motion::{anim_spring, lerp, lerp_color};
use crate::theme::{paint_vertical_gradient, AccentTheme, Palette, DESIGN_H, DESIGN_W};
use crate::ui::shell_state::{
    current_model_short_label, preset_display_color, preset_model_short_label, truncate_chars,
    LaunchPhase, NavPage, UiShellState, CTX_PRESET_LABELS_EN, CTX_PRESET_LABELS_ZH,
};
use crate::ui::widgets::{figma_launch_toggle, paint_window_controls};
use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};

pub fn draw_launch_screen(
    ui: &mut Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    server_manager: &mut ServerManager,
    rpc_manager: &mut RpcManager,
    lang: &mut Language,
    pal: &Palette,
    icons: &mut IconCache,
    open_webui: &mut impl FnMut(&str, u16),
) {
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();
    let now = ctx.input(|i| i.time);
    let t = now as f32;

    // 真实状态机映射到启动页阶段：
    // Starting / (Running 但尚未 listening) -> Starting 波动圆点；
    // Running && is_listening() -> Running 计时与 WebUI；
    // Idle / Error -> Idle 操作台（带错误提示条）。
    let server_state = server_manager.state();
    let listening = server_manager.is_listening();
    let phase = match &server_state {
        ServerState::Starting => {
            shell.running_since = None;
            LaunchPhase::Starting
        }
        ServerState::Running if listening => {
            if shell.running_since.is_none() {
                shell.running_since = Some(now);
            }
            LaunchPhase::Running
        }
        ServerState::Running => LaunchPhase::Starting,
        ServerState::Stopping => LaunchPhase::Starting,
        ServerState::Idle | ServerState::Error(_) => {
            shell.running_since = None;
            LaunchPhase::Idle
        }
    };

    let interval_ms = match phase {
        LaunchPhase::Starting => 16,
        LaunchPhase::Idle | LaunchPhase::Running => 25,
    };
    ctx.request_repaint_after(std::time::Duration::from_millis(interval_ms));

    let sx = full.width() / DESIGN_W;
    let sy = (full.height() / DESIGN_H).clamp(0.85, 1.50);
    let pt = |x: f32, y: f32| Pos2::new(full.left() + x * sx, full.top() + y * sy);
    let cx = full.center().x;
    let is_full = ctx.input(|i| {
        i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
    });
    let win_r = CornerRadius::same(if is_full { 0 } else { 16 });

    // 1. 潮汐呼吸渐变背景（适配当前强调色）
    let period = match phase {
        LaunchPhase::Idle => 4.8,
        LaunchPhase::Starting => 2.2,
        LaunchPhase::Running => 3.6,
    };
    let raw_wave = 0.5 + 0.5 * (t * std::f32::consts::TAU / period).sin();
    let tide = raw_wave * raw_wave * (3.0 - 2.0 * raw_wave);
    let phase_boost = match phase {
        LaunchPhase::Idle => 0.35 + tide * 0.45,
        LaunchPhase::Starting => 0.65 + tide * 0.35,
        LaunchPhase::Running => 0.45 + tide * 0.40,
    };
    let base_bottom = if pal.dark {
        Color32::from_rgb(0x1C, 0x1C, 0x1E)
    } else {
        Color32::from_rgb(0xF6, 0xF6, 0xF8)
    };
    let top_color = lerp_color(pal.glow_top, pal.glow_peak, phase_boost);
    let mid_stop = lerp(0.50, 0.66, tide);
    let mid_color = lerp_color(top_color, base_bottom, 0.72);

    paint_vertical_gradient(
        ui.painter(),
        full,
        &[
            (0.0, top_color),
            (mid_stop * 0.48, lerp_color(top_color, base_bottom, 0.36)),
            (mid_stop, mid_color),
            (0.84, base_bottom),
            (1.0, base_bottom),
        ],
    );

    // 随当前浅色/深色主题同步前景调色
    let launch_pal = *pal;

    if !is_full {
        ui.painter().rect_stroke(
            full.shrink(0.5),
            win_r,
            Stroke::new(
                1.0,
                if pal.dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 22)
                },
            ),
            egui::StrokeKind::Inside,
        );
    }

    // 2. 右上角窗口控制按钮
    paint_window_controls(ui, full, &launch_pal, "launch");

    // 3. 顶部 “^ 继续设置” -> 下拉切换至工作台 Server 页
    let setup_rect = Rect::from_center_size(pt(650.5, 48.0), Vec2::new(160.0, 56.0));
    let setup_resp = ui.interact(setup_rect, Id::new("launch_continue_setup"), Sense::click());
    let setup_hover = anim_spring(
        &ctx,
        Id::new("launch_setup_hover"),
        if setup_resp.hovered() { 1.0 } else { 0.0 },
    );
    let setup_col = lerp_color(
        launch_pal.text_muted,
        launch_pal.text_primary,
        setup_hover.clamp(0.0, 1.0),
    );
    let chev_y = pt(650.5, 36.0).y - setup_hover * 3.0;
    paint_chevron(
        ui.painter(),
        Pos2::new(cx, chev_y),
        17.0,
        ChevronDir::Up,
        Stroke::new(
            2.2,
            lerp_color(launch_pal.text_soft, launch_pal.text_primary, setup_hover),
        ),
    );
    ui.painter().text(
        Pos2::new(cx, pt(650.5, 62.0).y),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::V3ContinueSetup, lang),
        FontId::proportional(12.5),
        setup_col,
    );
    if setup_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if setup_resp.clicked() {
        shell.launch_preset_dropdown_open = false;
        shell.transition_to_workbench(NavPage::Server, false, now);
    }

    // 4. 居中几何 Logo 与官方 `llama.cpp` 字标
    let logo_y = match phase {
        LaunchPhase::Idle => 221.0 * sy + full.top(),
        LaunchPhase::Starting | LaunchPhase::Running => 265.0 * sy + full.top(),
    };
    let anim_logo_y = anim_spring(&ctx, Id::new("launch_logo_y"), logo_y);
    paint_llama_logo(ui.painter(), Pos2::new(cx, anim_logo_y), 93.0, pal.dark);

    let word_y = anim_logo_y + 88.0;
    paint_official_wordmark(
        &ctx,
        icons,
        ui.painter(),
        Pos2::new(cx, word_y),
        265.0,
        pal.dark,
    );

    // 5. 按运行阶段绘制中区交互控件
    match phase {
        LaunchPhase::Idle => {
            draw_idle_controls(
                ui,
                settings,
                shell,
                server_manager,
                rpc_manager,
                lang,
                &launch_pal,
                cx,
                word_y + 62.0,
                now,
            );
            // 若刚刚启动失败或运行中异常停止，给出明确错误横幅并支持直达日志页
            if let ServerState::Error(err) = &server_state {
                let zh = matches!(lang, Language::Zh);
                let hint = if zh {
                    "请到日志查看原因"
                } else {
                    "Check logs for details"
                };
                let full_msg = format!("{} · {}", truncate_chars(&err.text(lang), 34), hint);
                let err_rect = Rect::from_center_size(
                    Pos2::new(cx, (word_y + 394.0).min(full.bottom() - 94.0)),
                    Vec2::new(560.0, 36.0),
                );
                let banner_fill = if pal.dark {
                    Color32::from_rgba_unmultiplied(226, 32, 53, 55)
                } else {
                    Color32::from_rgb(0xFE, 0xEC, 0xEF)
                };
                let banner_stroke = if pal.dark {
                    Color32::from_rgb(0xFF, 0x5C, 0x6C)
                } else {
                    pal.danger_red
                };
                let banner_text = if pal.dark {
                    Color32::from_rgb(0xFF, 0xB4, 0xBB)
                } else {
                    Color32::from_rgb(0x9A, 0x10, 0x1E)
                };
                ui.painter()
                    .rect_filled(err_rect, CornerRadius::same(10), banner_fill);
                ui.painter().rect_stroke(
                    err_rect,
                    CornerRadius::same(10),
                    Stroke::new(1.0, banner_stroke),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    Pos2::new(err_rect.left() + 14.0, err_rect.center().y),
                    Align2::LEFT_CENTER,
                    full_msg,
                    FontId::proportional(12.5),
                    banner_text,
                );
                let log_btn_rect = Rect::from_min_size(
                    Pos2::new(err_rect.right() - 90.0, err_rect.top() + 5.0),
                    Vec2::new(82.0, 26.0),
                );
                let log_btn_resp = ui.interact(
                    log_btn_rect,
                    Id::new("launch_err_view_logs"),
                    Sense::click(),
                );
                ui.painter().rect_filled(
                    log_btn_rect,
                    CornerRadius::same(7),
                    if log_btn_resp.hovered() {
                        pal.accent
                    } else {
                        banner_fill
                    },
                );
                ui.painter().rect_stroke(
                    log_btn_rect,
                    CornerRadius::same(7),
                    Stroke::new(1.0, banner_stroke),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    log_btn_rect.center(),
                    Align2::CENTER_CENTER,
                    if zh { "查看日志 >" } else { "View Logs >" },
                    FontId::proportional(11.5),
                    if log_btn_resp.hovered() {
                        Color32::WHITE
                    } else {
                        banner_text
                    },
                );
                if log_btn_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if log_btn_resp.clicked() {
                    shell.launch_preset_dropdown_open = false;
                    shell.transition_to_workbench(NavPage::ServerLogs, true, now);
                }
            }
        }
        LaunchPhase::Starting => {
            let label = if matches!(server_state, ServerState::Stopping) {
                i18n::t(i18n::Key::StatusStopping, lang)
            } else {
                i18n::t(i18n::Key::StatusStarting, lang)
            };
            draw_starting_dots(ui, label, &launch_pal, cx, word_y + 84.0, t);

            // 启动超过 10 秒仍未就绪，允许用户直接取消启动
            if !matches!(server_state, ServerState::Stopping)
                && shell.starting_since.is_some_and(|s| now - s >= 10.0)
            {
                let cancel_rect =
                    Rect::from_center_size(Pos2::new(cx, word_y + 138.0), Vec2::new(108.0, 30.0));
                let cancel_resp =
                    ui.interact(cancel_rect, Id::new("launch_cancel_start"), Sense::click());
                let fill = if cancel_resp.hovered() {
                    launch_pal.pill_dark
                } else if launch_pal.dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                } else {
                    launch_pal.bg_input
                };
                ui.painter()
                    .rect_filled(cancel_rect, CornerRadius::same(9), fill);
                ui.painter().rect_stroke(
                    cancel_rect,
                    CornerRadius::same(9),
                    Stroke::new(
                        1.0,
                        if cancel_resp.hovered() {
                            launch_pal.accent
                        } else {
                            launch_pal.border_input
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    cancel_rect.center(),
                    Align2::CENTER_CENTER,
                    if matches!(lang, Language::Zh) {
                        "取消启动"
                    } else {
                        "Cancel Launch"
                    },
                    FontId::proportional(13.0),
                    if cancel_resp.hovered() {
                        launch_pal.pill_text()
                    } else {
                        launch_pal.text_soft
                    },
                );
                if cancel_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if cancel_resp.clicked() {
                    server_manager.stop();
                    shell.starting_since = None;
                    shell.running_since = None;
                }
            }
        }
        LaunchPhase::Running => {
            draw_running_state(
                ui,
                settings,
                shell,
                server_manager,
                lang,
                &launch_pal,
                cx,
                word_y + 72.0,
                now,
                t,
                open_webui,
            );
        }
    }

    // 6. 底部居中 “查看日志 v” -> 上滑切入 Server Logs 页
    let logs_rect =
        Rect::from_center_size(Pos2::new(cx, full.bottom() - 44.0), Vec2::new(140.0, 52.0));
    let logs_resp = ui.interact(logs_rect, Id::new("launch_view_logs"), Sense::click());
    let logs_hover = anim_spring(
        &ctx,
        Id::new("launch_logs_hover"),
        if logs_resp.hovered() { 1.0 } else { 0.0 },
    );
    ui.painter().text(
        Pos2::new(cx, full.bottom() - 56.0),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::V3ViewLogs, lang),
        FontId::proportional(12.5),
        lerp_color(
            launch_pal.text_muted,
            launch_pal.text_primary,
            logs_hover.clamp(0.0, 1.0),
        ),
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(cx, full.bottom() - 32.0 + logs_hover * 3.0),
        17.0,
        ChevronDir::Down,
        Stroke::new(
            2.2,
            lerp_color(
                launch_pal.text_soft,
                launch_pal.text_primary,
                logs_hover.clamp(0.0, 1.0),
            ),
        ),
    );
    if logs_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if logs_resp.clicked() {
        shell.launch_preset_dropdown_open = false;
        shell.transition_to_workbench(NavPage::ServerLogs, true, now);
    }

    // 7. 右下角自动隐藏的主题与语言快捷胶囊
    draw_launch_quick_hud(ui, settings, shell, lang, &launch_pal, full, now);
}

#[allow(clippy::too_many_arguments)]
fn draw_idle_controls(
    ui: &mut Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    server_manager: &mut ServerManager,
    rpc_manager: &RpcManager,
    lang: &Language,
    pal: &Palette,
    cx: f32,
    start_y: f32,
    _now: f64,
) {
    let ctx = ui.ctx().clone();
    let p = ui.painter();

    p.text(
        Pos2::new(cx, start_y),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::V3SelectPresetOrModel, lang),
        FontId::proportional(14.0),
        pal.text_muted,
    );

    // 预设选择胶囊 `439x39`
    let pill_rect = Rect::from_center_size(Pos2::new(cx, start_y + 41.0), Vec2::new(439.0, 39.0));
    let pill_resp = ui.interact(pill_rect, Id::new("launch_preset_pill"), Sense::click());
    let hover_t = anim_spring(
        &ctx,
        Id::new("launch_preset_h"),
        if pill_resp.hovered() { 1.0 } else { 0.0 },
    );
    let pill_bg = lerp_color(
        pal.launch_control,
        pal.pill_dark,
        (hover_t * 0.5).clamp(0.0, 0.7),
    );
    ui.painter()
        .rect_filled(pill_rect, CornerRadius::same(10), pill_bg);
    if shell.launch_preset_dropdown_open || pill_resp.hovered() || !pal.dark {
        let st_col = if shell.launch_preset_dropdown_open || pill_resp.hovered() {
            if pal.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 65)
            } else {
                pal.accent
            }
        } else {
            pal.border_input
        };
        ui.painter().rect_stroke(
            pill_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, st_col),
            egui::StrokeKind::Inside,
        );
    }

    let display_label = if let Some(idx) = shell.active_preset_index(settings) {
        let pr = &settings.presets[idx];
        format!("{} · {}", pr.name, preset_model_short_label(pr))
    } else {
        current_model_short_label(settings, lang)
    };
    ui.painter().text(
        pill_rect.center() - Vec2::new(10.0, 0.0),
        Align2::CENTER_CENTER,
        truncate_chars(&display_label, 38),
        FontId::proportional(14.5),
        pal.text_soft,
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(pill_rect.right() - 20.0, pill_rect.center().y),
        11.0,
        if shell.launch_preset_dropdown_open {
            ChevronDir::Up
        } else {
            ChevronDir::Down
        },
        Stroke::new(1.7, pal.text_soft),
    );
    if pill_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if pill_resp.clicked() {
        shell.launch_preset_dropdown_open = !shell.launch_preset_dropdown_open;
    }

    // 上下文长度滑块 (`预设值` ~ `1M`)
    let ctx_label_y = start_y + 92.0;
    ui.painter().text(
        Pos2::new(cx, ctx_label_y),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::LabelNCtx, lang).trim_end_matches(':'),
        FontId::proportional(14.0),
        pal.text_muted,
    );
    draw_context_slider(ui, shell, lang, pal, cx, ctx_label_y + 39.0);

    // RPC 分布式服务开关
    let rpc_y = ctx_label_y + 100.0;
    ui.painter().text(
        Pos2::new(cx, rpc_y),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::CheckboxRpcMode, lang),
        FontId::proportional(14.0),
        pal.text_muted,
    );
    let tog_rect = Rect::from_center_size(Pos2::new(cx, rpc_y + 28.0), Vec2::new(35.0, 17.0));
    let mut rpc_on = settings.rpc_mode;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(tog_rect));
    if figma_launch_toggle(&mut child, Id::new("launch_rpc_tog"), &mut rpc_on, pal) {
        settings.rpc_mode = rpc_on;
    }
    let _ = rpc_manager;

    // 启动按钮 `"启动 ▶"`
    let start_rect = Rect::from_center_size(Pos2::new(cx, rpc_y + 84.0), Vec2::new(164.0, 48.0));
    let start_resp = ui.interact(start_rect, Id::new("launch_start_btn"), Sense::click());
    let s_hover = anim_spring(
        &ctx,
        Id::new("launch_start_h"),
        if start_resp.hovered() { 1.0 } else { 0.0 },
    );
    let s_press = anim_spring(
        &ctx,
        Id::new("launch_start_p"),
        if start_resp.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
    );
    let sc = 1.0 + 0.04 * s_hover - 0.05 * s_press;
    let text_col = lerp_color(
        pal.text_primary,
        pal.accent,
        (s_hover * 0.45).clamp(0.0, 0.5),
    );
    ui.painter().text(
        start_rect.center() - Vec2::new(14.0, 0.0),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::V3StartShort, lang),
        FontId::proportional(27.0 * sc),
        text_col,
    );
    paint_play_triangle(
        ui.painter(),
        start_rect.center() + Vec2::new(30.0 * sc, 2.0),
        16.0 * sc,
        lerp_color(
            pal.text_primary,
            pal.accent,
            (s_hover * 0.65).clamp(0.0, 0.7),
        ),
    );
    if start_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if start_resp.clicked() {
        shell.launch_preset_dropdown_open = false;
        let effective = shell.effective_settings_for_launch(settings);
        server_manager.start(&effective);
    }

    // 浮动预设下拉菜单（支持分组展示常用/临时预设 + 点击外部或 Esc 自动关闭）
    if shell.launch_preset_dropdown_open {
        let has_both_groups = settings.presets.iter().any(|p| !p.imported)
            && settings.presets.iter().any(|p| p.imported);
        let menu_pos = Pos2::new(pill_rect.left(), pill_rect.bottom() + 6.0);
        let avail_h = (ctx.content_rect().bottom() - menu_pos.y - 8.0).max(120.0);
        let area_out = egui::Area::new(Id::new("launch_preset_menu_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu_pos)
            .show(&ctx, |ui| {
                // Area 会记住上次尺寸，每帧重设可用上限，避免预设数量变化后弹窗高度被锁死。
                let gap = ui.spacing().item_spacing.y;
                // 最多完整显示 10 项：标题 22 + 10 行 34 + 10 处行间距；
                // 两组都存在时再加分组间距/分隔线(6)/第二个标题及其间距。
                let list_max_h = 22.0
                    + 34.0 * 10.0
                    + gap * 10.0
                    + if has_both_groups {
                        4.0 + 6.0 + 2.0 + 22.0 + gap * 2.0
                    } else {
                        0.0
                    };
                ui.set_max_width(pill_rect.width() + 4.0);
                ui.set_max_height(avail_h);
                egui::Frame::NONE
                    .fill(if pal.dark {
                        Color32::from_rgb(0x28, 0x20, 0x24)
                    } else {
                        pal.bg_card
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if pal.dark {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 45)
                        } else {
                            pal.accent
                        },
                    ))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(pill_rect.width() - 12.0);
                        if settings.presets.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(i18n::t(i18n::Key::HintNoPresets, lang))
                                    .size(13.0)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                        } else {
                            let active_idx = shell.active_preset_index(settings);
                            let common_indices: Vec<usize> = settings
                                .presets
                                .iter()
                                .enumerate()
                                .filter(|(_, p)| !p.imported)
                                .map(|(i, _)| i)
                                .collect();
                            let temp_indices: Vec<usize> = settings
                                .presets
                                .iter()
                                .enumerate()
                                .filter(|(_, p)| p.imported)
                                .map(|(i, _)| i)
                                .collect();
                            egui::ScrollArea::vertical()
                                .id_salt("launch_preset_scroll")
                                .max_height(list_max_h)
                                .show(ui, |ui| {
                                    let row_w = pill_rect.width() - 16.0;
                                    let groups: [(&str, &[usize]); 2] = [
                                        (
                                            i18n::t(i18n::Key::V3PresetCommonTab, lang),
                                            &common_indices,
                                        ),
                                        (i18n::t(i18n::Key::V3PresetTempTab, lang), &temp_indices),
                                    ];
                                    let mut drawn_any = false;
                                    for (group_title, idxs) in groups {
                                        if idxs.is_empty() {
                                            continue;
                                        }
                                        if drawn_any {
                                            ui.add_space(4.0);
                                            ui.separator();
                                            ui.add_space(2.0);
                                        }
                                        drawn_any = true;
                                        let (hr, _) = ui.allocate_exact_size(
                                            Vec2::new(row_w, 22.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().text(
                                            Pos2::new(hr.left() + 10.0, hr.center().y),
                                            Align2::LEFT_CENTER,
                                            group_title,
                                            FontId::proportional(11.0),
                                            pal.text_dim,
                                        );
                                        for &idx in idxs {
                                            let selected = active_idx == Some(idx);
                                            let (r, resp) = ui.allocate_exact_size(
                                                Vec2::new(row_w, 34.0),
                                                Sense::click(),
                                            );
                                            let row_bg = if selected {
                                                pal.pill_dark
                                            } else if resp.hovered() {
                                                if pal.dark {
                                                    Color32::from_rgba_unmultiplied(
                                                        255, 255, 255, 18,
                                                    )
                                                } else {
                                                    pal.bg_hover
                                                }
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            ui.painter().rect_filled(
                                                r,
                                                CornerRadius::same(8),
                                                row_bg,
                                            );
                                            ui.painter().circle_filled(
                                                Pos2::new(r.left() + 14.0, r.center().y),
                                                4.0,
                                                preset_display_color(&settings.presets[idx], idx),
                                            );
                                            let label = format!(
                                                "{} · {}",
                                                settings.presets[idx].name,
                                                preset_model_short_label(&settings.presets[idx])
                                            );
                                            ui.painter().text(
                                                Pos2::new(r.left() + 28.0, r.center().y),
                                                Align2::LEFT_CENTER,
                                                truncate_chars(&label, 38),
                                                FontId::proportional(13.0),
                                                if selected {
                                                    pal.pill_text()
                                                } else {
                                                    pal.text_primary
                                                },
                                            );
                                            if resp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if resp.clicked() {
                                                shell.select_preset(settings, idx);
                                                shell.launch_preset_dropdown_open = false;
                                            }
                                        }
                                    }
                                });
                        }
                    });
            });

        let close_drop = ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                return true;
            }
            if i.pointer.primary_pressed() {
                if let Some(pos) = i.pointer.interact_pos() {
                    return !area_out.response.rect.contains(pos) && !pill_rect.contains(pos);
                }
            }
            false
        });
        if close_drop {
            shell.launch_preset_dropdown_open = false;
        }
    }
}

fn draw_context_slider(
    ui: &mut Ui,
    shell: &mut UiShellState,
    lang: &Language,
    pal: &Palette,
    cx: f32,
    track_y: f32,
) {
    let track_w = 434.0;
    let x0 = cx - track_w * 0.5;
    let step = track_w / 5.0;

    let track_hit = Rect::from_min_size(
        Pos2::new(x0 - 20.0, track_y - 22.0),
        Vec2::new(track_w + 40.0, 48.0),
    );
    let track_resp = ui.interact(
        track_hit,
        Id::new("launch_ctx_slider"),
        Sense::click_and_drag(),
    );
    let mut target_pos = shell.launch_ctx_index as f32;

    if track_resp.dragged() || track_resp.clicked() {
        if let Some(pos) = track_resp.interact_pointer_pos() {
            let continuous = ((pos.x - x0) / track_w * 5.0).clamp(0.0, 5.0);
            shell.launch_ctx_index = (continuous.round() as usize).min(5);
            target_pos = if track_resp.dragged() {
                continuous
            } else {
                shell.launch_ctx_index as f32
            };
        }
    }
    if track_resp.hovered() || track_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let spring_pos = anim_spring(ui.ctx(), Id::new("launch_ctx_idx"), target_pos).clamp(0.0, 5.0);

    let track_rect = Rect::from_min_size(Pos2::new(x0, track_y - 2.0), Vec2::new(track_w, 4.0));
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(2), pal.launch_control);

    let active_fill = if pal.dark {
        pal.pill_dark
    } else {
        lerp_color(pal.pill_dark, pal.accent, 0.35)
    };
    let fill_w = (spring_pos * step).max(0.0);
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_size(Pos2::new(x0, track_y - 2.0), Vec2::new(fill_w, 4.0));
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same(2), active_fill);
    }

    let labels = match lang {
        Language::Zh => &CTX_PRESET_LABELS_ZH,
        Language::En => &CTX_PRESET_LABELS_EN,
    };
    for (idx, lbl) in labels.iter().enumerate() {
        let nx = x0 + (idx as f32) * step;
        let center = Pos2::new(nx, track_y);
        let proximity = (1.0 - (spring_pos - idx as f32).abs()).clamp(0.0, 1.0);
        let tick_r = lerp(9.5, 10.5, proximity);
        ui.painter().circle_filled(
            center,
            tick_r,
            lerp_color(pal.launch_control, active_fill, proximity),
        );
        ui.painter().text(
            Pos2::new(nx, track_y + 23.0),
            Align2::CENTER_CENTER,
            *lbl,
            FontId::proportional(10.5),
            lerp_color(pal.text_muted, pal.text_primary, proximity),
        );
    }

    let thumb_center = Pos2::new(x0 + spring_pos * step, track_y);
    let thumb_r = if track_resp.dragged() { 12.0 } else { 11.0 };
    ui.painter().circle_filled(
        thumb_center,
        thumb_r + 5.0,
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 58),
    );
    ui.painter()
        .circle_filled(thumb_center, thumb_r, pal.accent);
    ui.painter()
        .circle_filled(thumb_center, 4.5, Color32::WHITE);
}

fn draw_starting_dots(ui: &mut Ui, label: &str, pal: &Palette, cx: f32, y: f32, t: f32) {
    let p = ui.painter();
    p.text(
        Pos2::new(cx, y),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(24.0),
        pal.text_primary,
    );

    let offsets = [58.0_f32, 77.0, 94.0];
    let speed = 5.4_f32;
    for (i, &dx) in offsets.iter().enumerate() {
        let wave = 0.5 + 0.5 * (t * speed - (i as f32) * 0.95).sin();
        let eased = wave * wave * (3.0 - 2.0 * wave);
        let base_decay = 1.0 - (i as f32) * 0.16;
        let radius = (1.7 + eased * 2.9) * base_decay;
        let alpha = ((135.0 + eased * 120.0) * (1.0 - i as f32 * 0.08)).clamp(90.0, 255.0) as u8;
        let base_dot = pal.text_primary;
        let dot_col =
            Color32::from_rgba_unmultiplied(base_dot.r(), base_dot.g(), base_dot.b(), alpha);

        p.circle_filled(Pos2::new(cx - dx, y + 1.0), radius, dot_col);
        p.circle_filled(Pos2::new(cx + dx, y + 1.0), radius, dot_col);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_running_state(
    ui: &mut Ui,
    settings: &AppSettings,
    shell: &mut UiShellState,
    server_manager: &mut ServerManager,
    lang: &Language,
    pal: &Palette,
    cx: f32,
    y: f32,
    now: f64,
    t: f32,
    open_webui: &mut impl FnMut(&str, u16),
) {
    let p = ui.painter();
    p.text(
        Pos2::new(cx, y),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::StatusRunning, lang),
        FontId::proportional(22.0),
        pal.text_primary,
    );

    for (i, &dx) in [64.0_f32, 81.0, 96.0].iter().enumerate() {
        let wave = 0.5 + 0.5 * (t * 2.8 - (i as f32) * 0.7).sin();
        let radius = 1.6 + wave * 1.4;
        let base_dot = pal.text_primary;
        let dot_col = Color32::from_rgba_unmultiplied(
            base_dot.r(),
            base_dot.g(),
            base_dot.b(),
            (165.0 + wave * 80.0) as u8,
        );
        p.circle_filled(Pos2::new(cx - dx, y + 1.0), radius, dot_col);
        p.circle_filled(Pos2::new(cx + dx, y + 1.0), radius, dot_col);
    }

    let elapsed = shell
        .running_since
        .map(|s| (now - s).max(0.0) as u64)
        .unwrap_or(0);
    let mins = elapsed / 60;
    let secs = elapsed % 60;
    p.text(
        Pos2::new(cx, y + 54.0),
        Align2::CENTER_CENTER,
        format!("{mins:02} : {secs:02}"),
        FontId::monospace(28.0),
        pal.text_primary,
    );

    let web_rect = Rect::from_center_size(Pos2::new(cx - 26.0, y + 104.0), Vec2::new(92.0, 26.0));
    let web_resp = ui.interact(web_rect, Id::new("launch_open_webui"), Sense::click());
    p.text(
        web_rect.center(),
        Align2::CENTER_CENTER,
        format!("{} ↗", i18n::t(i18n::Key::V3OpenWebClient, lang)),
        FontId::proportional(13.0),
        if web_resp.hovered() {
            pal.accent
        } else {
            pal.text_muted
        },
    );
    if web_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if web_resp.clicked() {
        open_webui(&settings.host, settings.port);
    }

    let stop_rect = Rect::from_center_size(Pos2::new(cx + 46.0, y + 104.0), Vec2::new(56.0, 24.0));
    let stop_resp = ui.interact(stop_rect, Id::new("launch_stop_btn"), Sense::click());
    p.rect_filled(
        stop_rect,
        CornerRadius::same(7),
        if stop_resp.hovered() {
            pal.pill_dark
        } else if pal.dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            pal.bg_input
        },
    );
    if !pal.dark || stop_resp.hovered() {
        p.rect_stroke(
            stop_rect,
            CornerRadius::same(7),
            Stroke::new(
                1.0,
                if stop_resp.hovered() {
                    pal.accent
                } else {
                    pal.border_input
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
    p.text(
        stop_rect.center(),
        Align2::CENTER_CENTER,
        i18n::t(i18n::Key::V3StopService, lang),
        FontId::proportional(12.0),
        if stop_resp.hovered() {
            pal.pill_text()
        } else {
            pal.text_soft
        },
    );
    if stop_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if stop_resp.clicked() {
        server_manager.stop();
        shell.running_since = None;
    }
}

fn draw_launch_quick_hud(
    ui: &mut Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    lang: &mut Language,
    pal: &Palette,
    full: Rect,
    now: f64,
) {
    let ctx = ui.ctx().clone();
    let wake_until = *shell.hud_wake_until.get_or_insert(now + 3.2);

    let pill_w = 198.0;
    let pill_h = 32.0;
    let base_rect = Rect::from_min_size(
        Pos2::new(full.right() - pill_w - 22.0, full.bottom() - pill_h - 18.0),
        Vec2::new(pill_w, pill_h),
    );
    let corner_zone = Rect::from_min_max(
        Pos2::new(full.right() - pill_w - 46.0, full.bottom() - pill_h - 46.0),
        full.max,
    );
    let pointer_in_zone = ctx
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| corner_zone.contains(p));
    if pointer_in_zone {
        shell.hud_wake_until = Some(now + 1.2);
    }

    let show_target = if pointer_in_zone || now < wake_until {
        1.0
    } else {
        0.0
    };
    let vis = anim_spring(&ctx, Id::new("launch_hud_vis"), show_target).clamp(0.0, 1.0);
    if vis <= 0.02 {
        return;
    }

    let slide_dy = (1.0 - vis) * 14.0;
    let rect = base_rect.translate(Vec2::new(0.0, slide_dy));
    let scale_alpha = |c: Color32| -> Color32 {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            ((c.a() as f32) * vis).round().clamp(0.0, 255.0) as u8,
        )
    };

    ui.painter().rect_filled(
        rect,
        CornerRadius::same(16),
        scale_alpha(if pal.dark {
            Color32::from_rgba_unmultiplied(44, 44, 46, 185)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 232)
        }),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(16),
        Stroke::new(
            1.0,
            scale_alpha(if pal.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 32)
            } else {
                pal.border_rail
            }),
        ),
        egui::StrokeKind::Inside,
    );

    let current_accent = AccentTheme::from_hex(&settings.accent_color);
    let ring_col = if pal.dark {
        Color32::WHITE
    } else {
        pal.text_primary
    };
    for (idx, theme) in AccentTheme::ALL.iter().enumerate() {
        let dc = Pos2::new(rect.left() + 18.0 + (idx as f32) * 21.0, rect.center().y);
        let hit = Rect::from_center_size(dc, Vec2::splat(18.0));
        let r = ui.interact(hit, Id::new(("launch_accent", idx)), Sense::click());
        let selected = *theme == current_accent;
        if selected {
            ui.painter()
                .circle_stroke(dc, 8.0, Stroke::new(1.5, scale_alpha(ring_col)));
        }
        ui.painter().circle_filled(
            dc,
            if selected { 5.2 } else { 5.8 },
            scale_alpha(theme.primary()),
        );
        if r.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if r.clicked() {
            settings.accent_color = theme.hex().to_string();
            shell.hud_wake_until = Some(now + 2.4);
        }
    }

    let lang_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 52.0, rect.top() + 5.0),
        Vec2::new(44.0, 22.0),
    );
    let lr = ui.interact(lang_rect, Id::new("launch_lang_tog"), Sense::click());
    ui.painter().rect_filled(
        lang_rect,
        CornerRadius::same(11),
        scale_alpha(if lr.hovered() {
            pal.pill_dark
        } else if pal.dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 24)
        } else {
            pal.bg_input
        }),
    );
    ui.painter().text(
        lang_rect.center(),
        Align2::CENTER_CENTER,
        match lang {
            Language::Zh => "中/EN",
            Language::En => "EN/中",
        },
        FontId::proportional(10.5),
        scale_alpha(if lr.hovered() {
            pal.pill_text()
        } else {
            pal.text_soft
        }),
    );
    if lr.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if lr.clicked() {
        match lang {
            Language::Zh => {
                *lang = Language::En;
                settings.language = "en".to_string();
            }
            Language::En => {
                *lang = Language::Zh;
                settings.language = "zh".to_string();
            }
        }
        shell.hud_wake_until = Some(now + 2.4);
    }
}
