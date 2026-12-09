use crate::config::settings::{
    is_server_binary_name, AppSettings, GpuLayersMode, KvCachePromiseWrapper,
    MaxContextPromiseWrapper,
};
use crate::i18n::{self, Key, Language};
use crate::kv_cache;
use crate::motion::anim_spring;
use crate::theme::Palette;
use crate::ui::widgets;
use egui::{CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};
use poll_promise::Promise;

#[derive(Clone, Default)]
struct ParamSearch {
    query: String,
    pending_focus: bool,
}

fn with_search<R>(ui: &egui::Ui, f: impl FnOnce(&mut ParamSearch) -> R) -> R {
    let id = egui::Id::new("params_panel_search");
    ui.memory_mut(|m| f(m.data.get_temp_mut_or_default::<ParamSearch>(id)))
}

pub fn render_search_bar(ui: &mut egui::Ui, lang: &Language, pal: &Palette, width: f32) {
    let mut query = with_search(ui, |s| s.query.clone());
    if widgets::figma_input_box(
        ui,
        ui.id().with("params_local_search_input"),
        &mut query,
        width,
        i18n::t(Key::ParamSearchHint, lang),
        pal,
    ) {
        with_search(ui, |s| {
            s.query = query;
            s.pending_focus = true;
        });
    }
    ui.add_space(10.0);
}

fn searchable<R>(
    ui: &mut egui::Ui,
    keywords: &[&str],
    external_query: &str,
    pal: &Palette,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (matched, take_focus) = with_search(ui, |s| {
        let ext = external_query.trim();
        let q = if !ext.is_empty() {
            ext.to_lowercase()
        } else {
            s.query.trim().to_lowercase()
        };
        if q.is_empty() {
            return (false, false);
        }
        let matched = keywords.iter().any(|k| k.to_lowercase().contains(&q));
        let take = matched && s.pending_focus;
        if take {
            s.pending_focus = false;
        }
        (matched, take)
    });
    if !matched {
        return content(ui);
    }
    let fill = egui::Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 28);
    let frame = egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(
            1.0,
            egui::Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 140),
        ))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, content);
    if take_focus {
        frame.response.scroll_to_me(Some(egui::Align::Center));
    }
    frame.inner
}

/// Figma 3.0 胶囊滑块 + 右侧紧凑数值微调框
fn figma_slider_f32(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    slider_w: f32,
    pal: &Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let min = *range.start();
        let max = *range.end();
        let span = (max - min).max(1e-6);

        let track_h = 6.0;
        let hit_h = 22.0;
        let (hit_rect, resp) = ui.allocate_exact_size(Vec2::new(slider_w, hit_h), Sense::click_and_drag());

        if (resp.clicked() || resp.dragged()) && span > 0.0 {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - hit_rect.left()) / hit_rect.width()).clamp(0.0, 1.0);
                let mut v = min + t * span;
                if step > 0.0 {
                    v = ((v as f64 / step).round() * step) as f32;
                }
                *value = v.clamp(min, max);
                changed = true;
            }
        }

        let frac = ((*value - min) / span).clamp(0.0, 1.0);
        let smooth_frac = anim_spring(ui.ctx(), id.with("s"), frac).clamp(0.0, 1.0);
        let track_rect = Rect::from_center_size(hit_rect.center(), Vec2::new(slider_w, track_h));
        let p = ui.painter();
        p.rect_filled(track_rect, CornerRadius::same(3), pal.bg_input);
        p.rect_stroke(
            track_rect,
            CornerRadius::same(3),
            Stroke::new(1.0, pal.border_input),
            egui::StrokeKind::Inside,
        );
        let fill_w = (track_rect.width() * smooth_frac).max(4.0);
        p.rect_filled(
            Rect::from_min_size(track_rect.min, Vec2::new(fill_w, track_h)),
            CornerRadius::same(3),
            pal.accent,
        );
        let knob_x = track_rect.left() + track_rect.width() * smooth_frac;
        let knob_r = if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 };
        p.circle_filled(Pos2::new(knob_x, track_rect.center().y), knob_r, pal.knob);
        p.circle_stroke(
            Pos2::new(knob_x, track_rect.center().y),
            knob_r,
            Stroke::new(1.5, pal.accent),
        );
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let mut dv_val = *value;
        if widgets::figma_drag_value(
            ui,
            id.with("dv"),
            &mut dv_val,
            range,
            step,
            76.0,
            "",
            pal,
        ) {
            *value = dv_val;
            changed = true;
        }
    });
    changed
}

#[allow(clippy::too_many_arguments)]
fn enable_drag_num<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    enabled: &mut bool,
    value: &mut Num,
    enable_key: Key,
    label_key: Key,
    help_key: Option<Key>,
    unit: Option<&str>,
    hint_key: Option<Key>,
    range: std::ops::RangeInclusive<Num>,
    speed: f64,
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_toggle_row(
            ui,
            ui.id().with((id_salt, "en")),
            enabled,
            i18n::t(enable_key, lang),
            help_key.map(|k| i18n::t(k, lang)),
            pal,
        );
        if *enabled {
            ui.add_space(6.0);
            ui.indent((id_salt, "ind"), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    ui.label(
                        egui::RichText::new(i18n::t(label_key, lang))
                            .size(13.0)
                            .color(pal.text_soft),
                    );
                    widgets::figma_drag_value(
                        ui,
                        ui.id().with((id_salt, "val")),
                        value,
                        range,
                        speed,
                        120.0,
                        "",
                        pal,
                    );
                    if let Some(u) = unit {
                        ui.label(egui::RichText::new(u).size(12.5).color(pal.text_muted));
                    }
                    if let Some(hk) = hint_key {
                        ui.label(
                            egui::RichText::new(i18n::t(hk, lang))
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    }
                });
            });
        }
    });
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn enable_slider_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    enabled: &mut bool,
    value: &mut f32,
    enable_key: Key,
    label_key: Key,
    help_key: Option<Key>,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_toggle_row(
            ui,
            ui.id().with((id_salt, "en")),
            enabled,
            i18n::t(enable_key, lang),
            help_key.map(|k| i18n::t(k, lang)),
            pal,
        );
        if *enabled {
            ui.add_space(6.0);
            ui.indent((id_salt, "ind"), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);
                    ui.label(
                        egui::RichText::new(i18n::t(label_key, lang))
                            .size(13.0)
                            .color(pal.text_soft),
                    );
                    figma_slider_f32(
                        ui,
                        ui.id().with((id_salt, "sld")),
                        value,
                        range,
                        step,
                        220.0,
                        pal,
                    );
                });
            });
        }
    });
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn enable_chips_str(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    enabled: &mut bool,
    selected: &mut String,
    enable_key: Key,
    label_key: Key,
    help_key: Option<Key>,
    hint_key: Option<Key>,
    options: &[(&str, &str)],
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_toggle_row(
            ui,
            ui.id().with((id_salt, "en")),
            enabled,
            i18n::t(enable_key, lang),
            help_key.map(|k| i18n::t(k, lang)),
            pal,
        );
        if *enabled {
            ui.add_space(6.0);
            ui.indent((id_salt, "ind"), |ui| {
                ui.label(
                    egui::RichText::new(i18n::t(label_key, lang))
                        .size(12.5)
                        .color(pal.text_muted),
                );
                ui.add_space(4.0);
                let chips: Vec<(&str, bool)> = options
                    .iter()
                    .map(|&(val, lbl)| (lbl, *selected == val))
                    .collect();
                if let Some(idx) =
                    widgets::figma_chip_group(ui, ui.id().with((id_salt, "chips")), &chips, pal)
                {
                    if let Some(&(val, _)) = options.get(idx) {
                        *selected = val.to_string();
                    }
                }
                if let Some(hk) = hint_key {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(i18n::t(hk, lang))
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                }
            });
        }
    });
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn enable_bool_sub(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    enabled: &mut bool,
    val: &mut bool,
    enable_key: Key,
    val_key: Key,
    help_key: Option<Key>,
    hint_key: Option<Key>,
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_toggle_row(
            ui,
            ui.id().with((id_salt, "en")),
            enabled,
            i18n::t(enable_key, lang),
            None,
            pal,
        );
        if *enabled {
            ui.add_space(6.0);
            ui.indent((id_salt, "ind"), |ui| {
                widgets::figma_toggle_row(
                    ui,
                    ui.id().with((id_salt, "val")),
                    val,
                    i18n::t(val_key, lang),
                    help_key.map(|k| i18n::t(k, lang)),
                    pal,
                );
                if let Some(hk) = hint_key {
                    ui.label(
                        egui::RichText::new(i18n::t(hk, lang))
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                }
            });
        }
    });
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn plain_toggle(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    val: &mut bool,
    label_key: Key,
    help_key: Option<Key>,
    hint_key: Option<Key>,
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_toggle_row(
            ui,
            ui.id().with(id_salt),
            val,
            i18n::t(label_key, lang),
            help_key.map(|k| i18n::t(k, lang)),
            pal,
        );
        if let Some(hk) = hint_key {
            ui.label(
                egui::RichText::new(i18n::t(hk, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );
        }
    });
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn plain_drag_num<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    val: &mut Num,
    label_key: Key,
    help_key: Option<Key>,
    hint_key: Option<Key>,
    range: std::ops::RangeInclusive<Num>,
    speed: f64,
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_field_header(
            ui,
            i18n::t(label_key, lang),
            help_key.map(|k| i18n::t(k, lang)),
            pal,
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            widgets::figma_drag_value(
                ui,
                ui.id().with(id_salt),
                val,
                range,
                speed,
                130.0,
                "",
                pal,
            );
            if let Some(hk) = hint_key {
                ui.label(
                    egui::RichText::new(i18n::t(hk, lang))
                        .size(12.0)
                        .color(pal.text_muted),
                );
            }
        });
    });
    ui.add_space(8.0);
}

#[allow(clippy::too_many_arguments)]
fn plain_text_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    ext_q: &str,
    keywords: &[&str],
    val: &mut String,
    label_key: Key,
    help_key: Option<Key>,
    hint_key: Option<Key>,
    width: f32,
    pal: &Palette,
    lang: &Language,
) {
    searchable(ui, keywords, ext_q, pal, |ui| {
        widgets::figma_field_header(
            ui,
            i18n::t(label_key, lang),
            help_key.map(|k| i18n::t(k, lang)),
            pal,
        );
        ui.add_space(4.0);
        widgets::figma_input_box(ui, ui.id().with(id_salt), val, width, "", pal);
        if let Some(hk) = hint_key {
            ui.add_space(3.0);
            ui.label(
                egui::RichText::new(i18n::t(hk, lang))
                    .size(12.0)
                    .color(pal.text_muted),
            );
        }
    });
    ui.add_space(8.0);
}

/// Server 设备 & MMProj 设备共用的 `llama-server --list-devices` 探测与 RPC 添加控件
#[allow(clippy::too_many_arguments)]
fn render_device_probe(
    ui: &mut egui::Ui,
    id_salt: &str,
    server_path: &std::path::Path,
    rpc_endpoints: &str,
    device_field: &mut String,
    show_list: &mut bool,
    list_output: &mut String,
    add_btn_key: Key,
    pal: &Palette,
    lang: &Language,
) {
    let server_available = !server_path.as_os_str().is_empty()
        && server_path
            .file_name()
            .map(|f| f.to_string_lossy().contains("llama-server"))
            .unwrap_or(false);

    if widgets::figma_auto_pill(
        ui,
        ui.id().with((id_salt, "probe_btn")),
        i18n::t(Key::BtnViewServerDeviceList, lang),
        false,
        server_available,
        pal,
    )
    .clicked()
    {
        if *show_list {
            *show_list = false;
        } else {
            list_output.clear();
            let mut cmd = std::process::Command::new(server_path);
            cmd.arg("--list-devices")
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
                        .filter(|line| {
                            line.starts_with(char::is_whitespace)
                                && line.trim().contains(':')
                                && !line.contains("Available devices")
                        })
                        .map(|line| line.trim().to_string())
                        .collect();
                    *list_output = if devices.is_empty() {
                        i18n::t(Key::HintServerDeviceListEmpty, lang).to_string()
                    } else {
                        devices.join("\n")
                    };
                }
                Err(e) => {
                    *list_output = format!("Failed: {}", e);
                }
            }
            *show_list = true;
        }
    }

    if !*show_list {
        return;
    }
    ui.add_space(8.0);
    egui::Frame::NONE
        .fill(pal.bg_input)
        .corner_radius(CornerRadius::same(11))
        .stroke(Stroke::new(1.0, pal.border_input))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(i18n::t(Key::LabelDeviceListTitle, lang))
                    .size(12.5)
                    .strong()
                    .color(pal.text_soft),
            );
            ui.add_space(6.0);
            if list_output.is_empty()
                || list_output == i18n::t(Key::HintServerDeviceListEmpty, lang)
            {
                ui.label(
                    egui::RichText::new(i18n::t(Key::HintServerDeviceListEmpty, lang))
                        .size(12.5)
                        .color(pal.text_muted),
                );
            } else {
                for (idx, line) in list_output.lines().enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    let dot_color = if line.contains("AMD") {
                        egui::Color32::from_rgb(220, 50, 50)
                    } else if line.contains("NVIDIA") {
                        egui::Color32::from_rgb(50, 180, 50)
                    } else if line.contains("Intel") || line.contains("INTEL") {
                        egui::Color32::from_rgb(50, 100, 220)
                    } else {
                        pal.accent
                    };
                    ui.horizontal_wrapped(|ui| {
                        let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(dr.center(), 4.0, dot_color);
                        ui.label(egui::RichText::new(line).size(12.5).color(pal.text_soft));
                        if let Some(entry) = line.split(':').next().map(|s| s.trim().to_string()) {
                            let already = device_field.split(',').any(|s| s.trim() == entry);
                            if widgets::figma_auto_pill(
                                ui,
                                ui.id().with((id_salt, "dev_add", idx)),
                                i18n::t(add_btn_key, lang),
                                false,
                                !already,
                                pal,
                            )
                            .clicked()
                            {
                                if device_field.is_empty() {
                                    *device_field = entry;
                                } else {
                                    *device_field = format!("{},{}", device_field, entry);
                                }
                            }
                        }
                    });
                }

                let rpc_nodes: Vec<String> = rpc_endpoints
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !rpc_nodes.is_empty() {
                    let rpc_color = egui::Color32::from_rgb(180, 120, 255);
                    let mut rpc_idx = 0usize;
                    for addr in rpc_nodes {
                        let is_multi_gpu = addr.ends_with('+');
                        let display_addr = addr.trim_end_matches('+');
                        let count = if is_multi_gpu { 2 } else { 1 };
                        for offset in 0..count {
                            let idx = rpc_idx + offset;
                            ui.horizontal_wrapped(|ui| {
                                let (dr, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                ui.painter().circle_filled(dr.center(), 4.0, rpc_color);
                                ui.label(
                                    egui::RichText::new(format!("RPC{}: {}", idx, display_addr))
                                        .size(12.5)
                                        .color(pal.text_soft),
                                );
                                if is_multi_gpu {
                                    ui.label(
                                        egui::RichText::new("MULTI-GPU")
                                            .size(10.5)
                                            .color(pal.warn_yellow),
                                    );
                                }
                                let rpc_entry = format!("RPC{}", idx);
                                let already = device_field.split(',').any(|s| s.trim() == rpc_entry);
                                if widgets::figma_auto_pill(
                                    ui,
                                    ui.id().with((id_salt, "rpc_add", idx)),
                                    i18n::t(add_btn_key, lang),
                                    false,
                                    !already,
                                    pal,
                                )
                                .clicked()
                                {
                                    if device_field.is_empty() {
                                        *device_field = rpc_entry;
                                    } else {
                                        *device_field = format!("{},{}", device_field, rpc_entry);
                                    }
                                }
                            });
                        }
                        rpc_idx += count;
                    }
                }
            }
        });
}

fn disp_quant_type(v: &str) -> String {
    if v == "iq4_nl" {
        return "IQ4_NL".to_string();
    }
    let mut c = v.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn render_for_dialog(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    pal: &Palette,
    card_w: f32,
) {
    let _ = render(ui, settings, lang, "", None, pal, card_w);
}

pub fn render(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    search_highlight: &str,
    _jump_anchor: Option<usize>,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let mut tops = Vec::with_capacity(16);
    let inner_w = (card_w - 118.0).max(240.0);
    let ext_q = search_highlight;

    render_search_bar(ui, lang, pal, card_w);

    let server_path_valid = settings
        .server_path
        .file_name()
        .and_then(|f| f.to_str())
        .is_some_and(is_server_binary_name);
    let can_start = server_path_valid && !settings.model_path.as_os_str().is_empty();

    tops.push(card_context_batch(ui, settings, lang, ext_q, can_start, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_thinking_conversation(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_gpu_device(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_kv_cache(ui, settings, lang, ext_q, pal, card_w));
    if settings.llama_cpp_type_effective().is_kvmem() {
        ui.add_space(18.0);
        tops.push(card_kvmem(ui, settings, lang, ext_q, pal, card_w, inner_w));
    }
    ui.add_space(18.0);
    tops.push(card_spec_decoding(ui, settings, lang, ext_q, pal, card_w));
    ui.add_space(18.0);
    tops.push(card_multimodal(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_threads(ui, settings, lang, ext_q, pal, card_w));
    ui.add_space(18.0);
    tops.push(card_sampling(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_samplers(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_structured_output(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_long_context(ui, settings, lang, ext_q, pal, card_w));
    ui.add_space(18.0);
    tops.push(card_adapter(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_runtime(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_loading(ui, settings, lang, ext_q, pal, card_w, inner_w));
    ui.add_space(18.0);
    tops.push(card_embedding(ui, settings, lang, ext_q, pal, card_w));

    ui.add_space(4.0);
    tops
}

fn card_context_batch(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    can_start: bool,
    pal: &Palette,
    card_w: f32,
    _inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionContextBatch, lang),
        pal,
        card_w,
        |ui| {
            searchable(
                ui,
                &[i18n::t(Key::LabelNCtx, lang), "--ctx-size"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::LabelNCtx, lang),
                        Some(i18n::t(Key::HelpNCtx, lang)),
                        pal,
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        widgets::figma_drag_value(
                            ui,
                            ui.id().with("ctx_size"),
                            &mut settings.context,
                            1..=1024,
                            1.0,
                            120.0,
                            "k",
                            pal,
                        );
                        ui.label(
                            egui::RichText::new(i18n::t(Key::HintKUnit, lang))
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                        if widgets::figma_auto_pill(
                            ui,
                            ui.id().with("btn_max_ctx_vram"),
                            i18n::t(Key::BtnSetMaxContextVram, lang),
                            false,
                            can_start && settings.max_context_promise.0.is_none(),
                            pal,
                        )
                        .clicked()
                        {
                            let s_clone = settings.clone();
                            let l_clone = lang.clone();
                            settings.max_context_promise =
                                MaxContextPromiseWrapper(Some(Promise::spawn_thread(
                                    "calc_max_context",
                                    move || kv_cache::calc_max_context_facade(&s_clone, &l_clone),
                                )));
                        }
                        if let Some(ref promise) = settings.max_context_promise.0 {
                            match promise.ready() {
                                Some(Ok(val)) => {
                                    settings.context = *val;
                                    settings.max_context_promise = MaxContextPromiseWrapper(None);
                                }
                                Some(Err(e)) => {
                                    log::warn!("[params_panel] calc_max_context failed: {}", e);
                                    settings.max_context_promise = MaxContextPromiseWrapper(None);
                                }
                                None => {
                                    ui.add(egui::Spinner::new().color(pal.accent));
                                }
                            }
                        }
                    });
                },
            );
            ui.add_space(10.0);

            enable_drag_num(
                ui,
                "batch_size",
                ext_q,
                &[i18n::t(Key::EnableBatchSize, lang), "--batch-size"],
                &mut settings.enable_batch_size,
                &mut settings.batch_size,
                Key::EnableBatchSize,
                Key::LabelBatchSize,
                Some(Key::HelpBatchSize),
                Some("k"),
                Some(Key::HintKUnit),
                0.0001..=16.0,
                0.0001,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "ubatch_size",
                ext_q,
                &[i18n::t(Key::EnableUBatchSize, lang), "--ubatch-size"],
                &mut settings.enable_ubatch_size,
                &mut settings.ubatch_size,
                Key::EnableUBatchSize,
                Key::LabelUBatchSize,
                Some(Key::HelpUBatchSize),
                Some("k"),
                Some(Key::HintKUnit),
                0.0001..=16.0,
                0.0001,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "session_timeout",
                ext_q,
                &[i18n::t(Key::EnableSessionTimeout, lang), "--timeout"],
                &mut settings.enable_session_timeout,
                &mut settings.session_timeout,
                Key::EnableSessionTimeout,
                Key::LabelSessionTimeout,
                Some(Key::HelpSessionTimeout),
                Some(i18n::t(Key::HintSUnit, lang)),
                None,
                60..=3600,
                10.0,
                pal,
                lang,
            );

            // KV Cache 占用估算
            searchable(
                ui,
                &[i18n::t(Key::LabelKvCacheRatio, lang), "kv-cache-ratio"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::LabelKvCacheRatio, lang),
                        Some(i18n::t(Key::HelpKvCacheRatio, lang)),
                        pal,
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        widgets::figma_drag_value(
                            ui,
                            ui.id().with("kv_cache_ratio"),
                            &mut settings.kv_cache_ratio,
                            0.0..=1.0,
                            0.01,
                            110.0,
                            "",
                            pal,
                        );
                        ui.label(
                            egui::RichText::new(i18n::t(Key::HintKvCacheRatio, lang))
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                        if widgets::figma_auto_pill(
                            ui,
                            ui.id().with("btn_calc_kv_cache"),
                            i18n::t(Key::BtnCalcKvCache, lang),
                            false,
                            can_start && settings.kv_cache_promise.0.is_none(),
                            pal,
                        )
                        .clicked()
                        {
                            let s_clone = settings.clone();
                            let l_clone = lang.clone();
                            settings.kv_cache_promise =
                                KvCachePromiseWrapper(Some(Promise::spawn_thread(
                                    "calc_kv_cache",
                                    move || kv_cache::calc_and_format(&s_clone, &l_clone),
                                )));
                        }
                        if let Some(ref promise) = settings.kv_cache_promise.0 {
                            match promise.ready() {
                                Some(Ok(result)) => {
                                    settings.kv_cache_result = Some(format!(
                                        "{} {}",
                                        i18n::t(Key::LabelKvCacheResult, lang),
                                        result
                                    ));
                                    settings.kv_cache_promise = KvCachePromiseWrapper(None);
                                }
                                Some(Err(e)) => {
                                    settings.kv_cache_result = Some(format!("Warning: {}", e));
                                    settings.kv_cache_promise = KvCachePromiseWrapper(None);
                                }
                                None => {
                                    ui.add(egui::Spinner::new().color(pal.accent));
                                }
                            }
                        } else if let Some(ref res) = settings.kv_cache_result {
                            ui.label(egui::RichText::new(res).size(12.5).color(pal.accent));
                        }
                    });
                },
            );
            ui.add_space(10.0);

            enable_chips_str(
                ui,
                "flash_attn",
                ext_q,
                &[i18n::t(Key::EnableFlashAttn, lang), "--flash-attn"],
                &mut settings.enable_flash_attn,
                &mut settings.flash_attn,
                Key::EnableFlashAttn,
                Key::LabelFlashAttn,
                Some(Key::HelpFlashAttn),
                None,
                &[
                    ("on", i18n::t(Key::FaModeOn, lang)),
                    ("off", i18n::t(Key::FaModeOff, lang)),
                    ("auto", i18n::t(Key::FaModeAuto, lang)),
                ],
                pal,
                lang,
            );
            enable_chips_str(
                ui,
                "fit_mode",
                ext_q,
                &[i18n::t(Key::EnableFit, lang), "--fit"],
                &mut settings.enable_fit,
                &mut settings.fit,
                Key::EnableFit,
                Key::LabelFit,
                Some(Key::HelpFit),
                None,
                &[
                    ("on", i18n::t(Key::FitModeOn, lang)),
                    ("off", i18n::t(Key::FitModeOff, lang)),
                ],
                pal,
                lang,
            );

            // --fit-target
            searchable(
                ui,
                &[i18n::t(Key::EnableFitTarget, lang), "--fit-target"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_fit_target"),
                        &mut settings.enable_fit_target,
                        i18n::t(Key::EnableFitTarget, lang),
                        Some(i18n::t(Key::HelpFitTarget, lang)),
                        pal,
                    );
                    if settings.enable_fit_target {
                        ui.add_space(6.0);
                        ui.indent("fit_target_ind", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(i18n::t(Key::LabelFitTarget, lang))
                                        .size(13.0)
                                        .color(pal.text_soft),
                                );
                                let (first, rest) = {
                                    let mut parts = settings.fit_target.splitn(2, ',');
                                    (
                                        parts.next().unwrap_or("").trim().to_string(),
                                        parts.next().map(|s| s.trim().to_string()),
                                    )
                                };
                                let mut num = first.parse::<u32>().unwrap_or(1024);
                                if widgets::figma_drag_value(
                                    ui,
                                    ui.id().with("fit_target_dv"),
                                    &mut num,
                                    0..=1048576,
                                    64.0,
                                    130.0,
                                    " MiB",
                                    pal,
                                ) {
                                    settings.fit_target = match &rest {
                                        Some(r) if !r.is_empty() => format!("{},{}", num, r),
                                        _ => num.to_string(),
                                    };
                                }
                            });
                        });
                    }
                },
            );
            ui.add_space(8.0);

            enable_drag_num(
                ui,
                "fit_ctx",
                ext_q,
                &[i18n::t(Key::EnableFitCtx, lang), "--fit-ctx"],
                &mut settings.enable_fit_ctx,
                &mut settings.fit_ctx,
                Key::EnableFitCtx,
                Key::LabelFitCtx,
                Some(Key::HelpFitCtx),
                Some("k"),
                Some(Key::HintKUnit),
                1..=1024,
                1.0,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_thinking_conversation(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionThinkingConversation, lang),
        pal,
        card_w,
        |ui| {
            ui.label(
                egui::RichText::new(i18n::t(Key::SubSectionThinking, lang))
                    .size(13.0)
                    .strong()
                    .color(pal.text_muted),
            );
            ui.add_space(8.0);

            enable_chips_str(
                ui,
                "reasoning",
                ext_q,
                &[
                    i18n::t(Key::EnableReasoning, lang),
                    i18n::t(Key::LabelReasoning, lang),
                    "--reasoning",
                ],
                &mut settings.enable_reasoning,
                &mut settings.reasoning,
                Key::EnableReasoning,
                Key::LabelReasoning,
                Some(Key::HelpReasoning),
                None,
                &[
                    ("auto", i18n::t(Key::ReasoningModeAuto, lang)),
                    ("on", i18n::t(Key::ReasoningModeOn, lang)),
                    ("off", i18n::t(Key::ReasoningModeOff, lang)),
                ],
                pal,
                lang,
            );
            enable_chips_str(
                ui,
                "reasoning_fmt",
                ext_q,
                &[
                    i18n::t(Key::EnableReasoningFormat, lang),
                    i18n::t(Key::LabelReasoningFormat, lang),
                    "--reasoning-format",
                ],
                &mut settings.enable_reasoning_format,
                &mut settings.reasoning_format,
                Key::EnableReasoningFormat,
                Key::LabelReasoningFormat,
                Some(Key::HelpReasoningFormat),
                None,
                &[
                    ("auto", i18n::t(Key::ReasoningFormatAuto, lang)),
                    ("none", i18n::t(Key::ReasoningFormatNone, lang)),
                    ("deepseek", i18n::t(Key::ReasoningFormatDeepseek, lang)),
                    ("deepseek-legacy", i18n::t(Key::ReasoningFormatDeepseekLegacy, lang)),
                ],
                pal,
                lang,
            );
            enable_chips_str(
                ui,
                "reasoning_effort",
                ext_q,
                &[
                    i18n::t(Key::EnableReasoningEffort, lang),
                    i18n::t(Key::LabelReasoningEffort, lang),
                    "--reasoning-effort",
                ],
                &mut settings.enable_reasoning_effort,
                &mut settings.reasoning_effort,
                Key::EnableReasoningEffort,
                Key::LabelReasoningEffort,
                Some(Key::HelpReasoningEffort),
                None,
                &[
                    ("", i18n::t(Key::EffortDefault, lang)),
                    ("minimal", i18n::t(Key::EffortMinimal, lang)),
                    ("low", i18n::t(Key::EffortLow, lang)),
                    ("medium", i18n::t(Key::EffortMedium, lang)),
                    ("high", i18n::t(Key::EffortHigh, lang)),
                    ("xhigh", i18n::t(Key::EffortXhigh, lang)),
                    ("max", i18n::t(Key::EffortMax, lang)),
                ],
                pal,
                lang,
            );
            enable_bool_sub(
                ui,
                "reasoning_preserve",
                ext_q,
                &[
                    i18n::t(Key::EnableReasoningPreserve, lang),
                    i18n::t(Key::LabelReasoningPreserve, lang),
                    "--reasoning-preserve",
                ],
                &mut settings.enable_reasoning_preserve,
                &mut settings.reasoning_preserve,
                Key::EnableReasoningPreserve,
                Key::LabelReasoningPreserve,
                Some(Key::HelpReasoningPreserve),
                None,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "reasoning_budget",
                ext_q,
                &[
                    i18n::t(Key::EnableReasoningBudget, lang),
                    i18n::t(Key::LabelReasoningBudget, lang),
                    "--reasoning-budget",
                ],
                &mut settings.enable_reasoning_budget,
                &mut settings.reasoning_budget,
                Key::EnableReasoningBudget,
                Key::LabelReasoningBudget,
                Some(Key::HelpReasoningBudget),
                None,
                Some(Key::HintReasoningBudget),
                -1..=32768,
                1.0,
                pal,
                lang,
            );

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(i18n::t(Key::SubSectionChat, lang))
                    .size(13.0)
                    .strong()
                    .color(pal.text_muted),
            );
            ui.add_space(8.0);

            searchable(
                ui,
                &[
                    i18n::t(Key::EnableJinja, lang),
                    i18n::t(Key::CheckboxJinja, lang),
                    i18n::t(Key::LabelChatTemplate, lang),
                    i18n::t(Key::LabelChatTemplateFile, lang),
                    "--jinja",
                    "--chat-template",
                    "--chat-template-file",
                ],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("enable_jinja"),
                        &mut settings.enable_jinja,
                        i18n::t(Key::EnableJinja, lang),
                        None,
                        pal,
                    );
                    if settings.enable_jinja {
                        ui.add_space(6.0);
                        ui.indent("jinja_ind", |ui| {
                            widgets::figma_toggle_row(
                                ui,
                                ui.id().with("jinja_enabled"),
                                &mut settings.jinja_enabled,
                                i18n::t(Key::CheckboxJinja, lang),
                                Some(i18n::t(Key::HelpJinja, lang)),
                                pal,
                            );
                            ui.add_space(8.0);
                            plain_text_row(
                                ui,
                                "chat_template",
                                ext_q,
                                &["--chat-template"],
                                &mut settings.chat_template,
                                Key::LabelChatTemplate,
                                Some(Key::HelpChatTemplate),
                                Some(Key::HintChatTemplate),
                                (inner_w - 40.0).max(200.0),
                                pal,
                                lang,
                            );
                            widgets::figma_field_header(
                                ui,
                                i18n::t(Key::LabelChatTemplateFile, lang),
                                Some(i18n::t(Key::HelpChatTemplateFile, lang)),
                                pal,
                            );
                            ui.add_space(4.0);
                            let mut file_str = settings.chat_template_file.to_string_lossy().to_string();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if widgets::figma_input_box(
                                    ui,
                                    ui.id().with("chat_tpl_file_in"),
                                    &mut file_str,
                                    (inner_w - 140.0).max(160.0),
                                    "",
                                    pal,
                                ) {
                                    settings.chat_template_file = std::path::PathBuf::from(&file_str);
                                }
                                if widgets::figma_auto_pill(
                                    ui,
                                    ui.id().with("chat_tpl_browse"),
                                    i18n::t(Key::BtnBrowse, lang),
                                    false,
                                    true,
                                    pal,
                                )
                                .clicked()
                                {
                                    if let Some(path) = rfd::FileDialog::new()
                                        .set_title(i18n::t(Key::DialogSelectChatTemplate, lang))
                                        .add_filter(
                                            i18n::t(Key::FilterTextFiles, lang),
                                            &["jinja", "txt", "json"],
                                        )
                                        .pick_file()
                                    {
                                        settings.chat_template_file = path;
                                    }
                                }
                            });
                        });
                    }
                },
            );
        },
    );
    r.min.y
}

fn card_gpu_device(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionGpuDevice, lang),
        pal,
        card_w,
        |ui| {
            // --n-gpu-layers
            searchable(
                ui,
                &[
                    i18n::t(Key::EnableGpuLayers, lang),
                    i18n::t(Key::LabelGpuDevice, lang),
                    "--n-gpu-layers",
                ],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_gpu_layers"),
                        &mut settings.enable_gpu_layers,
                        i18n::t(Key::EnableGpuLayers, lang),
                        Some(i18n::t(Key::HelpGpuDevice, lang)),
                        pal,
                    );
                    if settings.enable_gpu_layers {
                        ui.add_space(6.0);
                        ui.indent("gpu_layers_ind", |ui| {
                            let mut gpu_layers = match settings.gpu_layers_mode {
                                GpuLayersMode::Cpu => 0usize,
                                GpuLayersMode::All => 256usize,
                                GpuLayersMode::Manual(n) => n,
                            };
                            let chips = [
                                (
                                    i18n::t(Key::GpuModeAuto, lang),
                                    matches!(settings.gpu_layers_mode, GpuLayersMode::Cpu),
                                ),
                                (
                                    i18n::t(Key::GpuModeAll, lang),
                                    matches!(settings.gpu_layers_mode, GpuLayersMode::All),
                                ),
                                (
                                    i18n::t(Key::GpuModeManual, lang),
                                    matches!(settings.gpu_layers_mode, GpuLayersMode::Manual(_)),
                                ),
                            ];
                            if let Some(idx) = widgets::figma_chip_group(
                                ui,
                                ui.id().with("gpu_layers_mode"),
                                &chips,
                                pal,
                            ) {
                                settings.gpu_layers_mode = match idx {
                                    0 => GpuLayersMode::Cpu,
                                    1 => GpuLayersMode::All,
                                    _ => GpuLayersMode::Manual(gpu_layers),
                                };
                            }
                            if let GpuLayersMode::Manual(_) = settings.gpu_layers_mode {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    widgets::figma_drag_value(
                                        ui,
                                        ui.id().with("gpu_layers_manual_val"),
                                        &mut gpu_layers,
                                        0..=256,
                                        1.0,
                                        110.0,
                                        "",
                                        pal,
                                    );
                                    ui.label(
                                        egui::RichText::new(i18n::t(Key::HintGpuDevice, lang))
                                            .size(12.0)
                                            .color(pal.text_muted),
                                    );
                                });
                                settings.gpu_layers_mode = GpuLayersMode::Manual(gpu_layers);
                            }
                        });
                    }
                },
            );
            ui.add_space(8.0);

            enable_chips_str(
                ui,
                "tensor_read_lazy",
                ext_q,
                &[
                    i18n::t(Key::EnableTensorReadLazy, lang),
                    i18n::t(Key::LabelTensorReadLazy, lang),
                    "--tensor-read-lazy",
                ],
                &mut settings.enable_tensor_read_lazy,
                &mut settings.tensor_read_lazy,
                Key::EnableTensorReadLazy,
                Key::LabelTensorReadLazy,
                Some(Key::HelpTensorReadLazy),
                None,
                &[
                    ("auto", i18n::t(Key::TensorReadLazyAuto, lang)),
                    ("on", i18n::t(Key::TensorReadLazyOn, lang)),
                    ("off", i18n::t(Key::TensorReadLazyOff, lang)),
                ],
                pal,
                lang,
            );

            // --split-mode & --tensor-split
            searchable(
                ui,
                &[
                    i18n::t(Key::EnableSplitMode, lang),
                    i18n::t(Key::LabelSplitMode, lang),
                    i18n::t(Key::LabelTensorSplit, lang),
                    "--split-mode",
                    "--tensor-split",
                ],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_split_mode"),
                        &mut settings.enable_split_mode,
                        i18n::t(Key::EnableSplitMode, lang),
                        Some(i18n::t(Key::HelpSplitMode, lang)),
                        pal,
                    );
                    if settings.enable_split_mode {
                        ui.add_space(6.0);
                        ui.indent("split_mode_ind", |ui| {
                            let sm_opts = [
                                ("none", i18n::t(Key::SplitModeNone, lang)),
                                ("layer", i18n::t(Key::SplitModeLayer, lang)),
                                ("tensor", i18n::t(Key::SplitModeTensor, lang)),
                            ];
                            let chips: Vec<(&str, bool)> = sm_opts
                                .iter()
                                .map(|&(v, l)| (l, settings.split_mode == v))
                                .collect();
                            if let Some(idx) = widgets::figma_chip_group(
                                ui,
                                ui.id().with("split_mode_chips"),
                                &chips,
                                pal,
                            ) {
                                settings.split_mode = sm_opts[idx].0.to_string();
                            }
                            ui.label(
                                egui::RichText::new(i18n::t(Key::HintSplitMode, lang))
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                            ui.add_space(8.0);
                            plain_text_row(
                                ui,
                                "tensor_split",
                                ext_q,
                                &["--tensor-split"],
                                &mut settings.tensor_split,
                                Key::LabelTensorSplit,
                                Some(Key::HelpTensorSplit),
                                Some(Key::HintTensorSplit),
                                (inner_w - 40.0).max(200.0),
                                pal,
                                lang,
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for ratio in ["1:1", "1:2", "1:3", "1:4", "1:5", "1:6"] {
                                    let active = settings.tensor_split == ratio;
                                    if widgets::figma_auto_pill(
                                        ui,
                                        ui.id().with(("ts_ratio", ratio)),
                                        ratio,
                                        active,
                                        true,
                                        pal,
                                    )
                                    .clicked()
                                    {
                                        settings.tensor_split = ratio.to_string();
                                    }
                                }
                                if widgets::figma_auto_pill(
                                    ui,
                                    ui.id().with("ts_clear"),
                                    i18n::t(Key::BtnClearTensorSplit, lang),
                                    false,
                                    !settings.tensor_split.is_empty(),
                                    pal,
                                )
                                .clicked()
                                {
                                    settings.tensor_split.clear();
                                }
                            });
                        });
                    }
                },
            );
            ui.add_space(8.0);

            // --cpu-moe / --n-cpu-moe / --n-cpu-ffn
            searchable(
                ui,
                &[
                    i18n::t(Key::CheckboxCpuMoe, lang),
                    i18n::t(Key::LabelNCpuMoe, lang),
                    i18n::t(Key::LabelNCpuFfn, lang),
                    "--cpu-moe",
                    "--n-cpu-moe",
                    "--n-cpu-ffn",
                ],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("cpu_moe"),
                        &mut settings.cpu_moe,
                        i18n::t(Key::CheckboxCpuMoe, lang),
                        Some(i18n::t(Key::HelpCpuMoe, lang)),
                        pal,
                    );
                    ui.label(
                        egui::RichText::new(i18n::t(Key::HintCpuMoe, lang))
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                    if !settings.cpu_moe {
                        ui.add_space(6.0);
                        ui.indent("cpu_moe_ind", |ui| {
                            plain_drag_num(
                                ui,
                                "n_cpu_moe",
                                ext_q,
                                &["--n-cpu-moe"],
                                &mut settings.n_cpu_moe,
                                Key::LabelNCpuMoe,
                                None,
                                Some(Key::HintNCpuMoe),
                                0..=256,
                                1.0,
                                pal,
                                lang,
                            );
                            plain_drag_num(
                                ui,
                                "n_cpu_ffn",
                                ext_q,
                                &["--n-cpu-ffn"],
                                &mut settings.n_cpu_ffn,
                                Key::LabelNCpuFfn,
                                None,
                                Some(Key::HintNCpuFfn),
                                0..=256,
                                1.0,
                                pal,
                                lang,
                            );
                        });
                    }
                },
            );
            ui.add_space(8.0);

            // --override-tensor
            searchable(
                ui,
                &[
                    i18n::t(Key::EnableOverrideTensor, lang),
                    i18n::t(Key::LabelOverrideTensor, lang),
                    "--override-tensor",
                ],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_override_tensor"),
                        &mut settings.enable_override_tensor,
                        i18n::t(Key::EnableOverrideTensor, lang),
                        Some(i18n::t(Key::HelpOverrideTensor, lang)),
                        pal,
                    );
                    if settings.enable_override_tensor {
                        ui.add_space(6.0);
                        ui.indent("ov_tensor_ind", |ui| {
                            plain_text_row(
                                ui,
                                "override_tensor",
                                ext_q,
                                &["--override-tensor"],
                                &mut settings.override_tensor,
                                Key::LabelOverrideTensor,
                                None,
                                Some(Key::HintOverrideTensor),
                                (inner_w - 40.0).max(200.0),
                                pal,
                                lang,
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                let ffn_set = settings.override_tensor == ".ffn_(gate|up|down).=CPU";
                                if widgets::figma_auto_pill(
                                    ui,
                                    ui.id().with("ov_ffn"),
                                    i18n::t(Key::BtnFfnOffloadToCpu, lang),
                                    ffn_set,
                                    !ffn_set,
                                    pal,
                                )
                                .clicked()
                                {
                                    settings.override_tensor = ".ffn_(gate|up|down).=CPU".to_string();
                                }
                                let ngram_set = settings
                                    .override_tensor
                                    .contains("per_layer_token_embd.weight=CPU");
                                if widgets::figma_auto_pill(
                                    ui,
                                    ui.id().with("ov_ngram"),
                                    i18n::t(Key::BtnNGramOffloadToCpu, lang),
                                    ngram_set,
                                    !ngram_set,
                                    pal,
                                )
                                .clicked()
                                {
                                    settings.override_tensor =
                                        "per_layer_token_embd.weight=CPU".to_string();
                                }
                                if widgets::figma_auto_pill(
                                    ui,
                                    ui.id().with("ov_clear"),
                                    i18n::t(Key::BtnClearOverrideTensor, lang),
                                    false,
                                    !settings.override_tensor.is_empty(),
                                    pal,
                                )
                                .clicked()
                                {
                                    settings.override_tensor.clear();
                                }
                            });
                        });
                    }
                },
            );
            ui.add_space(8.0);

            enable_chips_str(
                ui,
                "numa",
                ext_q,
                &[i18n::t(Key::EnableNuma, lang), i18n::t(Key::LabelNuma, lang), "--numa"],
                &mut settings.enable_numa,
                &mut settings.numa,
                Key::EnableNuma,
                Key::LabelNuma,
                Some(Key::HelpNuma),
                None,
                &[
                    ("", i18n::t(Key::LoadModeAuto, lang)),
                    ("distribute", i18n::t(Key::NumaDistribute, lang)),
                    ("isolate", i18n::t(Key::NumaIsolate, lang)),
                    ("numactl", i18n::t(Key::NumaNumactl, lang)),
                ],
                pal,
                lang,
            );

            // --cpu-mask / --cpu-range / batch 变体
            for (salt, en, txt, ek, lk, hk, htk, flag) in [
                (
                    "cpu_mask",
                    &mut settings.enable_cpu_mask,
                    &mut settings.cpu_mask,
                    Key::EnableCpuMask,
                    Key::LabelCpuMask,
                    Key::HelpCpuMask,
                    Key::HintCpuMaskEmpty,
                    "--cpu-mask",
                ),
                (
                    "cpu_range",
                    &mut settings.enable_cpu_range,
                    &mut settings.cpu_range,
                    Key::EnableCpuRange,
                    Key::LabelCpuRange,
                    Key::HelpCpuRange,
                    Key::HintCpuRangeEmpty,
                    "--cpu-range",
                ),
                (
                    "cpu_mask_batch",
                    &mut settings.enable_cpu_mask_batch,
                    &mut settings.cpu_mask_batch,
                    Key::EnableCpuMaskBatch,
                    Key::LabelCpuMaskBatch,
                    Key::HelpCpuMaskBatch,
                    Key::HintCpuMaskBatchEmpty,
                    "--cpu-mask-batch",
                ),
                (
                    "cpu_range_batch",
                    &mut settings.enable_cpu_range_batch,
                    &mut settings.cpu_range_batch,
                    Key::EnableCpuRangeBatch,
                    Key::LabelCpuRangeBatch,
                    Key::HelpCpuRangeBatch,
                    Key::HintCpuRangeBatchEmpty,
                    "--cpu-range-batch",
                ),
            ] {
                searchable(ui, &[i18n::t(ek, lang), i18n::t(lk, lang), flag], ext_q, pal, |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with((salt, "en")),
                        en,
                        i18n::t(ek, lang),
                        Some(i18n::t(hk, lang)),
                        pal,
                    );
                    if *en {
                        ui.add_space(6.0);
                        ui.indent((salt, "ind"), |ui| {
                            plain_text_row(
                                ui,
                                salt,
                                ext_q,
                                &[flag],
                                txt,
                                lk,
                                None,
                                Some(htk),
                                (inner_w - 40.0).max(200.0),
                                pal,
                                lang,
                            );
                        });
                    }
                });
                ui.add_space(6.0);
            }

            enable_drag_num(
                ui,
                "main_gpu",
                ext_q,
                &[i18n::t(Key::EnableMainGpu, lang), i18n::t(Key::LabelMainGpu, lang), "--main-gpu"],
                &mut settings.enable_main_gpu,
                &mut settings.main_gpu,
                Key::EnableMainGpu,
                Key::LabelMainGpu,
                Some(Key::HelpMainGpu),
                None,
                Some(Key::HintMainGpuFirst),
                0..=16,
                1.0,
                pal,
                lang,
            );

            // --device + 设备探针
            plain_text_row(
                ui,
                "server_device",
                ext_q,
                &[i18n::t(Key::LabelServerDevice, lang), "--device"],
                &mut settings.device,
                Key::LabelServerDevice,
                Some(Key::HelpServerDevice),
                Some(Key::HintServerDevice),
                inner_w,
                pal,
                lang,
            );
            render_device_probe(
                ui,
                "server_dev_probe",
                &settings.server_path,
                &settings.rpc_endpoints,
                &mut settings.device,
                &mut settings.show_server_device_list,
                &mut settings.server_device_list_output,
                Key::BtnAddToDevice,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_kv_cache(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionKvCache, lang),
        pal,
        card_w,
        |ui| {
            enable_chips_str(
                ui,
                "load_mode",
                ext_q,
                &[i18n::t(Key::EnableLoadMode, lang), i18n::t(Key::LabelLoadMode, lang), "--load-mode"],
                &mut settings.enable_load_mode,
                &mut settings.load_mode,
                Key::EnableLoadMode,
                Key::LabelLoadMode,
                Some(Key::HelpLoadMode),
                None,
                &[
                    ("auto", i18n::t(Key::LoadModeAuto, lang)),
                    ("none", i18n::t(Key::LoadModeNone, lang)),
                    ("mmap", "mmap"),
                    ("mlock", "mlock"),
                    ("mmap+mlock", "mmap+mlock"),
                    ("dio", "dio"),
                ],
                pal,
                lang,
            );
            enable_bool_sub(
                ui,
                "cache_prompt",
                ext_q,
                &[i18n::t(Key::EnableCachePrompt, lang), i18n::t(Key::CheckboxCachePrompt, lang), "--cache-prompt"],
                &mut settings.enable_cache_prompt,
                &mut settings.cache_prompt,
                Key::EnableCachePrompt,
                Key::CheckboxCachePrompt,
                Some(Key::HelpCachePrompt),
                None,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "cache_reuse",
                ext_q,
                &[i18n::t(Key::EnableCacheReuse, lang), i18n::t(Key::LabelCacheReuse, lang), "--cache-reuse"],
                &mut settings.enable_cache_reuse,
                &mut settings.cache_reuse,
                Key::EnableCacheReuse,
                Key::LabelCacheReuse,
                Some(Key::HelpCacheReuse),
                None,
                Some(Key::HintCacheReuseDisabled),
                0..=65536,
                64.0,
                pal,
                lang,
            );
            enable_bool_sub(
                ui,
                "context_shift",
                ext_q,
                &[i18n::t(Key::EnableContextShift, lang), i18n::t(Key::CheckboxContextShift, lang), "--context-shift"],
                &mut settings.enable_context_shift,
                &mut settings.context_shift,
                Key::EnableContextShift,
                Key::CheckboxContextShift,
                Some(Key::HelpContextShift),
                None,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "cache_ram",
                ext_q,
                &[i18n::t(Key::AdvCacheRamEnable, lang), i18n::t(Key::AdvCacheRam, lang), "--cache-ram"],
                &mut settings.cache_ram_enabled,
                &mut settings.cache_ram,
                Key::AdvCacheRamEnable,
                Key::AdvCacheRam,
                Some(Key::AdvCacheRamHint),
                None,
                Some(Key::AdvCacheRamValueHint),
                -1..=1048576,
                512.0,
                pal,
                lang,
            );
            plain_toggle(
                ui,
                "no_host",
                ext_q,
                &[i18n::t(Key::AdvNoHost, lang), "--no-host"],
                &mut settings.no_host,
                Key::AdvNoHost,
                Some(Key::AdvNoHostHint),
                None,
                pal,
                lang,
            );
            enable_bool_sub(
                ui,
                "kv_offload",
                ext_q,
                &[i18n::t(Key::EnableKvOffload, lang), i18n::t(Key::CheckboxKvOffload, lang), "--kv-offload"],
                &mut settings.enable_kv_offload,
                &mut settings.kv_offload,
                Key::EnableKvOffload,
                Key::CheckboxKvOffload,
                Some(Key::HelpKvOffload),
                None,
                pal,
                lang,
            );

            if settings.llama_cpp_type_effective().is_kvmem() {
                searchable(
                    ui,
                    &[i18n::t(Key::LabelKvDtype, lang), "--kv-dtype"],
                    ext_q,
                    pal,
                    |ui| {
                        widgets::figma_field_header(
                            ui,
                            i18n::t(Key::LabelKvDtype, lang),
                            Some(i18n::t(Key::HelpKvDtype, lang)),
                            pal,
                        );
                        ui.add_space(6.0);
                        let opts: Vec<(&str, bool)> = ["f16", "f32", "q8_0", "q5_0", "q4_0"]
                            .into_iter()
                            .map(|t| (t, settings.kv_dtype == t))
                            .collect();
                        if let Some(idx) =
                            widgets::figma_chip_group(ui, ui.id().with("kv_dtype_chips"), &opts, pal)
                        {
                            settings.kv_dtype = opts[idx].0.to_string();
                        }
                    },
                );
                ui.add_space(8.0);
            } else {
                searchable(
                    ui,
                    &[
                        i18n::t(Key::CheckboxEnableCacheTypeKv, lang),
                        i18n::t(Key::LabelCacheTypeK, lang),
                        i18n::t(Key::LabelCacheTypeV, lang),
                        "--cache-type-k",
                        "--cache-type-v",
                    ],
                    ext_q,
                    pal,
                    |ui| {
                        widgets::figma_toggle_row(
                            ui,
                            ui.id().with("en_cache_type_kv"),
                            &mut settings.enable_cache_type_kv,
                            i18n::t(Key::CheckboxEnableCacheTypeKv, lang),
                            Some(i18n::t(Key::HelpEnableCacheTypeKv, lang)),
                            pal,
                        );
                        if settings.enable_cache_type_kv {
                            let kv_types = [
                                "f32", "f16", "bf16", "f8_e4m3", "q8_0", "q4_0", "q4_1", "iq4_nl",
                                "q5_0", "q5_1", "turbo2", "turbo3", "turbo4",
                            ];
                            let labels: Vec<String> = kv_types.iter().map(|t| disp_quant_type(t)).collect();
                            ui.add_space(6.0);
                            ui.indent("cache_kv_ind", |ui| {
                                widgets::figma_field_header(
                                    ui,
                                    i18n::t(Key::LabelCacheTypeK, lang),
                                    Some(i18n::t(Key::HelpCacheTypeK, lang)),
                                    pal,
                                );
                                ui.add_space(4.0);
                                let k_chips: Vec<(&str, bool)> = kv_types
                                    .iter()
                                    .zip(labels.iter())
                                    .map(|(t, l)| (l.as_str(), settings.cache_type_k == *t))
                                    .collect();
                                if let Some(idx) = widgets::figma_chip_group(
                                    ui,
                                    ui.id().with("cache_type_k"),
                                    &k_chips,
                                    pal,
                                ) {
                                    settings.cache_type_k = kv_types[idx].to_string();
                                }
                                ui.add_space(8.0);
                                widgets::figma_field_header(
                                    ui,
                                    i18n::t(Key::LabelCacheTypeV, lang),
                                    Some(i18n::t(Key::HelpCacheTypeV, lang)),
                                    pal,
                                );
                                ui.add_space(4.0);
                                let v_chips: Vec<(&str, bool)> = kv_types
                                    .iter()
                                    .zip(labels.iter())
                                    .map(|(t, l)| (l.as_str(), settings.cache_type_v == *t))
                                    .collect();
                                if let Some(idx) = widgets::figma_chip_group(
                                    ui,
                                    ui.id().with("cache_type_v"),
                                    &v_chips,
                                    pal,
                                ) {
                                    settings.cache_type_v = kv_types[idx].to_string();
                                }
                            });
                        }
                    },
                );
                ui.add_space(8.0);
            }

            enable_bool_sub(
                ui,
                "kv_unified",
                ext_q,
                &[i18n::t(Key::EnableKvUnified, lang), i18n::t(Key::CheckboxKvUnified, lang), "--kv-unified"],
                &mut settings.enable_kv_unified,
                &mut settings.kv_unified,
                Key::EnableKvUnified,
                Key::CheckboxKvUnified,
                Some(Key::HelpKvUnified),
                None,
                pal,
                lang,
            );
            plain_toggle(
                ui,
                "swa_full",
                ext_q,
                &[i18n::t(Key::CheckboxSwaFull, lang), "--swa-full"],
                &mut settings.swa_full,
                Key::CheckboxSwaFull,
                Some(Key::HelpSwaFull),
                None,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "moe_cache_mib",
                ext_q,
                &[i18n::t(Key::EnableMoeCacheMib, lang), i18n::t(Key::LabelMoeCacheMib, lang), "--moe-cache-mib"],
                &mut settings.enable_moe_cache_mib,
                &mut settings.moe_cache_mib,
                Key::EnableMoeCacheMib,
                Key::LabelMoeCacheMib,
                Some(Key::HelpMoeCacheMib),
                Some("MiB"),
                None,
                0.0..=65536.0,
                1.0,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "moe_cache_cpu_share",
                ext_q,
                &[i18n::t(Key::EnableMoeCacheCpuShare, lang), i18n::t(Key::LabelMoeCacheCpuShare, lang), "--moe-cache-cpu-share"],
                &mut settings.enable_moe_cache_cpu_share,
                &mut settings.moe_cache_cpu_share,
                Key::EnableMoeCacheCpuShare,
                Key::LabelMoeCacheCpuShare,
                Some(Key::HelpMoeCacheCpuShare),
                None,
                None,
                0.0..=1.0,
                0.01,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "ctx_checkpoints",
                ext_q,
                &[i18n::t(Key::EnableCtxCheckpoints, lang), i18n::t(Key::LabelCtxCheckpoints, lang), "--ctx-checkpoints"],
                &mut settings.enable_ctx_checkpoints,
                &mut settings.ctx_checkpoints,
                Key::EnableCtxCheckpoints,
                Key::LabelCtxCheckpoints,
                Some(Key::HelpCtxCheckpoints),
                None,
                None,
                1..=256,
                1.0,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "checkpoint_min_step",
                ext_q,
                &[i18n::t(Key::EnableCheckpointMinStep, lang), i18n::t(Key::LabelCheckpointMinStep, lang), "--checkpoint-min-step"],
                &mut settings.enable_checkpoint_min_step,
                &mut settings.checkpoint_min_step,
                Key::EnableCheckpointMinStep,
                Key::LabelCheckpointMinStep,
                Some(Key::HelpCheckpointMinStep),
                None,
                None,
                0..=8192,
                64.0,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_kvmem(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionKvmem, lang),
        pal,
        card_w,
        |ui| {
            plain_toggle(
                ui,
                "kvmem_enabled",
                ext_q,
                &[i18n::t(Key::LabelKvmemEnabled, lang), "--kvmem"],
                &mut settings.kvmem_enabled,
                Key::LabelKvmemEnabled,
                Some(Key::HelpKvmemEnabled),
                None,
                pal,
                lang,
            );
            plain_toggle(
                ui,
                "kvmem_trace",
                ext_q,
                &[i18n::t(Key::LabelKvmemTrace, lang), "--kvmem-trace"],
                &mut settings.kvmem_trace,
                Key::LabelKvmemTrace,
                Some(Key::HelpKvmemTrace),
                None,
                pal,
                lang,
            );
            if !settings.kvmem_enabled {
                return;
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(10.0);

            plain_drag_num(
                ui,
                "kvmem_budget",
                ext_q,
                &[i18n::t(Key::LabelKvmemBudget, lang), "--kvmem-budget"],
                &mut settings.kvmem_budget,
                Key::LabelKvmemBudget,
                Some(Key::HelpKvmemBudget),
                None,
                0..=1048576,
                256.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_block_tokens",
                ext_q,
                &[i18n::t(Key::LabelKvmemBlockTokens, lang), "--kvmem-block-tokens"],
                &mut settings.kvmem_block_tokens,
                Key::LabelKvmemBlockTokens,
                Some(Key::HelpKvmemBlockTokens),
                None,
                16..=8192,
                16.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_sink_tokens",
                ext_q,
                &[i18n::t(Key::LabelKvmemSinkTokens, lang), "--kvmem-sink-tokens"],
                &mut settings.kvmem_sink_tokens,
                Key::LabelKvmemSinkTokens,
                Some(Key::HelpKvmemSinkTokens),
                None,
                0..=1048576,
                128.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_gen_reserve",
                ext_q,
                &[i18n::t(Key::LabelKvmemGenReserve, lang), "--kvmem-gen-reserve"],
                &mut settings.kvmem_gen_reserve,
                Key::LabelKvmemGenReserve,
                Some(Key::HelpKvmemGenReserve),
                None,
                0..=65536,
                16.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_gpu_ratio",
                ext_q,
                &[i18n::t(Key::LabelKvmemGpuRatio, lang), "--kvmem-gpu-ratio"],
                &mut settings.kvmem_gpu_ratio,
                Key::LabelKvmemGpuRatio,
                Some(Key::HelpKvmemGpuRatio),
                None,
                0.0..=1.0,
                0.01,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_cpu_gb",
                ext_q,
                &[i18n::t(Key::LabelKvmemCpuGb, lang), "--kvmem-cpu-gb"],
                &mut settings.kvmem_cpu_gb,
                Key::LabelKvmemCpuGb,
                Some(Key::HelpKvmemCpuGb),
                None,
                0.0..=1024.0,
                1.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_recent_tokens",
                ext_q,
                &[i18n::t(Key::LabelKvmemRecentTokens, lang), "--kvmem-recent-tokens"],
                &mut settings.kvmem_recent_tokens,
                Key::LabelKvmemRecentTokens,
                Some(Key::HelpKvmemRecentTokens),
                None,
                0..=1048576,
                128.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_query_last",
                ext_q,
                &[i18n::t(Key::LabelKvmemQueryLast, lang), "--kvmem-query-last"],
                &mut settings.kvmem_query_last,
                Key::LabelKvmemQueryLast,
                Some(Key::HelpKvmemQueryLast),
                None,
                0..=4096,
                8.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "kvmem_query_max_tokens",
                ext_q,
                &[i18n::t(Key::LabelKvmemQueryMaxTokens, lang), "--kvmem-query-max-tokens"],
                &mut settings.kvmem_query_max_tokens,
                Key::LabelKvmemQueryMaxTokens,
                Some(Key::HelpKvmemQueryMaxTokens),
                None,
                0..=65536,
                16.0,
                pal,
                lang,
            );

            for (salt, cur, lk, hk, flag, vals) in [
                (
                    "kvmem_method",
                    &mut settings.kvmem_method,
                    Key::LabelKvmemMethod,
                    Key::HelpKvmemMethod,
                    "--kvmem-method",
                    &["retrieval", "recency"][..],
                ),
                (
                    "kvmem_query_replay",
                    &mut settings.kvmem_query_replay,
                    Key::LabelKvmemQueryReplay,
                    Key::HelpKvmemQueryReplay,
                    "--kvmem-query-replay",
                    &["auto", "legacy"][..],
                ),
                (
                    "kvmem_query_policy",
                    &mut settings.kvmem_query_policy,
                    Key::LabelKvmemQueryPolicy,
                    Key::HelpKvmemQueryPolicy,
                    "--kvmem-query-policy",
                    &["user", "legacy"][..],
                ),
                (
                    "kvmem_mtp_state",
                    &mut settings.kvmem_mtp_state,
                    Key::LabelKvmemMtpState,
                    Key::HelpKvmemMtpState,
                    "--kvmem-mtp-state",
                    &["auto", "replay", "snapshots"][..],
                ),
            ] {
                searchable(ui, &[i18n::t(lk, lang), flag], ext_q, pal, |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(lk, lang),
                        Some(i18n::t(hk, lang)),
                        pal,
                    );
                    ui.add_space(4.0);
                    let chips: Vec<(&str, bool)> = vals.iter().map(|&v| (v, *cur == v)).collect();
                    if let Some(idx) =
                        widgets::figma_chip_group(ui, ui.id().with(salt), &chips, pal)
                    {
                        *cur = vals[idx].to_string();
                    }
                });
                ui.add_space(8.0);
            }

            plain_drag_num(
                ui,
                "kvmem_nvme_gb",
                ext_q,
                &[i18n::t(Key::LabelKvmemNvmeGb, lang), "--kvmem-nvme-gb"],
                &mut settings.kvmem_nvme_gb,
                Key::LabelKvmemNvmeGb,
                Some(Key::HelpKvmemNvmeGb),
                None,
                0.0..=4096.0,
                1.0,
                pal,
                lang,
            );
            searchable(
                ui,
                &[i18n::t(Key::LabelKvmemNvmeDir, lang), "--kvmem-nvme-dir"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::LabelKvmemNvmeDir, lang),
                        Some(i18n::t(Key::HelpKvmemNvmeDir, lang)),
                        pal,
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        widgets::figma_input_box(
                            ui,
                            ui.id().with("kvmem_nvme_dir_in"),
                            &mut settings.kvmem_nvme_dir,
                            (inner_w - 110.0).max(160.0),
                            "",
                            pal,
                        );
                        if widgets::figma_auto_pill(
                            ui,
                            ui.id().with("kvmem_nvme_dir_browse"),
                            i18n::t(Key::BtnBrowse, lang),
                            false,
                            true,
                            pal,
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                settings.kvmem_nvme_dir = path.to_string_lossy().to_string();
                            }
                        }
                    });
                },
            );
            ui.add_space(8.0);

            plain_toggle(
                ui,
                "kvmem_harvest_v",
                ext_q,
                &[i18n::t(Key::LabelKvmemHarvestV, lang), "--kvmem-harvest-v"],
                &mut settings.kvmem_harvest_v,
                Key::LabelKvmemHarvestV,
                Some(Key::HelpKvmemHarvestV),
                None,
                pal,
                lang,
            );

            ui.add_enabled_ui(settings.kvmem_nvme_gb > 0.0, |ui| {
                plain_toggle(
                    ui,
                    "kvmem_raw_k_nvme",
                    ext_q,
                    &[i18n::t(Key::LabelKvmemRawKNvme, lang), "--kvmem-raw-k-nvme"],
                    &mut settings.kvmem_raw_k_nvme,
                    Key::LabelKvmemRawKNvme,
                    Some(Key::HelpKvmemRawKNvme),
                    None,
                    pal,
                    lang,
                );
            });
        },
    );
    r.min.y
}

fn card_spec_decoding(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionSpecDecoding, lang),
        pal,
        card_w,
        |ui| {
            searchable(
                ui,
                &[i18n::t(Key::SpecTypeLabel, lang), "--spec-type"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::SpecTypeLabel, lang),
                        Some(i18n::t(Key::HelpSpecType, lang)),
                        pal,
                    );
                    ui.add_space(6.0);
                    let spec_options = [
                        ("none", i18n::t(Key::SpecTypeNone, lang)),
                        ("draft-simple", i18n::t(Key::SpecTypeDraftSimple, lang)),
                        ("draft-eagle3", i18n::t(Key::SpecTypeDraftEagle3, lang)),
                        ("draft-mtp", i18n::t(Key::SpecTypeDraftMtp, lang)),
                        ("draft-dflash", i18n::t(Key::SpecTypeDraftDflash, lang)),
                        ("draft-dspark", i18n::t(Key::SpecTypeDraftDspark, lang)),
                        ("draft-dflash2", i18n::t(Key::SpecTypeDraftDflash2, lang)),
                        ("draft-lilicorr", i18n::t(Key::SpecTypeDraftLilicorr, lang)),
                        ("ngram-simple", i18n::t(Key::SpecTypeNgramSimple, lang)),
                        ("ngram-map-k", i18n::t(Key::SpecTypeNgramMapK, lang)),
                        ("ngram-map-k4v", i18n::t(Key::SpecTypeNgramMapK4V, lang)),
                        ("ngram-mod", i18n::t(Key::SpecTypeNgramMod, lang)),
                        ("ngram-cache", i18n::t(Key::SpecTypeNgramCache, lang)),
                    ];
                    let chips: Vec<(&str, bool)> = spec_options
                        .iter()
                        .map(|&(val, lbl)| {
                            let sel = if val == "none" {
                                settings.spec_type == "none"
                            } else {
                                settings.spec_type.split(',').any(|s| s == val)
                            };
                            (lbl, sel)
                        })
                        .collect();
                    if let Some(idx) =
                        widgets::figma_chip_group(ui, ui.id().with("spec_type_chips"), &chips, pal)
                    {
                        let value = spec_options[idx].0;
                        let mut parts: Vec<String> = settings
                            .spec_type
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty() && s != "none")
                            .collect();
                        if value == "none" {
                            parts.clear();
                        } else if parts.iter().any(|s| s == value) {
                            parts.retain(|s| s != value);
                        } else if value.starts_with("draft-") {
                            parts.retain(|s| !s.starts_with("draft-"));
                            parts.push(value.to_string());
                        } else {
                            parts.push(value.to_string());
                        }
                        settings.spec_type = if parts.is_empty() {
                            "none".to_string()
                        } else {
                            parts.join(",")
                        };
                    }
                },
            );
            ui.add_space(10.0);

            let is_draft = settings
                .spec_type
                .split(',')
                .any(|s| s.starts_with("draft-"));
            if is_draft {
                enable_drag_num(
                    ui,
                    "spec_draft_n_max",
                    ext_q,
                    &[i18n::t(Key::EnableSpecDraftNMax, lang), "--spec-draft-n-max"],
                    &mut settings.enable_spec_draft_n_max,
                    &mut settings.spec_draft_n_max,
                    Key::EnableSpecDraftNMax,
                    Key::SpecDraftNMaxLabel,
                    Some(Key::HelpSpecDraftNMax),
                    None,
                    None,
                    0..=64,
                    1.0,
                    pal,
                    lang,
                );
                enable_drag_num(
                    ui,
                    "spec_draft_n_min",
                    ext_q,
                    &[i18n::t(Key::EnableSpecDraftNMin, lang), "--spec-draft-n-min"],
                    &mut settings.enable_spec_draft_n_min,
                    &mut settings.spec_draft_n_min,
                    Key::EnableSpecDraftNMin,
                    Key::SpecDraftNMinLabel,
                    Some(Key::HelpSpecDraftNMin),
                    None,
                    None,
                    0..=32,
                    1.0,
                    pal,
                    lang,
                );
                enable_slider_row(
                    ui,
                    "spec_draft_p_min",
                    ext_q,
                    &[i18n::t(Key::EnableSpecDraftPMin, lang), "--spec-draft-p-min"],
                    &mut settings.enable_spec_draft_p_min,
                    &mut settings.spec_draft_p_min,
                    Key::EnableSpecDraftPMin,
                    Key::SpecDraftPMinLabel,
                    Some(Key::HelpSpecDraftPMin),
                    0.0..=1.0,
                    0.01,
                    pal,
                    lang,
                );
                enable_slider_row(
                    ui,
                    "spec_draft_p_split",
                    ext_q,
                    &[i18n::t(Key::EnableSpecDraftPSplit, lang), "--spec-draft-p-split"],
                    &mut settings.enable_spec_draft_p_split,
                    &mut settings.spec_draft_p_split,
                    Key::EnableSpecDraftPSplit,
                    Key::SpecDraftPSplitLabel,
                    Some(Key::HelpSpecDraftPSplit),
                    0.0..=1.0,
                    0.01,
                    pal,
                    lang,
                );
                enable_drag_num(
                    ui,
                    "spec_draft_n_ubatch",
                    ext_q,
                    &[i18n::t(Key::EnableSpecDraftNUbatch, lang), "--spec-draft-n-ubatch"],
                    &mut settings.enable_spec_draft_n_ubatch,
                    &mut settings.spec_draft_n_ubatch,
                    Key::EnableSpecDraftNUbatch,
                    Key::SpecDraftNUbatchLabel,
                    Some(Key::HelpSpecDraftNUbatch),
                    None,
                    None,
                    0..=64,
                    1.0,
                    pal,
                    lang,
                );
                enable_chips_str(
                    ui,
                    "spec_draft_sampling",
                    ext_q,
                    &[i18n::t(Key::EnableSpecDraftSampling, lang), "--spec-draft-sampling"],
                    &mut settings.enable_spec_draft_sampling,
                    &mut settings.spec_draft_sampling,
                    Key::EnableSpecDraftSampling,
                    Key::SpecDraftSamplingLabel,
                    Some(Key::HelpSpecDraftSampling),
                    None,
                    &[("greedy", "greedy"), ("probabilistic", "probabilistic")],
                    pal,
                    lang,
                );

                if settings.llama_cpp_type_effective().is_kvmem() {
                    searchable(
                        ui,
                        &[i18n::t(Key::LabelSpecKvDtype, lang), "--spec-kv-dtype"],
                        ext_q,
                        pal,
                        |ui| {
                            widgets::figma_field_header(
                                ui,
                                i18n::t(Key::LabelSpecKvDtype, lang),
                                Some(i18n::t(Key::HelpSpecKvDtype, lang)),
                                pal,
                            );
                            ui.add_space(4.0);
                            let opts: Vec<(&str, bool)> = ["f16", "f32", "q8_0", "q5_0", "q4_0"]
                                .into_iter()
                                .map(|t| (t, settings.spec_kv_dtype == t))
                                .collect();
                            if let Some(idx) = widgets::figma_chip_group(
                                ui,
                                ui.id().with("spec_kv_dtype"),
                                &opts,
                                pal,
                            ) {
                                settings.spec_kv_dtype = opts[idx].0.to_string();
                            }
                        },
                    );
                    ui.add_space(8.0);
                } else {
                    let draft_kv_types = [
                        ("f32", "f32"),
                        ("f16", "f16"),
                        ("bf16", "bf16"),
                        ("f8_e4m3", "f8_e4m3"),
                        ("q8_0", "q8_0"),
                        ("q4_0", "q4_0"),
                        ("q4_1", "q4_1"),
                        ("iq4_nl", "iq4_nl"),
                        ("q5_0", "q5_0"),
                        ("q5_1", "q5_1"),
                    ];
                    enable_chips_str(
                        ui,
                        "spec_draft_type_k",
                        ext_q,
                        &[i18n::t(Key::LabelSpecDraftTypeK, lang), "--spec-draft-type-k"],
                        &mut settings.enable_spec_draft_type_k,
                        &mut settings.spec_draft_type_k,
                        Key::LabelSpecDraftTypeK,
                        Key::LabelSpecDraftTypeK,
                        Some(Key::HelpSpecDraftTypeK),
                        None,
                        &draft_kv_types,
                        pal,
                        lang,
                    );
                    enable_chips_str(
                        ui,
                        "spec_draft_type_v",
                        ext_q,
                        &[i18n::t(Key::LabelSpecDraftTypeV, lang), "--spec-draft-type-v"],
                        &mut settings.enable_spec_draft_type_v,
                        &mut settings.spec_draft_type_v,
                        Key::LabelSpecDraftTypeV,
                        Key::LabelSpecDraftTypeV,
                        Some(Key::HelpSpecDraftTypeV),
                        None,
                        &draft_kv_types,
                        pal,
                        lang,
                    );
                }
            }

            // ngram-* 类型参数
            for (ngram_ty, (k_n, k_m, k_h), (v_n, v_m, v_h)) in [
                (
                    "ngram-simple",
                    (
                        Key::SpecNgramSimpleSizeNLabel,
                        Key::SpecNgramSimpleSizeMLabel,
                        Key::SpecNgramSimpleMinHitsLabel,
                    ),
                    (
                        &mut settings.spec_ngram_simple_size_n,
                        &mut settings.spec_ngram_simple_size_m,
                        &mut settings.spec_ngram_simple_min_hits,
                    ),
                ),
                (
                    "ngram-map-k",
                    (
                        Key::SpecNgramMapKSizeNLabel,
                        Key::SpecNgramMapKSizeMLabel,
                        Key::SpecNgramMapKMinHitsLabel,
                    ),
                    (
                        &mut settings.spec_ngram_map_k_size_n,
                        &mut settings.spec_ngram_map_k_size_m,
                        &mut settings.spec_ngram_map_k_min_hits,
                    ),
                ),
                (
                    "ngram-map-k4v",
                    (
                        Key::SpecNgramMapK4VSizeNLabel,
                        Key::SpecNgramMapK4VSizeMLabel,
                        Key::SpecNgramMapK4VMinHitsLabel,
                    ),
                    (
                        &mut settings.spec_ngram_map_k4v_size_n,
                        &mut settings.spec_ngram_map_k4v_size_m,
                        &mut settings.spec_ngram_map_k4v_min_hits,
                    ),
                ),
            ] {
                if settings.spec_type.split(',').any(|s| s.trim() == ngram_ty) {
                    plain_drag_num(
                        ui,
                        &format!("{ngram_ty}_n"),
                        ext_q,
                        &[i18n::t(k_n, lang)],
                        v_n,
                        k_n,
                        Some(Key::HelpSpecNgramSizeN),
                        None,
                        1..=256,
                        1.0,
                        pal,
                        lang,
                    );
                    plain_drag_num(
                        ui,
                        &format!("{ngram_ty}_m"),
                        ext_q,
                        &[i18n::t(k_m, lang)],
                        v_m,
                        k_m,
                        Some(Key::HelpSpecNgramSizeM),
                        None,
                        1..=256,
                        1.0,
                        pal,
                        lang,
                    );
                    plain_drag_num(
                        ui,
                        &format!("{ngram_ty}_h"),
                        ext_q,
                        &[i18n::t(k_h, lang)],
                        v_h,
                        k_h,
                        Some(Key::HelpSpecNgramMinHits),
                        None,
                        1..=128,
                        1.0,
                        pal,
                        lang,
                    );
                }
            }

            if settings.spec_type.split(',').any(|s| s == "ngram-mod") {
                plain_drag_num(
                    ui,
                    "ngram_mod_n_min",
                    ext_q,
                    &[i18n::t(Key::SpecNgramModNMinLabel, lang)],
                    &mut settings.spec_ngram_mod_n_min,
                    Key::SpecNgramModNMinLabel,
                    Some(Key::HelpSpecNgramModNMin),
                    None,
                    1..=256,
                    1.0,
                    pal,
                    lang,
                );
                plain_drag_num(
                    ui,
                    "ngram_mod_n_max",
                    ext_q,
                    &[i18n::t(Key::SpecNgramModNMaxLabel, lang)],
                    &mut settings.spec_ngram_mod_n_max,
                    Key::SpecNgramModNMaxLabel,
                    Some(Key::HelpSpecNgramModNMax),
                    None,
                    1..=256,
                    1.0,
                    pal,
                    lang,
                );
                plain_drag_num(
                    ui,
                    "ngram_mod_n_match",
                    ext_q,
                    &[i18n::t(Key::SpecNgramModNMatchLabel, lang)],
                    &mut settings.spec_ngram_mod_n_match,
                    Key::SpecNgramModNMatchLabel,
                    Some(Key::HelpSpecNgramModNMatch),
                    None,
                    1..=128,
                    1.0,
                    pal,
                    lang,
                );
            }
        },
    );
    r.min.y
}

fn card_multimodal(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::Multimodal, lang),
        pal,
        card_w,
        |ui| {
            enable_chips_str(
                ui,
                "mmproj_auto",
                ext_q,
                &[i18n::t(Key::EnableMmprojAuto, lang), i18n::t(Key::LabelMmprojAuto, lang), "--mmproj-auto"],
                &mut settings.enable_mmproj_auto,
                &mut settings.mmproj_auto,
                Key::EnableMmprojAuto,
                Key::LabelMmprojAuto,
                Some(Key::HelpMmprojAuto),
                None,
                &[
                    ("auto", i18n::t(Key::MmprojAuto, lang)),
                    ("no-mmproj", i18n::t(Key::MmprojOff, lang)),
                    ("no-mmproj-auto", i18n::t(Key::MmprojNoAuto, lang)),
                ],
                pal,
                lang,
            );

            // --mmproj-offload
            searchable(
                ui,
                &[i18n::t(Key::EnableMmprojOffload, lang), i18n::t(Key::LabelMmprojOffload, lang)],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_mmproj_offload"),
                        &mut settings.enable_mmproj_offload,
                        i18n::t(Key::EnableMmprojOffload, lang),
                        Some(i18n::t(Key::HelpMmprojOffload, lang)),
                        pal,
                    );
                    if settings.enable_mmproj_offload {
                        ui.add_space(6.0);
                        ui.indent("mmproj_offload_ind", |ui| {
                            let opts = [
                                (i18n::t(Key::MmprojOffloadOn, lang), settings.mmproj_offload),
                                (i18n::t(Key::MmprojOffloadOff, lang), !settings.mmproj_offload),
                            ];
                            if let Some(idx) = widgets::figma_chip_group(
                                ui,
                                ui.id().with("mmproj_offload_chips"),
                                &opts,
                                pal,
                            ) {
                                settings.mmproj_offload = idx == 0;
                            }
                        });
                    }
                },
            );
            ui.add_space(8.0);

            plain_text_row(
                ui,
                "mmproj_device",
                ext_q,
                &[i18n::t(Key::LabelMmprojDevice, lang), "--mmproj-device"],
                &mut settings.mmproj_device,
                Key::LabelMmprojDevice,
                Some(Key::HelpMmprojDevice),
                None,
                inner_w,
                pal,
                lang,
            );
            render_device_probe(
                ui,
                "mmproj_dev_probe",
                &settings.server_path,
                &settings.rpc_endpoints,
                &mut settings.mmproj_device,
                &mut settings.show_mmproj_device_list,
                &mut settings.mmproj_device_list_output,
                Key::BtnAddToMmprojDevice,
                pal,
                lang,
            );
            ui.add_space(10.0);

            plain_drag_num(
                ui,
                "image_min_tokens",
                ext_q,
                &[i18n::t(Key::LabelImageMinTokens, lang), "--image-min-tokens"],
                &mut settings.image_min_tokens,
                Key::LabelImageMinTokens,
                Some(Key::HelpImageTokens),
                None,
                0..=32768,
                1.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "image_max_tokens",
                ext_q,
                &[i18n::t(Key::LabelImageMaxTokens, lang), "--image-max-tokens"],
                &mut settings.image_max_tokens,
                Key::LabelImageMaxTokens,
                Some(Key::HelpImageTokens),
                None,
                0..=32768,
                1.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "mtmd_batch_max_tokens",
                ext_q,
                &[i18n::t(Key::LabelMtmdBatchMaxTokens, lang)],
                &mut settings.mtmd_batch_max_tokens,
                Key::LabelMtmdBatchMaxTokens,
                Some(Key::HelpMtmdBatch),
                None,
                1..=32768,
                1.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "video_fps",
                ext_q,
                &[i18n::t(Key::LabelVideoFps, lang), "--video-fps"],
                &mut settings.video_fps,
                Key::LabelVideoFps,
                Some(Key::HelpVideoFps),
                None,
                0.1..=60.0,
                0.1,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "video_timestamp_interval",
                ext_q,
                &[i18n::t(Key::LabelVideoTimestampInterval, lang)],
                &mut settings.video_timestamp_interval,
                Key::LabelVideoTimestampInterval,
                Some(Key::HelpVideoTimestamp),
                None,
                0..=60000,
                100.0,
                pal,
                lang,
            );

            searchable(
                ui,
                &[i18n::t(Key::LabelVideoFfmpegDir, lang)],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::LabelVideoFfmpegDir, lang),
                        Some(i18n::t(Key::HelpVideoFfmpegDir, lang)),
                        pal,
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        widgets::figma_input_box(
                            ui,
                            ui.id().with("video_ffmpeg_dir"),
                            &mut settings.video_ffmpeg_dir,
                            (inner_w - 110.0).max(160.0),
                            "",
                            pal,
                        );
                        if widgets::figma_auto_pill(
                            ui,
                            ui.id().with("video_ffmpeg_browse"),
                            i18n::t(Key::BtnBrowse, lang),
                            false,
                            true,
                            pal,
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                settings.video_ffmpeg_dir = path.to_string_lossy().to_string();
                            }
                        }
                    });
                },
            );
        },
    );
    r.min.y
}

fn card_threads(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionThreads, lang),
        pal,
        card_w,
        |ui| {
            plain_drag_num(
                ui,
                "threads",
                ext_q,
                &[i18n::t(Key::LabelThreads, lang), "--threads"],
                &mut settings.threads,
                Key::LabelThreads,
                Some(Key::HelpThreads),
                Some(Key::HintThreadsDefault),
                -1..=256,
                1.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "threads_batch",
                ext_q,
                &[i18n::t(Key::LabelThreadsBatch, lang), "--threads-batch"],
                &mut settings.threads_batch,
                Key::LabelThreadsBatch,
                Some(Key::HelpThreadsBatch),
                Some(Key::HintThreadsBatchDefault),
                -1..=256,
                1.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "n_predict",
                ext_q,
                &[i18n::t(Key::LabelNPredict, lang), "--predict"],
                &mut settings.n_predict,
                Key::LabelNPredict,
                Some(Key::HelpNPredict),
                Some(Key::HintNPredictLimit),
                -1..=65536,
                128.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "keep",
                ext_q,
                &[i18n::t(Key::LabelKeep, lang), "--keep"],
                &mut settings.keep,
                Key::LabelKeep,
                Some(Key::HelpKeep),
                Some(Key::HintKeepNone),
                0..=8192,
                16.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "seed",
                ext_q,
                &[i18n::t(Key::LabelSeed, lang), "--seed"],
                &mut settings.seed,
                Key::LabelSeed,
                Some(Key::HelpSeed),
                Some(Key::HintSeedRandom),
                -1..=i32::MAX as i64,
                1.0,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_sampling(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionSampling, lang),
        pal,
        card_w,
        |ui| {
            searchable(
                ui,
                &[i18n::t(Key::AdvFrequencyPenalty, lang), "--frequency-penalty"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::AdvFrequencyPenalty, lang),
                        Some(i18n::t(Key::AdvFrequencyPenaltyHint, lang)),
                        pal,
                    );
                    ui.add_space(4.0);
                    figma_slider_f32(
                        ui,
                        ui.id().with("freq_penalty"),
                        &mut settings.frequency_penalty,
                        -2.0..=2.0,
                        0.01,
                        240.0,
                        pal,
                    );
                },
            );
            ui.add_space(8.0);

            plain_drag_num(
                ui,
                "repeat_last_n",
                ext_q,
                &[i18n::t(Key::AdvRepeatLastN, lang), "--repeat-last-n"],
                &mut settings.repeat_last_n,
                Key::AdvRepeatLastN,
                Some(Key::AdvRepeatLastNHint),
                None,
                -1..=65536,
                16.0,
                pal,
                lang,
            );

            searchable(
                ui,
                &[i18n::t(Key::AdvDryMultiplier, lang), "--dry-multiplier"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_field_header(
                        ui,
                        i18n::t(Key::AdvDryMultiplier, lang),
                        Some(i18n::t(Key::AdvDryHint, lang)),
                        pal,
                    );
                    ui.add_space(4.0);
                    figma_slider_f32(
                        ui,
                        ui.id().with("dry_mult"),
                        &mut settings.dry_multiplier,
                        0.0..=5.0,
                        0.05,
                        240.0,
                        pal,
                    );
                    if settings.dry_multiplier > 0.0 {
                        ui.add_space(6.0);
                        ui.indent("dry_ind", |ui| {
                            plain_drag_num(
                                ui,
                                "dry_base",
                                ext_q,
                                &["--dry-base"],
                                &mut settings.dry_base,
                                Key::AdvDryBase,
                                Some(Key::AdvDryBaseHint),
                                None,
                                0.0..=10.0,
                                0.05,
                                pal,
                                lang,
                            );
                            plain_drag_num(
                                ui,
                                "dry_allowed_len",
                                ext_q,
                                &["--dry-allowed-length"],
                                &mut settings.dry_allowed_length,
                                Key::AdvDryAllowedLength,
                                Some(Key::AdvDryAllowedLengthHint),
                                None,
                                0..=64,
                                1.0,
                                pal,
                                lang,
                            );
                            plain_drag_num(
                                ui,
                                "dry_penalty_last_n",
                                ext_q,
                                &["--dry-penalty-last-n"],
                                &mut settings.dry_penalty_last_n,
                                Key::AdvDryPenaltyLastN,
                                Some(Key::AdvDryPenaltyLastNHint),
                                None,
                                0..=65536,
                                16.0,
                                pal,
                                lang,
                            );
                            plain_text_row(
                                ui,
                                "dry_seq_breaker",
                                ext_q,
                                &["--dry-sequence-breaker"],
                                &mut settings.dry_sequence_breaker,
                                Key::AdvDrySequenceBreaker,
                                Some(Key::AdvDrySequenceBreakerHint),
                                None,
                                (inner_w - 40.0).max(200.0),
                                pal,
                                lang,
                            );
                        });
                    }
                },
            );
            ui.add_space(8.0);

            plain_text_row(
                ui,
                "logit_bias",
                ext_q,
                &[i18n::t(Key::AdvLogitBias, lang), "--logit-bias"],
                &mut settings.logit_bias,
                Key::AdvLogitBias,
                Some(Key::AdvLogitBiasHint),
                None,
                inner_w,
                pal,
                lang,
            );

            enable_slider_row(
                ui,
                "temperature",
                ext_q,
                &[i18n::t(Key::EnableTemperature, lang), i18n::t(Key::LabelTemperature, lang), "--temp"],
                &mut settings.enable_temperature,
                &mut settings.temperature,
                Key::EnableTemperature,
                Key::LabelTemperature,
                Some(Key::HelpTemperature),
                0.0..=2.0,
                0.01,
                pal,
                lang,
            );
            enable_slider_row(
                ui,
                "top_p",
                ext_q,
                &[i18n::t(Key::EnableTopP, lang), i18n::t(Key::LabelTopP, lang), "--top-p"],
                &mut settings.enable_top_p,
                &mut settings.top_p,
                Key::EnableTopP,
                Key::LabelTopP,
                Some(Key::HelpTopP),
                0.0..=1.0,
                0.01,
                pal,
                lang,
            );
            enable_drag_num(
                ui,
                "top_k",
                ext_q,
                &[i18n::t(Key::EnableTopK, lang), i18n::t(Key::LabelTopK, lang), "--top-k"],
                &mut settings.enable_top_k,
                &mut settings.top_k,
                Key::EnableTopK,
                Key::LabelTopK,
                Some(Key::HelpTopK),
                None,
                None,
                0..=1000,
                1.0,
                pal,
                lang,
            );
            enable_slider_row(
                ui,
                "repeat_penalty",
                ext_q,
                &[i18n::t(Key::EnableRepeatPenalty, lang), "--repeat-penalty"],
                &mut settings.enable_repeat_penalty,
                &mut settings.repeat_penalty,
                Key::EnableRepeatPenalty,
                Key::LabelRepeatPenalty,
                Some(Key::HelpRepeatPenalty),
                0.0..=2.0,
                0.01,
                pal,
                lang,
            );
            enable_slider_row(
                ui,
                "presence_penalty",
                ext_q,
                &[i18n::t(Key::EnablePresencePenalty, lang), "--presence-penalty"],
                &mut settings.enable_presence_penalty,
                &mut settings.presence_penalty,
                Key::EnablePresencePenalty,
                Key::LabelPresencePenalty,
                Some(Key::HelpPresencePenalty),
                -2.0..=2.0,
                0.01,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_samplers(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionSamplers, lang),
        pal,
        card_w,
        |ui| {
            enable_slider_row(
                ui,
                "min_p",
                ext_q,
                &[i18n::t(Key::CheckboxMinP, lang), "--min-p"],
                &mut settings.enable_min_p,
                &mut settings.min_p,
                Key::CheckboxMinP,
                Key::LabelMinP,
                Some(Key::HelpMinP),
                0.0..=1.0,
                0.01,
                pal,
                lang,
            );
            enable_slider_row(
                ui,
                "top_n_sigma",
                ext_q,
                &[i18n::t(Key::CheckboxTopNSigma, lang), "--top-n-sigma"],
                &mut settings.enable_top_n_sigma,
                &mut settings.top_n_sigma,
                Key::CheckboxTopNSigma,
                Key::LabelTopNSigma,
                Some(Key::HelpTopNSigma),
                -1.0..=1.0,
                0.01,
                pal,
                lang,
            );

            // XTC
            searchable(
                ui,
                &[i18n::t(Key::CheckboxXtc, lang), "--xtc-probability", "--xtc-threshold"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_xtc"),
                        &mut settings.enable_xtc,
                        i18n::t(Key::CheckboxXtc, lang),
                        Some(i18n::t(Key::HelpXtc, lang)),
                        pal,
                    );
                    if settings.enable_xtc {
                        ui.add_space(6.0);
                        ui.indent("xtc_ind", |ui| {
                            ui.label(
                                egui::RichText::new(i18n::t(Key::LabelXtcProbability, lang))
                                    .size(12.5)
                                    .color(pal.text_soft),
                            );
                            figma_slider_f32(
                                ui,
                                ui.id().with("xtc_prob"),
                                &mut settings.xtc_probability,
                                0.0..=1.0,
                                0.01,
                                220.0,
                                pal,
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(i18n::t(Key::LabelXtcThreshold, lang))
                                    .size(12.5)
                                    .color(pal.text_soft),
                            );
                            figma_slider_f32(
                                ui,
                                ui.id().with("xtc_thresh"),
                                &mut settings.xtc_threshold,
                                0.0..=1.0,
                                0.01,
                                220.0,
                                pal,
                            );
                        });
                    }
                },
            );
            ui.add_space(8.0);

            enable_slider_row(
                ui,
                "typical_p",
                ext_q,
                &[i18n::t(Key::CheckboxTypicalP, lang), "--typical"],
                &mut settings.enable_typical_p,
                &mut settings.typical_p,
                Key::CheckboxTypicalP,
                Key::LabelTypicalP,
                Some(Key::HelpTypicalP),
                0.0..=1.0,
                0.01,
                pal,
                lang,
            );

            // Mirostat
            searchable(
                ui,
                &[i18n::t(Key::CheckboxMirostat, lang), "--mirostat"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_mirostat"),
                        &mut settings.enable_mirostat,
                        i18n::t(Key::CheckboxMirostat, lang),
                        Some(i18n::t(Key::HelpMirostat, lang)),
                        pal,
                    );
                    if settings.enable_mirostat {
                        ui.add_space(6.0);
                        ui.indent("miro_ind", |ui| {
                            let m_opts = [
                                (0, i18n::t(Key::MirostatOff, lang)),
                                (1, i18n::t(Key::MirostatV1, lang)),
                                (2, i18n::t(Key::MirostatV2, lang)),
                            ];
                            let chips: Vec<(&str, bool)> = m_opts
                                .iter()
                                .map(|&(v, l)| (l, settings.mirostat == v))
                                .collect();
                            if let Some(idx) = widgets::figma_chip_group(
                                ui,
                                ui.id().with("miro_mode"),
                                &chips,
                                pal,
                            ) {
                                settings.mirostat = m_opts[idx].0;
                            }
                            ui.add_space(6.0);
                            plain_drag_num(
                                ui,
                                "mirostat_lr",
                                ext_q,
                                &["--mirostat-lr"],
                                &mut settings.mirostat_lr,
                                Key::LabelMirostatLr,
                                None,
                                None,
                                0.0..=1.0,
                                0.01,
                                pal,
                                lang,
                            );
                            plain_drag_num(
                                ui,
                                "mirostat_ent",
                                ext_q,
                                &["--mirostat-ent"],
                                &mut settings.mirostat_ent,
                                Key::LabelMirostatEnt,
                                None,
                                None,
                                0.0..=20.0,
                                0.1,
                                pal,
                                lang,
                            );
                        });
                    }
                },
            );
            ui.add_space(8.0);

            // Dynatemp
            searchable(
                ui,
                &[i18n::t(Key::CheckboxDynatemp, lang), "--dynatemp-range"],
                ext_q,
                pal,
                |ui| {
                    widgets::figma_toggle_row(
                        ui,
                        ui.id().with("en_dynatemp"),
                        &mut settings.enable_dynatemp,
                        i18n::t(Key::CheckboxDynatemp, lang),
                        Some(i18n::t(Key::HelpDynatemp, lang)),
                        pal,
                    );
                    if settings.enable_dynatemp {
                        ui.add_space(6.0);
                        ui.indent("dynatemp_ind", |ui| {
                            plain_drag_num(
                                ui,
                                "dynatemp_range",
                                ext_q,
                                &["--dynatemp-range"],
                                &mut settings.dynatemp_range,
                                Key::LabelDynatempRange,
                                None,
                                None,
                                0.0..=1.0,
                                0.05,
                                pal,
                                lang,
                            );
                            plain_drag_num(
                                ui,
                                "dynatemp_exp",
                                ext_q,
                                &["--dynatemp-exp"],
                                &mut settings.dynatemp_exp,
                                Key::LabelDynatempExp,
                                None,
                                None,
                                0.0..=2.0,
                                0.05,
                                pal,
                                lang,
                            );
                        });
                    }
                },
            );
            ui.add_space(8.0);

            plain_text_row(
                ui,
                "sampler_seq",
                ext_q,
                &[i18n::t(Key::LabelSamplerSeq, lang), "--sampler-seq"],
                &mut settings.sampler_seq,
                Key::LabelSamplerSeq,
                Some(Key::HelpSamplerSeq),
                None,
                inner_w,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_structured_output(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionStructuredOutput, lang),
        pal,
        card_w,
        |ui| {
            plain_text_row(
                ui,
                "json_schema",
                ext_q,
                &[i18n::t(Key::LabelJsonSchema, lang), "--json-schema"],
                &mut settings.json_schema,
                Key::LabelJsonSchema,
                Some(Key::HelpJsonSchema),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "grammar",
                ext_q,
                &[i18n::t(Key::LabelGrammar, lang), "--grammar"],
                &mut settings.grammar,
                Key::LabelGrammar,
                Some(Key::HelpGrammar),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "grammar_file",
                ext_q,
                &[i18n::t(Key::AdvGrammarFile, lang), "--grammar-file"],
                &mut settings.grammar_file,
                Key::AdvGrammarFile,
                Some(Key::AdvGrammarFileHint),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "json_schema_file",
                ext_q,
                &[i18n::t(Key::AdvJsonSchemaFile, lang), "--json-schema-file"],
                &mut settings.json_schema_file,
                Key::AdvJsonSchemaFile,
                Some(Key::AdvJsonSchemaFileHint),
                None,
                inner_w,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_long_context(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionAdvLongContext, lang),
        pal,
        card_w,
        |ui| {
            enable_chips_str(
                ui,
                "rope_scaling",
                ext_q,
                &[i18n::t(Key::EnableRopeScaling, lang), i18n::t(Key::AdvRopeScaling, lang), "--rope-scaling"],
                &mut settings.enable_rope_scaling,
                &mut settings.rope_scaling,
                Key::EnableRopeScaling,
                Key::AdvRopeScaling,
                Some(Key::HelpEnableRopeScaling),
                Some(Key::AdvRopeScalingHint),
                &[
                    ("none", i18n::t(Key::RopeScalingNone, lang)),
                    ("linear", i18n::t(Key::RopeScalingLinear, lang)),
                    ("yarn", i18n::t(Key::RopeScalingYarn, lang)),
                ],
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "rope_scale",
                ext_q,
                &[i18n::t(Key::AdvRopeScale, lang), "--rope-scale"],
                &mut settings.rope_scale,
                Key::AdvRopeScale,
                Some(Key::AdvRopeScaleHint),
                None,
                0.0..=1000.0,
                0.01,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "rope_freq_base",
                ext_q,
                &[i18n::t(Key::AdvRopeFreqBase, lang), "--rope-freq-base"],
                &mut settings.rope_freq_base,
                Key::AdvRopeFreqBase,
                Some(Key::AdvRopeFreqBaseHint),
                None,
                0.0..=1.0e9,
                1000.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "rope_freq_scale",
                ext_q,
                &[i18n::t(Key::AdvRopeFreqScale, lang), "--rope-freq-scale"],
                &mut settings.rope_freq_scale,
                Key::AdvRopeFreqScale,
                Some(Key::AdvRopeFreqScaleHint),
                None,
                0.0..=1000.0,
                0.01,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "yarn_orig_ctx",
                ext_q,
                &[i18n::t(Key::AdvYarnOrigCtx, lang), "--yarn-orig-ctx"],
                &mut settings.yarn_orig_ctx,
                Key::AdvYarnOrigCtx,
                Some(Key::AdvYarnOrigCtxHint),
                None,
                0..=10_000_000,
                1024.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "yarn_ext_factor",
                ext_q,
                &[i18n::t(Key::AdvYarnExtFactor, lang), "--yarn-ext-factor"],
                &mut settings.yarn_ext_factor,
                Key::AdvYarnExtFactor,
                Some(Key::AdvYarnExtFactorHint),
                None,
                -1.0..=100.0,
                0.01,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "yarn_attn_factor",
                ext_q,
                &[i18n::t(Key::AdvYarnAttnFactor, lang), "--yarn-attn-factor"],
                &mut settings.yarn_attn_factor,
                Key::AdvYarnAttnFactor,
                Some(Key::AdvYarnAttnFactorHint),
                None,
                -1.0..=100.0,
                0.01,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "yarn_beta_slow",
                ext_q,
                &[i18n::t(Key::AdvYarnBetaSlow, lang), "--yarn-beta-slow"],
                &mut settings.yarn_beta_slow,
                Key::AdvYarnBetaSlow,
                Some(Key::AdvYarnBetaSlowHint),
                None,
                -1.0..=1000.0,
                0.01,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "yarn_beta_fast",
                ext_q,
                &[i18n::t(Key::AdvYarnBetaFast, lang), "--yarn-beta-fast"],
                &mut settings.yarn_beta_fast,
                Key::AdvYarnBetaFast,
                Some(Key::AdvYarnBetaFastHint),
                None,
                -1.0..=1000.0,
                0.01,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_adapter(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionAdvAdapter, lang),
        pal,
        card_w,
        |ui| {
            plain_text_row(
                ui,
                "lora_path",
                ext_q,
                &[i18n::t(Key::AdvLoraPath, lang), "--lora"],
                &mut settings.lora_path,
                Key::AdvLoraPath,
                Some(Key::AdvLoraPathHint),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "lora_scaled",
                ext_q,
                &[i18n::t(Key::AdvLoraScaled, lang), "--lora-scaled"],
                &mut settings.lora_scaled,
                Key::AdvLoraScaled,
                Some(Key::AdvLoraScaledHint),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "control_vector",
                ext_q,
                &[i18n::t(Key::AdvControlVector, lang), "--control-vector"],
                &mut settings.control_vector,
                Key::AdvControlVector,
                Some(Key::AdvControlVectorHint),
                None,
                inner_w,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_runtime(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionAdvRuntime, lang),
        pal,
        card_w,
        |ui| {
            plain_text_row(
                ui,
                "slot_save_path",
                ext_q,
                &[i18n::t(Key::AdvSlotSavePath, lang), "--slot-save-path"],
                &mut settings.slot_save_path,
                Key::AdvSlotSavePath,
                Some(Key::AdvSlotSavePathHint),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "sleep_idle_seconds",
                ext_q,
                &[i18n::t(Key::AdvSleepIdle, lang), "--sleep-idle-seconds"],
                &mut settings.sleep_idle_seconds,
                Key::AdvSleepIdle,
                Some(Key::AdvSleepIdleHint),
                None,
                -1..=604800,
                30.0,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "threads_http",
                ext_q,
                &[i18n::t(Key::AdvThreadsHttp, lang), "--threads-http"],
                &mut settings.threads_http,
                Key::AdvThreadsHttp,
                Some(Key::AdvThreadsHttpHint),
                None,
                -1..=256,
                1.0,
                pal,
                lang,
            );
            plain_toggle(
                ui,
                "metrics_enabled",
                ext_q,
                &[i18n::t(Key::AdvMetrics, lang), "--metrics"],
                &mut settings.metrics_enabled,
                Key::AdvMetrics,
                Some(Key::AdvMetricsHint),
                None,
                pal,
                lang,
            );
            plain_toggle(
                ui,
                "log_jsonl",
                ext_q,
                &[i18n::t(Key::AdvLogJsonl, lang), "--log-jsonl"],
                &mut settings.log_jsonl,
                Key::AdvLogJsonl,
                Some(Key::AdvLogJsonlHint),
                None,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_loading(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
    inner_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionAdvLoading, lang),
        pal,
        card_w,
        |ui| {
            plain_toggle(
                ui,
                "check_tensors",
                ext_q,
                &[i18n::t(Key::AdvCheckTensors, lang), "--check-tensors"],
                &mut settings.check_tensors,
                Key::AdvCheckTensors,
                Some(Key::AdvCheckTensorsHint),
                None,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "shard",
                ext_q,
                &[i18n::t(Key::LabelShard, lang), "--shard"],
                &mut settings.shard,
                Key::LabelShard,
                Some(Key::HelpShard),
                None,
                inner_w,
                pal,
                lang,
            );
            enable_bool_sub(
                ui,
                "warmup",
                ext_q,
                &[i18n::t(Key::EnableWarmup, lang), i18n::t(Key::AdvWarmup, lang), "--no-warmup"],
                &mut settings.enable_warmup,
                &mut settings.warmup_enabled,
                Key::EnableWarmup,
                Key::AdvWarmup,
                Some(Key::AdvWarmupHint),
                None,
                pal,
                lang,
            );
            enable_bool_sub(
                ui,
                "cont_batching",
                ext_q,
                &[i18n::t(Key::EnableContBatching, lang), i18n::t(Key::AdvContBatching, lang), "--cont-batching"],
                &mut settings.enable_cont_batching,
                &mut settings.cont_batching,
                Key::EnableContBatching,
                Key::AdvContBatching,
                Some(Key::AdvContBatchingHint),
                None,
                pal,
                lang,
            );
            plain_text_row(
                ui,
                "override_kv",
                ext_q,
                &[i18n::t(Key::AdvOverrideKv, lang), "--override-kv"],
                &mut settings.override_kv,
                Key::AdvOverrideKv,
                Some(Key::AdvOverrideKvHint),
                None,
                inner_w,
                pal,
                lang,
            );
            plain_drag_num(
                ui,
                "prio",
                ext_q,
                &[i18n::t(Key::AdvPrio, lang), "--prio"],
                &mut settings.prio,
                Key::AdvPrio,
                Some(Key::AdvPrioHint),
                None,
                -1..=3,
                1.0,
                pal,
                lang,
            );
        },
    );
    r.min.y
}

fn card_embedding(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &Language,
    ext_q: &str,
    pal: &Palette,
    card_w: f32,
) -> f32 {
    let (r, _) = widgets::figma_card(
        ui,
        i18n::t(Key::SectionAdvEmbedding, lang),
        pal,
        card_w,
        |ui| {
            plain_toggle(
                ui,
                "embeddings_enabled",
                ext_q,
                &[i18n::t(Key::AdvEmbeddings, lang), "--embeddings"],
                &mut settings.embeddings_enabled,
                Key::AdvEmbeddings,
                Some(Key::AdvEmbeddingsHint),
                None,
                pal,
                lang,
            );
            enable_chips_str(
                ui,
                "pooling",
                ext_q,
                &[i18n::t(Key::EnablePooling, lang), i18n::t(Key::AdvPooling, lang), "--pooling"],
                &mut settings.enable_pooling,
                &mut settings.pooling,
                Key::EnablePooling,
                Key::AdvPooling,
                Some(Key::AdvPoolingHint),
                None,
                &[
                    ("none", i18n::t(Key::PoolingNone, lang)),
                    ("mean", i18n::t(Key::PoolingMean, lang)),
                    ("cls", i18n::t(Key::PoolingCls, lang)),
                    ("last", i18n::t(Key::PoolingLast, lang)),
                    ("rank", i18n::t(Key::PoolingRank, lang)),
                ],
                pal,
                lang,
            );
            plain_toggle(
                ui,
                "rerank_enabled",
                ext_q,
                &[i18n::t(Key::AdvRerank, lang), "--rerank"],
                &mut settings.rerank_enabled,
                Key::AdvRerank,
                Some(Key::AdvRerankHint),
                None,
                pal,
                lang,
            );
        },
    );
    r.min.y
}
