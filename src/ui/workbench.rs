//! Figma 3.0 工作台主壳层（左侧导航与预设下拉 + 顶部渐隐与居中弹簧锚点跑马灯 + 右侧遥测与启停 + 模态弹窗）

use crate::app::open_repo_url;
use crate::config::settings::{AppSettings, Preset, SettingsManager};
use crate::downloader::DownloadVariant;
use crate::engine::rpc::{RpcManager, RpcState};
use crate::engine::server::{ServerManager, ServerState};
use crate::i18n::{self, Key, Language};
use crate::icons::{
    paint_chevron, paint_logs_icon, paint_mascot_badge, paint_model_icon_tex, paint_play_triangle,
    paint_search_icon, paint_service_icon, paint_settings_icon_tex, paint_warning_triangle,
    paint_wrench_icon, ChevronDir, IconCache,
};
use crate::motion::{anim_spring, lerp, lerp_color, scale_rect_about_center};
use crate::telemetry::TelemetrySnapshot;
use crate::theme::{
    paint_vertical_gradient, Palette, ANCHOR_CENTER_X, CARD_W, CARD_X, DESIGN_H, DESIGN_W, RAIL_W,
    RAIL_X, SCROLLBAR_X, SIDEBAR_W,
};
use crate::ui::preset_share::{PresetConfigUi, PresetShareUi};
use crate::ui::presets_panel::PresetPanelRequest;
use crate::ui::search_index;
use crate::ui::shell_state::{
    preset_display_color, preset_model_short_label, truncate_chars, NavPage, UiShellState,
};
use crate::ui::widgets::{
    figma_auto_pill, figma_custom_scrollbar, figma_dialog, figma_input_box, figma_rail_action_tile,
    figma_rail_metric_card, paint_window_controls,
};
use crate::ui::{
    build_panel, launch_commands_panel, log_panel, mcp_panel, model_panel, params_panel,
    presets_panel, rpc_panel, server_panel, settings_panel,
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};

pub struct WorkbenchContext<'a> {
    pub settings: &'a mut AppSettings,
    pub settings_manager: &'a SettingsManager,
    pub shell: &'a mut UiShellState,
    pub server_manager: &'a mut ServerManager,
    pub rpc_manager: &'a mut RpcManager,
    pub router_handle: &'a crate::engine::router::RouterHandle,
    pub telemetry: &'a TelemetrySnapshot,
    pub downloader: &'a crate::downloader::DownloadHandle,
    pub check_update: &'a mut Option<poll_promise::Promise<(String, Option<String>)>>,
    pub updater: &'a crate::updater::UpdaterHandle,
    pub env_check: &'a crate::env_check::EnvCheckHandle,
    pub clone_handle: &'a crate::build::CloneHandle,
    pub build_handle: &'a mut crate::build::BuildHandle,
    pub share: &'a mut PresetShareUi,
    pub config: &'a mut PresetConfigUi,
    pub notice: &'a mut Option<(bool, String, f64)>,
    pub lang: &'a mut Language,
    pub show_about: &'a mut bool,
    pub debug_mode: &'a mut bool,
    pub icons: &'a mut IconCache,
}

struct WorkbenchLayoutMetrics {
    rail_x: f32,
    scrollbar_x: f32,
    scroll_area_rect: Rect,
    eff_card_w: f32,
    left_pad: f32,
    anchor_center_x: f32,
}

/// 将程序化滚动目标限制在 `[0, max_scroll]`，避免目标超出最大滚动量时永远无法收敛。
fn clamp_scroll_target(target_y: f32, max_scroll: f32) -> f32 {
    target_y.clamp(0.0, max_scroll.max(0.0))
}

/// 根据当前滚动位置解析高亮锚点；内容可滚动且已到达底部时固定落在最后一项。
fn resolve_active_anchor(rel_section_offsets: &[f32], scroll: f32, max_scroll: f32) -> usize {
    if rel_section_offsets.is_empty() {
        return 0;
    }
    if rel_section_offsets.len() > 1 && max_scroll > 0.5 && scroll >= max_scroll - 0.5 {
        return rel_section_offsets.len() - 1;
    }
    let lookahead = scroll + 145.0;
    let mut best_idx = 0;
    for (i, &off) in rel_section_offsets.iter().enumerate() {
        if lookahead >= off {
            best_idx = i;
        }
    }
    best_idx
}

fn compute_workbench_layout(full: Rect) -> WorkbenchLayoutMetrics {
    let rail_x = full.right() - (DESIGN_W - RAIL_X);
    let scrollbar_x = rail_x - (RAIL_X - SCROLLBAR_X);
    let scroll_right = (scrollbar_x - 18.0).max(full.left() + SIDEBAR_W + 400.0);
    let scroll_area_rect = Rect::from_min_max(
        Pos2::new(full.left() + SIDEBAR_W, full.top()),
        Pos2::new(scroll_right, full.bottom()),
    );
    let avail_w = scroll_area_rect.width();
    let base_left_pad = (CARD_X - SIDEBAR_W).max(20.0);
    let (eff_card_w, left_pad, anchor_center_x) = if avail_w <= 881.0 {
        let cw = (avail_w - base_left_pad).clamp(580.0, CARD_W);
        let lp = (avail_w - cw).clamp(16.0, base_left_pad);
        let acx = full.left() + SIDEBAR_W + (ANCHOR_CENTER_X - SIDEBAR_W) * (avail_w / 881.0);
        (cw, lp, acx)
    } else {
        let extra_w = avail_w - 881.0;
        let cw = (CARD_W + extra_w * 0.55).min(avail_w - 96.0).min(1180.0);
        let center_span = scrollbar_x - (full.left() + SIDEBAR_W);
        let centered_pad = ((center_span - cw) * 0.5).max(24.0);
        let blend = (extra_w / 160.0).clamp(0.0, 1.0);
        let lp = lerp(base_left_pad, centered_pad, blend);
        let card_center_x = full.left() + SIDEBAR_W + lp + cw * 0.5;
        let acx = lerp(full.left() + ANCHOR_CENTER_X, card_center_x, blend);
        (cw, lp, acx)
    };
    WorkbenchLayoutMetrics {
        rail_x,
        scrollbar_x,
        scroll_area_rect,
        eff_card_w,
        left_pad,
        anchor_center_x,
    }
}

pub fn draw_workbench(ui: &mut Ui, wc: &mut WorkbenchContext<'_>, pal: &Palette) {
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();
    let now = ctx.input(|i| i.time);
    let is_full = ctx.input(|i| {
        i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
    });
    let win_r = CornerRadius::same(if is_full { 0 } else { 16 });

    ui.painter().rect_filled(full, win_r, pal.bg_window);

    // -----------------------------------------------------------------------
    // 1. Scrollable Content Area (`1301px` 下 card `w=831`，全屏时自适应居中扩展)
    // -----------------------------------------------------------------------
    let layout = compute_workbench_layout(full);
    let eff_card_w = layout.eff_card_w;
    let scroll_area_rect = layout.scroll_area_rect;
    let scroll_id = Id::new(("wb_scroll", wc.shell.active_page));
    let is_log_page = matches!(
        wc.shell.active_page,
        NavPage::ServerLogs | NavPage::RpcLogs | NavPage::BuildLogs
    );

    let max_scroll_key = scroll_id.with("max_y");
    let mut current_scroll = wc.shell.scroll_offsets[wc.shell.active_page.as_index()];
    if let Some(raw_target) = ctx.data(|d| d.get_temp::<f32>(scroll_id.with("target_y"))) {
        let max_scroll = ctx
            .data(|d| d.get_temp::<f32>(max_scroll_key))
            .unwrap_or(f32::INFINITY);
        let target_y = clamp_scroll_target(raw_target, max_scroll);
        let dt = ctx.input(|i| i.unstable_dt).max(1.0 / 60.0);
        let diff = target_y - current_scroll;
        if diff.abs() < 0.8 {
            current_scroll = target_y;
            ctx.data_mut(|d| d.remove::<f32>(scroll_id.with("target_y")));
        } else {
            current_scroll += diff * (1.0 - (-14.0 * dt).exp());
            ctx.request_repaint();
        }
    }

    let mut section_tops: Vec<f32> = Vec::new();
    let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(scroll_area_rect));
    let mut outer_scroll = ScrollArea::vertical()
        .id_salt(scroll_id)
        .vertical_scroll_offset(current_scroll)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if is_log_page {
        // 日志页卡片高度已按视口自适应铺满，页面本身不应滚动；
        // 禁用外层滚轮/拖拽，避免日志框到达边界后滚轮连锁带动整页（卡片）轻微位移
        outer_scroll = outer_scroll.scroll_source(egui::scroll_area::ScrollSource::NONE);
    }
    let scroll_out = outer_scroll.show(&mut scroll_ui, |ui| {
        ui.set_width(scroll_area_rect.width());
        ui.add_space(128.0);
        ui.horizontal(|ui| {
            ui.add_space(layout.left_pad);
            ui.vertical(|ui| {
                ui.set_width(eff_card_w);
                section_tops = draw_active_page_content(ui, wc, pal, eff_card_w, now);
            });
        });
        ui.add_space(if is_log_page { 20.0 } else { 48.0 });
    });
    let content_h = scroll_out.content_size.y;
    let new_scroll = scroll_out.state.clamped_offset().y;
    wc.shell.scroll_offsets[wc.shell.active_page.as_index()] = new_scroll;
    let max_scroll = (content_h - scroll_area_rect.height()).max(0.0);
    ctx.data_mut(|d| d.insert_temp(max_scroll_key, max_scroll));
    if let Some(target_y) = ctx.data(|d| d.get_temp::<f32>(scroll_id.with("target_y"))) {
        if target_y > max_scroll {
            ctx.data_mut(|d| d.insert_temp(scroll_id.with("target_y"), max_scroll));
        }
    }

    let mut rel_section_offsets: Vec<f32> = section_tops
        .iter()
        .map(|&screen_y| (screen_y - scroll_area_rect.top() + new_scroll - 128.0).max(0.0))
        .collect();
    if rel_section_offsets.is_empty() {
        rel_section_offsets.push(0.0);
    }

    let programmatic_scroll_active = ctx
        .data(|d| d.get_temp::<f32>(scroll_id.with("target_y")))
        .is_some();
    if !programmatic_scroll_active && rel_section_offsets.len() > 1 {
        let best_idx = resolve_active_anchor(&rel_section_offsets, new_scroll, max_scroll);
        set_active_anchor_for_page(wc.shell, best_idx);
    }

    if let Some(sec_idx) = wc.shell.pending_jump_anchor.take() {
        if let Some(&off) = rel_section_offsets.get(sec_idx) {
            ctx.data_mut(|d| {
                d.insert_temp(
                    scroll_id.with("target_y"),
                    clamp_scroll_target(off, max_scroll),
                )
            });
            ctx.request_repaint();
        }
    }

    // -----------------------------------------------------------------------
    // 2. Top Header Frosted Fade + Aligned Title & Search + Centered Carousel
    // -----------------------------------------------------------------------
    draw_top_header_overlay(ui, wc, pal, full, &layout, &rel_section_offsets, scroll_id);

    // -----------------------------------------------------------------------
    // 3. Left Sidebar
    // -----------------------------------------------------------------------
    draw_left_sidebar(ui, wc, pal, full, win_r, now);

    // -----------------------------------------------------------------------
    // 4. Custom Crimson Scrollbar
    // -----------------------------------------------------------------------
    let sb_rect = Rect::from_min_size(
        Pos2::new(layout.scrollbar_x, full.top() + 134.0),
        Vec2::new(7.0, (full.height() - 160.0).max(120.0)),
    );
    let mut sb_offset = new_scroll;
    figma_custom_scrollbar(
        ui,
        Id::new("wb_custom_scrollbar"),
        sb_rect,
        &mut sb_offset,
        content_h,
        scroll_area_rect.height(),
        pal,
    );
    if (sb_offset - new_scroll).abs() > 0.5 {
        wc.shell.scroll_offsets[wc.shell.active_page.as_index()] = sb_offset;
        ctx.data_mut(|d| d.remove::<f32>(scroll_id.with("target_y")));
        ctx.request_repaint();
    }

    // -----------------------------------------------------------------------
    // 5. Right Telemetry & Action Rail (`rail_x`)
    // -----------------------------------------------------------------------
    draw_right_rail(ui, wc, pal, full, layout.rail_x, now);

    // -----------------------------------------------------------------------
    // 6. Top Window Controls (`_`, `[ ]`, `X`)
    // -----------------------------------------------------------------------
    paint_window_controls(ui, full, pal, "wb");

    // -----------------------------------------------------------------------
    // 7. Popups & Modals
    // -----------------------------------------------------------------------
    draw_sidebar_preset_popup(ui, wc, pal, full);
    draw_workbench_modals(ui, wc, pal, now);
    draw_toast(ui, wc.shell, pal, full, now);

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
}

fn draw_active_page_content(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    card_w: f32,
    now: f64,
) -> Vec<f32> {
    match wc.shell.active_page {
        NavPage::Presets => {
            let req = presets_panel::ui(
                ui,
                wc.settings,
                wc.shell,
                wc.lang,
                wc.share,
                wc.config,
                wc.rpc_manager,
                wc.server_manager,
                wc.notice,
                pal,
                card_w,
            );
            match req {
                PresetPanelRequest::StartServer => {
                    let eff = wc.shell.effective_settings_for_launch(wc.settings);
                    wc.server_manager.start(&eff);
                    wc.shell.running_since = None;
                    wc.shell.transition_to_launch(now);
                }
                PresetPanelRequest::StartRpc => {
                    try_start_rpc(wc, now, true);
                }
                PresetPanelRequest::None => {}
            }
            Vec::new()
        }
        NavPage::Server => server_panel::render(
            ui,
            wc.settings,
            wc.settings_manager,
            wc.shell,
            wc.lang,
            wc.server_manager,
            wc.rpc_manager,
            wc.downloader,
            wc.check_update,
            pal,
            card_w,
        ),
        NavPage::RemoteRpc => rpc_panel::render(
            ui,
            wc.settings,
            wc.settings_manager,
            wc.lang,
            wc.rpc_manager,
            pal,
            card_w,
        ),
        NavPage::Model => {
            let mut tops = crate::ui::router_panel::render(
                ui,
                wc.settings,
                wc.router_handle,
                wc.server_manager,
                wc.lang,
                pal,
                card_w,
            );
            tops.extend(model_panel::render(ui, wc.settings, wc.lang, pal, card_w));
            tops
        }
        NavPage::Params => {
            let hl = wc.shell.search_query.clone();
            params_panel::render(ui, wc.settings, wc.lang, &hl, None, pal, card_w)
        }
        NavPage::Mcp => mcp_panel::render(ui, wc.settings, wc.lang, pal, card_w),
        NavPage::ServerLogs => log_panel::render_server(
            ui,
            wc.settings,
            wc.shell,
            wc.server_manager,
            wc.lang,
            pal,
            card_w,
        ),
        NavPage::RpcLogs => log_panel::render_rpc(
            ui,
            wc.settings,
            wc.shell,
            wc.rpc_manager,
            wc.lang,
            pal,
            card_w,
        ),
        NavPage::LaunchCommand => launch_commands_panel::render(
            ui,
            wc.server_manager,
            wc.rpc_manager,
            wc.lang,
            pal,
            card_w,
        ),
        NavPage::Build => {
            let out = build_panel::render(
                ui,
                wc.settings,
                wc.lang,
                wc.env_check,
                wc.clone_handle,
                wc.build_handle,
                pal,
                card_w,
            );
            if out.1 {
                wc.shell.set_page(NavPage::BuildLogs);
            }
            out.0
        }
        NavPage::BuildLogs => {
            log_panel::render_build(ui, wc.settings, wc.build_handle, wc.lang, pal, card_w)
        }
        NavPage::Settings => {
            let out = settings_panel::render(
                ui,
                wc.settings,
                wc.settings_manager,
                wc.lang,
                wc.server_manager,
                wc.show_about,
                wc.debug_mode,
                wc.updater,
                pal,
                card_w,
            );
            *wc.lang = if wc.settings.language == "en" {
                Language::En
            } else {
                Language::Zh
            };
            if let Some(msg) = out.toast {
                wc.shell.push_toast(msg, now);
            }
            if out.open_launch {
                wc.shell.transition_to_launch(now);
            }
            out.tops
        }
    }
}

// ===========================================================================
// Left Sidebar (`250x830`)
// ===========================================================================
fn draw_left_sidebar(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
    win_r: CornerRadius,
    now: f64,
) {
    let ctx = ui.ctx().clone();
    let zh = matches!(*wc.lang, Language::Zh);
    let sb = Rect::from_min_size(full.min, Vec2::new(SIDEBAR_W, full.height()));
    let sy = (full.height() / DESIGN_H).clamp(0.75, 1.35);
    let p_y = |y: f32| full.top() + y * sy;

    let sb_r = CornerRadius {
        nw: win_r.nw,
        sw: win_r.sw,
        ne: 16,
        se: 16,
    };
    ui.painter().rect_filled(sb, sb_r, pal.bg_sidebar);
    ui.painter().rect_stroke(
        sb.shrink(0.5),
        sb_r,
        Stroke::new(1.0, pal.border_sidebar),
        egui::StrokeKind::Inside,
    );

    // 1. Mascot Badge `(48, 46, 64x64)`
    let badge_rect =
        Rect::from_min_size(Pos2::new(full.left() + 48.0, p_y(46.0)), Vec2::splat(64.0));
    let badge_resp = ui.interact(badge_rect, Id::new("sb_mascot_home"), Sense::click());
    let badge_scale = 1.0
        + 0.03
            * anim_spring(
                &ctx,
                Id::new("sb_bh"),
                if badge_resp.hovered() { 1.0 } else { 0.0 },
            );
    paint_mascot_badge(
        &ctx,
        wc.icons,
        ui.painter(),
        scale_rect_about_center(badge_rect, badge_scale),
        pal.accent,
    );
    if badge_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if badge_resp.clicked() {
        wc.shell.transition_to_launch(now);
    }
    badge_resp.on_hover_text(if zh {
        "返回启动界面"
    } else {
        "Return to Launch Screen"
    });

    // 2. Brand lockup
    ui.painter().text(
        Pos2::new(full.left() + 48.0, p_y(120.0)),
        Align2::LEFT_TOP,
        "llama.cpp",
        FontId::proportional(24.0),
        pal.text_primary,
    );
    ui.painter().text(
        Pos2::new(full.left() + 48.0, p_y(150.0)),
        Align2::LEFT_TOP,
        "Launcher",
        FontId::proportional(24.0),
        pal.accent,
    );
    ui.painter().text(
        Pos2::new(full.left() + 48.0, p_y(187.0)),
        Align2::LEFT_TOP,
        concat!("v", env!("CARGO_PKG_VERSION")),
        FontId::proportional(15.5),
        pal.text_dim,
    );

    // 3. Primary `"▶ 预设管理"`
    let presets_rect = Rect::from_min_size(
        Pos2::new(full.left() + 24.0, p_y(222.0)),
        Vec2::new(200.0, 42.0),
    );
    let presets_resp = ui.interact(presets_rect, Id::new("sb_presets_hdr"), Sense::click());
    let is_presets = wc.shell.active_page == NavPage::Presets;
    paint_play_triangle(
        ui.painter(),
        Pos2::new(full.left() + 36.0, presets_rect.center().y + 1.0),
        16.0,
        if is_presets {
            pal.accent
        } else {
            pal.text_primary
        },
    );
    ui.painter().text(
        Pos2::new(full.left() + 56.0, presets_rect.center().y),
        Align2::LEFT_CENTER,
        NavPage::Presets.module_title(wc.lang),
        FontId::proportional(28.0),
        if is_presets || presets_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_soft
        },
    );
    if presets_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if presets_resp.clicked() {
        wc.shell.set_page(NavPage::Presets);
    }

    // 4. Preset pill + Save button
    let drop_rect = Rect::from_min_size(
        Pos2::new(full.left() + 33.0, p_y(279.0)),
        Vec2::new(137.0, 31.0),
    );
    ctx.data_mut(|d| d.insert_temp(Id::new("sb_drop_rect"), drop_rect));
    let drop_resp = ui.interact(drop_rect, Id::new("sb_preset_drop"), Sense::click());
    ui.painter()
        .rect_filled(drop_rect, CornerRadius::same(10), pal.pill_dark);
    if wc.shell.sidebar_preset_dropdown_open || drop_resp.hovered() || !pal.dark {
        let stroke_col = if wc.shell.sidebar_preset_dropdown_open || drop_resp.hovered() {
            pal.accent
        } else {
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 145)
        };
        ui.painter().rect_stroke(
            drop_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, stroke_col),
            egui::StrokeKind::Inside,
        );
    }

    let active_idx = wc.shell.active_preset_index(wc.settings);
    let (dot_col, short_name) = match active_idx {
        Some(idx) => {
            let p = &wc.settings.presets[idx];
            (
                preset_display_color(p, idx),
                truncate_chars(&preset_model_short_label(p), 10),
            )
        }
        None => (
            pal.text_dim,
            truncate_chars(i18n::t(Key::V3SelectPresetOrModel, wc.lang), 10),
        ),
    };
    ui.painter().circle_filled(
        Pos2::new(drop_rect.left() + 10.0, drop_rect.center().y),
        3.0,
        dot_col,
    );
    let sb_text_col = pal.pill_text();
    ui.painter().text(
        Pos2::new(drop_rect.left() + 18.0, drop_rect.center().y),
        Align2::LEFT_CENTER,
        short_name,
        FontId::proportional(13.0),
        sb_text_col,
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(drop_rect.right() - 12.0, drop_rect.center().y),
        8.5,
        if wc.shell.sidebar_preset_dropdown_open {
            ChevronDir::Up
        } else {
            ChevronDir::Down
        },
        Stroke::new(1.5, sb_text_col),
    );
    if drop_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if drop_resp.clicked() && !wc.settings.presets.is_empty() {
        wc.shell.sidebar_preset_dropdown_open = !wc.shell.sidebar_preset_dropdown_open;
    }

    // Save button (`x=178, w=35, h=31`)
    let save_rect = Rect::from_min_size(
        Pos2::new(full.left() + 178.0, p_y(279.0)),
        Vec2::new(35.0, 31.0),
    );
    let flash_until = ctx
        .data(|d| d.get_temp::<f64>(Id::new("sb_save_flash_until")))
        .unwrap_or(-10.0);
    let save_flashing = now < flash_until;
    let save_fill = if save_flashing {
        pal.ok_green
    } else {
        pal.pill_dark
    };
    let save_resp = ui.interact(save_rect, Id::new("sb_save_btn_exact"), Sense::click());
    ui.painter()
        .rect_filled(save_rect, CornerRadius::same(10), save_fill);
    if save_resp.hovered() || (!pal.dark && !save_flashing) {
        let st_col = if save_resp.hovered() {
            if pal.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 130)
            } else {
                pal.accent
            }
        } else {
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 145)
        };
        ui.painter().rect_stroke(
            save_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, st_col),
            egui::StrokeKind::Inside,
        );
    }
    if save_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        save_rect.center(),
        Align2::CENTER_CENTER,
        if zh { "保存" } else { "Save" },
        FontId::proportional(11.5),
        if save_flashing {
            Color32::WHITE
        } else {
            pal.pill_text()
        },
    );
    if save_resp.clicked() {
        if let Some(idx) = active_idx {
            let old = &wc.settings.presets[idx];
            let name = old.name.clone();
            let color = old.color.clone();
            let imported = old.imported;
            let imported_decl = old.imported_decl.clone();
            let mut updated = Preset::from_settings(wc.settings, name);
            updated.color = color;
            updated.imported = imported;
            updated.imported_decl = imported_decl;
            wc.settings.presets[idx] = updated;
        }
        let _ = wc.settings_manager.save(wc.settings);
        ctx.data_mut(|d| d.insert_temp(Id::new("sb_save_flash_until"), now + 1.0));
        wc.shell.push_toast(
            if zh {
                "已保存当前配置与预设"
            } else {
                "Saved config & preset"
            },
            now,
        );
    }

    // 5. Dynamic Flowing Accordion Tree
    let mut active_dot_y: Option<f32> = None;
    let mut cur_y = p_y(333.0);

    // --- Group 0: 服务配置 ---
    let exp_svc = anim_spring(
        &ctx,
        Id::new("sb_exp_svc"),
        if wc.shell.accordion[0] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    draw_nav_group_header(
        ui,
        Pos2::new(full.left() + 30.0, cur_y),
        NavPage::Server.module_title(wc.lang),
        wc.shell.accordion[0],
        Id::new("grp_service"),
        pal,
        |p, r| {
            paint_service_icon(
                p,
                Rect::from_min_size(r.min, Vec2::new(22.0, 15.0)),
                pal.text_soft,
            )
        },
        || wc.shell.accordion[0] = !wc.shell.accordion[0],
    );
    cur_y += 30.0;
    let svc_sub_h = 54.0 * exp_svc;
    if exp_svc > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, svc_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_svc * 255.0).round() as u8;
        let items = [
            (
                NavPage::Server,
                i18n::t(Key::NavServer, wc.lang),
                "nav_server",
            ),
            (NavPage::RemoteRpc, i18n::t(Key::NavRpc, wc.lang), "nav_rpc"),
        ];
        for (k, (page, label, nid)) in items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                label,
                wc.shell.active_page == *page,
                Id::new(*nid),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.active_page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += svc_sub_h + 6.0;

    // --- Group 1: 模型配置 ---
    let exp_mod = anim_spring(
        &ctx,
        Id::new("sb_exp_mod"),
        if wc.shell.accordion[1] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let mod_icon_pos = Pos2::new(full.left() + 31.0, cur_y);
    paint_model_icon_tex(
        &ctx,
        wc.icons,
        ui.painter(),
        Rect::from_min_size(mod_icon_pos, Vec2::new(19.0, 20.0)),
        pal.text_soft,
    );
    draw_nav_group_header(
        ui,
        mod_icon_pos,
        NavPage::Model.module_title(wc.lang),
        wc.shell.accordion[1],
        Id::new("grp_model"),
        pal,
        |_, _| {},
        || wc.shell.accordion[1] = !wc.shell.accordion[1],
    );
    cur_y += 30.0;
    let mod_sub_h = 80.0 * exp_mod;
    if exp_mod > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, mod_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_mod * 255.0).round() as u8;
        let items = [
            (NavPage::Model, i18n::t(Key::TabModel, wc.lang), "nav_model"),
            (
                NavPage::Params,
                i18n::t(Key::TabParams, wc.lang),
                "nav_params",
            ),
            (NavPage::Mcp, i18n::t(Key::TabMcp, wc.lang), "nav_mcp"),
        ];
        for (k, (page, label, nid)) in items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                label,
                wc.shell.active_page == *page,
                Id::new(*nid),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.active_page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += mod_sub_h + 6.0;

    // --- Group 2: 日志管理 ---
    let exp_logs = anim_spring(
        &ctx,
        Id::new("sb_exp_logs"),
        if wc.shell.accordion[2] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    draw_nav_group_header(
        ui,
        Pos2::new(full.left() + 33.0, cur_y),
        NavPage::ServerLogs.module_title(wc.lang),
        wc.shell.accordion[2],
        Id::new("grp_logs"),
        pal,
        |p, r| {
            paint_logs_icon(
                p,
                Rect::from_min_size(r.min + Vec2::new(0.0, 2.0), Vec2::new(17.0, 15.0)),
                pal.text_soft,
            )
        },
        || wc.shell.accordion[2] = !wc.shell.accordion[2],
    );
    cur_y += 30.0;
    let logs_sub_h = 80.0 * exp_logs;
    if exp_logs > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, logs_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_logs * 255.0).round() as u8;
        let items = [
            (
                NavPage::ServerLogs,
                i18n::t(Key::TabLog, wc.lang),
                "nav_srv_logs",
            ),
            (
                NavPage::RpcLogs,
                i18n::t(Key::TabRpcLog, wc.lang),
                "nav_rpc_logs",
            ),
            (
                NavPage::LaunchCommand,
                i18n::t(Key::TabCommands, wc.lang),
                "nav_cli",
            ),
        ];
        for (k, (page, label, nid)) in items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                label,
                wc.shell.active_page == *page,
                Id::new(*nid),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.active_page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += logs_sub_h + 6.0;

    // --- Group 3: 编译配置 ---
    let exp_build = anim_spring(
        &ctx,
        Id::new("sb_exp_build"),
        if wc.shell.accordion[3] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let build_hdr_rect = Rect::from_min_size(
        Pos2::new(full.left() + 24.0, cur_y - 4.0),
        Vec2::new(196.0, 28.0),
    );
    let build_hdr_resp = ui.interact(build_hdr_rect, Id::new("grp_build_hdr"), Sense::click());
    paint_wrench_icon(
        &ctx,
        wc.icons,
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(full.left() + 29.0, build_hdr_rect.center().y - 11.5),
            Vec2::splat(23.0),
        ),
        pal.text_soft,
    );
    ui.painter().text(
        Pos2::new(full.left() + 61.0, build_hdr_rect.center().y),
        Align2::LEFT_CENTER,
        NavPage::Build.module_title(wc.lang),
        FontId::proportional(19.5),
        if build_hdr_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_soft
        },
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(full.left() + 160.0, build_hdr_rect.center().y),
        9.5,
        if wc.shell.accordion[3] {
            ChevronDir::Down
        } else {
            ChevronDir::Right
        },
        Stroke::new(1.6, pal.text_muted),
    );
    if build_hdr_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if build_hdr_resp.clicked() {
        wc.shell.accordion[3] = !wc.shell.accordion[3];
    }
    cur_y += 30.0;
    let build_sub_h = 54.0 * exp_build;
    if exp_build > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, build_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_build * 255.0).round() as u8;
        let items = [
            (
                NavPage::Build,
                i18n::t(Key::NavBuild, wc.lang),
                "nav_build_main",
            ),
            (
                NavPage::BuildLogs,
                i18n::t(Key::NavBuildLog, wc.lang),
                "nav_build_logs",
            ),
        ];
        for (k, (page, label, nid)) in items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                label,
                wc.shell.active_page == *page,
                Id::new(*nid),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.active_page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += build_sub_h;

    // --- Group 4: 设置 ---
    let set_y = cur_y.max(p_y(771.0)).min(full.bottom() - 44.0);
    let set_rect =
        Rect::from_min_size(Pos2::new(full.left() + 24.0, set_y), Vec2::new(196.0, 34.0));
    let set_resp = ui.interact(set_rect, Id::new("nav_settings"), Sense::click());
    let set_active = wc.shell.active_page == NavPage::Settings;
    paint_settings_icon_tex(
        &ctx,
        wc.icons,
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(full.left() + 31.0, set_rect.center().y - 9.5),
            Vec2::splat(19.0),
        ),
        if set_active {
            pal.accent
        } else {
            pal.text_soft
        },
    );
    ui.painter().text(
        Pos2::new(full.left() + 61.0, set_rect.center().y),
        Align2::LEFT_CENTER,
        NavPage::Settings.module_title(wc.lang),
        FontId::proportional(19.5),
        if set_active {
            pal.accent
        } else {
            pal.text_soft
        },
    );
    if set_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if set_resp.clicked() {
        wc.shell.set_page(NavPage::Settings);
    }

    if let Some(target_y) = active_dot_y {
        let dot_y = anim_spring(&ctx, Id::new("sb_active_dot_y"), target_y);
        ui.painter()
            .circle_filled(Pos2::new(full.left() + 50.0, dot_y), 3.0, pal.accent);
    }
}

fn draw_nav_group_header(
    ui: &mut Ui,
    pos: Pos2,
    title: &str,
    expanded: bool,
    id: Id,
    pal: &Palette,
    paint_icon: impl FnOnce(&egui::Painter, Rect),
    on_toggle: impl FnOnce(),
) {
    let rect = Rect::from_min_size(pos - Vec2::new(6.0, 4.0), Vec2::new(196.0, 28.0));
    let resp = ui.interact(rect, id, Sense::click());
    paint_icon(
        ui.painter(),
        Rect::from_min_size(pos + Vec2::new(0.0, 2.0), Vec2::new(20.0, 17.0)),
    );
    ui.painter().text(
        Pos2::new(pos.x + 30.0, pos.y + 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(19.5),
        if resp.hovered() {
            pal.text_primary
        } else {
            pal.text_soft
        },
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(pos.x + 128.0, pos.y + 10.0),
        9.5,
        if expanded {
            ChevronDir::Down
        } else {
            ChevronDir::Right
        },
        Stroke::new(1.6, pal.text_muted),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        on_toggle();
    }
}

fn draw_nav_subitem_alpha(
    ui: &mut Ui,
    pos: Pos2,
    title: &str,
    active: bool,
    id: Id,
    pal: &Palette,
    alpha: u8,
) -> bool {
    let rect = Rect::from_min_size(pos - Vec2::new(8.0, 2.0), Vec2::new(160.0, 24.0));
    let resp = ui.interact(rect, id, Sense::click());
    let base = if active {
        pal.accent
    } else if resp.hovered() {
        pal.text_soft
    } else {
        pal.text_muted
    };
    let col = Color32::from_rgba_unmultiplied(
        base.r(),
        base.g(),
        base.b(),
        ((base.a() as u16 * alpha as u16) / 255) as u8,
    );
    ui.painter().text(
        Pos2::new(pos.x, pos.y + 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.5),
        col,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

// ===========================================================================
// Top Header Overlay & Anchor Carousel
// ===========================================================================
fn page_anchors(page: NavPage, is_kvmem: bool, zh: bool) -> &'static [&'static str] {
    match (page, zh) {
        (NavPage::Presets, true) => &["常用预设", "引入/临时"],
        (NavPage::Presets, false) => &["Common", "Imported"],
        (NavPage::Server, true) => &["配置", "网络", "功能", "API安全/部署"],
        (NavPage::Server, false) => &["Config", "Network", "Features", "API Security"],
        (NavPage::RemoteRpc, true) => &["RPC客户端配置", "缓存"],
        (NavPage::RemoteRpc, false) => &["RPC Client", "Cache"],
        (NavPage::Model, true) => &["模型文件夹", "模型文件", "mmproj", "DFlash"],
        (NavPage::Model, false) => &["Model Dir", "GGUF Files", "mmproj", "DFlash"],
        (NavPage::Params, true) if is_kvmem => &[
            "上下文与批次",
            "思考与对话",
            "GPU与设备",
            "KV缓存",
            "KVMem",
            "投机解码",
            "多模态",
            "线程",
            "采样参数",
            "采样器扩展",
            "结构化输出",
            "长上下文",
            "适配器",
            "运行时",
            "模型加载",
            "嵌入重排",
        ],
        (NavPage::Params, true) => &[
            "上下文与批次",
            "思考与对话",
            "GPU与设备",
            "KV缓存",
            "投机解码",
            "多模态",
            "线程",
            "采样参数",
            "采样器扩展",
            "结构化输出",
            "长上下文",
            "适配器",
            "运行时",
            "模型加载",
            "嵌入重排",
        ],
        (NavPage::Params, false) if is_kvmem => &[
            "Context",
            "Thinking",
            "GPU",
            "KV Cache",
            "KVMem",
            "Speculative",
            "Multimodal",
            "Threads",
            "Sampling",
            "Samplers",
            "Structured",
            "Long Ctx",
            "Adapters",
            "Runtime",
            "Loading",
            "Embedding",
        ],
        (NavPage::Params, false) => &[
            "Context",
            "Thinking",
            "GPU",
            "KV Cache",
            "Speculative",
            "Multimodal",
            "Threads",
            "Sampling",
            "Samplers",
            "Structured",
            "Long Ctx",
            "Adapters",
            "Runtime",
            "Loading",
            "Embedding",
        ],
        (NavPage::Mcp, true) => &["MCP 设置", "MCP 服务器"],
        (NavPage::Mcp, false) => &["MCP Settings", "MCP Servers"],
        (NavPage::ServerLogs, true) => &["服务器日志"],
        (NavPage::ServerLogs, false) => &["Server Logs"],
        (NavPage::RpcLogs, true) => &["远程调用日志"],
        (NavPage::RpcLogs, false) => &["RPC Logs"],
        (NavPage::LaunchCommand, true) => &["启动命令"],
        (NavPage::LaunchCommand, false) => &["CLI Command"],
        (NavPage::Build, true) => &["环境检测", "源码拉取", "CMake选项", "开始编译"],
        (NavPage::Build, false) => &["Environment", "Git Source", "CMake Options", "Build"],
        (NavPage::BuildLogs, true) => &["llama.cpp 编译日志"],
        (NavPage::BuildLogs, false) => &["Build Logs"],
        (NavPage::Settings, true) => &["常规与启动器", "主题外观", "调试与服务", "关于与更新"],
        (NavPage::Settings, false) => &["General", "Appearance", "Debug & Service", "About"],
    }
}

fn get_active_anchor_for_page(shell: &UiShellState) -> usize {
    match shell.active_page {
        NavPage::Presets => shell.presets_tab,
        NavPage::Server => shell.server_anchor_idx,
        NavPage::RemoteRpc => shell.rpc_anchor_idx,
        NavPage::Model => shell.model_anchor_idx,
        NavPage::Params => shell.params_anchor_idx,
        NavPage::Mcp => shell.mcp_anchor_idx,
        NavPage::Build => shell.build_anchor_idx,
        NavPage::Settings => shell.settings_anchor_idx,
        _ => 0,
    }
}

fn set_active_anchor_for_page(shell: &mut UiShellState, idx: usize) {
    match shell.active_page {
        NavPage::Presets => shell.presets_tab = idx.min(1),
        NavPage::Server => shell.server_anchor_idx = idx,
        NavPage::RemoteRpc => shell.rpc_anchor_idx = idx,
        NavPage::Model => shell.model_anchor_idx = idx,
        NavPage::Params => shell.params_anchor_idx = idx,
        NavPage::Mcp => shell.mcp_anchor_idx = idx,
        NavPage::Build => shell.build_anchor_idx = idx,
        NavPage::Settings => shell.settings_anchor_idx = idx,
        _ => {}
    }
}

fn draw_top_header_overlay(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
    layout: &WorkbenchLayoutMetrics,
    section_offsets: &[f32],
    scroll_id: Id,
) {
    let ctx = ui.ctx().clone();
    let zh = matches!(*wc.lang, Language::Zh);
    let is_kvmem = wc.settings.llama_cpp_type_effective().is_kvmem();
    let header_rect = Rect::from_min_max(
        Pos2::new(full.left() + SIDEBAR_W, full.top()),
        Pos2::new(layout.scrollbar_x - 4.0, full.top() + 123.0),
    );

    let bg_solid = pal.bg_window;
    let c90 = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 230);
    let c55 = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 140);
    let c18 = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 46);
    let bg_clear = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 0);
    paint_vertical_gradient(
        ui.painter(),
        header_rect,
        &[
            (0.0, bg_solid),
            (0.68, bg_solid),
            (0.78, c90),
            (0.88, c55),
            (0.95, c18),
            (1.0, bg_clear),
        ],
    );

    let hdr_cy = full.top() + 62.0;
    let mod_title = wc.shell.active_page.module_title(wc.lang);
    let mod_galley = ui.painter().layout_no_wrap(
        mod_title.into(),
        FontId::proportional(24.0),
        pal.text_primary,
    );
    let title_pos = Pos2::new(full.left() + 306.0, hdr_cy);
    ui.painter().text(
        title_pos,
        Align2::LEFT_CENTER,
        mod_title,
        FontId::proportional(24.0),
        pal.text_primary,
    );

    let search_rect = Rect::from_center_size(
        Pos2::new(title_pos.x + mod_galley.size().x + 22.0, hdr_cy + 1.0),
        Vec2::splat(17.5),
    );
    let search_resp = ui.interact(
        search_rect.expand(5.0),
        Id::new("hdr_search_btn"),
        Sense::click(),
    );
    paint_search_icon(
        ui.painter(),
        search_rect,
        if wc.shell.search_popup_open || search_resp.hovered() {
            pal.accent
        } else {
            pal.text_soft
        },
    );
    if search_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if search_resp.clicked() || ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
        wc.shell.search_popup_open = !wc.shell.search_popup_open;
    }

    // Centered Anchor Carousel (`center_x = 733`)
    let anchors = page_anchors(wc.shell.active_page, is_kvmem, zh);
    let active_idx = get_active_anchor_for_page(wc.shell).min(anchors.len().saturating_sub(1));
    let spring_idx = anim_spring(
        &ctx,
        Id::new(("hdr_carousel_idx", wc.shell.active_page)),
        active_idx as f32,
    )
    .clamp(0.0, (anchors.len().saturating_sub(1)) as f32);

    let center_x = layout.anchor_center_x;
    let ul_rect = Rect::from_min_size(
        Pos2::new(center_x - 11.0, hdr_cy + 19.0),
        Vec2::new(22.0, 3.0),
    );
    ui.painter()
        .rect_filled(ul_rect, CornerRadius::same(2), pal.accent);

    let mut item_widths: Vec<f32> = Vec::with_capacity(anchors.len());
    let mut item_sizes: Vec<f32> = Vec::with_capacity(anchors.len());
    for (i, &lbl) in anchors.iter().enumerate() {
        let closeness = (1.0 - (spring_idx - i as f32).abs()).clamp(0.0, 1.0);
        let fsize = lerp(12.0, 24.0, closeness);
        let g =
            ui.painter()
                .layout_no_wrap(lbl.into(), FontId::proportional(fsize), pal.text_primary);
        item_widths.push(g.size().x);
        item_sizes.push(fsize);
    }

    const ANCHOR_GAP: f32 = 26.0;
    let mut raw_centers = vec![0.0_f32; anchors.len()];
    for i in 1..anchors.len() {
        raw_centers[i] =
            raw_centers[i - 1] + 0.5 * item_widths[i - 1] + ANCHOR_GAP + 0.5 * item_widths[i];
    }
    let idx_lo = (spring_idx.floor() as usize).min(anchors.len().saturating_sub(1));
    let idx_hi = (spring_idx.ceil() as usize).min(anchors.len().saturating_sub(1));
    let frac = spring_idx - idx_lo as f32;
    let anchor_shift = lerp(raw_centers[idx_lo], raw_centers[idx_hi], frac);

    for (i, &lbl) in anchors.iter().enumerate() {
        let cx = center_x + (raw_centers[i] - anchor_shift);
        if cx < title_pos.x + mod_galley.size().x + 58.0 || cx > layout.scrollbar_x - 24.0 {
            continue;
        }
        let closeness = (1.0 - (spring_idx - i as f32).abs()).clamp(0.0, 1.0);
        let cy = lerp(hdr_cy + 2.0, hdr_cy, closeness);
        let fsize = item_sizes[i];
        let col = lerp_color(pal.text_muted, pal.text_primary, closeness);

        let hit = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(item_widths[i] + 18.0, 32.0));
        let resp = ui.interact(
            hit,
            Id::new(("hdr_anchor", wc.shell.active_page, i)),
            Sense::click(),
        );
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            set_active_anchor_for_page(wc.shell, i);
            if wc.shell.active_page == NavPage::Presets {
                wc.shell.presets_tab = i.min(1);
            } else if let Some(&off) = section_offsets.get(i) {
                ctx.data_mut(|d| d.insert_temp(scroll_id.with("target_y"), off));
                ctx.request_repaint();
            }
        }
        ui.painter().text(
            Pos2::new(cx, cy),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(fsize),
            col,
        );
    }

    if wc.shell.search_popup_open {
        draw_header_search_popup(
            ui,
            wc,
            pal,
            Pos2::new(title_pos.x, full.top() + 92.0),
            search_rect.expand(6.0),
        );
    }
}

fn draw_header_search_popup(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    origin: Pos2,
    search_btn_rect: Rect,
) {
    let ctx = ui.ctx().clone();
    let is_kvmem = wc.settings.llama_cpp_type_effective().is_kvmem();
    let results = search_index::search(wc.lang, &wc.shell.search_query, is_kvmem);

    let area_out = egui::Area::new(Id::new("hdr_search_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(origin)
        .show(&ctx, |ui| {
            egui::Frame::NONE
                .fill(pal.bg_card)
                .stroke(Stroke::new(1.0, pal.accent))
                .corner_radius(CornerRadius::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                })
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(480.0);
                    figma_input_box(
                        ui,
                        Id::new("hdr_search_input"),
                        &mut wc.shell.search_query,
                        480.0,
                        i18n::t(Key::V3GlobalSearchHint, wc.lang),
                        pal,
                    );
                    ui.add_space(8.0);
                    ScrollArea::vertical()
                        .id_salt("hdr_search_scroll")
                        .max_height(264.0)
                        .show(ui, |ui| {
                            if results.is_empty() {
                                ui.label(
                                    egui::RichText::new(i18n::t(
                                        Key::V3GlobalSearchNoResults,
                                        wc.lang,
                                    ))
                                    .size(12.5)
                                    .color(pal.text_muted),
                                );
                                return;
                            }
                            for (idx, item) in results.iter().enumerate() {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(470.0, 30.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(7),
                                        pal.pill_dark,
                                    );
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let title_col = if resp.hovered() {
                                    pal.pill_text()
                                } else {
                                    pal.text_primary
                                };
                                let sub_col = if resp.hovered() {
                                    if pal.dark {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 210)
                                    } else {
                                        pal.text_soft
                                    }
                                } else {
                                    pal.text_muted
                                };
                                let sub_font = FontId::proportional(10.5);
                                let sub_galley = ui.painter().layout_no_wrap(
                                    item.module_sub.into(),
                                    sub_font,
                                    sub_col,
                                );
                                let sub_w = sub_galley.size().x;
                                let title_max_w = (r.width() - 18.0 - sub_w - 16.0).max(80.0);
                                let title_font = FontId::proportional(12.5);
                                let clipped_title = fit_text_to_width(
                                    ui.painter(),
                                    item.title,
                                    &title_font,
                                    title_max_w,
                                );
                                let row_painter =
                                    ui.painter().with_clip_rect(r.shrink2(Vec2::new(4.0, 0.0)));
                                row_painter.text(
                                    Pos2::new(r.left() + 10.0, r.center().y),
                                    Align2::LEFT_CENTER,
                                    clipped_title,
                                    title_font,
                                    title_col,
                                );
                                row_painter.galley(
                                    Pos2::new(
                                        r.right() - 8.0 - sub_w,
                                        r.center().y - sub_galley.size().y * 0.5,
                                    ),
                                    sub_galley,
                                    sub_col,
                                );
                                if resp.clicked() {
                                    wc.shell.set_page(item.page);
                                    set_active_anchor_for_page(wc.shell, item.section_idx);
                                    wc.shell.pending_jump_anchor = Some(item.section_idx);
                                    if !item.highlight_query.is_empty() {
                                        wc.shell.search_query = item.highlight_query.to_string();
                                    }
                                    wc.shell.search_popup_open = false;
                                }
                                let _ = idx;
                            }
                        });
                });
        });

    let clicked_outside = ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            return true;
        }
        if i.pointer.primary_pressed() {
            if let Some(pos) = i.pointer.interact_pos() {
                return !area_out.response.rect.contains(pos) && !search_btn_rect.contains(pos);
            }
        }
        false
    });
    if clicked_outside {
        wc.shell.search_popup_open = false;
    }
}

// ===========================================================================
// Right Telemetry & Action Rail (`x: 1182, w: 84`)
// ===========================================================================
fn draw_right_rail(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
    x: f32,
    now: f64,
) {
    let sy = (full.height() / DESIGN_H).clamp(0.75, 1.35);
    let zh = matches!(*wc.lang, Language::Zh);

    let cpu = Some(wc.telemetry.cpu_percent.round().clamp(0.0, 100.0) as u32);
    let ram = Some(wc.telemetry.ram_percent.round().clamp(0.0, 100.0) as u32);
    let gpu = wc
        .telemetry
        .gpu_percent
        .map(|v| v.round().clamp(0.0, 100.0) as u32);
    let vram = wc
        .telemetry
        .vram_percent
        .map(|v| v.round().clamp(0.0, 100.0) as u32);

    let metrics = [("CPU", cpu), ("RAM", ram), ("GPU", gpu), ("VRAM", vram)];
    for (idx, &(lbl, val)) in metrics.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(x, full.top() + (79.0 + (idx as f32) * 62.0) * sy),
            Vec2::new(RAIL_W, 55.0),
        );
        figma_rail_metric_card(ui.painter(), rect, lbl, val, pal);
    }

    let running_stacked = i18n::t(Key::V3RunningTwoLines, wc.lang);
    let idle_lbl = i18n::t(Key::V3StartShort, wc.lang);

    let rpc_rect =
        Rect::from_min_size(Pos2::new(x, full.bottom() - 221.0), Vec2::new(RAIL_W, 89.0));
    let rpc_active = matches!(
        wc.rpc_manager.state(),
        RpcState::Running | RpcState::Starting
    );
    if figma_rail_action_tile(
        ui,
        Id::new("rail_rpc_btn"),
        rpc_rect,
        "RPC",
        rpc_active,
        running_stacked,
        idle_lbl,
        pal,
    ) {
        if !rpc_active {
            try_start_rpc(wc, now, false);
        } else {
            wc.rpc_manager.stop();
        }
    }

    let srv_rect =
        Rect::from_min_size(Pos2::new(x, full.bottom() - 110.0), Vec2::new(RAIL_W, 89.0));
    let srv_active = matches!(
        wc.server_manager.state(),
        ServerState::Starting | ServerState::Running
    );
    if figma_rail_action_tile(
        ui,
        Id::new("rail_srv_btn"),
        srv_rect,
        "Server",
        srv_active,
        running_stacked,
        idle_lbl,
        pal,
    ) {
        if !srv_active {
            if wc.settings.model_path.as_os_str().is_empty() {
                wc.shell
                    .push_toast(i18n::t(Key::V3NoModelSelected, wc.lang), now);
            } else {
                let eff = wc.shell.effective_settings_for_launch(wc.settings);
                wc.server_manager.start(&eff);
                wc.shell.running_since = None;
                wc.shell.transition_to_launch(now);
            }
        } else {
            // 运行时点击跳转到启动/运行控制页，在里面点击「停止」
            let _ = zh;
            wc.shell.transition_to_launch(now);
        }
    }
}

// ===========================================================================
// Sidebar Preset Dropdown Popup (25-char auto-fit)
// ===========================================================================
fn draw_sidebar_preset_popup(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
) {
    if !wc.shell.sidebar_preset_dropdown_open {
        return;
    }
    if wc.settings.presets.is_empty() {
        wc.shell.sidebar_preset_dropdown_open = false;
        return;
    }
    let ctx = ui.ctx().clone();
    let sy = (full.height() / DESIGN_H).clamp(0.75, 1.35);
    let pos = Pos2::new(full.left() + 33.0, full.top() + 314.0 * sy);
    let drop_rect = ctx
        .data(|d| d.get_temp::<Rect>(Id::new("sb_drop_rect")))
        .unwrap_or(Rect::NOTHING);

    let mut display_labels: Vec<String> = Vec::with_capacity(wc.settings.presets.len());
    let mut max_text_w = 136.0_f32;
    let mut common_indices: Vec<usize> = Vec::new();
    let mut temp_indices: Vec<usize> = Vec::new();
    for (i, p) in wc.settings.presets.iter().enumerate() {
        let disp = truncate_chars(&format!("{} · {}", p.name, preset_model_short_label(p)), 26);
        let galley =
            ui.painter()
                .layout_no_wrap(disp.clone(), FontId::proportional(12.0), pal.text_primary);
        max_text_w = max_text_w.max(galley.size().x);
        display_labels.push(disp);
        if p.imported {
            temp_indices.push(i);
        } else {
            common_indices.push(i);
        }
    }
    let menu_w = (max_text_w + 36.0).clamp(192.0, 320.0);
    let active_idx = wc.shell.active_preset_index(wc.settings);
    let has_both_groups = !common_indices.is_empty() && !temp_indices.is_empty();
    let avail_h = (full.bottom() - pos.y - 8.0).max(120.0);

    let area_out = egui::Area::new(Id::new("sb_preset_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(&ctx, |ui| {
            // Area 会记住上一次打开时的尺寸；每帧按当前内容和窗口空间重设可用上限，
            // 否则预设增删后弹窗高度/宽度会被旧尺寸锁死（内容只能滚动）。
            let gap = ui.spacing().item_spacing.y;
            // 最多完整显示 10 项：标题 20 + 10 行 28 + 10 处行间距；
            // 两组都存在时再加分组间距/分隔线(6)/第二个标题及其间距。
            let list_max_h = 20.0
                + 28.0 * 10.0
                + gap * 10.0
                + if has_both_groups {
                    4.0 + 6.0 + 2.0 + 20.0 + gap * 2.0
                } else {
                    0.0
                };
            ui.set_max_width(menu_w + 16.0);
            ui.set_max_height(avail_h);
            egui::Frame::NONE
                .fill(pal.bg_card)
                .stroke(Stroke::new(1.0, pal.accent))
                .corner_radius(CornerRadius::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                })
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(menu_w);
                    ScrollArea::vertical()
                        .id_salt("sb_preset_menu_scroll")
                        .max_height(list_max_h)
                        .show(ui, |ui| {
                            let groups: [(&str, &[usize]); 2] = [
                                (i18n::t(Key::V3PresetCommonTab, wc.lang), &common_indices),
                                (i18n::t(Key::V3PresetTempTab, wc.lang), &temp_indices),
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
                                let (hr, _) =
                                    ui.allocate_exact_size(Vec2::new(menu_w, 20.0), Sense::hover());
                                ui.painter().text(
                                    Pos2::new(hr.left() + 8.0, hr.center().y),
                                    Align2::LEFT_CENTER,
                                    group_title,
                                    FontId::proportional(10.5),
                                    pal.text_dim,
                                );
                                for &i in idxs {
                                    let label = &display_labels[i];
                                    let sel = active_idx == Some(i);
                                    let (r, resp) = ui.allocate_exact_size(
                                        Vec2::new(menu_w, 28.0),
                                        Sense::click(),
                                    );
                                    if sel {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(7),
                                            pal.pill_dark,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(7),
                                            pal.bg_hover,
                                        );
                                    }
                                    let dot_col = preset_display_color(&wc.settings.presets[i], i);
                                    ui.painter().circle_filled(
                                        Pos2::new(r.left() + 10.0, r.center().y),
                                        3.5,
                                        dot_col,
                                    );
                                    let tc = if sel {
                                        pal.pill_text()
                                    } else {
                                        pal.text_primary
                                    };
                                    ui.painter().text(
                                        Pos2::new(r.left() + 20.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(12.0),
                                        tc,
                                    );
                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        wc.shell.select_preset(wc.settings, i);
                                        wc.shell.sidebar_preset_dropdown_open = false;
                                    }
                                }
                            }
                        });
                });
        });

    let close_menu = ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            return true;
        }
        if i.pointer.primary_pressed() {
            if let Some(pt) = i.pointer.interact_pos() {
                return !area_out.response.rect.contains(pt) && !drop_rect.contains(pt);
            }
        }
        false
    });
    if close_menu {
        wc.shell.sidebar_preset_dropdown_open = false;
    }
}

// ===========================================================================
// Global Modals (Download 5s Warning / RPC Conflict / About) & Toast
// ===========================================================================
fn draw_workbench_modals(ui: &mut Ui, wc: &mut WorkbenchContext<'_>, pal: &Palette, now: f64) {
    let ctx = ui.ctx().clone();
    let zh = matches!(*wc.lang, Language::Zh);

    // 1. Online Download 5s countdown confirmation
    if wc.shell.download_warning_open {
        let elapsed = (now - wc.shell.download_warning_opened_at).max(0.0);
        let remaining = (5.0 - elapsed).max(0.0);
        let can_confirm = remaining <= 0.0;
        if !can_confirm {
            ctx.request_repaint();
        }
        let mut trigger_dl = false;
        let should_close = figma_dialog(
            &ctx,
            "wb_download_warn_dialog",
            i18n::t(Key::WarningLlamaCppUpdateTitle, wc.lang),
            476.0,
            260.0,
            pal,
            |ui, _| {
                ui.horizontal_top(|ui| {
                    let (ico_r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    paint_warning_triangle(ui.painter(), ico_r.center(), 20.0, pal.warn_yellow);
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(i18n::t(Key::WarningLlamaCppUpdateMessage, wc.lang))
                            .size(13.5)
                            .color(pal.warn_yellow),
                    );
                });
                ui.add_space(12.0);
                ui.checkbox(
                    &mut wc.shell.download_warning_dont_ask,
                    egui::RichText::new(i18n::t(Key::V3DownloadWarnDontShowAgain, wc.lang))
                        .size(13.0)
                        .color(pal.text_soft),
                );
            },
            |ui| {
                let mut close = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm_lbl = if can_confirm {
                        i18n::t(Key::V3DownloadWarnConfirm, wc.lang).to_string()
                    } else {
                        format!(
                            "{} ({}s)",
                            i18n::t(Key::V3DownloadWarnConfirm, wc.lang),
                            remaining.ceil() as u64
                        )
                    };
                    if figma_auto_pill(
                        ui,
                        Id::new("dl_warn_confirm"),
                        &confirm_lbl,
                        true,
                        can_confirm,
                        pal,
                    )
                    .clicked()
                    {
                        trigger_dl = true;
                        close = true;
                    }
                    if figma_auto_pill(
                        ui,
                        Id::new("dl_warn_cancel"),
                        i18n::t(Key::BtnCancel, wc.lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
                close
            },
        );
        if trigger_dl {
            if wc.shell.download_warning_dont_ask {
                wc.settings.skip_download_warning = true;
                let _ = wc.settings_manager.save(wc.settings);
            }
            let variant = DownloadVariant::from_settings_with_gpu_target(
                &wc.settings.download_variant,
                &wc.settings.rocm_gpu_target,
            );
            wc.downloader.start_download(
                wc.settings_manager.config_dir().to_path_buf(),
                variant,
                wc.settings.release_channel.clone(),
                wc.settings.download_cuda_lib,
                wc.settings.llama_branch.clone(),
            );
        }
        if should_close {
            wc.shell.download_warning_open = false;
        }
        return;
    }

    // 2. RPC conflict secondary confirmation
    if wc.shell.rpc_conflict_modal_open {
        let mut confirm = false;
        let should_close = figma_dialog(
            &ctx,
            "wb_rpc_conflict_dialog",
            i18n::t(Key::V3RpcConflictTitle, wc.lang),
            468.0,
            240.0,
            pal,
            |ui, _| {
                ui.horizontal_top(|ui| {
                    let (ico_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    paint_warning_triangle(ui.painter(), ico_r.center(), 18.0, pal.warn_yellow);
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(i18n::t(Key::V3RpcConflictBody, wc.lang))
                            .size(13.5)
                            .color(pal.text_soft),
                    );
                });
            },
            |ui| {
                let mut close = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if figma_auto_pill(
                        ui,
                        Id::new("rpc_conf_ok"),
                        i18n::t(Key::V3RpcConflictConfirm, wc.lang),
                        true,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        confirm = true;
                        close = true;
                    }
                    if figma_auto_pill(
                        ui,
                        Id::new("rpc_conf_cancel"),
                        i18n::t(Key::BtnCancel, wc.lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
                close
            },
        );
        if confirm {
            wc.server_manager.stop();
            wc.settings.rpc_mode = true;
            try_start_rpc(wc, now, false);
            if !matches!(wc.rpc_manager.state(), RpcState::Error(_)) {
                wc.shell.push_toast(
                    if zh {
                        "已关闭旧 Server 实例并启动 RPC 服务"
                    } else {
                        "Server stopped & RPC started"
                    },
                    now,
                );
            }
        }
        if should_close {
            wc.shell.rpc_conflict_modal_open = false;
        }
        return;
    }

    // 3. About modal
    if *wc.show_about {
        let should_close = figma_dialog(
            &ctx,
            "wb_about_dialog",
            i18n::t(Key::AboutTitle, wc.lang),
            420.0,
            280.0,
            pal,
            |ui, _| {
                ui.label(
                    egui::RichText::new(i18n::t(Key::AboutVersion, wc.lang))
                        .size(15.0)
                        .strong()
                        .color(pal.text_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(i18n::t(Key::AboutDescription, wc.lang))
                        .size(13.0)
                        .color(pal.text_soft),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(i18n::t(Key::AboutCopyright, wc.lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );
            },
            |ui| {
                let mut close = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if figma_auto_pill(
                        ui,
                        Id::new("about_close_btn"),
                        i18n::t(Key::BtnClose, wc.lang),
                        true,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                    if figma_auto_pill(
                        ui,
                        Id::new("about_open_repo"),
                        i18n::t(Key::MenuItemRepo, wc.lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        open_repo_url();
                    }
                });
                close
            },
        );
        if should_close {
            *wc.show_about = false;
        }
    }
}

fn fit_text_to_width(painter: &egui::Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    if g.size().x <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().chain(std::iter::once(&'…')).collect();
        let w = painter
            .layout_no_wrap(cand, font.clone(), Color32::WHITE)
            .size()
            .x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "…".to_string()
    } else {
        chars[..lo].iter().chain(std::iter::once(&'…')).collect()
    }
}

fn try_start_rpc(wc: &mut WorkbenchContext<'_>, now: f64, toast_on_ok: bool) {
    let zh = matches!(*wc.lang, Language::Zh);
    if wc.settings.rpc_server_path.as_os_str().is_empty()
        || !wc
            .rpc_manager
            .check_rpc_server(&wc.settings.rpc_server_path)
    {
        let mut found = None;
        if let Some(dir) = wc
            .settings
            .server_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            for name in [
                "ggml-rpc-server.exe",
                "rpc-server.exe",
                "llama-rpc-server.exe",
                "ggml-rpc-server",
                "rpc-server",
                "llama-rpc-server",
            ] {
                let p = dir.join(name);
                if p.is_file() {
                    found = Some(p);
                    break;
                }
            }
        }
        if found.is_none() {
            found = wc.settings_manager.auto_detect_rpc_path();
        }
        if let Some(path) = found {
            wc.settings.rpc_server_path = path;
            if wc.settings.realtime_save {
                let _ = wc.settings_manager.save(wc.settings);
            }
        }
    }
    wc.rpc_manager.start(wc.settings);
    match wc.rpc_manager.state().clone() {
        RpcState::Error(err) => {
            let suffix = if matches!(
                err,
                crate::engine::ErrorInfo::Key(Key::ErrRpcPathMissing)
                    | crate::engine::ErrorInfo::Key(Key::ErrRpcFileNotFound)
            ) {
                if zh {
                    "（请前往「远程调用」配置 rpc-server 路径）"
                } else {
                    " (configure rpc-server path in Remote RPC)"
                }
            } else {
                ""
            };
            wc.shell
                .push_toast(format!("{}{}", err.text(wc.lang), suffix), now);
        }
        _ if toast_on_ok => {
            wc.shell.push_toast(
                if zh {
                    "已启动 RPC 服务"
                } else {
                    "RPC service started"
                },
                now,
            );
        }
        _ => {}
    }
}

fn draw_toast(ui: &mut Ui, shell: &mut UiShellState, pal: &Palette, full: Rect, now: f64) {
    if let Some((ref msg, until)) = shell.toast {
        if now < until {
            let toast_pos = Pos2::new(
                (full.center().x - 190.0).max(full.left() + 20.0),
                full.bottom() - 56.0,
            );
            egui::Area::new(Id::new("wb_toast"))
                .order(egui::Order::Tooltip)
                .fixed_pos(toast_pos)
                .show(ui.ctx(), |ui| {
                    ui.set_max_width(380.0);
                    egui::Frame::NONE
                        .fill(if pal.dark { pal.pill_dark } else { pal.bg_card })
                        .stroke(Stroke::new(1.0, pal.accent))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(16, 8))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(msg).size(13.0).color(if pal.dark {
                                Color32::WHITE
                            } else {
                                pal.text_primary
                            }));
                        });
                });
            ui.ctx().request_repaint();
        } else {
            shell.toast = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_workbench_layout_preserves_design_and_centers_fullscreen() {
        let design = compute_workbench_layout(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(DESIGN_W, DESIGN_H),
        ));
        assert!((design.rail_x - RAIL_X).abs() < 0.01);
        assert!((design.scrollbar_x - SCROLLBAR_X).abs() < 0.01);
        assert!((design.eff_card_w - CARD_W).abs() < 0.01);
        assert!((design.left_pad - (CARD_X - SIDEBAR_W)).abs() < 0.01);
        assert!((design.anchor_center_x - ANCHOR_CENTER_X).abs() < 0.01);

        let full_hd =
            compute_workbench_layout(Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0)));
        assert!((full_hd.rail_x - (1920.0 - (DESIGN_W - RAIL_X))).abs() < 0.01);
        assert!((full_hd.scrollbar_x - (full_hd.rail_x - (RAIL_X - SCROLLBAR_X))).abs() < 0.01);
        assert!(full_hd.eff_card_w > CARD_W);
        assert!(full_hd.left_pad > (CARD_X - SIDEBAR_W));
        let card_left = SIDEBAR_W + full_hd.left_pad;
        let card_right = card_left + full_hd.eff_card_w;
        assert!(card_right < full_hd.scrollbar_x - 20.0);
        assert!(full_hd.anchor_center_x < full_hd.scrollbar_x - 24.0);

        let mcp_zh = page_anchors(NavPage::Mcp, false, true);
        assert_eq!(mcp_zh, &["MCP 设置", "MCP 服务器"]);
    }

    #[test]
    fn scroll_target_and_anchor_handle_last_section_overshoot() {
        let offsets = [0.0, 300.0, 620.0, 900.0];
        let max_scroll = 640.0;
        // 最后一张卡片目标偏移超出最大滚动量时需收敛到 max_scroll
        assert_eq!(clamp_scroll_target(900.0, max_scroll), max_scroll);
        assert_eq!(clamp_scroll_target(-8.0, max_scroll), 0.0);
        // 到达底部时高亮应停留在最后一项，而不是回退到上一项
        assert_eq!(resolve_active_anchor(&offsets, max_scroll, max_scroll), 3);
        assert_eq!(resolve_active_anchor(&offsets, 300.0, max_scroll), 1);
    }
}
