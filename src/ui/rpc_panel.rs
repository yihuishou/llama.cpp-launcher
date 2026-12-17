//! Figma 3.0 远程 RPC 客户端面板

use crate::config::settings::{AppSettings, SettingsManager};
use crate::engine::rpc::RpcManager;
use crate::i18n::{self, Language};
use crate::theme::Palette;
use crate::ui::widgets;
use egui::{Color32, Id, Ui};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 缓存目录大小计算（3 秒节流，避免 60fps 动画每帧扫描磁盘）
static CACHE_SIZE_MEMO: Mutex<Option<(std::path::PathBuf, u64, Instant)>> = Mutex::new(None);

fn cached_dir_size(path: &std::path::Path) -> u64 {
    if let Ok(mut guard) = CACHE_SIZE_MEMO.lock() {
        if let Some((ref cached_path, size, at)) = *guard {
            if cached_path == path && at.elapsed() < Duration::from_secs(3) {
                return size;
            }
        }
        let computed = if path.exists() { dir_size(path) } else { 0 };
        *guard = Some((path.to_path_buf(), computed, Instant::now()));
        return computed;
    }
    if path.exists() {
        dir_size(path)
    } else {
        0
    }
}

fn invalidate_dir_size_cache() {
    if let Ok(mut guard) = CACHE_SIZE_MEMO.lock() {
        *guard = None;
    }
}

fn rpc_cache_dir() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            std::path::PathBuf::from(local_app_data)
                .join("llama.cpp")
                .join("rpc")
        } else {
            std::path::PathBuf::from(r"C:\Users\Default\AppData\Local\llama.cpp\rpc")
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            std::path::PathBuf::from(home)
                .join(".cache")
                .join("llama.cpp")
                .join("rpc")
        } else {
            std::path::PathBuf::from("/tmp/llama.cpp/rpc")
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        std::path::PathBuf::from("/tmp/llama.cpp/rpc")
    }
}

fn dir_size(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_file() {
                total += meta.len();
            } else if meta.is_dir() {
                total += dir_size(&entry.path());
            }
        }
    }
    total
}

fn format_size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes > 0 {
        format!("{} B", bytes)
    } else {
        "0 B".to_string()
    }
}

fn format_device_info(line: &str) -> String {
    let trimmed_line = line.trim();
    let device_id = trimmed_line
        .strip_prefix("Device ")
        .and_then(|s| s.split(':').next())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let prefix = if trimmed_line.contains("AMD")
        || trimmed_line.contains("Radeon")
        || trimmed_line.contains("ROCm")
    {
        "ROCm"
    } else if trimmed_line.contains("NVIDIA") || trimmed_line.contains("CUDA") {
        "CUDA"
    } else {
        ""
    };
    let name = trimmed_line
        .split(':')
        .nth(1)
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let vram = trimmed_line
        .split("VRAM:")
        .nth(1)
        .and_then(|s| s.trim().split_whitespace().next())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    if !device_id.is_empty() && !name.is_empty() {
        if !vram.is_empty() {
            format!("{}{}: {} ({} MiB)", prefix, device_id, name, vram)
        } else {
            format!("{}{}: {}", prefix, device_id, name)
        }
    } else {
        line.to_string()
    }
}

pub fn render(
    ui: &mut Ui,
    settings: &mut AppSettings,
    settings_manager: &SettingsManager,
    lang: &Language,
    rpc_manager: &RpcManager,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let col_w = ((card_w - 148.0) * 0.5).clamp(240.0, 320.0);

    // ── Card 0: RPC 客户端配置 ──
    let (r0, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::PanelRpcTitle, lang),
        pal,
        card_w,
        |ui| {
            widgets::figma_field_header(ui, i18n::t(i18n::Key::LabelRpcPath, lang), None, pal);
            ui.add_space(6.0);
            let mut rpc_path_str = settings.rpc_server_path.to_string_lossy().to_string();
            if widgets::figma_input_box(
                ui,
                Id::new("rpc_exe_path"),
                &mut rpc_path_str,
                (card_w - 120.0).min(680.0),
                "D:/llama.cpp/bin/ggml-rpc-server.exe",
                pal,
            ) {
                settings.rpc_server_path = std::path::PathBuf::from(rpc_path_str);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if widgets::figma_auto_pill(
                    ui,
                    Id::new("rpc_browse"),
                    i18n::t(i18n::Key::BtnBrowse, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title(i18n::t(i18n::Key::DialogSelectRpc, lang))
                        .add_filter(i18n::t(i18n::Key::FilterExecutable, lang), &["exe"])
                        .pick_file()
                    {
                        settings.rpc_server_path = path;
                    }
                }
                if widgets::figma_auto_pill(
                    ui,
                    Id::new("rpc_detect"),
                    i18n::t(i18n::Key::BtnAutoDetect, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = settings_manager.auto_detect_rpc_path() {
                        settings.rpc_server_path = path;
                    } else {
                        settings.rpc_server_path = std::path::PathBuf::new();
                    }
                }
                #[cfg(target_os = "linux")]
                {
                    let rpc_exists = rpc_manager.check_rpc_server(&settings.rpc_server_path);
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("rpc_auth"),
                        i18n::t(i18n::Key::BtnAutoAuthorize, lang),
                        false,
                        rpc_exists,
                        pal,
                    )
                    .clicked()
                    {
                        if let Err(e) = rpc_manager.authorize_rpc_server(&settings.rpc_server_path)
                        {
                            log::error!("自动授权失败: {}", e);
                        }
                    }
                }
            });

            ui.add_space(16.0);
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
                    Id::new("rpc_host_in"),
                    &mut settings.rpc_host,
                    col_w,
                    "127.0.0.1",
                    pal,
                );
                cols[0].add_space(8.0);
                cols[0].horizontal(|ui| {
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("rpc_h_local"),
                        i18n::t(i18n::Key::BtnHostLocal, lang),
                        settings.rpc_host == "127.0.0.1",
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        settings.rpc_host = "127.0.0.1".to_string();
                    }
                    if widgets::figma_auto_pill(
                        ui,
                        Id::new("rpc_h_any"),
                        i18n::t(i18n::Key::BtnHostAny, lang),
                        settings.rpc_host == "0.0.0.0",
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        settings.rpc_host = "0.0.0.0".to_string();
                    }
                });

                cols[0].add_space(12.0);
                widgets::figma_field_header(
                    &mut cols[0],
                    i18n::t(i18n::Key::LabelRpcThreads, lang),
                    Some(i18n::t(i18n::Key::HintRpcThreads, lang)),
                    pal,
                );
                cols[0].add_space(6.0);
                widgets::figma_drag_value(
                    &mut cols[0],
                    Id::new("rpc_threads_in"),
                    &mut settings.rpc_threads,
                    1..=1024,
                    1.0,
                    160.0,
                    "",
                    pal,
                );

                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelPort, lang),
                    None,
                    pal,
                );
                cols[1].add_space(6.0);
                widgets::figma_drag_value(
                    &mut cols[1],
                    Id::new("rpc_port_in"),
                    &mut settings.rpc_port,
                    1..=65535,
                    1.0,
                    160.0,
                    "",
                    pal,
                );
                cols[1].add_space(12.0);
                widgets::figma_field_header(
                    &mut cols[1],
                    i18n::t(i18n::Key::LabelRpcDevice, lang),
                    Some(i18n::t(i18n::Key::HintRpcDevice, lang)),
                    pal,
                );
                cols[1].add_space(6.0);
                widgets::figma_input_box(
                    &mut cols[1],
                    Id::new("rpc_dev_in"),
                    &mut settings.rpc_device,
                    col_w,
                    "CUDA0",
                    pal,
                );
            });

            ui.add_space(12.0);
            let rpc_available = rpc_manager.check_rpc_server(&settings.rpc_server_path);
            if widgets::figma_auto_pill(
                ui,
                Id::new("rpc_view_devs"),
                i18n::t(i18n::Key::BtnViewDeviceList, lang),
                settings.show_device_list,
                rpc_available,
                pal,
            )
            .clicked()
            {
                if settings.show_device_list {
                    settings.show_device_list = false;
                } else {
                    settings.device_list_output.clear();
                    let mut cmd = std::process::Command::new(&settings.rpc_server_path);
                    cmd.arg("-d")
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped());
                    #[cfg(target_os = "windows")]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000u32);
                    }
                    match cmd.output() {
                        Ok(output) => {
                            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
                            let raw = if !stdout.is_empty() { stdout } else { stderr };
                            let devices: Vec<String> = raw
                                .lines()
                                .filter(|l| l.contains("Device"))
                                .map(|l| l.trim().to_string())
                                .collect();
                            settings.device_list_output = if devices.is_empty() {
                                i18n::t(i18n::Key::HintDeviceListEmpty, lang).to_string()
                            } else {
                                devices.join("\n")
                            };
                        }
                        Err(e) => {
                            settings.device_list_output = format!("Error: {}", e);
                        }
                    }
                    settings.show_device_list = true;
                }
            }

            if settings.show_device_list {
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::LabelDeviceListTitle, lang))
                        .size(13.0)
                        .color(pal.text_soft),
                );
                ui.add_space(6.0);
                if settings.device_list_output.is_empty()
                    || settings.device_list_output == i18n::t(i18n::Key::HintDeviceListEmpty, lang)
                {
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::HintDeviceListEmpty, lang))
                            .color(pal.text_muted),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("rpc_dev_list")
                        .max_height(180.0)
                        .show(ui, |ui| {
                            for (i, line) in settings.device_list_output.lines().enumerate() {
                                if line.is_empty() {
                                    continue;
                                }
                                let dot_color = if line.contains("AMD") {
                                    Color32::from_rgb(220, 50, 50)
                                } else if line.contains("NVIDIA") {
                                    Color32::from_rgb(50, 180, 50)
                                } else if line.contains("Intel") || line.contains("INTEL") {
                                    Color32::from_rgb(50, 100, 220)
                                } else {
                                    pal.accent
                                };
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("●").color(dot_color).size(10.0));
                                    ui.label(
                                        egui::RichText::new(format_device_info(line))
                                            .color(pal.text_primary)
                                            .size(13.0),
                                    );
                                    let device_entry = line
                                        .strip_prefix("Device ")
                                        .and_then(|s| s.split(':').next())
                                        .map(|s| s.trim().to_string())
                                        .map(|did| {
                                            if line.contains("AMD")
                                                || line.contains("Radeon")
                                                || line.contains("ROCm")
                                            {
                                                format!("ROCm{}", did)
                                            } else if line.contains("NVIDIA")
                                                || line.contains("CUDA")
                                            {
                                                format!("CUDA{}", did)
                                            } else {
                                                did
                                            }
                                        });
                                    if let Some(ref entry) = device_entry {
                                        let already = settings
                                            .rpc_device
                                            .split(',')
                                            .any(|s| s.trim() == entry);
                                        if widgets::figma_auto_pill(
                                            ui,
                                            Id::new(("rpc_add_dev", i)),
                                            i18n::t(i18n::Key::BtnAddToDevice, lang),
                                            false,
                                            !already,
                                            pal,
                                        )
                                        .clicked()
                                        {
                                            if settings.rpc_device.is_empty() {
                                                settings.rpc_device = entry.clone();
                                            } else {
                                                settings.rpc_device =
                                                    format!("{},{}", settings.rpc_device, entry);
                                            }
                                        }
                                    }
                                });
                            }
                        });
                }
            }
        },
    );
    tops.push(r0.top());
    ui.add_space(28.0);

    // ── Card 1: 缓存 ──
    let (r1, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionCache, lang),
        pal,
        card_w,
        |ui| {
            let cache_dir = rpc_cache_dir();
            let cache_size = cached_dir_size(&cache_dir);
            let size_text = format_size(cache_size);
            ui.horizontal(|ui| {
                widgets::figma_toggle_row(
                    ui,
                    Id::new("rpc_cache_tog"),
                    &mut settings.rpc_cache,
                    i18n::t(i18n::Key::CheckboxRpcCache, lang),
                    None,
                    pal,
                );
                ui.label(
                    egui::RichText::new(&size_text)
                        .size(12.5)
                        .color(pal.text_muted),
                );
            });
            ui.add_space(10.0);
            if widgets::figma_auto_pill(
                ui,
                Id::new("rpc_clear_cache"),
                i18n::t(i18n::Key::BtnClearRpcCache, lang),
                false,
                true,
                pal,
            )
            .clicked()
            {
                if cache_dir.exists() {
                    match std::fs::remove_dir_all(&cache_dir) {
                        Ok(()) => {
                            log::info!("已清除 RPC 缓存目录: {}", cache_dir.display());
                            invalidate_dir_size_cache();
                        }
                        Err(e) => {
                            log::error!("清除 RPC 缓存目录失败: {} - {}", cache_dir.display(), e)
                        }
                    }
                }
            }
        },
    );
    tops.push(r1.top());
    tops
}
