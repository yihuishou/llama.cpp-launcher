//! Figma 3.0 Server 配置面板（完整保留后端能力：变体下载/Lemonade ROCm/TurboQuant/网络/RPC/API安全）

use crate::config::settings::{AppSettings, LlamaCppType, SettingsManager};
use crate::engine::rpc::RpcManager;
use crate::engine::server::ServerManager;
use crate::i18n::{self, Language};
use crate::theme::Palette;
use crate::ui::shell_state::UiShellState;
use crate::ui::widgets;
use egui::{Id, Ui, Vec2};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;

#[allow(clippy::too_many_arguments)]
pub fn render(
    ui: &mut Ui,
    settings: &mut AppSettings,
    settings_manager: &SettingsManager,
    shell: &mut UiShellState,
    lang: &Language,
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))] server_manager: &ServerManager,
    _rpc_manager: &RpcManager,
    downloader: &crate::downloader::DownloadHandle,
    check_update: &mut Option<poll_promise::Promise<(String, Option<String>)>>,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let now = ui.ctx().input(|i| i.time);
    let snapshot = downloader.snapshot();
    if let crate::downloader::DownloadState::Success(path) = &snapshot.state {
        let new_path = PathBuf::from(path.as_str());
        if settings.server_path != new_path {
            settings.server_path = new_path;
        }
    }

    let mut tops = Vec::new();
    let col_w = ((card_w - 148.0) * 0.5).clamp(240.0, 320.0);

    // ── Card 0: 配置（可执行文件、类型、分支、变体、下载与更新）──
    let (r0, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::PanelServerTitle, lang),
        pal,
        card_w,
        |ui| {
            widgets::figma_field_header(ui, i18n::t(i18n::Key::LabelServerPath, lang), None, pal);
            ui.add_space(6.0);
            let mut srv_path = settings.server_path.to_string_lossy().to_string();
            if widgets::figma_input_box(
                ui,
                Id::new("srv_exe_path"),
                &mut srv_path,
                (card_w - 120.0).min(680.0),
                "D:/llama.cpp/bin/llama-server.exe",
                pal,
            ) {
                settings.server_path = PathBuf::from(srv_path);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if widgets::figma_auto_pill(
                    ui,
                    Id::new("srv_browse"),
                    i18n::t(i18n::Key::BtnBrowse, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title(i18n::t(i18n::Key::DialogSelectServer, lang))
                        .add_filter(i18n::t(i18n::Key::FilterExecutable, lang), &["exe"])
                        .pick_file()
                    {
                        settings.server_path = path;
                    }
                }
                if widgets::figma_auto_pill(
                    ui,
                    Id::new("srv_detect"),
                    i18n::t(i18n::Key::BtnAutoDetect, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = settings_manager.auto_detect_server_path() {
                        settings.server_path = path;
                    } else {
                        settings.server_path = PathBuf::new();
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    let server_exists = server_manager.check_server(&settings.server_path);
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_auth"),
                        i18n::t(i18n::Key::BtnAutoAuthorize, lang),
                        false,
                        server_exists,
                        pal,
                    )
                    .clicked()
                    {
                        if let Err(e) = server_manager.authorize_server(&settings.server_path) {
                            log::error!("自动授权失败: {}", e);
                        }
                    }
                }
                if widgets::figma_auto_pill(
                    ui,
                    Id::new("srv_ver"),
                    i18n::t(i18n::Key::BtnCheckVersion, lang),
                    false,
                    !settings.server_path.as_os_str().is_empty(),
                    pal,
                )
                .clicked()
                {
                    settings.llama_version = get_local_llama_version(&settings.server_path);
                }
                if !settings.llama_version.is_empty() {
                    ui.label(
                        egui::RichText::new(&settings.llama_version)
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                }
                if settings.update_available == Some(true) {
                    let text = if let Some(ref tag) = settings.new_version_tag {
                        format!("{} {}", i18n::t(i18n::Key::StatusNewVersion, lang), tag)
                    } else {
                        i18n::t(i18n::Key::StatusNewVersion, lang).to_string()
                    };
                    ui.label(egui::RichText::new(text).size(12.0).color(pal.accent));
                }
            });

            ui.add_space(14.0);
            ui.columns(2, |cols| {
                // 左列：llama.cpp 类型 + 分支 + 发布通道
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::LabelLlamaCppType, lang),
                    None,
                    pal,
                );
                cols[0].add_space(6.0);
                let type_opts = [
                    (
                        i18n::t(i18n::Key::LlamaCppTypeAuto, lang),
                        settings.llama_cpp_type.is_none(),
                    ),
                    (
                        i18n::t(i18n::Key::LlamaCppTypeStandard, lang),
                        settings.llama_cpp_type == Some(LlamaCppType::Standard),
                    ),
                    (
                        i18n::t(i18n::Key::LlamaCppTypeKvmem, lang),
                        settings.llama_cpp_type == Some(LlamaCppType::Kvmem),
                    ),
                ];
                if let Some(sel) = widgets::figma_chip_group(
                    &mut cols[0],
                    Id::new("srv_type_grp"),
                    &type_opts,
                    pal,
                ) {
                    settings.llama_cpp_type = match sel {
                        0 => None,
                        1 => Some(LlamaCppType::Standard),
                        _ => Some(LlamaCppType::Kvmem),
                    };
                }

                cols[0].add_space(12.0);
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::BranchLabel, lang),
                    None,
                    pal,
                );
                cols[0].add_space(6.0);
                let branch_opts = [
                    (
                        i18n::t(i18n::Key::BranchMain, lang),
                        settings.llama_branch == "main",
                    ),
                    (
                        i18n::t(i18n::Key::BranchLemonadeRocm, lang),
                        settings.llama_branch == "lemonade_rocm",
                    ),
                    (
                        i18n::t(i18n::Key::BranchTurboQuant, lang),
                        settings.llama_branch == "turboquant",
                    ),
                ];
                if let Some(sel) = widgets::figma_chip_group(
                    &mut cols[0],
                    Id::new("srv_branch_grp"),
                    &branch_opts,
                    pal,
                ) {
                    settings.llama_branch =
                        ["main", "lemonade_rocm", "turboquant"][sel].to_string();
                }

                let is_lemonade = settings.llama_branch == "lemonade_rocm";
                let is_turboquant = settings.llama_branch == "turboquant";
                if is_lemonade {
                    settings.download_variant = "rocm_lemonade".to_string();
                    if settings.release_channel != "preview" {
                        settings.release_channel = "preview".to_string();
                    }
                } else if !is_lemonade && !is_turboquant {
                    cols[0].add_space(12.0);
                    widgets::figma_field_header(
                        &mut cols[0],
                        i18n::t(i18n::Key::ReleaseChannelLabel, lang),
                        None,
                        pal,
                    );
                    cols[0].add_space(6.0);
                    let ch_opts = [
                        (
                            i18n::t(i18n::Key::ReleaseChannelStable, lang),
                            settings.release_channel == "stable",
                        ),
                        (
                            i18n::t(i18n::Key::ReleaseChannelPreview, lang),
                            settings.release_channel == "preview",
                        ),
                    ];
                    if let Some(sel) = widgets::figma_chip_group(
                        &mut cols[0],
                        Id::new("srv_ch_grp"),
                        &ch_opts,
                        pal,
                    ) {
                        settings.release_channel =
                            if sel == 0 { "stable" } else { "preview" }.to_string();
                    }
                }

                // 右列：计算后端 / GPU 目标 + 内嵌 CUDA + 下载/检查更新
                let is_linux = cfg!(target_os = "linux");
                if is_lemonade {
                    widgets::figma_field_header(
                        &mut cols[1],
                        i18n::t(i18n::Key::GpuTargetLabel, lang),
                        None,
                        pal,
                    );
                    cols[1].add_space(6.0);
                    let targets = [
                        ("gfx103X", i18n::t(i18n::Key::VariantGpuGfx103X, lang)),
                        ("gfx110X", i18n::t(i18n::Key::VariantGpuGfx110X, lang)),
                        ("gfx1150", i18n::t(i18n::Key::VariantGpuGfx1150, lang)),
                        ("gfx1151", i18n::t(i18n::Key::VariantGpuGfx1151, lang)),
                        ("gfx120X", i18n::t(i18n::Key::VariantGpuGfx120X, lang)),
                        ("gfx908", i18n::t(i18n::Key::VariantGpuGfx908, lang)),
                        ("gfx90a", i18n::t(i18n::Key::VariantGpuGfx90a, lang)),
                    ];
                    let opts: Vec<(&str, bool)> = targets
                        .iter()
                        .map(|(k, l)| (*l, *k == settings.rocm_gpu_target))
                        .collect();
                    if let Some(sel) =
                        widgets::figma_chip_group(&mut cols[1], Id::new("srv_rocm_tgt"), &opts, pal)
                    {
                        settings.rocm_gpu_target = targets[sel].0.to_string();
                    }
                } else {
                    if settings.download_variant == "gpu"
                        || settings.download_variant == "rocm_lemonade"
                    {
                        settings.download_variant =
                            if is_linux { "vulkan" } else { "cuda124" }.to_string();
                    }
                    widgets::figma_field_header(
                        &mut cols[1],
                        i18n::t(i18n::Key::SubSectionLlamaCppDownload, lang),
                        None,
                        pal,
                    );
                    cols[1].add_space(6.0);
                    let mut vlist: Vec<(&str, &str)> =
                        vec![("cpu", i18n::t(i18n::Key::VariantCpu, lang))];
                    if !is_linux {
                        vlist.push(("cuda124", i18n::t(i18n::Key::VariantGpuCuda, lang)));
                        vlist.push(("cuda133", i18n::t(i18n::Key::VariantGpuCuda133, lang)));
                    }
                    if !(is_turboquant && !is_linux) {
                        vlist.push(("rocm10", i18n::t(i18n::Key::VariantGpuRocm10, lang)));
                    }
                    vlist.push(("vulkan", i18n::t(i18n::Key::VariantGpuVulkan, lang)));
                    if !is_turboquant {
                        vlist.push(("sycl", i18n::t(i18n::Key::VariantGpuSycl, lang)));
                        vlist.push(("openvino", i18n::t(i18n::Key::VariantGpuOpenVino, lang)));
                    }
                    let opts: Vec<(&str, bool)> = vlist
                        .iter()
                        .map(|(k, l)| (*l, *k == settings.download_variant))
                        .collect();
                    if let Some(sel) =
                        widgets::figma_chip_group(&mut cols[1], Id::new("srv_var_grp"), &opts, pal)
                    {
                        settings.download_variant = vlist[sel].0.to_string();
                    }
                }

                if cfg!(target_os = "windows")
                    && !is_turboquant
                    && (settings.download_variant == "cuda124"
                        || settings.download_variant == "cuda133")
                {
                    cols[1].add_space(10.0);
                    widgets::figma_toggle_row(
                        &mut cols[1],
                        Id::new("srv_cudart_tog"),
                        &mut settings.download_cuda_lib,
                        i18n::t(i18n::Key::CudaLibDownloadLabel, lang),
                        None,
                        pal,
                    );
                }

                cols[1].add_space(12.0);
                let platform_supported = cfg!(target_os = "windows") || cfg!(target_os = "linux");
                let busy = downloader.is_busy();
                let checking = check_update.is_some();

                cols[1].horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_dl_btn"),
                        i18n::t(i18n::Key::BtnDownloadLlamaCpp, lang),
                        true,
                        platform_supported && !busy,
                        pal,
                    )
                    .clicked()
                    {
                        if settings.skip_download_warning {
                            let variant =
                                crate::downloader::DownloadVariant::from_settings_with_gpu_target(
                                    &settings.download_variant,
                                    &settings.rocm_gpu_target,
                                );
                            downloader.start_download(
                                settings_manager.config_dir().to_path_buf(),
                                variant,
                                settings.release_channel.clone(),
                                settings.download_cuda_lib,
                                settings.llama_branch.clone(),
                            );
                        } else {
                            shell.download_warning_open = true;
                            shell.download_warning_opened_at = now;
                            shell.download_warning_dont_ask = false;
                        }
                    }

                    if busy {
                        if widgets::figma_auto_pill(
                            ui,
                            Id::new("srv_dl_cancel"),
                            i18n::t(i18n::Key::BtnCancel, lang),
                            false,
                            true,
                            pal,
                        )
                        .clicked()
                        {
                            downloader.request_cancel();
                        }
                    }

                    let upd_lbl = if checking {
                        i18n::t(i18n::Key::StatusChecking, lang)
                    } else {
                        i18n::t(i18n::Key::BtnCheckUpdate, lang)
                    };
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_chk_upd"),
                        upd_lbl,
                        false,
                        !settings.server_path.as_os_str().is_empty() && !checking,
                        pal,
                    )
                    .clicked()
                    {
                        let variant =
                            crate::downloader::DownloadVariant::from_settings_with_gpu_target(
                                &settings.download_variant,
                                &settings.rocm_gpu_target,
                            );
                        let server_path = settings.server_path.clone();
                        let release_channel = settings.release_channel.clone();
                        let llama_branch = settings.llama_branch.clone();
                        *check_update = Some(poll_promise::Promise::spawn_thread(
                            "check-update",
                            move || {
                                let llama_version = get_local_llama_version(&server_path);
                                match crate::downloader::fetch_latest_tag(
                                    variant,
                                    &release_channel,
                                    &llama_branch,
                                ) {
                                    Ok(latest) => {
                                        let up_to_date = is_local_version_up_to_date(
                                            &llama_version,
                                            &latest,
                                            &llama_branch,
                                        );
                                        (
                                            llama_version,
                                            if up_to_date { None } else { Some(latest) },
                                        )
                                    }
                                    Err(e) => {
                                        log::error!("检查更新失败: {}", e);
                                        (llama_version, None)
                                    }
                                }
                            },
                        ));
                    }
                });

                match &snapshot.state {
                    crate::downloader::DownloadState::Running => {
                        cols[1]
                            .ctx()
                            .request_repaint_after(std::time::Duration::from_millis(80));
                        let phase_key = match snapshot.phase {
                            crate::downloader::Phase::FetchingRelease => i18n::Key::DlPhaseFetching,
                            crate::downloader::Phase::Downloading => i18n::Key::DlPhaseDownloading,
                            crate::downloader::Phase::Extracting => i18n::Key::DlPhaseExtracting,
                            crate::downloader::Phase::LocatingServer => i18n::Key::DlPhaseLocating,
                        };
                        let ratio = snapshot
                            .total
                            .map(|t| {
                                if t > 0 {
                                    snapshot.done as f32 / t as f32
                                } else {
                                    0.0
                                }
                            })
                            .unwrap_or(0.0);
                        cols[1].add_space(8.0);
                        cols[1].label(
                            egui::RichText::new(format!(
                                "{} ({:.1}%)",
                                i18n::t(phase_key, lang),
                                ratio * 100.0
                            ))
                            .size(12.5)
                            .color(pal.text_soft),
                        );
                        cols[1].add_space(4.0);
                        let (bar_r, _) = cols[1].allocate_exact_size(
                            Vec2::new((col_w - 10.0).max(180.0), 6.0),
                            egui::Sense::hover(),
                        );
                        cols[1].painter().rect_filled(
                            bar_r,
                            egui::CornerRadius::same(3),
                            pal.bg_input,
                        );
                        cols[1].painter().rect_filled(
                            egui::Rect::from_min_size(
                                bar_r.min,
                                Vec2::new(bar_r.width() * ratio.clamp(0.0, 1.0), 6.0),
                            ),
                            egui::CornerRadius::same(3),
                            pal.accent,
                        );
                    }
                    crate::downloader::DownloadState::Success(_) => {
                        cols[1].add_space(6.0);
                        cols[1].label(
                            egui::RichText::new(i18n::t(i18n::Key::DlSuccess, lang))
                                .size(12.5)
                                .color(pal.ok_green),
                        );
                    }
                    crate::downloader::DownloadState::Error(msg) => {
                        let disp = if msg == crate::downloader::ERR_NETWORK {
                            i18n::t(i18n::Key::UpdNetworkError, lang).to_string()
                        } else {
                            format!("{}: {}", i18n::t(i18n::Key::DlFailed, lang), msg)
                        };
                        cols[1].add_space(6.0);
                        cols[1].label(egui::RichText::new(disp).size(12.5).color(pal.danger_red));
                    }
                    crate::downloader::DownloadState::Idle => {}
                }
            });
        },
    );
    tops.push(r0.top());
    ui.add_space(28.0);

    // ── Card 1: 网络 ──
    let (r1, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionNetwork, lang),
        pal,
        card_w,
        |ui| {
            ui.columns(2, |cols| {
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::LabelHost, lang),
                    None,
                    pal,
                );
                cols[0].add_space(6.0);
                widgets::figma_input_box(
                    &mut cols[0],
                    Id::new("srv_host"),
                    &mut settings.host,
                    col_w,
                    "127.0.0.1",
                    pal,
                );
                cols[0].add_space(8.0);
                cols[0].horizontal(|ui| {
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_h_loc"),
                        i18n::t(i18n::Key::BtnHostLocal, lang),
                        settings.host == "127.0.0.1",
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        settings.host = "127.0.0.1".to_string();
                    }
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_h_any"),
                        i18n::t(i18n::Key::BtnHostAny, lang),
                        settings.host == "0.0.0.0",
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        settings.host = "0.0.0.0".to_string();
                    }
                });
                cols[0].add_space(12.0);
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::LabelParallelSlots, lang),
                    None,
                    pal,
                );
                cols[0].add_space(6.0);
                widgets::figma_drag_value(
                    &mut cols[0],
                    Id::new("srv_slots"),
                    &mut settings.parallel_slots,
                    -1..=1024,
                    1.0,
                    160.0,
                    "",
                    pal,
                );
                if settings.parallel_slots == 0 {
                    settings.parallel_slots = 1;
                }

                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelPort, lang),
                    None,
                    pal,
                );
                cols[1].add_space(6.0);
                widgets::figma_drag_value(
                    &mut cols[1],
                    Id::new("srv_port"),
                    &mut settings.port,
                    1..=65535,
                    1.0,
                    160.0,
                    "",
                    pal,
                );
                cols[1].add_space(39.0);
                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelAlias, lang),
                    None,
                    pal,
                );
                cols[1].add_space(6.0);
                widgets::figma_input_box(
                    &mut cols[1],
                    Id::new("srv_alias"),
                    &mut settings.alias,
                    col_w,
                    "",
                    pal,
                );
            });
        },
    );
    tops.push(r1.top());
    ui.add_space(28.0);

    // ── Card 2: 功能开关 ──
    let (r2, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionFeatures, lang),
        pal,
        card_w,
        |ui| {
            ui.columns(2, |cols| {
                widgets::figma_toggle_row(
                    &mut cols[0],
                    Id::new("srv_verb"),
                    &mut settings.verbose,
                    i18n::t(i18n::Key::CheckboxVerbose, lang),
                    None,
                    pal,
                );
                cols[0].add_space(8.0);
                widgets::figma_toggle_row(
                    &mut cols[0],
                    Id::new("srv_ts_en"),
                    &mut settings.enable_log_timestamps,
                    i18n::t(i18n::Key::EnableLogTimestamps, lang),
                    None,
                    pal,
                );
                if settings.enable_log_timestamps {
                    cols[0].indent("ts_sub", |ui| {
                        widgets::figma_toggle_row(
                            ui,
                            Id::new("srv_ts_val"),
                            &mut settings.log_timestamps,
                            i18n::t(i18n::Key::CheckboxLogTimestamps, lang),
                            None,
                            pal,
                        );
                    });
                }
                cols[0].add_space(8.0);
                widgets::figma_toggle_row(
                    &mut cols[0],
                    Id::new("srv_offline"),
                    &mut settings.offline_mode,
                    i18n::t(i18n::Key::CheckboxOfflineMode, lang),
                    None,
                    pal,
                );
                cols[0].add_space(8.0);
                let rpc_help = if matches!(lang, Language::Zh) {
                    "开启后为 llama-server 传入 --rpc <节点地址> 连接远端算力节点（与右下角「启动本机 RPC 服务」互不冲突，可独立开关）"
                } else {
                    "Passes --rpc <endpoints> to llama-server as an RPC client. Independent from the bottom-right local RPC worker."
                };
                widgets::figma_toggle_row(
                    &mut cols[0],
                    Id::new("srv_rpc"),
                    &mut settings.rpc_mode,
                    i18n::t(i18n::Key::CheckboxRpcMode, lang),
                    Some(rpc_help),
                    pal,
                );

                widgets::figma_toggle_row(
                    &mut cols[1],
                    Id::new("srv_webui"),
                    &mut settings.web_ui_enabled,
                    i18n::t(i18n::Key::CheckboxEnableWebClient, lang),
                    None,
                    pal,
                );
                if settings.web_ui_enabled {
                    cols[1].add_space(6.0);
                    cols[1].indent("webui_sub", |ui| {
                        widgets::figma_field_header(
                            ui,
                            i18n::t(i18n::Key::LabelWebUiPath, lang),
                            Some(i18n::t(i18n::Key::HelpWebUiPath, lang)),
                            pal,
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            widgets::figma_input_box(
                                ui,
                                Id::new("srv_static_path"),
                                &mut settings.static_path,
                                (col_w - 110.0).max(120.0),
                                "",
                                pal,
                            );
                            if widgets::figma_auto_pill(
                                ui,
                                Id::new("srv_static_browse"),
                                i18n::t(i18n::Key::BtnBrowse, lang),
                                false,
                                true,
                                pal,
                            )
                            .clicked()
                            {
                                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                    settings.static_path = p.to_string_lossy().to_string();
                                }
                            }
                        });
                    });
                }

                cols[1].add_space(8.0);
                widgets::figma_toggle_row(
                    &mut cols[1],
                    Id::new("srv_lv_en"),
                    &mut settings.enable_log_verbosity,
                    i18n::t(i18n::Key::CheckboxEnableLogVerbosity, lang),
                    Some(i18n::t(i18n::Key::HelpEnableLogVerbosity, lang)),
                    pal,
                );
                if settings.enable_log_verbosity {
                    cols[1].add_space(6.0);
                    let lv_labels = [
                        i18n::t(i18n::Key::LogVerbosity0, lang),
                        i18n::t(i18n::Key::LogVerbosity1, lang),
                        i18n::t(i18n::Key::LogVerbosity2, lang),
                        i18n::t(i18n::Key::LogVerbosity3, lang),
                        i18n::t(i18n::Key::LogVerbosity4, lang),
                        i18n::t(i18n::Key::LogVerbosity5, lang),
                    ];
                    widgets::figma_segmented_log_verbosity(
                        &mut cols[1],
                        Id::new("srv_lv_seg"),
                        &mut settings.log_verbosity,
                        &lv_labels,
                        pal,
                    );
                }
            });

            if settings.rpc_mode {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                widgets::figma_field_header(
                    ui,
                    i18n::t(i18n::Key::LabelRpcEndpoints, lang),
                    None,
                    pal,
                );
                ui.add_space(6.0);
                let mut endpoints: Vec<String> = settings
                    .rpc_endpoints
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if endpoints.is_empty() {
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::HintRpcEndpointsEmpty, lang))
                            .size(12.5)
                            .color(pal.text_muted),
                    );
                } else {
                    let mut remove_idx: Option<usize> = None;
                    for (i, ep) in endpoints.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{}.", i + 1))
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                            let multi = ep.ends_with('+');
                            ui.label(
                                egui::RichText::new(ep.trim_end_matches('+'))
                                    .size(13.0)
                                    .color(pal.text_primary),
                            );
                            if multi {
                                ui.label(
                                    egui::RichText::new("MULTI-GPU")
                                        .size(11.0)
                                        .color(pal.warn_yellow),
                                );
                            }
                            if widgets::figma_auto_pill(
                                ui,
                                Id::new(("ep_rm", i)),
                                "×",
                                false,
                                true,
                                pal,
                            )
                            .clicked()
                            {
                                remove_idx = Some(i);
                            }
                        });
                    }
                    if let Some(ri) = remove_idx {
                        endpoints.remove(ri);
                        settings.rpc_endpoints = endpoints.join(",");
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    widgets::figma_input_box(
                        ui,
                        Id::new("srv_ep_add_in"),
                        &mut settings.rpc_endpoint_input,
                        220.0,
                        "127.0.0.1:50052",
                        pal,
                    );
                    ui.checkbox(
                        &mut settings.rpc_endpoint_multi_gpu,
                        egui::RichText::new(i18n::t(i18n::Key::CheckboxMultiGpuNode, lang))
                            .size(12.0)
                            .color(pal.text_soft),
                    );
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_ep_add_btn"),
                        i18n::t(i18n::Key::BtnAddEndpoint, lang),
                        false,
                        !settings.rpc_endpoint_input.trim().is_empty(),
                        pal,
                    )
                    .clicked()
                    {
                        let trimmed = settings.rpc_endpoint_input.trim();
                        if !trimmed.is_empty() {
                            let addr = if settings.rpc_endpoint_multi_gpu {
                                format!("{}+", trimmed)
                            } else {
                                trimmed.to_string()
                            };
                            if !endpoints.iter().any(|e| e.trim_end_matches('+') == trimmed) {
                                if settings.rpc_endpoints.is_empty() {
                                    settings.rpc_endpoints = addr;
                                } else {
                                    settings.rpc_endpoints =
                                        format!("{},{}", settings.rpc_endpoints, addr);
                                }
                            }
                            settings.rpc_endpoint_input.clear();
                        }
                    }
                    let local_addr = format!("127.0.0.1:{}", settings.rpc_port);
                    let already = endpoints.iter().any(|s| s == &local_addr);
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_ep_add_loc"),
                        i18n::t(i18n::Key::BtnAddLocalRpcClient, lang),
                        false,
                        !already,
                        pal,
                    )
                    .clicked()
                    {
                        if settings.rpc_endpoints.is_empty() {
                            settings.rpc_endpoints = local_addr;
                        } else {
                            settings.rpc_endpoints =
                                format!("{},{}", settings.rpc_endpoints, local_addr);
                        }
                    }
                });
            }
        },
    );
    tops.push(r2.top());
    ui.add_space(28.0);

    // ── Card 3: API 安全 / 部署 ──
    let (r3, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionApiSecurity, lang),
        pal,
        card_w,
        |ui| {
            ui.columns(2, |cols| {
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::LabelApiKey, lang),
                    Some(i18n::t(i18n::Key::HelpApiKey, lang)),
                    pal,
                );
                cols[0].add_space(6.0);
                widgets::figma_input_box(
                    &mut cols[0],
                    Id::new("srv_ak"),
                    &mut settings.api_key,
                    col_w,
                    "",
                    pal,
                );
                cols[0].add_space(10.0);
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::AdvApiKeyFile, lang),
                    Some(i18n::t(i18n::Key::AdvApiKeyFileHint, lang)),
                    pal,
                );
                cols[0].add_space(6.0);
                cols[0].horizontal(|ui| {
                    widgets::figma_input_box(
                        ui,
                        Id::new("srv_akf"),
                        &mut settings.api_key_file,
                        (col_w - 86.0).max(120.0),
                        "",
                        pal,
                    );
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_akf_b"),
                        i18n::t(i18n::Key::BtnBrowseCert, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            settings.api_key_file = p.to_string_lossy().to_string();
                        }
                    }
                });
                cols[0].add_space(10.0);
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::LabelSslCertFile, lang),
                    Some(i18n::t(i18n::Key::HelpSsl, lang)),
                    pal,
                );
                cols[0].add_space(6.0);
                cols[0].horizontal(|ui| {
                    let mut cert_s = settings.ssl_cert_file.to_string_lossy().to_string();
                    if widgets::figma_input_box(
                        ui,
                        Id::new("srv_cert"),
                        &mut cert_s,
                        (col_w - 86.0).max(120.0),
                        "",
                        pal,
                    ) {
                        settings.ssl_cert_file = PathBuf::from(cert_s);
                    }
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_cert_b"),
                        i18n::t(i18n::Key::BtnBrowseCert, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("PEM", &["pem", "crt", "cer"])
                            .pick_file()
                        {
                            settings.ssl_cert_file = p;
                        }
                    }
                });

                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelApiPrefix, lang),
                    Some(i18n::t(i18n::Key::HelpApiPrefix, lang)),
                    pal,
                );
                cols[1].add_space(6.0);
                widgets::figma_input_box(
                    &mut cols[1],
                    Id::new("srv_prefix"),
                    &mut settings.api_prefix,
                    col_w,
                    "/v1",
                    pal,
                );
                cols[1].add_space(10.0);
                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelCorsOrigins, lang),
                    Some(i18n::t(i18n::Key::HelpCorsOrigins, lang)),
                    pal,
                );
                cols[1].add_space(6.0);
                widgets::figma_input_box(
                    &mut cols[1],
                    Id::new("srv_cors"),
                    &mut settings.cors_origins,
                    col_w,
                    "*",
                    pal,
                );
                cols[1].add_space(10.0);
                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelSslKeyFile, lang),
                    Some(i18n::t(i18n::Key::HelpSsl, lang)),
                    pal,
                );
                cols[1].add_space(6.0);
                cols[1].horizontal(|ui| {
                    let mut key_s = settings.ssl_key_file.to_string_lossy().to_string();
                    if widgets::figma_input_box(
                        ui,
                        Id::new("srv_ssl_k"),
                        &mut key_s,
                        (col_w - 86.0).max(120.0),
                        "",
                        pal,
                    ) {
                        settings.ssl_key_file = PathBuf::from(key_s);
                    }
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("srv_ssl_kb"),
                        i18n::t(i18n::Key::BtnBrowseCert, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("PEM", &["pem", "key"])
                            .pick_file()
                        {
                            settings.ssl_key_file = p;
                        }
                    }
                });
            });
            ui.add_space(10.0);
            widgets::figma_toggle_row(
                ui,
                Id::new("srv_reuse"),
                &mut settings.reuse_port,
                i18n::t(i18n::Key::CheckboxReusePort, lang),
                Some(i18n::t(i18n::Key::HelpReusePort, lang)),
                pal,
            );
        },
    );
    tops.push(r3.top());
    tops
}

/// 运行 llama-server --version，返回解析出的版本字符串
pub fn get_local_llama_version(server_path: &std::path::Path) -> String {
    let mut cmd = std::process::Command::new(server_path);
    cmd.arg("--version")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x0800_0000u32); // CREATE_NO_WINDOW
    match cmd.output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let all_lines: Vec<&str> = stdout.lines().chain(stderr.lines()).collect();
            // 兼容 "version: xxx" 与 llama.cpp 的 "version = xxx (bxxx, hash)" 两种格式
            let version_line = all_lines
                .iter()
                .find(|line| line.contains("version:"))
                .or_else(|| {
                    all_lines
                        .iter()
                        .find(|line| line.trim_start().starts_with("version"))
                });
            version_line
                .and_then(|line| {
                    // 去掉 "version:" / "version =" 前缀，保留版本号部分
                    let value = if let Some(v) = line.split_once("version:") {
                        v.1
                    } else if let Some(v) = line.split_once("version") {
                        v.1
                    } else {
                        return None;
                    };
                    let trimmed = value.trim().trim_start_matches('=').trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                })
                .unwrap_or_else(|| "未知版本".to_string())
        }
        Err(e) => format!("获取失败: {}", e),
    }
}

/// 从版本字符串中提取 build 标签（如 "b10549" 或 "build 10621"）
pub fn extract_build_tag(version: &str) -> Option<String> {
    // 先尝试匹配 "build 10621" 格式
    if let Some(pos) = version.find("build ") {
        let start = pos + 6; // "build " 长度
        let bytes = version.as_bytes();
        if start < bytes.len()
            && bytes[start..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count()
                > 0
        {
            let end = start
                + bytes[start..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .count();
            return Some(format!("b{}", &version[start..end]));
        }
    }
    // 再尝试匹配 "b10621" 格式
    let bytes = version.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'b' && bytes[i + 1].is_ascii_digit() {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            return Some(format!("b{}", &version[start..end]));
        }
        i += 1;
    }
    // 兜底：匹配纯数字开头或 "version: 10549 ..." 形式
    let trimmed = version
        .trim_start()
        .strip_prefix("version:")
        .unwrap_or(version)
        .trim_start();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 3 {
        return Some(format!("b{}", digits));
    }
    None
}

/// 分支感知的版本比对：
/// TurboQuant 远端 tag 为 `b10269-1.5.1`，而本地 `--version` 通常仅输出 `b10269` 或含完整后缀，
/// 直接全等 `build_tag == latest` 会导致 TurboQuant 误报有更新。
pub fn is_local_version_up_to_date(
    local_version: &str,
    latest_tag: &str,
    llama_branch: &str,
) -> bool {
    if latest_tag.is_empty() {
        return true;
    }
    if local_version.contains(latest_tag) {
        return true;
    }
    let Some(local_build) = extract_build_tag(local_version) else {
        return false;
    };
    if llama_branch == "turboquant" {
        let latest_build = latest_tag.split('-').next().unwrap_or(latest_tag);
        return local_build == latest_build;
    }
    local_build == latest_tag
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn up_to_date_matches_main_and_turboquant() {
        assert!(is_local_version_up_to_date(
            "version: 10549 (abcdef)",
            "b10549",
            "main"
        ));
        assert!(is_local_version_up_to_date(
            "b10549 (commit)",
            "b10549",
            "main"
        ));
        assert!(!is_local_version_up_to_date(
            "b10500 (commit)",
            "b10549",
            "main"
        ));
        assert!(is_local_version_up_to_date(
            "build 10269 (turboquant)",
            "b10269-1.5.1",
            "turboquant"
        ));
        assert!(is_local_version_up_to_date(
            "version: b10269-1.5.1",
            "b10269-1.5.1",
            "turboquant"
        ));
        assert!(!is_local_version_up_to_date(
            "version: b10200-1.4.0",
            "b10269-1.5.1",
            "turboquant"
        ));
    }
}
