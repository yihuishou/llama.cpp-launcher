//! Figma 3.0 预设管理面板（完整对接 Preset / Share / Config / Linux Service / Color Picker / Copy-Paste）

use crate::config::settings::{AppSettings, Preset, PresetCopyScope};
use crate::engine::rpc::RpcManager;
use crate::engine::server::ServerManager;
use crate::i18n::{self, Language};
use crate::icons::{paint_chevron, paint_warning_triangle, ChevronDir};
use crate::theme::Palette;
use crate::ui::preset_share::{
    config_window, decl_window, export_params_json, import_params_json, share_window,
    PresetConfigUi, PresetShareUi,
};
use crate::ui::shell_state::{
    preset_display_color, preset_model_short_label, truncate_chars, UiShellState,
    PRESET_COLOR_SWATCHES,
};
use crate::ui::widgets;
use egui::{Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};

#[derive(Debug, PartialEq)]
pub enum PresetPanelRequest {
    None,
    StartServer,
    StartRpc,
}

#[allow(clippy::too_many_arguments)]
pub fn ui(
    ui: &mut Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    lang: &Language,
    share: &mut PresetShareUi,
    config: &mut PresetConfigUi,
    _rpc_manager: &RpcManager,
    server_manager: &ServerManager,
    notice: &Option<(bool, String, f64)>,
    pal: &Palette,
    card_w: f32,
) -> PresetPanelRequest {
    let now = ui.ctx().input(|i| i.time);
    let mut request = PresetPanelRequest::None;

    if let Some((ok, msg, _)) = notice {
        let fg = if *ok { pal.ok_green } else { pal.danger_red };
        ui.label(egui::RichText::new(msg).size(13.0).color(fg));
        ui.add_space(6.0);
    }

    // 过滤当前标签（0 = 全部常用；1 = 外部引入/临时）
    let indices: Vec<usize> = settings
        .presets
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            if shell.presets_tab == 0 {
                !p.imported
            } else {
                p.imported
            }
        })
        .map(|(i, _)| i)
        .collect();

    if indices.is_empty() {
        ui.allocate_ui(Vec2::new(card_w, 120.0), |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::HintNoPresets, lang))
                        .size(14.0)
                        .color(pal.text_muted),
                );
            });
        });
    } else {
        let gap = 20.0;
        let cols = if card_w >= 1090.0 && indices.len() >= 3 {
            3
        } else {
            2
        };
        let max_single = if cols == 2 { 520.0 } else { 390.0 };
        let single_w =
            ((card_w - gap * (cols as f32 - 1.0) - 18.0) / cols as f32).clamp(320.0, max_single);
        let active_idx = shell.active_preset_index(settings);

        let mut action_load: Option<usize> = None;
        let mut action_start_server: Option<usize> = None;
        let mut action_delete: Option<usize> = None;
        let mut action_share: Option<String> = None;
        let mut action_config: Option<Preset> = None;
        let mut action_copy: Option<(usize, PresetCopyScope)> = None;
        let mut action_paste: Option<(usize, PresetCopyScope)> = None;
        let mut action_toggle_auto: Option<usize> = None;
        let mut open_color_for: Option<(usize, Pos2)> = None;

        for row in indices.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &idx in row {
                    let is_active = active_idx == Some(idx);
                    draw_preset_card(
                        ui,
                        settings,
                        shell,
                        idx,
                        is_active,
                        single_w,
                        lang,
                        pal,
                        now,
                        &mut action_load,
                        &mut action_start_server,
                        &mut action_delete,
                        &mut action_share,
                        &mut action_config,
                        &mut action_copy,
                        &mut action_paste,
                        &mut action_toggle_auto,
                        &mut open_color_for,
                    );
                }
            });
            ui.add_space(20.0);
        }

        if let Some((idx, scope)) = action_copy {
            if idx < settings.presets.len() {
                shell.preset_clipboard = Some((scope, settings.presets[idx].clone()));
                shell.push_toast(
                    match lang {
                        Language::Zh => "已复制模块配置",
                        Language::En => "Copied section settings",
                    },
                    now,
                );
            }
        }
        if let Some((idx, scope)) = action_paste {
            if let Some((clip_scope, ref clip_preset)) = shell.preset_clipboard {
                if clip_scope == scope && idx < settings.presets.len() {
                    settings.presets[idx].copy_scope_from(clip_preset, scope);
                    if shell.active_preset_index(settings) == Some(idx) {
                        settings.presets[idx].clone().apply_to(settings);
                    }
                    shell.push_toast(
                        match lang {
                            Language::Zh => "已粘贴到目标预设",
                            Language::En => "Pasted settings into preset",
                        },
                        now,
                    );
                } else {
                    shell.push_toast(
                        match lang {
                            Language::Zh => "复制与粘贴的目标分组不一致",
                            Language::En => "Source & target section mismatch",
                        },
                        now,
                    );
                }
            }
        }
        if let Some(idx) = action_toggle_auto {
            if idx < settings.presets.len() {
                let target_name = &settings.presets[idx].name;
                if settings.auto_start_preset_name.as_deref() == Some(target_name.as_str()) {
                    settings.auto_start_preset_name = None;
                } else {
                    settings.auto_start_preset_name = Some(target_name.clone());
                }
            }
        }
        if let Some(idx) = action_load {
            shell.select_preset(settings, idx);
            shell.set_page(crate::ui::shell_state::NavPage::Server);
        }
        if let Some(idx) = action_start_server {
            shell.select_preset(settings, idx);
            request = PresetPanelRequest::StartServer;
        }
        if let Some(name) = action_share {
            share.open();
            share.share_selected = vec![name];
        }
        if let Some(p) = action_config {
            config.open_for(&p, settings.clone());
        }
        if let Some(idx) = action_delete {
            if let Some(target) = settings.presets.get(idx) {
                shell.delete_preset_confirm = Some((idx, target.name.clone()));
                shell.color_picker_preset = None;
                shell.editing_preset_name = None;
            }
        }
        if let Some((idx, pos)) = open_color_for {
            if shell
                .color_picker_preset
                .as_ref()
                .is_some_and(|(cur, _)| *cur == idx)
            {
                shell.color_picker_preset = None;
            } else {
                shell.color_custom_hex = settings
                    .presets
                    .get(idx)
                    .map(|p| p.color.clone())
                    .unwrap_or_default();
                shell.color_picker_preset = Some((idx, pos));
            }
        }
    }

    // 底部功能栏：新建预设 / 导入分享码 / 导出·导入参数 JSON / Linux Service
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 8.0);
        if widgets::figma_auto_pill(
            ui,
            Id::new("preset_btn_new"),
            i18n::t(i18n::Key::V3PresetNewBtn, lang),
            true,
            true,
            pal,
        )
        .clicked()
        {
            shell.new_preset_input.clear();
            shell.new_preset_modal_open = true;
        }
        if widgets::figma_auto_pill(
            ui,
            Id::new("preset_btn_import_share"),
            &format!("↓ {}", i18n::t(i18n::Key::V3PresetImportBtn, lang)),
            false,
            true,
            pal,
        )
        .clicked()
        {
            share.open_import();
        }
        if widgets::figma_auto_pill(
            ui,
            Id::new("preset_btn_share_mgr"),
            i18n::t(i18n::Key::BtnSharePresets, lang),
            false,
            true,
            pal,
        )
        .clicked()
        {
            share.open();
        }
        if widgets::figma_auto_pill(
            ui,
            Id::new("preset_btn_export_json"),
            i18n::t(i18n::Key::BtnExportParams, lang),
            false,
            true,
            pal,
        )
        .clicked()
        {
            match export_params_json(settings) {
                Ok(json) => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("llama_cpp_launcher_parameter_export.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        if let Err(e) = std::fs::write(&path, &json) {
                            log::error!("[export] 写入失败: {}", e);
                        } else {
                            shell.push_toast(i18n::t(i18n::Key::MenuItemSaveConfig, lang), now);
                        }
                    }
                }
                Err(e) => log::error!("[export] 序列化失败: {}", e),
            }
        }
        if widgets::figma_auto_pill(
            ui,
            Id::new("preset_btn_import_json"),
            i18n::t(i18n::Key::BtnImportParams, lang),
            false,
            true,
            pal,
        )
        .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            {
                match std::fs::read_to_string(&path) {
                    Ok(content) => match import_params_json(&content, settings) {
                        Ok(()) => {
                            shell.push_toast(i18n::t(i18n::Key::MenuItemLoadConfig, lang), now);
                        }
                        Err(e) => log::error!("[import] 解析失败: {}", e),
                    },
                    Err(e) => log::error!("[import] 读取失败: {}", e),
                }
            }
        }
        if widgets::figma_auto_pill(
            ui,
            Id::new("preset_btn_linux_svc"),
            i18n::t(i18n::Key::BtnLinuxServiceFile, lang),
            false,
            true,
            pal,
        )
        .on_hover_text(i18n::t(i18n::Key::LinuxServiceFileHint, lang))
        .clicked()
        {
            settings.show_linux_service_file = true;
        }
    });

    // 颜色选择弹出层（12 色盘 + 自定义 Hex；点击外部自动保存关闭）
    draw_color_picker_popover(ui.ctx(), settings, shell, lang, pal);

    // 新建预设模态框
    if shell.new_preset_modal_open {
        let do_create = std::cell::Cell::new(false);
        let input_cell = std::cell::RefCell::new(shell.new_preset_input.clone());
        let should_close = widgets::figma_dialog(
            ui.ctx(),
            "new_preset_modal",
            i18n::t(i18n::Key::V3PresetNewBtn, lang),
            420.0,
            240.0,
            pal,
            |ui, _| {
                widgets::figma_field_header(
                    ui,
                    i18n::t(i18n::Key::LabelPresetName, lang),
                    None,
                    pal,
                );
                ui.add_space(6.0);
                let mut draft = input_cell.borrow_mut();
                let resp = widgets::figma_input_box(
                    ui,
                    Id::new("new_preset_name_edit"),
                    &mut draft,
                    360.0,
                    "Qwen3-32B",
                    pal,
                );
                let _ = resp;
                if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) && !draft.trim().is_empty() {
                    do_create.set(true);
                }
            },
            |ui| {
                let mut cancel = false;
                let nonempty = !input_cell.borrow().trim().is_empty();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("np_cancel"),
                        i18n::t(i18n::Key::BtnCancel, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("np_ok"),
                        i18n::t(i18n::Key::BtnSavePreset, lang),
                        true,
                        nonempty,
                        pal,
                    )
                    .clicked()
                    {
                        do_create.set(true);
                    }
                });
                cancel
            },
        );
        shell.new_preset_input = input_cell.into_inner();
        if do_create.get() {
            let trimmed = shell.new_preset_input.trim().to_string();
            if !trimmed.is_empty() {
                let mut new_preset = Preset::from_settings(settings, trimmed.clone());
                new_preset.imported = shell.presets_tab == 1;
                if let Some(pos) = settings.presets.iter().position(|p| p.name == trimmed) {
                    let old_color = settings.presets[pos].color.clone();
                    new_preset.color = old_color;
                    settings.presets[pos] = new_preset;
                } else {
                    settings.presets.push(new_preset);
                }
                shell.active_preset_name = Some(trimmed);
                shell.new_preset_modal_open = false;
                shell.new_preset_input.clear();
            }
        } else if should_close {
            shell.new_preset_modal_open = false;
        }
    }

    // 删除预设二次确认弹窗
    if let Some((del_idx, del_name)) = shell.delete_preset_confirm.clone() {
        let mut confirm_delete = false;
        let zh = matches!(lang, Language::Zh);
        let should_close = widgets::figma_dialog(
            ui.ctx(),
            "delete_preset_confirm_modal",
            i18n::t(i18n::Key::V3PresetDeleteConfirmTitle, lang),
            440.0,
            230.0,
            pal,
            |ui, _| {
                ui.horizontal_top(|ui| {
                    let (ico_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    paint_warning_triangle(ui.painter(), ico_r.center(), 18.0, pal.warn_yellow);
                    ui.add_space(6.0);
                    let msg = if zh {
                        format!("确定要删除预设「{}」吗？\n删除后将无法恢复。", del_name)
                    } else {
                        format!(
                            "Delete preset \"{}\"?\nThis action cannot be undone.",
                            del_name
                        )
                    };
                    ui.add(
                        egui::Label::new(egui::RichText::new(msg).size(13.5).color(pal.text_soft))
                            .wrap(),
                    );
                });
            },
            |ui| {
                let mut cancel = false;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("dp_confirm"),
                        i18n::t(i18n::Key::V3PresetDeleteConfirmBtn, lang),
                        true,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        confirm_delete = true;
                        cancel = true;
                    }
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("dp_cancel"),
                        i18n::t(i18n::Key::BtnCancel, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        cancel = true;
                    }
                });
                cancel
            },
        );
        if confirm_delete {
            let actual_idx = if settings
                .presets
                .get(del_idx)
                .is_some_and(|p| p.name == del_name)
            {
                Some(del_idx)
            } else {
                settings.presets.iter().position(|p| p.name == del_name)
            };
            if let Some(idx) = actual_idx {
                let removed = settings.presets.remove(idx);
                if settings.auto_start_preset_name.as_deref() == Some(removed.name.as_str()) {
                    settings.auto_start_preset_name = None;
                }
                if shell.active_preset_name.as_deref() == Some(removed.name.as_str()) {
                    shell.active_preset_name = settings.presets.first().map(|p| p.name.clone());
                }
                shell.color_picker_preset = None;
                shell.editing_preset_name = None;
            }
            shell.delete_preset_confirm = None;
        } else if should_close {
            shell.delete_preset_confirm = None;
        }
    }

    // 分享 / 引入 / 独立配置 / 依赖声明 / Linux Service 弹窗
    share_window(ui.ctx(), settings, share, lang);
    config_window(ui.ctx(), settings, config, share, lang);
    decl_window(
        ui.ctx(),
        settings.dark_mode,
        &settings.accent_color,
        share,
        lang,
    );
    draw_linux_service_modal(ui.ctx(), settings, server_manager, lang, pal);

    request
}

#[allow(clippy::too_many_arguments)]
fn draw_preset_card(
    ui: &mut Ui,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    idx: usize,
    is_active: bool,
    card_w: f32,
    lang: &Language,
    pal: &Palette,
    _now: f64,
    action_load: &mut Option<usize>,
    action_start_server: &mut Option<usize>,
    action_delete: &mut Option<usize>,
    action_share: &mut Option<String>,
    action_config: &mut Option<Preset>,
    action_copy: &mut Option<(usize, PresetCopyScope)>,
    action_paste: &mut Option<(usize, PresetCopyScope)>,
    action_toggle_auto: &mut Option<usize>,
    open_color_for: &mut Option<(usize, Pos2)>,
) {
    let preset = &settings.presets[idx];
    let dot_col = preset_display_color(preset, idx);
    let preset_name = preset.name.clone();
    let model_label = truncate_chars(&preset_model_short_label(preset), 34);
    let is_imported = preset.imported;
    let is_auto = settings.auto_start_preset_name.as_deref() == Some(preset_name.as_str());

    let border = if is_active {
        Stroke::new(1.2, pal.accent)
    } else if !pal.dark {
        Stroke::new(1.0, pal.border_sidebar)
    } else {
        Stroke::NONE
    };

    let inner_w = (card_w - 44.0).max(260.0);
    ui.allocate_ui_with_layout(
        Vec2::new(card_w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::NONE
                .fill(pal.bg_card)
                .corner_radius(CornerRadius::same(22))
                .stroke(border)
                .inner_margin(egui::Margin {
                    left: 22,
                    right: 22,
                    top: 18,
                    bottom: 18,
                })
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);

                        // ── 顶部标题行：预设名称（支持点击内联重命名） + 颜色设置 ● ──
                        ui.allocate_ui_with_layout(
                            Vec2::new(inner_w, 28.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let is_editing = shell
                                    .editing_preset_name
                                    .as_ref()
                                    .is_some_and(|(ei, _)| *ei == idx);
                                if is_editing {
                                    if let Some((_, ref mut draft_name)) = shell.editing_preset_name
                                    {
                                        let edit_id = Id::new(("preset_rename_inline", idx));
                                        let (er, _) = ui.allocate_exact_size(
                                            Vec2::new(186.0, 28.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            er,
                                            CornerRadius::same(8),
                                            pal.bg_input,
                                        );
                                        ui.painter().rect_stroke(
                                            er,
                                            CornerRadius::same(8),
                                            Stroke::new(1.0, pal.accent),
                                            egui::StrokeKind::Inside,
                                        );
                                        let inner = er.shrink2(Vec2::new(8.0, 3.0));
                                        let mut child =
                                            ui.new_child(egui::UiBuilder::new().max_rect(inner));
                                        let resp = child.add_sized(
                                            inner.size(),
                                            egui::TextEdit::singleline(draft_name)
                                                .id(edit_id)
                                                .font(FontId::proportional(15.0))
                                                .text_color(pal.text_primary)
                                                .frame(egui::Frame::NONE),
                                        );
                                        if !resp.has_focus() {
                                            resp.request_focus();
                                        }
                                        let clicked_elsewhere = ui.ctx().input(|i| {
                                            i.key_pressed(egui::Key::Enter)
                                                || (i.pointer.primary_pressed()
                                                    && i.pointer
                                                        .interact_pos()
                                                        .is_some_and(|p| !er.contains(p)))
                                        });
                                        if clicked_elsewhere {
                                            let new_name = draft_name.trim().to_string();
                                            if !new_name.is_empty() {
                                                let old_name = settings.presets[idx].name.clone();
                                                settings.presets[idx].name = new_name.clone();
                                                if settings.auto_start_preset_name.as_deref()
                                                    == Some(old_name.as_str())
                                                {
                                                    settings.auto_start_preset_name =
                                                        Some(new_name.clone());
                                                }
                                                if shell.active_preset_name.as_deref()
                                                    == Some(old_name.as_str())
                                                {
                                                    shell.active_preset_name = Some(new_name);
                                                }
                                            }
                                            shell.editing_preset_name = None;
                                        }
                                    }
                                } else {
                                    let lbl = ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(truncate_chars(&preset_name, 20))
                                                .size(19.0)
                                                .color(pal.text_primary),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if lbl.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if lbl.clicked() {
                                        shell.editing_preset_name =
                                            Some((idx, preset_name.clone()));
                                    }
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (cr, cresp) = ui.allocate_exact_size(
                                            Vec2::new(78.0, 22.0),
                                            Sense::click(),
                                        );
                                        ui.painter().circle_filled(
                                            Pos2::new(cr.right() - 8.0, cr.center().y),
                                            4.5,
                                            dot_col,
                                        );
                                        ui.painter().text(
                                            Pos2::new(cr.right() - 18.0, cr.center().y),
                                            Align2::RIGHT_CENTER,
                                            i18n::t(i18n::Key::V3PresetColorLabel, lang),
                                            FontId::proportional(11.0),
                                            if cresp.hovered() {
                                                pal.text_primary
                                            } else {
                                                pal.text_muted
                                            },
                                        );
                                        if cresp.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if cresp.clicked() {
                                            *open_color_for = Some((
                                                idx,
                                                Pos2::new(cr.right(), cr.bottom() + 6.0),
                                            ));
                                        }
                                    },
                                );
                            },
                        );

                        // 副标题：模型文件名 + 引入/自启动标识（固定 inner_w 宽度，长名称自动截断，防止撑宽卡片）
                        ui.add_space(4.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(inner_w, 22.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let mut auto = is_auto;
                                if ui
                                    .checkbox(
                                        &mut auto,
                                        egui::RichText::new(i18n::t(
                                            i18n::Key::CheckboxAutoStartPreset,
                                            lang,
                                        ))
                                        .size(11.5)
                                        .color(pal.text_muted),
                                    )
                                    .changed()
                                {
                                    *action_toggle_auto = Some(idx);
                                }
                                if is_imported {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(i18n::t(
                                                    i18n::Key::ImportedTag,
                                                    lang,
                                                ))
                                                .size(11.0)
                                                .color(pal.accent),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::new(1.0, pal.accent))
                                            .corner_radius(CornerRadius::same(5)),
                                        )
                                        .clicked()
                                    {
                                        *action_config = Some(settings.presets[idx].clone());
                                    }
                                }
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&model_label)
                                                    .size(13.0)
                                                    .color(pal.text_soft),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                            },
                        );

                        ui.add_space(10.0);

                        // ── 中下区：左侧 复制/粘贴矩阵 + 右侧 删除/编辑/分享/启动（显式零垂直间距，确保底边严格对齐）──
                        ui.horizontal_top(|ui| {
                            let left_col_w = 186.0_f32;
                            let right_col_w = 88.0_f32;
                            let copy_cx = 112.0_f32;
                            let paste_cx = 148.0_f32;
                            let zh = matches!(lang, Language::Zh);

                            // 左侧 Copy / Paste 表（总高 = 18 + 4 + 7*21 = 169px）
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.set_min_width(left_col_w);
                                ui.set_max_width(left_col_w);

                                let (hdr_r, _) = ui.allocate_exact_size(
                                    Vec2::new(left_col_w, 18.0),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    Pos2::new(hdr_r.left() + copy_cx, hdr_r.center().y),
                                    Align2::CENTER_CENTER,
                                    i18n::t(i18n::Key::V3PresetCopyCol, lang),
                                    FontId::proportional(10.5),
                                    pal.text_dim,
                                );
                                ui.painter().text(
                                    Pos2::new(hdr_r.left() + paste_cx, hdr_r.center().y),
                                    Align2::CENTER_CENTER,
                                    i18n::t(i18n::Key::V3PresetPasteCol, lang),
                                    FontId::proportional(10.5),
                                    pal.text_dim,
                                );
                                ui.add_space(4.0);

                                let display_rows: [(&str, PresetCopyScope, bool); 7] = [
                                    (
                                        if zh { "服务配置" } else { "Service" },
                                        PresetCopyScope::ServiceAll,
                                        false,
                                    ),
                                    (
                                        if zh { "服务器" } else { "Server" },
                                        PresetCopyScope::Server,
                                        true,
                                    ),
                                    (
                                        if zh { "远程调用" } else { "Remote RPC" },
                                        PresetCopyScope::Rpc,
                                        true,
                                    ),
                                    (
                                        if zh { "模型配置" } else { "ModelCfg" },
                                        PresetCopyScope::ModelAll,
                                        false,
                                    ),
                                    (
                                        if zh { "模型" } else { "Model" },
                                        PresetCopyScope::Model,
                                        true,
                                    ),
                                    (
                                        if zh { "参数" } else { "Params" },
                                        PresetCopyScope::Params,
                                        true,
                                    ),
                                    (
                                        if zh { "MCP管理" } else { "MCP" },
                                        PresetCopyScope::Mcp,
                                        true,
                                    ),
                                ];

                                for (r_idx, &(label, scope, indent)) in
                                    display_rows.iter().enumerate()
                                {
                                    let (row_r, _) = ui.allocate_exact_size(
                                        Vec2::new(left_col_w, 21.0),
                                        Sense::hover(),
                                    );
                                    let text_x = row_r.left() + if indent { 10.0 } else { 0.0 };
                                    ui.painter().text(
                                        Pos2::new(text_x, row_r.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(11.5),
                                        if indent {
                                            pal.text_muted
                                        } else {
                                            pal.text_soft
                                        },
                                    );

                                    let can_paste = shell
                                        .preset_clipboard
                                        .as_ref()
                                        .is_some_and(|(s, _)| *s == scope);
                                    let cp_rect = Rect::from_center_size(
                                        Pos2::new(row_r.left() + copy_cx, row_r.center().y),
                                        Vec2::splat(16.0),
                                    );
                                    let cp_resp = ui.interact(
                                        cp_rect,
                                        Id::new(("preset_cp", idx, r_idx)),
                                        Sense::click(),
                                    );
                                    let cp_col = if cp_resp.hovered() {
                                        pal.accent
                                    } else {
                                        pal.text_muted
                                    };
                                    ui.painter().rect_stroke(
                                        Rect::from_center_size(
                                            cp_rect.center(),
                                            Vec2::new(9.0, 11.0),
                                        ),
                                        CornerRadius::same(2),
                                        Stroke::new(1.1, cp_col),
                                        egui::StrokeKind::Inside,
                                    );
                                    if cp_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if cp_resp.clicked() {
                                        *action_copy = Some((idx, scope));
                                    }

                                    let pa_rect = Rect::from_center_size(
                                        Pos2::new(row_r.left() + paste_cx, row_r.center().y),
                                        Vec2::splat(16.0),
                                    );
                                    let pa_resp = ui.interact(
                                        pa_rect,
                                        Id::new(("preset_pa", idx, r_idx)),
                                        Sense::click(),
                                    );
                                    let pa_col = if !can_paste {
                                        pal.text_dim
                                    } else if pa_resp.hovered() {
                                        pal.accent
                                    } else {
                                        pal.text_soft
                                    };
                                    ui.painter().circle_stroke(
                                        pa_rect.center(),
                                        6.0,
                                        Stroke::new(1.1, pa_col),
                                    );
                                    ui.painter().text(
                                        pa_rect.center() + Vec2::new(0.0, -0.5),
                                        Align2::CENTER_CENTER,
                                        "+",
                                        FontId::proportional(10.5),
                                        pa_col,
                                    );
                                    if pa_resp.hovered() && can_paste {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if pa_resp.clicked() && can_paste {
                                        *action_paste = Some((idx, scope));
                                    }
                                    let _ = id_tag(idx, r_idx);
                                }
                            });

                            // 右侧动作链接列（65 + 4*26 = 169px，与左侧最后一行 MCP管理 底边精准平齐）
                            let mid_gap = (inner_w - left_col_w - right_col_w).max(8.0);
                            ui.add_space(mid_gap);
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_col_w, 169.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add_space(65.0);
                                    let act_row = |ui: &mut Ui,
                                                   label: &str,
                                                   suffix: &str,
                                                   id_s: (&str, usize),
                                                   highlight: bool|
                                     -> bool {
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(right_col_w, 26.0),
                                            Sense::click(),
                                        );
                                        let col = if highlight && resp.hovered() {
                                            pal.accent
                                        } else if resp.hovered() {
                                            pal.text_primary
                                        } else {
                                            pal.text_soft
                                        };
                                        ui.painter().text(
                                            Pos2::new(r.left() + 6.0, r.center().y),
                                            Align2::LEFT_CENTER,
                                            label,
                                            FontId::proportional(13.0),
                                            col,
                                        );
                                        if suffix == ">" {
                                            paint_chevron(
                                                ui.painter(),
                                                Pos2::new(r.right() - 8.0, r.center().y),
                                                8.0,
                                                ChevronDir::Right,
                                                Stroke::new(1.3, col),
                                            );
                                        } else {
                                            ui.painter().text(
                                                Pos2::new(r.right() - 8.0, r.center().y),
                                                Align2::CENTER_CENTER,
                                                suffix,
                                                FontId::proportional(13.0),
                                                col,
                                            );
                                        }
                                        if resp.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        let _ = Id::new(id_s);
                                        resp.clicked()
                                    };

                                    if act_row(
                                        ui,
                                        i18n::t(i18n::Key::BtnDeletePreset, lang),
                                        "×",
                                        ("pdel", idx),
                                        true,
                                    ) {
                                        *action_delete = Some(idx);
                                    }
                                    if act_row(
                                        ui,
                                        if zh { "编辑" } else { "Edit" },
                                        ">",
                                        ("pedit", idx),
                                        false,
                                    ) {
                                        *action_load = Some(idx);
                                    }
                                    if act_row(
                                        ui,
                                        if zh { "分享" } else { "Share" },
                                        ">",
                                        ("pshare", idx),
                                        false,
                                    ) {
                                        *action_share = Some(preset_name.clone());
                                    }
                                    if act_row(
                                        ui,
                                        i18n::t(i18n::Key::V3StartShort, lang),
                                        ">",
                                        ("pstart", idx),
                                        true,
                                    ) {
                                        *action_start_server = Some(idx);
                                    }
                                },
                            );
                        });
                    });
                });
        },
    );
}

#[inline]
fn id_tag(idx: usize, row: usize) -> (usize, usize) {
    (idx, row)
}

fn draw_color_picker_popover(
    ctx: &egui::Context,
    settings: &mut AppSettings,
    shell: &mut UiShellState,
    lang: &Language,
    pal: &Palette,
) {
    let Some((idx, anchor)) = shell.color_picker_preset else {
        return;
    };
    if idx >= settings.presets.len() {
        shell.color_picker_preset = None;
        return;
    }

    let screen = ctx.content_rect();
    let pop_w = 248.0;
    let pop_h = 152.0;
    let pos = Pos2::new(
        (anchor.x - pop_w).clamp(screen.left() + 260.0, screen.right() - pop_w - 20.0),
        anchor
            .y
            .clamp(screen.top() + 80.0, screen.bottom() - pop_h - 16.0),
    );

    let area_out = egui::Area::new(Id::new("preset_color_popover"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(pal.bg_card)
                .stroke(Stroke::new(1.0, pal.border_input))
                .corner_radius(CornerRadius::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 20,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                })
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(pop_w - 28.0);
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::V3PresetColorLabel, lang))
                            .size(13.0)
                            .color(pal.text_primary),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for (s_i, &hex) in PRESET_COLOR_SWATCHES.iter().enumerate() {
                            let c = crate::theme::parse_hex(hex);
                            let selected = settings.presets[idx].color.eq_ignore_ascii_case(hex);
                            let (sr, sresp) =
                                ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                            if selected {
                                ui.painter().circle_stroke(
                                    sr.center(),
                                    11.0,
                                    Stroke::new(1.5, pal.text_primary),
                                );
                            }
                            ui.painter().circle_filled(sr.center(), 8.0, c);
                            if sresp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if sresp.clicked() {
                                settings.presets[idx].color = hex.to_string();
                                shell.color_custom_hex = hex.to_string();
                            }
                            let _ = s_i;
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if widgets::figma_input_box(
                            ui,
                            Id::new("preset_color_hex_edit"),
                            &mut shell.color_custom_hex,
                            110.0,
                            "#E6324B",
                            pal,
                        ) {
                            let trimmed = shell.color_custom_hex.trim();
                            if trimmed.starts_with('#') && trimmed.len() == 7 {
                                settings.presets[idx].color = trimmed.to_string();
                            }
                        }
                        if widgets::figma_auto_pill(
                            ui,
                            Id::new("preset_color_reset"),
                            i18n::t(i18n::Key::V3ResetDefaultColor, lang),
                            false,
                            true,
                            pal,
                        )
                        .clicked()
                        {
                            settings.presets[idx].color.clear();
                            shell.color_custom_hex.clear();
                            shell.color_picker_preset = None;
                        }
                    });
                });
        });

    let close = ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            return true;
        }
        if i.pointer.primary_pressed() {
            if let Some(p) = i.pointer.interact_pos() {
                return !area_out.response.rect.contains(p);
            }
        }
        false
    });
    if close {
        shell.color_picker_preset = None;
    }
}

fn draw_linux_service_modal(
    ctx: &egui::Context,
    settings: &mut AppSettings,
    server_manager: &ServerManager,
    lang: &Language,
    pal: &Palette,
) {
    if !settings.show_linux_service_file {
        return;
    }
    let template = i18n::t(i18n::Key::LinuxServiceFileContent, lang);
    let mut content = {
        let username = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "your-username".to_string());
        let home_dir = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("/home/{}", username));
        let template = template
            .replace("your-username", &username)
            .replace("/home/your-username", &home_dir);
        let cmd = server_manager.build_launch_command(settings);
        let mut lines: Vec<String> = template.lines().map(String::from).collect();
        let mut in_exec = false;
        for line in &mut lines {
            if line.starts_with("ExecStart=") {
                *line = format!("ExecStart={}", cmd);
                in_exec = true;
            } else if in_exec && line.starts_with("    ") {
                line.clear();
            } else {
                in_exec = false;
            }
        }
        let mut res = Vec::new();
        let mut prev_empty = false;
        for l in lines {
            let empty = l.trim().is_empty();
            if !empty || !prev_empty {
                res.push(l);
            }
            prev_empty = empty;
        }
        res.join("\n")
    };

    #[derive(PartialEq)]
    enum Act {
        None,
        Copy,
        Save,
    }
    let mut act = Act::None;
    let close = widgets::figma_dialog(
        ctx,
        "linux_service_modal",
        i18n::t(i18n::Key::LinuxServiceFileWindowTitle, lang),
        560.0,
        460.0,
        pal,
        |ui, avail_h| {
            ui.label(
                egui::RichText::new(i18n::t(i18n::Key::LinuxServiceFileHint, lang))
                    .size(12.5)
                    .color(pal.text_muted),
            );
            ui.add_space(6.0);
            widgets::figma_multiline_box(
                ui,
                Id::new("linux_svc_edit"),
                &mut content,
                Vec2::new(ui.available_width(), (avail_h - 40.0).max(160.0)),
                "",
                true,
                pal,
            );
        },
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::figma_auto_pill(
                    ui,
                    Id::new("lsvc_save"),
                    i18n::t(i18n::Key::BtnSaveServiceFile, lang),
                    true,
                    true,
                    pal,
                )
                .clicked()
                {
                    act = Act::Save;
                }
                let cp_lbl = if settings.linux_service_file_copied {
                    "✓"
                } else {
                    i18n::t(i18n::Key::BtnCopyServiceFile, lang)
                };
                if widgets::figma_auto_pill(ui, Id::new("lsvc_copy"), cp_lbl, false, true, pal)
                    .clicked()
                {
                    act = Act::Copy;
                }
            });
            false
        },
    );
    if close {
        settings.linux_service_file_copied = false;
        settings.show_linux_service_file = false;
    } else {
        match act {
            Act::Copy => {
                ctx.copy_text(content);
                settings.linux_service_file_copied = true;
            }
            Act::Save => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(i18n::t(i18n::Key::LinuxServiceFileWindowTitle, lang))
                    .add_filter("Service File", &["service"])
                    .save_file()
                {
                    let _ = std::fs::write(&path, &content);
                }
            }
            Act::None => {}
        }
    }
}
