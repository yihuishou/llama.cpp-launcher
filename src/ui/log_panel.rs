use crate::build::BuildHandle;
use crate::config::settings::AppSettings;
use crate::engine::rpc::RpcManager;
use crate::engine::server::{LogEntry, LogLevel, ServerManager};
use crate::i18n;
use crate::theme::Palette;
use crate::ui::shell_state::UiShellState;
use crate::ui::widgets;

fn render_log_entries(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    title_key: i18n::Key,
    lang: &i18n::Language,
    logs: &[LogEntry],
    progress: f32,
    scroll_salt: &'static str,
    pal: &Palette,
    card_w: f32,
) -> (Vec<f32>, bool) {
    let mut tops = Vec::new();
    let mut clear_clicked = false;
    let card_top_y = ui.cursor().top();
    let (r_card, _) = widgets::figma_card(
        ui,
        i18n::t(title_key, lang),
        pal,
        card_w,
        |ui| {
            let auto_scroll_before = settings.auto_scroll_logs;

            let slice: &[LogEntry] = if settings.max_log_lines > 0
                && logs.len() > settings.max_log_lines as usize
            {
                &logs[logs.len() - settings.max_log_lines as usize..]
            } else {
                logs
            };

            let mut full_text = String::new();
            for entry in slice {
                let prefix = match entry.level {
                    LogLevel::Info => "",
                    LogLevel::Warn => "[WARN] ",
                    LogLevel::Error => "[ERR] ",
                };
                full_text.push_str(prefix);
                full_text.push_str(&entry.text);
                full_text.push('\n');
            }

            let zh = matches!(lang, i18n::Language::Zh);
            let now_t = ui.ctx().input(|i| i.time);
            let copy_flash_id = ui.id().with((scroll_salt, "copy_flash"));
            let copy_flashed = ui
                .ctx()
                .data(|d| d.get_temp::<f64>(copy_flash_id))
                .is_some_and(|until| now_t < until);

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with((scroll_salt, "clear")),
                    i18n::t(i18n::Key::BtnClearLogs, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    clear_clicked = true;
                }

                let copy_lbl = if copy_flashed {
                    if zh { "已复制" } else { "Copied" }
                } else if zh {
                    "复制日志"
                } else {
                    "Copy Logs"
                };
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with((scroll_salt, "copy_all")),
                    copy_lbl,
                    copy_flashed,
                    !full_text.is_empty(),
                    pal,
                )
                .clicked()
                {
                    ui.ctx().copy_text(full_text.clone());
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(copy_flash_id, now_t + 1.8));
                }

                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::LabelMaxLogLines, lang))
                        .size(13.0)
                        .color(pal.text_soft),
                );
                let mut max_lines = settings.max_log_lines;
                if widgets::figma_drag_value(
                    ui,
                    ui.id().with((scroll_salt, "max_lines")),
                    &mut max_lines,
                    -1..=10000,
                    1.0,
                    88.0,
                    "",
                    pal,
                ) {
                    settings.max_log_lines = max_lines;
                }

                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::HintLogSession, lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );

                if progress > 0.0 {
                    let frac = progress.clamp(0.0, 1.0);
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::LabelPreFillProgress, lang))
                            .size(12.5)
                            .color(pal.text_soft),
                    );
                    let (bar_rect, _) =
                        ui.allocate_exact_size(egui::vec2(130.0, 18.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(bar_rect, egui::CornerRadius::same(9), pal.bg_input);
                    p.rect_stroke(
                        bar_rect,
                        egui::CornerRadius::same(9),
                        egui::Stroke::new(1.0, pal.border_input),
                        egui::StrokeKind::Inside,
                    );
                    let fill_w = (bar_rect.width() * frac).max(6.0);
                    p.rect_filled(
                        egui::Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, 18.0)),
                        egui::CornerRadius::same(9),
                        pal.accent,
                    );
                    p.text(
                        bar_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{:.0}%", frac * 100.0),
                        egui::FontId::proportional(11.0),
                        egui::Color32::WHITE,
                    );
                }

                widgets::figma_toggle_row(
                    ui,
                    ui.id().with((scroll_salt, "auto_scroll")),
                    &mut settings.auto_scroll_logs,
                    i18n::t(i18n::Key::CheckboxAutoScroll, lang),
                    None,
                    pal,
                );
            });

            let should_scroll_to_bottom = !auto_scroll_before && settings.auto_scroll_logs;

            ui.add_space(10.0);

            if settings.max_log_lines != 0 {
                // 按实测卡片顶部/工具栏已占用高度自适应计算日志区高度，保证卡片完整落在窗口内且外层不出现滚动条
                let win_h = ui.ctx().content_rect().height();
                let consumed_above_box = (ui.cursor().top() - card_top_y).max(90.0);
                // 128(顶栏) + 20(底边距) + 24(内框上下边距) + 30(卡片底边距) + 10(防抖余量) = 212
                let log_h = (win_h - consumed_above_box - 212.0).max(180.0);
                let mut viewport_rect = egui::Rect::NOTHING;
                let drag_id = egui::Id::new((scroll_salt, "drag_scroll_y"));
                let pending_drag_y = ui.ctx().data(|d| d.get_temp::<f32>(drag_id));
                egui::Frame::NONE
                    .fill(pal.bg_input)
                    .corner_radius(egui::CornerRadius::same(11))
                    .stroke(egui::Stroke::new(1.0, pal.border_input))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        let mut sa = egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .min_scrolled_height(log_h)
                            .max_height(log_h)
                            .id_salt(scroll_salt)
                            .stick_to_bottom(settings.auto_scroll_logs);
                        if let Some(y) = pending_drag_y {
                            sa = sa.vertical_scroll_offset(y);
                        }
                        let info_col = pal.text_soft;
                        let warn_col = pal.warn_yellow;
                        let err_col = pal.danger_red;
                        let scroll_output = sa.show(ui, |ui| {
                            if should_scroll_to_bottom {
                                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                            }

                            let mut text_slice: &str = &full_text;
                            let mut layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                                    let mut job = egui::text::LayoutJob::default();
                                    job.wrap.max_width = wrap_width;
                                    let font = egui::FontId::monospace(12.5);
                                    for line in buf.as_str().split_inclusive('\n') {
                                        let col = if line.starts_with("[ERR] ") {
                                            err_col
                                        } else if line.starts_with("[WARN] ") {
                                            warn_col
                                        } else {
                                            info_col
                                        };
                                        job.append(
                                            line,
                                            0.0,
                                            egui::TextFormat::simple(font.clone(), col),
                                        );
                                    }
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };

                            let resp = ui.add_sized(
                                egui::vec2(ui.available_width(), (log_h - 4.0).max(120.0)),
                                egui::TextEdit::multiline(&mut text_slice)
                                    .id_salt((scroll_salt, "editor"))
                                    .frame(egui::Frame::NONE)
                                    .desired_width(f32::INFINITY)
                                    .layouter(&mut layouter),
                            );
                            resp.context_menu(|ui| {
                                if ui
                                    .button(if zh { "复制全部日志" } else { "Copy All Logs" })
                                    .clicked()
                                {
                                    ui.ctx().copy_text(full_text.clone());
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(copy_flash_id, now_t + 1.8)
                                    });
                                    ui.close();
                                }
                            });
                            viewport_rect = ui.clip_rect();
                        });

                        let cur_y = scroll_output.state.clamped_offset().y;
                        let max_y = (scroll_output.content_size.y - viewport_rect.height()).max(0.0);
                        auto_scroll_on_drag(ui.ctx(), drag_id, cur_y, max_y, viewport_rect);
                    });
            }
        },
    );
    tops.push(r_card.min.y);
    (tops, clear_clicked)
}

/// 按住左键拖选时，指针接近/越过日志视口上下边缘 → 按比例推进滚动偏移。
fn auto_scroll_on_drag(
    ctx: &egui::Context,
    drag_id: egui::Id,
    current_y: f32,
    max_y: f32,
    viewport: egui::Rect,
) {
    if viewport == egui::Rect::NOTHING {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    }
    let Some(pointer) = ctx.input(|i| i.pointer.interact_pos()) else {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    };
    let dragging = ctx.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging());
    if !dragging {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    }

    const EDGE: f32 = 32.0;
    const SPEED: f32 = 18.0;
    const OVERSHOOT: f32 = 96.0;

    let mut dy = 0.0;
    if pointer.y < viewport.top() + EDGE && pointer.y > viewport.top() - OVERSHOOT {
        let t = ((viewport.top() + EDGE - pointer.y) / EDGE).clamp(0.0, 1.0);
        dy = -SPEED * t;
    } else if pointer.y > viewport.bottom() - EDGE && pointer.y < viewport.bottom() + OVERSHOOT {
        let t = ((pointer.y - (viewport.bottom() - EDGE)) / EDGE).clamp(0.0, 1.0);
        dy = SPEED * t;
    }
    if dy == 0.0 {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    }

    let next_y = (current_y + dy).clamp(0.0, max_y);
    ctx.data_mut(|d| d.insert_temp(drag_id, next_y));
    ctx.request_repaint();
}

/// 服务器日志面板（使用 `logs_if_changed` 实现稳态零拷贝刷新）
pub fn render_server(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    server: &mut ServerManager,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    if let Some(fresh) = server.logs_if_changed(&mut shell.server_log_rev) {
        shell.server_log_cache = fresh;
    }
    let progress = server.progress();
    let logs = shell.server_log_cache.as_slice();
    let (tops, cleared) = render_log_entries(
        ui,
        settings,
        i18n::Key::PanelLogTitle,
        lang,
        logs,
        progress,
        "server_log_scroll_area",
        pal,
        card_w,
    );
    if cleared {
        server.clear_logs();
        shell.server_log_cache.clear();
        shell.server_log_rev = u64::MAX;
    }
    tops
}

/// 远程调用日志面板（使用 `logs_if_changed` 实现稳态零拷贝刷新）
pub fn render_rpc(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    rpc: &mut RpcManager,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    if let Some(fresh) = rpc.logs_if_changed(&mut shell.rpc_log_rev) {
        shell.rpc_log_cache = fresh;
    }
    let logs = shell.rpc_log_cache.as_slice();
    let (tops, cleared) = render_log_entries(
        ui,
        settings,
        i18n::Key::PanelRpcLogTitle,
        lang,
        logs,
        0.0,
        "rpc_log_scroll_area",
        pal,
        card_w,
    );
    if cleared {
        rpc.clear_logs();
        shell.rpc_log_cache.clear();
        shell.rpc_log_rev = u64::MAX;
    }
    tops
}

/// llama.cpp 编译日志面板
pub fn render_build(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    build: &mut BuildHandle,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let logs = build.log().snapshot();
    let (tops, cleared) = render_log_entries(
        ui,
        settings,
        i18n::Key::PanelBuildLogTitle,
        lang,
        &logs,
        0.0,
        "build_log_scroll_area",
        pal,
        card_w,
    );
    if cleared {
        build.log().clear();
    }
    tops
}
