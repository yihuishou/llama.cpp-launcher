use crate::config::settings::{parse_mcp_servers, AppSettings};
use crate::i18n;
use crate::theme::Palette;
use crate::ui::widgets;

pub fn render_for_dialog(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) {
    let _ = render(ui, settings, lang, pal, card_w);
}

/// MCP 管理面板：
/// 读取用户已有的 Cursor-compatible mcpServers 配置 → 可视化 → 启用/禁用 →
/// 启动 llama-server 时由 ServerManager 生成"当前启用"配置并拼接 --mcp-servers-config。
pub fn render(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let parsed = parse_mcp_servers(&settings.mcp_config_json);

    // ── MCP 设置 ──
    let (r_settings, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionMcpSettings, lang),
        pal,
        card_w,
        |ui| {
            widgets::figma_toggle_row(
                ui,
                ui.id().with("mcp_enabled_toggle"),
                &mut settings.mcp_enabled,
                i18n::t(i18n::Key::CheckboxMcpEnabled, lang),
                None,
                pal,
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("mcp_edit_cfg_btn"),
                    i18n::t(i18n::Key::BtnEditMcpConfig, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    settings.mcp_editor_text = settings.mcp_config_json.clone();
                    settings.mcp_editor_error.clear();
                    settings.mcp_editor_open = true;
                }
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::HintMcpTip, lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );
                match &parsed {
                    Ok(servers) if !servers.is_empty() => {
                        let enabled = servers
                            .iter()
                            .filter(|s| {
                                settings
                                    .mcp_server_states
                                    .get(&s.name)
                                    .copied()
                                    .unwrap_or(false)
                            })
                            .count();
                        ui.label(
                            egui::RichText::new(format!("{}/{}", enabled, servers.len()))
                                .size(12.0)
                                .color(pal.accent),
                        );
                    }
                    Ok(_) => {}
                    Err(e) => {
                        if !settings.mcp_config_json.trim().is_empty() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} {}",
                                    i18n::t(i18n::Key::ErrMcpConfigInvalid, lang),
                                    e
                                ))
                                .size(12.0)
                                .color(pal.danger_red),
                            );
                        }
                    }
                }
            });
        },
    );
    tops.push(r_settings.min.y);

    // ── MCP Servers 列表 ──
    if let Ok(servers) = &parsed {
        if !servers.is_empty() {
            ui.add_space(18.0);
            let (r_list, _) = widgets::figma_card(
                ui,
                i18n::t(i18n::Key::SectionMcpServers, lang),
                pal,
                card_w,
                |ui| {
                    for (idx, s) in servers.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let state = settings
                                .mcp_server_states
                                .entry(s.name.clone())
                                .or_insert(false);
                            widgets::figma_toggle(ui, ui.id().with(("mcp_srv", idx)), state, pal);
                            ui.label(
                                egui::RichText::new(&s.name)
                                    .size(13.5)
                                    .strong()
                                    .color(pal.text_primary),
                            );
                        });
                        ui.indent(format!("mcp_summary_{}", s.name), |ui| {
                            if !s.is_object {
                                ui.label(
                                    egui::RichText::new(i18n::t(
                                        i18n::Key::HintMcpEntryInvalid,
                                        lang,
                                    ))
                                    .size(12.0)
                                    .color(pal.danger_red),
                                );
                            } else if s.command.is_empty() {
                                ui.label(
                                    egui::RichText::new(i18n::t(
                                        i18n::Key::HintMcpUnsupported,
                                        lang,
                                    ))
                                    .size(12.0)
                                    .color(pal.warn_yellow),
                                );
                            } else {
                                let mut summary = s.command.clone();
                                if !s.args.is_empty() {
                                    summary.push(' ');
                                    summary.push_str(&s.args.join(" "));
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(summary)
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("({} ms)", s.timeout_ms))
                                            .size(12.0)
                                            .color(pal.text_dim),
                                    );
                                });
                            }
                        });
                        if idx + 1 < servers.len() {
                            ui.add_space(6.0);
                        }
                    }
                },
            );
            tops.push(r_list.min.y);
        }
    }

    editor_window(ui.ctx(), settings, lang, pal);
    tops
}

/// MCP 配置编辑窗口：多行文本编辑 + JSON 校验 + 保存/取消
fn editor_window(
    ctx: &egui::Context,
    settings: &mut AppSettings,
    lang: &i18n::Language,
    pal: &Palette,
) {
    if !settings.mcp_editor_open {
        return;
    }

    #[derive(PartialEq)]
    enum McpEditorAction {
        None,
        Save,
        Cancel,
    }
    let mut action = McpEditorAction::None;
    let mut save_failed = false;
    let should_close = widgets::figma_dialog(
        ctx,
        "mcp_editor_dialog",
        i18n::t(i18n::Key::TitleMcpEditor, lang),
        580.0,
        ctx.content_rect().height() * 0.8,
        pal,
        |ui, avail_h| {
            let start_y = ui.cursor().top();
            ui.label(
                egui::RichText::new(i18n::t(i18n::Key::HintMcpEditorTip, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );
            if !settings.mcp_editor_error.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} {}",
                        i18n::t(i18n::Key::ErrMcpConfigInvalid, lang),
                        settings.mcp_editor_error
                    ))
                    .size(12.5)
                    .color(pal.danger_red),
                );
            }
            ui.add_space(8.0);
            let used_h = (ui.cursor().top() - start_y).max(0.0);
            let box_h = (avail_h - used_h - 8.0).max(160.0);
            widgets::figma_multiline_box(
                ui,
                ui.id().with("mcp_editor_multiline"),
                &mut settings.mcp_editor_text,
                egui::vec2(ui.available_width(), box_h),
                "{ \"mcpServers\": { ... } }",
                true,
                pal,
            );
        },
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("mcp_editor_save"),
                    i18n::t(i18n::Key::BtnMcpSave, lang),
                    true,
                    true,
                    pal,
                )
                .clicked()
                {
                    action = McpEditorAction::Save;
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("mcp_editor_cancel"),
                    i18n::t(i18n::Key::BtnMcpCancel, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    action = McpEditorAction::Cancel;
                }
            });
            action != McpEditorAction::None
        },
    );

    if should_close {
        match action {
            McpEditorAction::Save => match parse_mcp_servers(&settings.mcp_editor_text) {
                Ok(servers) => {
                    let mut states = settings.mcp_server_states.clone();
                    for s in &servers {
                        states
                            .entry(s.name.clone())
                            .or_insert(s.is_object && !s.command.is_empty());
                    }
                    states.retain(|name, _| servers.iter().any(|s| &s.name == name));
                    settings.mcp_server_states = states;
                    settings.mcp_config_json = settings.mcp_editor_text.clone();
                    settings.mcp_editor_error.clear();
                }
                Err(e) => {
                    settings.mcp_editor_error = e;
                    save_failed = true;
                }
            },
            McpEditorAction::Cancel => {
                settings.mcp_editor_error.clear();
            }
            McpEditorAction::None => {}
        }
    }
    settings.mcp_editor_open = !should_close || save_failed;
}
