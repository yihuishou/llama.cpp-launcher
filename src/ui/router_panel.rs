//! Router 模式控制面板：开关配置 + 模型列表 + 加载/卸载/刷新
//!
//! 渲染在「模型」页顶部，仅在 router_mode 开启时显示运行时控制区，
//! 但开关配置区始终可见（方便用户先打开再启动 Server）。

use crate::config::settings::AppSettings;
use crate::engine::router::{self, RouterHandle, LoadParams};
use crate::engine::server::{ServerManager, ServerState};
use crate::i18n::{self, Language};
use crate::theme::Palette;
use crate::ui::widgets;
use egui::Id;

/// 渲染 router 面板，返回卡片顶部 y 坐标列表（对齐工作台锚点跑马灯）
pub fn render(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    router_handle: &RouterHandle,
    server_manager: &ServerManager,
    lang: &Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let zh = matches!(lang, Language::Zh);

    let (rect, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::RouterTitle, lang),
        pal,
        card_w,
        |ui| {
            // ── 开关与配置 ──
            widgets::figma_toggle_row(
                ui,
                Id::new("router_mode_toggle"),
                &mut settings.router_mode,
                i18n::t(i18n::Key::RouterEnable, lang),
                Some(i18n::t(i18n::Key::RouterEnableHint, lang)),
                pal,
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(i18n::t(i18n::Key::RouterModelsDirHint, lang))
                    .size(11.0)
                    .color(pal.text_muted),
            );

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::RouterModelsMax, lang))
                        .size(12.0)
                        .color(pal.text_soft),
                );
                ui.add(
                    egui::DragValue::new(&mut settings.router_models_max)
                        .speed(1.0)
                        .range(1..=64),
                );
            });

            ui.add_space(4.0);
            widgets::figma_toggle_row(
                ui,
                Id::new("router_no_autoload_toggle"),
                &mut settings.router_no_autoload,
                i18n::t(i18n::Key::RouterNoAutoload, lang),
                Some(i18n::t(i18n::Key::RouterNoAutoloadHint, lang)),
                pal,
            );

            ui.add_space(6.0);
            widgets::figma_field_header(
                ui,
                i18n::t(i18n::Key::RouterPresetPath, lang),
                Some(i18n::t(i18n::Key::RouterKeyHint, lang)),
                pal,
            );
            ui.add_space(4.0);
            let mut preset_str = settings.router_preset_path.to_string_lossy().to_string();
            let input_w = (card_w - 118.0).max(240.0);
            if widgets::figma_input_box(
                ui,
                Id::new("router_preset_path_input"),
                &mut preset_str,
                input_w,
                "",
                pal,
            ) {
                settings.router_preset_path = std::path::PathBuf::from(&preset_str);
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let export = widgets::figma_auto_pill(
                    ui,
                    Id::new("router_export_ini_btn"),
                    i18n::t(i18n::Key::RouterExportIni, lang),
                    false,
                    true,
                    pal,
                );
                if export.clicked() {
                    let (ini, _) = crate::config::router_preset::export_presets_to_ini(settings);
                    let path = if settings.router_preset_path.as_os_str().is_empty() {
                        crate::config::router_preset::default_export_path(settings)
                    } else {
                        settings.router_preset_path.clone()
                    };
                    match crate::config::router_preset::write_ini(&path, &ini) {
                        Ok(()) => {
                            settings.router_preset_path = path;
                        }
                        Err(e) => {
                            log::warn!("[router] export INI failed: {}", e);
                        }
                    }
                }
            });

            // 能力探测提示（KVMem / 版本不支持）
            if settings.router_mode {
                ui.add_space(6.0);
                let snap = router_handle.snapshot();
                match snap.supported {
                    Some(false) => {
                        ui.label(
                            egui::RichText::new(i18n::t(i18n::Key::RouterUnsupported, lang))
                                .size(11.0)
                                .color(pal.danger_red),
                        );
                    }
                    None => {
                        ui.label(
                            egui::RichText::new(i18n::t(i18n::Key::RouterChecking, lang))
                                .size(11.0)
                                .color(pal.text_muted),
                        );
                    }
                    Some(true) => {}
                }
                if settings.llama_cpp_type_effective().is_kvmem() {
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::RouterKvmemWarn, lang))
                            .size(11.0)
                            .color(pal.warn_yellow),
                    );
                }
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            // ── 运行时控制（需 router 模式且 Server 已运行）──
            let running = matches!(
                server_manager.state(),
                ServerState::Running | ServerState::Starting
            );
            if !settings.router_mode {
                return;
            }
            if !running {
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::RouterNotRunning, lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );
                return;
            }

            let snap = router_handle.snapshot();
            let base = router::base_url_from_settings(&settings.host, settings.port);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let refresh = widgets::figma_auto_pill(
                    ui,
                    Id::new("router_refresh_btn"),
                    i18n::t(i18n::Key::RouterBtnRefresh, lang),
                    false,
                    !snap.busy,
                    pal,
                );
                if refresh.clicked() {
                    router_handle.refresh(base.clone());
                }
                if snap.busy {
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::RouterBusy, lang))
                            .size(11.0)
                            .color(pal.text_muted),
                    );
                }
            });

            if let Some(ref err) = snap.last_error {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{}: {}",
                        i18n::t(i18n::Key::RouterErrorPrefix, lang),
                        err
                    ))
                    .size(11.0)
                    .color(pal.danger_red),
                );
            }

            ui.add_space(8.0);
            if snap.models.is_empty() {
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::RouterNoModels, lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );
                return;
            }

            // 模型列表：每行显示 id + 状态 + 加载/卸载按钮
            egui::ScrollArea::vertical()
                .id_salt("router_model_list")
                .max_height(220.0)
                .show(ui, |ui| {
                    for m in &snap.models {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let status_text = match m.status.as_str() {
                                "loaded" => i18n::t(i18n::Key::RouterModelStatusLoaded, lang),
                                "loading" => i18n::t(i18n::Key::RouterModelStatusLoading, lang),
                                "unloaded" => i18n::t(i18n::Key::RouterModelStatusUnloaded, lang),
                                _ => m.status.as_str(),
                            };
                            ui.label(
                                egui::RichText::new(&m.id)
                                    .size(12.0)
                                    .color(pal.text_primary),
                            );
                            ui.label(
                                egui::RichText::new(format!("[{}]", status_text))
                                    .size(11.0)
                                    .color(if m.status == "loaded" {
                                        pal.ok_green
                                    } else {
                                        pal.text_muted
                                    }),
                            );
                            let is_loaded = m.status == "loaded" || m.status == "loading";
                            let btn_label = if is_loaded {
                                i18n::t(i18n::Key::RouterBtnUnload, lang)
                            } else {
                                i18n::t(i18n::Key::RouterBtnLoad, lang)
                            };
                            let btn = widgets::figma_auto_pill(
                                ui,
                                Id::new(("router_model_btn", &m.id)),
                                btn_label,
                                false,
                                !snap.busy,
                                pal,
                            );
                            if btn.clicked() {
                                if is_loaded {
                                    router_handle.unload(base.clone(), m.id.clone());
                                } else {
                                    // 加载时透传当前配置中的加载期参数（非 preset 逐模型覆盖时生效）
                                    let params = LoadParams {
                                        n_ctx: Some(settings.context_actual() as i64),
                                        n_gpu_layers: if settings.enable_gpu_layers {
                                            // -1/负值表示全部上 GPU，用 99 兼容大多数版本
                                            Some(99)
                                        } else {
                                            Some(0)
                                        },
                                        n_parallel: if settings.parallel_slots > 0 {
                                            Some(settings.parallel_slots)
                                        } else {
                                            None
                                        },
                                    };
                                    router_handle.load(base.clone(), m.id.clone(), params);
                                }
                            }
                        });
                    }
                });

            let _ = zh;
        },
    );
    tops.push(rect.top());
    tops
}
