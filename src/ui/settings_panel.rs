//! 设置面板 —— 通用与启动器 / 外观与主题 / 调试与系统服务 / 关于与自更新

use crate::app::{disable_auto_start, enable_auto_start, open_repo_url};
use crate::config::settings::{AppSettings, SettingsManager};
use crate::i18n::{self, Language};
use crate::theme::{AccentTheme, Palette};
use crate::ui::widgets;
use egui::{Color32, CornerRadius, RichText, Stroke};
use std::cell::RefCell;
use std::time::{Duration, Instant};

pub struct SettingsPanelOutput {
    pub tops: Vec<f32>,
    pub open_launch: bool,
    pub toast: Option<String>,
}

struct ServiceProbeCache {
    checked_at: Instant,
    status: String,
    exists: bool,
}

thread_local! {
    static SERVICE_PROBE_CACHE: RefCell<Option<ServiceProbeCache>> = const { RefCell::new(None) };
}

fn cached_service_probe() -> (String, bool) {
    if !cfg!(target_os = "linux") {
        return ("unknown".to_string(), false);
    }
    let now = Instant::now();
    if let Some(hit) = SERVICE_PROBE_CACHE.with(|cell| {
        let guard = cell.borrow();
        guard
            .as_ref()
            .filter(|c| now.duration_since(c.checked_at) < Duration::from_secs(3))
            .map(|c| (c.status.clone(), c.exists))
    }) {
        return hit;
    }
    let status = check_service_status();
    let exists = check_service_exists();
    SERVICE_PROBE_CACHE.with(|cell| {
        *cell.borrow_mut() = Some(ServiceProbeCache {
            checked_at: now,
            status: status.clone(),
            exists,
        });
    });
    (status, exists)
}

fn invalidate_service_probe() {
    SERVICE_PROBE_CACHE.with(|cell| *cell.borrow_mut() = None);
}

pub fn render(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    settings_manager: &SettingsManager,
    lang: &Language,
    server_manager: &crate::engine::server::ServerManager,
    show_about: &mut bool,
    debug_mode: &mut bool,
    updater: &crate::updater::UpdaterHandle,
    pal: &Palette,
    card_w: f32,
) -> SettingsPanelOutput {
    let mut tops = Vec::with_capacity(4);
    let mut open_launch = false;
    let mut toast: Option<String> = None;
    let is_zh = matches!(lang, Language::Zh);

    // ── Card 1: 通用与启动器 ──
    let (r_general, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SettingsLauncher, lang),
        pal,
        card_w,
        |ui| {
            // 语言
            widgets::figma_field_header(ui, i18n::t(i18n::Key::LabelLanguage, lang), None, pal);
            ui.add_space(6.0);
            let zh = i18n::t(i18n::Key::LangZh, lang);
            let en = i18n::t(i18n::Key::LangEn, lang);
            let is_en = settings.language == "en";
            if let Some(idx) = widgets::figma_chip_group(
                ui,
                ui.id().with("settings_lang_chips"),
                &[(zh, !is_en), (en, is_en)],
                pal,
            ) {
                settings.language = if idx == 1 {
                    "en".to_string()
                } else {
                    "zh".to_string()
                };
            }

            ui.add_space(12.0);
            // 默认启动主界面
            widgets::figma_field_header(
                ui,
                i18n::t(i18n::Key::V3DefaultStartViewLabel, lang),
                None,
                pal,
            );
            ui.add_space(6.0);
            let is_launch = settings.default_start_view == "launch";
            let lbl_server = i18n::t(i18n::Key::V3DefaultStartViewServer, lang);
            let lbl_launch = i18n::t(i18n::Key::V3DefaultStartViewLaunch, lang);
            if let Some(idx) = widgets::figma_chip_group(
                ui,
                ui.id().with("settings_start_view_chips"),
                &[(lbl_server, !is_launch), (lbl_launch, is_launch)],
                pal,
            ) {
                settings.default_start_view = if idx == 1 {
                    "launch".to_string()
                } else {
                    "server".to_string()
                };
                let _ = settings_manager.save(settings);
            }

            ui.add_space(12.0);
            // 快捷切换开关
            let mut auto = settings.auto_start;
            if widgets::figma_toggle_row(
                ui,
                ui.id().with("settings_auto_start"),
                &mut auto,
                i18n::t(i18n::Key::MenuItemAutoStart, lang),
                None,
                pal,
            ) {
                settings.auto_start = auto;
                if auto {
                    enable_auto_start(settings.silent_start);
                } else {
                    disable_auto_start();
                }
                let _ = settings_manager.save(settings);
            }

            if settings.auto_start {
                ui.add_space(6.0);
                let mut silent = settings.silent_start;
                if widgets::figma_toggle_row(
                    ui,
                    ui.id().with("settings_silent_start"),
                    &mut silent,
                    i18n::t(i18n::Key::MenuItemSilentStart, lang),
                    None,
                    pal,
                ) {
                    settings.silent_start = silent;
                    enable_auto_start(silent);
                    let _ = settings_manager.save(settings);
                }
            }

            ui.add_space(6.0);
            let mut rt = settings.realtime_save;
            if widgets::figma_toggle_row(
                ui,
                ui.id().with("settings_realtime_save"),
                &mut rt,
                i18n::t(i18n::Key::SettingsRealtimeSave, lang),
                None,
                pal,
            ) {
                settings.realtime_save = rt;
                let _ = settings_manager.save(settings);
            }

            ui.add_space(6.0);
            if widgets::figma_toggle_row(
                ui,
                ui.id().with("settings_skip_dl_warn"),
                &mut settings.skip_download_warning,
                i18n::t(i18n::Key::V3SkipDownloadWarning, lang),
                None,
                pal,
            ) {
                let _ = settings_manager.save(settings);
            }

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("settings_open_launch"),
                    i18n::t(i18n::Key::V3OpenLaunchScreen, lang),
                    true,
                    true,
                    pal,
                )
                .clicked()
                {
                    open_launch = true;
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("settings_save_cfg"),
                    i18n::t(i18n::Key::MenuItemSaveConfig, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if settings_manager.save(settings).is_ok() {
                        toast = Some(
                            if is_zh {
                                "配置已保存"
                            } else {
                                "Config saved"
                            }
                            .to_string(),
                        );
                    }
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("settings_load_cfg"),
                    i18n::t(i18n::Key::MenuItemLoadConfig, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Ok(s) = settings_manager.load() {
                        *settings = s;
                        toast = Some(
                            if is_zh {
                                "配置已重新加载"
                            } else {
                                "Config reloaded"
                            }
                            .to_string(),
                        );
                    }
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("settings_shortcut"),
                    i18n::t(i18n::Key::MenuItemCreateShortcut, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if crate::shortcut::create_desktop_shortcut().is_ok() {
                        toast = Some(
                            if is_zh {
                                "桌面快捷方式已创建"
                            } else {
                                "Desktop shortcut created"
                            }
                            .to_string(),
                        );
                    }
                }
            });
        },
    );
    tops.push(r_general.min.y);

    ui.add_space(18.0);

    // ── Card 2: 外观与主题 ──
    let (r_appearance, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::ThemeAppearance, lang),
        pal,
        card_w,
        |ui| {
            widgets::figma_field_header(ui, i18n::t(i18n::Key::ThemeColor, lang), None, pal);
            ui.add_space(8.0);
            let cur_theme = AccentTheme::from_hex(&settings.accent_color);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(12.0, 10.0);
                for theme in AccentTheme::ALL {
                    let selected = theme == cur_theme;
                    let col = theme.primary();
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::click());
                    let p = ui.painter();
                    if selected {
                        p.circle_stroke(
                            rect.center(),
                            16.0,
                            Stroke::new(2.0, if pal.dark { Color32::WHITE } else { col }),
                        );
                    } else if resp.hovered() {
                        p.circle_stroke(rect.center(), 15.5, Stroke::new(1.5, pal.border_input));
                    }
                    p.circle_filled(rect.center(), 12.5, col);
                    if selected {
                        let c = rect.center();
                        let chk_st = Stroke::new(2.0, Color32::WHITE);
                        p.line_segment(
                            [c + egui::vec2(-4.5, 0.2), c + egui::vec2(-1.0, 3.8)],
                            chk_st,
                        );
                        p.line_segment(
                            [c + egui::vec2(-1.0, 3.8), c + egui::vec2(5.2, -3.5)],
                            chk_st,
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.on_hover_text(theme.name(is_zh)).clicked() {
                        settings.accent_color = theme.hex().to_string();
                        if settings.realtime_save {
                            let _ = settings_manager.save(settings);
                        }
                    }
                }
            });

            ui.add_space(14.0);
            let mode_title = if is_zh { "颜色模式" } else { "Color Mode" };
            widgets::figma_field_header(ui, mode_title, None, pal);
            ui.add_space(6.0);
            let theme_opts = [
                (
                    i18n::t(i18n::Key::ThemeLight, lang),
                    settings.theme_mode == "light",
                ),
                (
                    i18n::t(i18n::Key::ThemeDark, lang),
                    settings.theme_mode == "dark",
                ),
                (
                    i18n::t(i18n::Key::ThemeSystem, lang),
                    settings.theme_mode != "light" && settings.theme_mode != "dark",
                ),
            ];
            if let Some(idx) =
                widgets::figma_chip_group(ui, ui.id().with("settings_theme_mode"), &theme_opts, pal)
            {
                settings.theme_mode = match idx {
                    0 => "light".to_string(),
                    1 => "dark".to_string(),
                    _ => "auto".to_string(),
                };
                if settings.realtime_save {
                    let _ = settings_manager.save(settings);
                }
            }
        },
    );
    tops.push(r_appearance.min.y);

    ui.add_space(18.0);

    // ── Card 3: 调试与系统服务 ──
    let debug_svc_title = if is_zh {
        "调试与系统服务"
    } else {
        "Debug & Service"
    };
    let (r_debug, _) = widgets::figma_card(ui, debug_svc_title, pal, card_w, |ui| {
        let mut log_to_file = settings.log_to_file;
        if widgets::figma_toggle_row(
            ui,
            ui.id().with("settings_log_to_file"),
            &mut log_to_file,
            i18n::t(i18n::Key::MenuItemLogToFile, lang),
            None,
            pal,
        ) {
            settings.log_to_file = log_to_file;
            crate::set_log_to_file(log_to_file);
            let _ = settings_manager.save(settings);
        }

        ui.add_space(6.0);
        widgets::figma_toggle_row(
            ui,
            ui.id().with("settings_debug_mode"),
            debug_mode,
            i18n::t(i18n::Key::MenuItemDebugMode, lang),
            None,
            pal,
        );

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(12.0);

        widgets::figma_field_header(
            ui,
            i18n::t(i18n::Key::SettingsSystemService, lang),
            None,
            pal,
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(i18n::t(i18n::Key::SystemServiceDescription, lang))
                .size(12.5)
                .color(pal.text_muted),
        );

        let (status, service_exists) = cached_service_probe();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(i18n::t(i18n::Key::SystemServiceStatus, lang))
                    .size(13.0)
                    .strong()
                    .color(pal.text_soft),
            );
            let (status_text, status_color) = match status.as_str() {
                "running" => (
                    i18n::t(i18n::Key::SystemServiceStatusRunning, lang),
                    pal.ok_green,
                ),
                "stopped" => (
                    i18n::t(i18n::Key::SystemServiceStatusStopped, lang),
                    pal.danger_red,
                ),
                _ => (
                    i18n::t(i18n::Key::SystemServiceStatusUnknown, lang),
                    pal.text_muted,
                ),
            };
            ui.label(RichText::new(status_text).size(13.0).color(status_color));
        });

        ui.add_space(8.0);
        let on_linux = cfg!(target_os = "linux");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_start"),
                i18n::t(i18n::Key::SystemServiceStart, lang),
                false,
                on_linux && status != "running",
                pal,
            )
            .clicked()
            {
                if let Err(e) = run_systemctl("start") {
                    log::warn!("[system-service] start failed: {}", e);
                }
                invalidate_service_probe();
            }
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_stop"),
                i18n::t(i18n::Key::SystemServiceStop, lang),
                false,
                on_linux && status == "running",
                pal,
            )
            .clicked()
            {
                if let Err(e) = run_systemctl("stop") {
                    log::warn!("[system-service] stop failed: {}", e);
                }
                invalidate_service_probe();
            }
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_restart"),
                i18n::t(i18n::Key::SystemServiceRestart, lang),
                false,
                on_linux && status == "running",
                pal,
            )
            .clicked()
            {
                if let Err(e) = run_systemctl("restart") {
                    log::warn!("[system-service] restart failed: {}", e);
                }
                invalidate_service_probe();
            }
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_details"),
                i18n::t(i18n::Key::SystemServiceViewDetails, lang),
                false,
                !settings.system_service_selected_preset.is_empty(),
                pal,
            )
            .clicked()
            {
                settings.show_system_service_details = true;
            }
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_uninstall"),
                i18n::t(i18n::Key::SystemServiceUninstall, lang),
                false,
                on_linux && service_exists,
                pal,
            )
            .clicked()
            {
                if let Err(e) = uninstall_service() {
                    log::warn!("[system-service] uninstall failed: {}", e);
                }
                invalidate_service_probe();
            }
        });

        if !on_linux {
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::t(i18n::Key::SystemServiceNotAvailable, lang))
                    .size(12.0)
                    .color(pal.text_dim),
            );
        } else if !service_exists {
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::t(i18n::Key::SystemServiceNotFound, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );
        }

        ui.add_space(10.0);
        widgets::figma_field_header(
            ui,
            i18n::t(i18n::Key::SystemServiceSelectPreset, lang),
            None,
            pal,
        );
        ui.add_space(6.0);
        let preset_names: Vec<String> = settings.presets.iter().map(|p| p.name.clone()).collect();
        if preset_names.is_empty() {
            ui.label(
                RichText::new(i18n::t(i18n::Key::SystemServiceNoPresets, lang))
                    .size(12.5)
                    .color(pal.text_dim),
            );
        } else {
            let chip_opts: Vec<(&str, bool)> = preset_names
                .iter()
                .map(|n| (n.as_str(), *n == settings.system_service_selected_preset))
                .collect();
            if let Some(idx) =
                widgets::figma_chip_group(ui, ui.id().with("svc_preset_chips"), &chip_opts, pal)
            {
                if let Some(picked) = preset_names.get(idx) {
                    settings.system_service_selected_preset = picked.clone();
                }
            }
        }

        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_apply_update"),
                i18n::t(i18n::Key::SystemServiceApplyAndUpdate, lang),
                false,
                on_linux && !settings.system_service_selected_preset.is_empty(),
                pal,
            )
            .clicked()
            {
                let selected_name = settings.system_service_selected_preset.clone();
                if let Some(preset) = settings
                    .presets
                    .iter()
                    .find(|p| p.name == selected_name)
                    .cloned()
                {
                    preset.apply_to(settings);
                    let template = i18n::t(i18n::Key::LinuxServiceFileContent, lang);
                    let cmd = server_manager.build_launch_command(settings);
                    let content = build_systemd_service_file(&template, &cmd);
                    if let Err(e) = create_service_file(&content) {
                        log::warn!("[system-service] update failed: {}", e);
                    }
                    invalidate_service_probe();
                }
            }
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("svc_generate"),
                i18n::t(i18n::Key::SystemServiceGenerate, lang),
                false,
                on_linux,
                pal,
            )
            .clicked()
            {
                let template = i18n::t(i18n::Key::LinuxServiceFileContent, lang);
                let cmd = server_manager.build_launch_command(settings);
                let content = build_systemd_service_file(&template, &cmd);
                if let Err(e) = create_service_file(&content) {
                    log::warn!("[system-service] create failed: {}", e);
                }
                invalidate_service_probe();
            }
            ui.label(
                RichText::new("/etc/systemd/system/llama-server.service")
                    .size(12.0)
                    .color(pal.text_dim),
            );
        });
    });
    tops.push(r_debug.min.y);

    // ── 服务详情弹窗 ──
    if settings.show_system_service_details {
        let template = i18n::t(i18n::Key::LinuxServiceFileContent, lang);
        let cmd = if let Some(preset) = settings
            .presets
            .iter()
            .find(|p| p.name == settings.system_service_selected_preset)
        {
            let mut temp_settings = settings.clone();
            preset.clone().apply_to(&mut temp_settings);
            server_manager.build_launch_command(&temp_settings)
        } else {
            server_manager.build_launch_command(settings)
        };
        let mut content = build_systemd_service_file(&template, &cmd);

        let mut copy_clicked = false;
        let should_close = widgets::figma_dialog(
            ui.ctx(),
            "system_service_details_dialog",
            i18n::t(i18n::Key::SystemServiceDetailsServiceWindowTitle, lang),
            540.0,
            ui.ctx().content_rect().height() * 0.8,
            pal,
            |ui, avail_h| {
                widgets::figma_multiline_box(
                    ui,
                    ui.id().with("systemd_service_preview"),
                    &mut content,
                    egui::vec2(ui.available_width(), (avail_h - 10.0).max(160.0)),
                    "",
                    true,
                    pal,
                );
            },
            |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::figma_auto_pill(
                        ui,
                        ui.id().with("svc_copy_unit"),
                        i18n::t(i18n::Key::BtnCopyServiceFile, lang),
                        true,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        copy_clicked = true;
                    }
                });
                false
            },
        );
        if copy_clicked {
            ui.ctx().copy_text(content);
        }
        settings.show_system_service_details = !should_close;
    }

    ui.add_space(18.0);

    // ── Card 4: 关于与更新 ──
    let (r_about, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SettingsAbout, lang),
        pal,
        card_w,
        |ui| {
            ui.label(
                RichText::new(i18n::t(i18n::Key::AboutVersion, lang))
                    .size(14.5)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::t(i18n::Key::AboutDescription, lang))
                    .size(13.0)
                    .color(pal.text_soft),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(i18n::t(i18n::Key::AboutCopyright, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );

            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("about_repo_btn"),
                    i18n::t(i18n::Key::MenuItemRepo, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    open_repo_url();
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("about_dialog_btn"),
                    i18n::t(i18n::Key::AboutTitle, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    *show_about = true;
                }
            });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);

            let status = updater.snapshot();
            let busy = matches!(
                status.state,
                crate::updater::UpdateState::Checking
                    | crate::updater::UpdateState::Downloading
                    | crate::updater::UpdateState::Installing
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                match status.state {
                    crate::updater::UpdateState::Idle
                    | crate::updater::UpdateState::UpToDate
                    | crate::updater::UpdateState::Error(_) => {
                        if widgets::figma_auto_pill(
                            ui,
                            ui.id().with("upd_check_btn"),
                            i18n::t(i18n::Key::BtnCheckUpdate, lang),
                            false,
                            !busy,
                            pal,
                        )
                        .clicked()
                        {
                            updater.check();
                        }
                    }
                    crate::updater::UpdateState::Available(_) => {
                        if widgets::figma_auto_pill(
                            ui,
                            ui.id().with("upd_install_btn"),
                            i18n::t(i18n::Key::BtnInstallUpdate, lang),
                            true,
                            true,
                            pal,
                        )
                        .clicked()
                        {
                            updater.install();
                        }
                    }
                    _ => {
                        widgets::figma_auto_pill(
                            ui,
                            ui.id().with("upd_busy_btn"),
                            i18n::t(i18n::Key::BtnCheckUpdate, lang),
                            false,
                            false,
                            pal,
                        );
                    }
                }

                let (status_str, status_col) = match &status.state {
                    crate::updater::UpdateState::Checking => (
                        i18n::t(i18n::Key::UpdChecking, lang).to_string(),
                        pal.text_muted,
                    ),
                    crate::updater::UpdateState::UpToDate => (
                        i18n::t(i18n::Key::UpdLatest, lang).to_string(),
                        pal.ok_green,
                    ),
                    crate::updater::UpdateState::Available(v) => (
                        format!("{} v{}", i18n::t(i18n::Key::UpdAvailable, lang), v),
                        pal.warn_yellow,
                    ),
                    crate::updater::UpdateState::Downloading => {
                        let pct = if status.total > 0 {
                            format!(
                                "{} ({:.0}%)",
                                i18n::t(i18n::Key::UpdDownloading, lang),
                                status.done as f64 * 100.0 / status.total as f64
                            )
                        } else {
                            i18n::t(i18n::Key::UpdDownloading, lang).to_string()
                        };
                        (pct, pal.text_soft)
                    }
                    crate::updater::UpdateState::Installing => (
                        i18n::t(i18n::Key::UpdInstalling, lang).to_string(),
                        pal.warn_yellow,
                    ),
                    crate::updater::UpdateState::Error(msg) => {
                        let txt = if msg == crate::updater::ERR_NETWORK {
                            i18n::t(i18n::Key::UpdNetworkError, lang).to_string()
                        } else {
                            format!("{}: {}", i18n::t(i18n::Key::UpdError, lang), msg)
                        };
                        (txt, pal.danger_red)
                    }
                    crate::updater::UpdateState::Idle => (String::new(), pal.text_muted),
                };
                if !status_str.is_empty() {
                    ui.label(RichText::new(status_str).size(12.5).color(status_col));
                }
            });

            if let crate::updater::UpdateState::Downloading = status.state {
                ui.add_space(8.0);
                let frac = if status.total > 0 {
                    (status.done as f64 / status.total as f64).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(280.0, 14.0), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(7), pal.bg_input);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(7),
                    Stroke::new(1.0, pal.border_input),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(
                        rect.min,
                        egui::vec2((rect.width() * frac).max(6.0), rect.height()),
                    ),
                    CornerRadius::same(7),
                    pal.accent,
                );
            }
        },
    );
    tops.push(r_about.min.y);

    SettingsPanelOutput {
        tops,
        open_launch,
        toast,
    }
}

/// 构建 systemd 服务文件内容
fn build_systemd_service_file(template: &str, cmd: &str) -> String {
    let username = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "your-username".to_string());

    let home_dir = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("/home/{}", username));

    let template = template
        .replace("your-username", &username)
        .replace("/home/your-username", &home_dir);

    let mut lines: Vec<String> = template.lines().map(String::from).collect();
    let mut in_exec_start = false;

    for line in &mut lines {
        if line.starts_with("ExecStart=") {
            *line = format!("ExecStart={}", cmd);
            in_exec_start = true;
        } else if in_exec_start && line.starts_with("    ") {
            line.clear();
        } else {
            in_exec_start = false;
        }
    }

    let mut result = Vec::new();
    let mut prev_empty = false;
    for line in lines {
        let is_empty = line.trim().is_empty();
        if !is_empty || !prev_empty {
            result.push(line);
        }
        prev_empty = is_empty;
    }

    result.join("\n")
}

/// 检查服务状态
fn check_service_status() -> String {
    let output = std::process::Command::new("systemctl")
        .args(["is-active", "llama-server.service"])
        .output();
    match output {
        Ok(o) => {
            let status = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if status == "active" {
                "running".to_string()
            } else if status == "inactive" || status == "failed" {
                "stopped".to_string()
            } else {
                "unknown".to_string()
            }
        }
        Err(_) => "unknown".to_string(),
    }
}

/// 检查服务是否存在
fn check_service_exists() -> bool {
    let output = std::process::Command::new("systemctl")
        .args(["list-unit-files", "llama-server.service"])
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).contains("llama-server.service"),
        Err(_) => false,
    }
}

/// 执行 systemctl 命令（需要 pkexec）
fn run_systemctl(action: &str) -> Result<String, String> {
    let output = std::process::Command::new("pkexec")
        .args(["systemctl", action, "llama-server.service"])
        .output()
        .map_err(|e| format!("执行失败: {}", e))?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Err(if stderr.is_empty() {
            "操作被取消".to_string()
        } else {
            stderr
        })
    }
}

/// 生成服务文件并复制到 systemd 目录
fn create_service_file(content: &str) -> Result<String, String> {
    let temp_path = "/tmp/llama-server.service";
    std::fs::write(temp_path, content).map_err(|e| format!("写入临时文件失败: {}", e))?;

    let output = std::process::Command::new("pkexec")
        .args(["cp", temp_path, "/etc/systemd/system/llama-server.service"])
        .output()
        .map_err(|e| format!("复制文件失败: {}", e))?;

    if !output.status.success() {
        return Err("复制文件失败".to_string());
    }

    Ok("/etc/systemd/system/llama-server.service".to_string())
}

/// 卸载服务：先停止（如果运行中），再删除服务文件
fn uninstall_service() -> Result<String, String> {
    let status = check_service_status();
    if status == "running" {
        run_systemctl("stop")?;
    }

    let output = std::process::Command::new("pkexec")
        .args(["rm", "/etc/systemd/system/llama-server.service"])
        .output()
        .map_err(|e| format!("删除服务文件失败: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(if stderr.is_empty() {
            "删除服务文件失败".to_string()
        } else {
            stderr
        });
    }

    let _ = std::process::Command::new("pkexec")
        .args(["systemctl", "daemon-reload"])
        .output();

    Ok("服务已卸载".to_string())
}
