//! llama.cpp 编译面板 —— 编译环境检测 + 源码仓库/分支/Tag + CMake 选项 + 克隆/编译入口

use crate::config::settings::AppSettings;
use crate::i18n::{self, Language};
use crate::theme::Palette;
use crate::ui::widgets;
use egui::{CornerRadius, RichText, Stroke};
use std::borrow::Cow;

pub fn render(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    env_check: &crate::env_check::EnvCheckHandle,
    clone_handle: &crate::build::CloneHandle,
    build_handle: &crate::build::BuildHandle,
    pal: &Palette,
    card_w: f32,
) -> (Vec<f32>, bool) {
    let mut tops = Vec::with_capacity(4);
    let mut open_build_logs = false;
    let is_zh = matches!(lang, Language::Zh);
    let inner_w = (card_w - 118.0).max(240.0);

    // ── Card 1: 编译环境检测 ──
    let (r_env, _) = widgets::figma_card_with_header_right(
        ui,
        i18n::t(i18n::Key::EnvCheckTitle, lang),
        pal,
        card_w,
        |ui| {
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("build_env_check_btn"),
                i18n::t(i18n::Key::EnvCheckBtnRun, lang),
                true,
                !env_check.is_busy(),
                pal,
            )
            .clicked()
            {
                env_check.run();
            }
        },
        |ui| match &env_check.snapshot().state {
            crate::env_check::EnvCheckState::Running => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(pal.accent));
                    ui.label(
                        RichText::new(i18n::t(i18n::Key::EnvCheckStatusRunning, lang))
                            .size(13.0)
                            .color(pal.text_muted),
                    );
                });
            }
            crate::env_check::EnvCheckState::Done(results) => {
                ui.label(
                    RichText::new(i18n::t(i18n::Key::EnvCheckStatusDone, lang))
                        .size(12.5)
                        .color(pal.text_muted),
                );
                ui.add_space(8.0);
                let entries = crate::env_check::to_entries(results);
                render_env_entries(ui, &entries, lang, pal);
            }
            crate::env_check::EnvCheckState::Idle => {
                if settings.env_check_result.is_empty() {
                    ui.label(
                        RichText::new(i18n::t(i18n::Key::EnvCheckStatusIdle, lang))
                            .size(13.0)
                            .color(pal.text_muted),
                    );
                } else {
                    render_env_entries(ui, &settings.env_check_result, lang, pal);
                }
            }
        },
    );
    tops.push(r_env.min.y);

    ui.add_space(18.0);

    // ── Card 2: 源码拉取 ──
    let clone_card_title = if is_zh { "源码拉取" } else { "Source Code" };
    let (r_src, _) = widgets::figma_card(ui, clone_card_title, pal, card_w, |ui| {
        widgets::figma_field_header(ui, i18n::t(i18n::Key::BuildGitRepo, lang), None, pal);
        ui.add_space(6.0);
        widgets::figma_input_box(
            ui,
            ui.id().with("build_git_repo"),
            &mut settings.build_git_repo,
            inner_w,
            "https://github.com/ggml-org/llama.cpp.git",
            pal,
        );
        ui.add_space(12.0);

        let col_w = ((inner_w - 24.0) * 0.5).max(160.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            ui.vertical(|ui| {
                ui.set_width(col_w);
                widgets::figma_field_header(ui, i18n::t(i18n::Key::BuildBranch, lang), None, pal);
                ui.add_space(6.0);
                widgets::figma_input_box(
                    ui,
                    ui.id().with("build_branch"),
                    &mut settings.build_branch,
                    col_w,
                    "master",
                    pal,
                );
            });
            ui.vertical(|ui| {
                ui.set_width(col_w);
                widgets::figma_field_header(ui, i18n::t(i18n::Key::BuildTag, lang), None, pal);
                ui.add_space(6.0);
                widgets::figma_input_box(
                    ui,
                    ui.id().with("build_tag"),
                    &mut settings.build_tag,
                    col_w,
                    "",
                    pal,
                );
            });
        });

        ui.add_space(14.0);
        let action_enabled = can_clone(env_check, settings) && !clone_handle.is_busy();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("build_btn_clone"),
                i18n::t(i18n::Key::BuildBtnClone, lang),
                false,
                action_enabled,
                pal,
            )
            .clicked()
            {
                clone_handle.start_clone(
                    settings.build_git_repo.trim().to_string(),
                    settings.build_branch.trim().to_string(),
                    settings.build_tag.trim().to_string(),
                );
            }
            if widgets::figma_auto_pill(
                ui,
                ui.id().with("build_btn_update"),
                i18n::t(i18n::Key::BuildBtnUpdate, lang),
                false,
                action_enabled,
                pal,
            )
            .clicked()
            {
                clone_handle.start_update(
                    settings.build_branch.trim().to_string(),
                    settings.build_tag.trim().to_string(),
                );
            }
        });
        ui.add_space(8.0);
        render_clone_status(ui, clone_handle, lang, pal);
    });
    tops.push(r_src.min.y);

    ui.add_space(18.0);

    // ── Card 3: CMake 选项 ──
    let (r_opts, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::BuildOptions, lang),
        pal,
        card_w,
        |ui| {
            ui.label(
                RichText::new(i18n::t(i18n::Key::BuildOptionsHint, lang))
                    .size(12.5)
                    .color(pal.text_muted),
            );
            ui.add_space(12.0);
            render_cmake_options(ui, settings, env_check, lang, pal, inner_w);
        },
    );
    tops.push(r_opts.min.y);

    ui.add_space(18.0);

    // ── Card 4: 开始编译 ──
    let (r_build, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::BuildBtnBuild, lang),
        pal,
        card_w,
        |ui| {
            widgets::figma_field_header(ui, i18n::t(i18n::Key::BuildCmdPreview, lang), None, pal);
            ui.add_space(6.0);
            let command_preview = crate::build::cmake_command_preview(settings);
            egui::Frame::NONE
                .fill(pal.bg_input)
                .corner_radius(CornerRadius::same(11))
                .stroke(Stroke::new(1.0, pal.border_input))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(inner_w - 24.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&command_preview)
                                .monospace()
                                .size(12.5)
                                .color(pal.text_soft),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });

            ui.add_space(14.0);
            let build_enabled = can_build(env_check, settings, clone_handle);
            let building = build_handle.is_busy();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("build_copy_cmd"),
                    i18n::t(i18n::Key::BtnCopyToClipboard, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    ui.ctx().copy_text(command_preview.clone());
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("build_start_btn"),
                    i18n::t(i18n::Key::BuildBtnBuild, lang),
                    true,
                    build_enabled && !building,
                    pal,
                )
                .clicked()
                {
                    build_handle.start(settings);
                }
                if building
                    && widgets::figma_auto_pill(
                        ui,
                        ui.id().with("build_cancel_btn"),
                        i18n::t(i18n::Key::BuildBtnCancelBuild, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                {
                    build_handle.request_cancel();
                }
                let view_logs_label = if is_zh {
                    "查看编译日志 >"
                } else {
                    "View Build Logs >"
                };
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("build_open_logs_btn"),
                    view_logs_label,
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    open_build_logs = true;
                }
            });

            ui.add_space(8.0);
            render_build_status(ui, build_handle, lang, pal);
            if !build_enabled && !building {
                ui.label(
                    RichText::new(i18n::t(i18n::Key::BuildBtnBuildHint, lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );
            }
        },
    );
    tops.push(r_build.min.y);

    (tops, open_build_logs)
}

/// 渲染编译状态：进行中（按阶段）/ 完成 / 失败；空闲时不渲染。
fn render_build_status(
    ui: &mut egui::Ui,
    build_handle: &crate::build::BuildHandle,
    lang: &Language,
    pal: &Palette,
) {
    use crate::build::{BuildPhase, BuildState};

    let status = build_handle.snapshot();
    match &status.state {
        BuildState::Running => {
            let key = match status.phase {
                Some(BuildPhase::Compile) => i18n::Key::BuildStatusCompiling,
                _ => i18n::Key::BuildStatusConfiguring,
            };
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().color(pal.accent));
                ui.label(
                    RichText::new(i18n::t(key, lang))
                        .size(13.0)
                        .color(pal.text_soft),
                );
            });
            ui.label(
                RichText::new(i18n::t(i18n::Key::BuildLogHint, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );
        }
        BuildState::Done => {
            ui.label(
                RichText::new(i18n::t(i18n::Key::BuildStatusDone, lang))
                    .size(12.5)
                    .color(pal.ok_green),
            );
        }
        BuildState::Failed(msg) => {
            ui.label(
                RichText::new(i18n::t(i18n::Key::BuildStatusError, lang))
                    .size(12.5)
                    .color(pal.danger_red),
            );
            ui.label(RichText::new(msg.as_str()).size(12.0).color(pal.text_muted));
            ui.label(
                RichText::new(i18n::t(i18n::Key::BuildLogHint, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );
        }
        BuildState::Idle => {}
    }
}

/// 渲染克隆 / 更新状态
fn render_clone_status(
    ui: &mut egui::Ui,
    clone_handle: &crate::build::CloneHandle,
    lang: &Language,
    pal: &Palette,
) {
    use crate::build::{CloneState, SourceOp};

    let status = clone_handle.snapshot();
    let is_update = status.op == Some(SourceOp::Update);
    match &status.state {
        CloneState::Running => {
            let key = if is_update {
                i18n::Key::BuildStatusUpdating
            } else {
                i18n::Key::BuildStatusCloning
            };
            ui.label(
                RichText::new(i18n::t(key, lang))
                    .size(12.5)
                    .color(pal.text_soft),
            );
            if let Some(percent) = status.percent {
                let frac = (percent as f32 / 100.0).clamp(0.0, 1.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(260.0, 16.0), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(8), pal.bg_input);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, pal.border_input),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(
                        rect.min,
                        egui::vec2((rect.width() * frac).max(6.0), rect.height()),
                    ),
                    CornerRadius::same(8),
                    pal.accent,
                );
                p.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{percent}%"),
                    egui::FontId::proportional(11.0),
                    egui::Color32::WHITE,
                );
            }
        }
        CloneState::Done(path) => {
            let key = if is_update {
                i18n::Key::BuildUpdateDone
            } else {
                i18n::Key::BuildCloneDone
            };
            ui.label(
                RichText::new(i18n::t(key, lang))
                    .size(12.5)
                    .color(pal.ok_green),
            );
            ui.label(
                RichText::new(path.display().to_string())
                    .size(12.0)
                    .color(pal.text_muted),
            );
        }
        CloneState::Failed(msg) => {
            let key = if is_update {
                i18n::Key::BuildUpdateFailed
            } else {
                i18n::Key::BuildCloneFailed
            };
            ui.label(
                RichText::new(i18n::t(key, lang))
                    .size(12.5)
                    .color(pal.danger_red),
            );
            ui.label(RichText::new(msg.as_str()).size(12.0).color(pal.text_muted));
        }
        CloneState::Idle => {
            if let Some(dir) = crate::build::source_code_dir() {
                ui.label(
                    RichText::new(dir.display().to_string())
                        .size(12.0)
                        .color(pal.text_muted),
                );
            }
        }
    }
}

/// 检测结果条目里指定组件是否可用
fn entry_found(entries: &[crate::env_check::EnvCheckEntry], id: &str) -> bool {
    entries.iter().any(|e| e.id == id && e.found)
}

/// 当前生效的检测条目：优先本次运行结果，否则回退到已保存结果。
fn env_entries<'a>(
    env_check: &crate::env_check::EnvCheckHandle,
    settings: &'a AppSettings,
) -> Cow<'a, [crate::env_check::EnvCheckEntry]> {
    match &env_check.snapshot().state {
        crate::env_check::EnvCheckState::Done(results) => {
            Cow::Owned(crate::env_check::to_entries(results))
        }
        _ => Cow::Borrowed(settings.env_check_result.as_slice()),
    }
}

/// 指定组件是否可用：优先本次运行结果，否则回退到已保存结果。
fn component_available(
    env_check: &crate::env_check::EnvCheckHandle,
    settings: &AppSettings,
    id: &str,
) -> bool {
    entry_found(&env_entries(env_check, settings), id)
}

/// 「克隆仓库」是否可点：git 可用 + 仓库地址、分支均非空。
fn can_clone(env_check: &crate::env_check::EnvCheckHandle, settings: &AppSettings) -> bool {
    component_available(env_check, settings, crate::env_check::ID_GIT)
        && !settings.build_git_repo.trim().is_empty()
        && !settings.build_branch.trim().is_empty()
}

/// 「开始编译」是否可点：环境必需项齐全 + CUDA/ROCm 工具包至少一个可用 + 源码目录非空 + 非克隆中
fn can_build(
    env_check: &crate::env_check::EnvCheckHandle,
    settings: &AppSettings,
    clone_handle: &crate::build::CloneHandle,
) -> bool {
    if clone_handle.is_busy() {
        return false;
    }
    let entries = env_entries(env_check, settings);
    crate::env_check::all_required_found_entries(&entries)
        && (entry_found(&entries, crate::env_check::ID_CUDA)
            || entry_found(&entries, crate::env_check::ID_ROCM))
        && crate::build::source_dir_ready(settings)
}

/// 开关显示名：`选项名 (说明)`；spec 固定为 `=OFF` 的前置「禁用」
fn option_display_label(option: &str, desc: i18n::Key, lang: &Language) -> String {
    let name = crate::build::option_label(option);
    if crate::build::option_is_disable(option) {
        format!(
            "{} {} ({})",
            i18n::t(i18n::Key::BuildDisablePrefix, lang),
            name,
            i18n::t(desc, lang)
        )
    } else {
        format!("{} ({})", name, i18n::t(desc, lang))
    }
}

fn render_option_group(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    group: crate::build::OptionGroup,
    gated: Option<bool>,
    title: i18n::Key,
    missing: Option<i18n::Key>,
    lang: &Language,
    pal: &Palette,
) {
    ui.label(
        RichText::new(i18n::t(title, lang))
            .size(13.0)
            .color(pal.text_muted),
    );
    ui.add_space(6.0);
    if let Some(false) = gated {
        if let Some(missing) = missing {
            ui.label(
                RichText::new(i18n::t(missing, lang))
                    .size(12.5)
                    .color(pal.text_dim),
            );
        }
        return;
    }
    for (idx, &(option, desc)) in crate::build::cmake_options(group).iter().enumerate() {
        let mut checked = crate::build::is_option_selected(&settings.build_cmake_options, option);
        let label = option_display_label(option, desc, lang);
        if widgets::figma_toggle_row(
            ui,
            ui.id().with(("cmake_opt", format!("{group:?}"), idx)),
            &mut checked,
            &label,
            None,
            pal,
        ) {
            crate::build::set_option_selected(&mut settings.build_cmake_options, option, checked);
        }
        ui.add_space(4.0);
    }
}

/// 2 列排列 CMake 分组开关，对齐 Figma 设计稿
fn render_cmake_options(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    env_check: &crate::env_check::EnvCheckHandle,
    lang: &Language,
    pal: &Palette,
    inner_w: f32,
) {
    let cuda_ok = component_available(env_check, settings, crate::env_check::ID_CUDA);
    let rocm_ok = component_available(env_check, settings, crate::env_check::ID_ROCM);
    let col_w = ((inner_w - 24.0) * 0.5).max(200.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(col_w);
            render_option_group(
                ui,
                settings,
                crate::build::OptionGroup::General,
                None,
                i18n::Key::BuildGeneral,
                None,
                lang,
                pal,
            );
        });
        ui.vertical(|ui| {
            ui.set_width(col_w);
            render_option_group(
                ui,
                settings,
                crate::build::OptionGroup::Cuda,
                Some(cuda_ok),
                i18n::Key::BuildCuda,
                Some(i18n::Key::BuildCudaMissing),
                lang,
                pal,
            );
        });
    });

    ui.add_space(12.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.vertical(|ui| {
            ui.set_width(col_w);
            render_option_group(
                ui,
                settings,
                crate::build::OptionGroup::Ui,
                None,
                i18n::Key::BuildUiAssets,
                None,
                lang,
                pal,
            );
        });
        ui.vertical(|ui| {
            ui.set_width(col_w);
            render_option_group(
                ui,
                settings,
                crate::build::OptionGroup::Hip,
                Some(rocm_ok),
                i18n::Key::BuildRocm,
                Some(i18n::Key::BuildRocmMissing),
                lang,
                pal,
            );
        });
    });
}

/// 渲染环境检测结果列表
fn render_env_entries(
    ui: &mut egui::Ui,
    entries: &[crate::env_check::EnvCheckEntry],
    lang: &Language,
    pal: &Palette,
) {
    for entry in entries {
        let Some(key) = crate::env_check::id_to_key(&entry.id) else {
            continue;
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
            ui.label(
                RichText::new(i18n::t(key, lang))
                    .size(13.0)
                    .color(pal.text_soft),
            );

            let required = if entry.required {
                i18n::Key::EnvCheckTagRequired
            } else {
                i18n::Key::EnvCheckTagOptional
            };
            ui.label(
                RichText::new(i18n::t(required, lang))
                    .size(12.0)
                    .color(pal.text_dim),
            );

            let (tag, color) = if entry.found {
                (i18n::Key::EnvCheckTagFound, pal.ok_green)
            } else {
                (i18n::Key::EnvCheckTagMissing, pal.danger_red)
            };
            ui.label(RichText::new(i18n::t(tag, lang)).size(12.0).color(color));

            if !entry.version.is_empty() {
                ui.label(
                    RichText::new(&entry.version)
                        .size(12.0)
                        .color(pal.text_muted),
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env_check::{EnvCheckEntry, EnvCheckHandle, ID_GIT};

    fn git_entry(found: bool) -> EnvCheckEntry {
        EnvCheckEntry {
            id: ID_GIT.to_string(),
            found,
            ..Default::default()
        }
    }

    #[test]
    fn entry_found_requires_id_and_found() {
        assert!(entry_found(&[git_entry(true)], ID_GIT));
        assert!(!entry_found(&[git_entry(false)], ID_GIT));
        assert!(!entry_found(&[], ID_GIT));
        assert!(!entry_found(&[git_entry(true)], crate::env_check::ID_CUDA));
    }

    #[test]
    fn can_clone_needs_git_and_nonempty_repo_and_branch() {
        let handle = EnvCheckHandle::new();
        let mut settings = AppSettings {
            env_check_result: vec![git_entry(true)],
            build_git_repo: "https://github.com/ggml-org/llama.cpp.git".to_string(),
            build_branch: "master".to_string(),
            ..Default::default()
        };
        assert!(can_clone(&handle, &settings));

        settings.build_git_repo = "   ".to_string();
        assert!(!can_clone(&handle, &settings));

        settings.build_git_repo = "https://github.com/ggml-org/llama.cpp.git".to_string();
        settings.build_branch = String::new();
        assert!(!can_clone(&handle, &settings));

        settings.build_branch = "master".to_string();
        settings.env_check_result = vec![git_entry(false)];
        assert!(!can_clone(&handle, &settings));

        settings.env_check_result = Vec::new();
        assert!(!can_clone(&handle, &settings));
    }

    #[test]
    fn can_build_needs_required_gpu_and_source() {
        let env_handle = EnvCheckHandle::new();
        let clone_handle = crate::build::CloneHandle::default();
        let source_dir = std::env::temp_dir().join("llama_launcher_can_build_probe");
        let _ = std::fs::remove_dir_all(&source_dir);
        std::fs::create_dir_all(&source_dir).unwrap();

        let mut settings = AppSettings {
            env_check_result: vec![
                EnvCheckEntry {
                    id: ID_GIT.to_string(),
                    required: true,
                    found: true,
                    ..Default::default()
                },
                EnvCheckEntry {
                    id: crate::env_check::ID_CUDA.to_string(),
                    found: true,
                    ..Default::default()
                },
            ],
            build_work_dir: source_dir.display().to_string(),
            ..Default::default()
        };
        assert!(!can_build(&env_handle, &settings, &clone_handle));

        std::fs::write(source_dir.join("CMakeLists.txt"), "").unwrap();
        assert!(can_build(&env_handle, &settings, &clone_handle));

        settings
            .env_check_result
            .retain(|e| e.id != crate::env_check::ID_CUDA);
        assert!(!can_build(&env_handle, &settings, &clone_handle));

        settings.env_check_result.push(EnvCheckEntry {
            id: crate::env_check::ID_ROCM.to_string(),
            found: true,
            ..Default::default()
        });
        assert!(can_build(&env_handle, &settings, &clone_handle));

        settings.env_check_result[0].found = false;
        assert!(!can_build(&env_handle, &settings, &clone_handle));

        settings.env_check_result = Vec::new();
        assert!(!can_build(&env_handle, &settings, &clone_handle));

        let _ = std::fs::remove_dir_all(&source_dir);
    }

    #[test]
    fn disable_spec_gets_disabled_prefix_in_label() {
        let lang = i18n::Language::Zh;

        let disabled = option_display_label(
            "LLAMA_BUILD_TESTS=OFF",
            i18n::Key::BuildOptLlamaBuildTests,
            &lang,
        );
        assert!(
            disabled.starts_with("禁用 LLAMA_BUILD_TESTS ("),
            "{disabled}"
        );

        let plain = option_display_label("GGML_CUDA", i18n::Key::BuildOptCuda, &lang);
        assert!(plain.starts_with("GGML_CUDA ("), "{plain}");
        assert!(!plain.contains("禁用"));
    }
}
