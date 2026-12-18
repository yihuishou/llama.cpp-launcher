#![allow(dead_code)]

use crate::icons::{paint_chevron, paint_play_triangle, ChevronDir};
use crate::motion::{anim_spring, lerp_color, scale_rect_about_center};
use crate::theme::Palette;
use egui::{
    Align, Color32, CornerRadius, FontId, Id, Layout, Painter, Pos2, Rect, Response, Sense, Stroke,
    Ui, Vec2,
};

#[inline]
fn hover_border_tint(pal: &Palette) -> Color32 {
    if pal.dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 165)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 140)
    }
}

/// Figma `37x18 r:9` 胶囊开关
pub fn figma_toggle(ui: &mut Ui, id: Id, on: &mut bool, pal: &Palette) -> bool {
    let desired = Vec2::new(37.0, 18.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
    }

    let t = anim_spring(ui.ctx(), id.with("t"), if *on { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let press_t = anim_spring(
        ui.ctx(),
        id.with("p"),
        if resp.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
    );

    let bg = lerp_color(pal.bg_input, pal.accent, t);
    let border_alpha = ((1.0 - t) * 92.0).round() as u8;
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), bg);
    if border_alpha > 2 {
        let base_rgb = if pal.dark { 255 } else { 0 };
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(base_rgb, base_rgb, base_rgb, border_alpha),
            ),
            egui::StrokeKind::Inside,
        );
    }

    let knob_w = 12.0 + press_t * 2.5;
    let knob_x = rect.left() + 3.0 + t * (rect.width() - 6.0 - knob_w);
    let knob_rect =
        Rect::from_min_size(Pos2::new(knob_x, rect.top() + 3.0), Vec2::new(knob_w, 12.0));
    painter.rect_filled(knob_rect, CornerRadius::same(6), pal.knob);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 启动页 `35x17 r:6` 开关
pub fn figma_launch_toggle(ui: &mut Ui, id: Id, on: &mut bool, pal: &Palette) -> bool {
    let desired = Vec2::new(35.0, 17.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let t = anim_spring(ui.ctx(), id, if *on { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let bg = lerp_color(pal.launch_control, pal.accent, t);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), bg);
    let kx = rect.left() + 3.0 + t * (rect.width() - 6.0 - 11.0);
    let kr = Rect::from_min_size(Pos2::new(kx, rect.top() + 3.0), Vec2::new(11.0, 11.0));
    p.rect_filled(kr, CornerRadius::same(6), Color32::WHITE);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// `17x17 r:4` `[？]` 悬停提示徽标
pub fn figma_help_badge(ui: &mut Ui, tooltip: &str, pal: &Palette) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
    let bg = if resp.hovered() {
        pal.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    let border = if resp.hovered() {
        pal.accent
    } else {
        pal.border_help
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center() + Vec2::new(0.5, 0.0),
        egui::Align2::CENTER_CENTER,
        "?",
        FontId::proportional(11.0),
        if resp.hovered() {
            pal.text_primary
        } else {
            pal.text_muted
        },
    );
    resp.on_hover_text(tooltip);
}

/// 字段标签行（13.5px + 可选 `[？]`）
pub fn figma_field_header(ui: &mut Ui, label: &str, help: Option<&str>, pal: &Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(egui::RichText::new(label).size(13.5).color(pal.text_soft));
        if let Some(tip) = help {
            figma_help_badge(ui, tip, pal);
        }
    });
}

/// `r:11` 文本输入框（背景铺底 + 焦点强调描边）
pub fn figma_input_box(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    width: f32,
    hint: &str,
    pal: &Palette,
) -> bool {
    let height = 31.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let focused_prev = ui.ctx().memory(|m| m.has_focus(id));
    let focus_t =
        anim_spring(ui.ctx(), id.with("f"), if focused_prev { 1.0 } else { 0.0 }).clamp(0.0, 1.0);

    let border = lerp_color(pal.border_input, pal.accent, focus_t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), pal.bg_input);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0 + 0.35 * focus_t, border),
        egui::StrokeKind::Inside,
    );

    let inner_rect = rect.shrink2(Vec2::new(11.0, 4.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let resp = child.add_sized(
        inner_rect.size(),
        egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(egui::RichText::new(hint).size(13.0).color(pal.text_dim))
            .font(FontId::proportional(13.5))
            .text_color(pal.text_primary)
            .frame(egui::Frame::NONE),
    );
    if resp.hovered() && !focused_prev {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0, hover_border_tint(pal)),
            egui::StrokeKind::Inside,
        );
    }
    resp.changed()
}

/// 密码 / 密钥单行输入框（掩码显示）
pub fn figma_password_box(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    width: f32,
    hint: &str,
    pal: &Palette,
) -> bool {
    let height = 31.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let focused_prev = ui.ctx().memory(|m| m.has_focus(id));
    let focus_t =
        anim_spring(ui.ctx(), id.with("f"), if focused_prev { 1.0 } else { 0.0 }).clamp(0.0, 1.0);

    let border = lerp_color(pal.border_input, pal.accent, focus_t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), pal.bg_input);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0 + 0.35 * focus_t, border),
        egui::StrokeKind::Inside,
    );

    let inner_rect = rect.shrink2(Vec2::new(11.0, 4.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let resp = child.add_sized(
        inner_rect.size(),
        egui::TextEdit::singleline(text)
            .id(id)
            .password(true)
            .hint_text(egui::RichText::new(hint).size(13.0).color(pal.text_dim))
            .font(FontId::proportional(13.5))
            .text_color(pal.text_primary)
            .frame(egui::Frame::NONE),
    );
    resp.changed()
}

/// 多行等宽/常规文本输入框
pub fn figma_multiline_box(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    size: Vec2,
    hint: &str,
    monospace: bool,
    pal: &Palette,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let focused_prev = ui.ctx().memory(|m| m.has_focus(id));
    let focus_t =
        anim_spring(ui.ctx(), id.with("f"), if focused_prev { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let border = lerp_color(pal.border_input, pal.accent, focus_t);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), pal.bg_input);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0 + 0.35 * focus_t, border),
        egui::StrokeKind::Inside,
    );
    let inner_rect = rect.shrink2(Vec2::new(10.0, 8.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let font = if monospace {
        FontId::monospace(12.5)
    } else {
        FontId::proportional(13.0)
    };
    let mut changed = false;
    egui::ScrollArea::vertical()
        .id_salt(id.with("sc"))
        .max_height(inner_rect.height())
        .show(&mut child, |ui| {
            let r = ui.add(
                egui::TextEdit::multiline(text)
                    .id(id)
                    .desired_width(inner_rect.width())
                    .desired_rows(((inner_rect.height() / 18.0).floor() as usize).max(3))
                    .hint_text(egui::RichText::new(hint).size(12.5).color(pal.text_dim))
                    .font(font)
                    .text_color(pal.text_primary)
                    .frame(egui::Frame::NONE),
            );
            changed = r.changed();
        });
    changed
}

/// 胶囊数值框（带 - / + 微调按钮与 DragValue 输入）
pub fn figma_drag_value<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    id: Id,
    value: &mut Num,
    range: std::ops::RangeInclusive<Num>,
    speed: f64,
    width: f32,
    suffix: &str,
    pal: &Palette,
) -> bool {
    let height = 31.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), pal.bg_input);

    let inner = rect.shrink2(Vec2::new(10.0, 4.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    {
        // Strip egui::DragValue's inner button frame/stroke so only the unified r:11 container renders
        let vis = &mut child.style_mut().visuals;
        vis.extreme_bg_color = pal.bg_input;
        vis.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        vis.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        vis.widgets.inactive.bg_stroke = Stroke::NONE;
        vis.widgets.hovered.bg_fill = Color32::TRANSPARENT;
        vis.widgets.hovered.weak_bg_fill = Color32::TRANSPARENT;
        vis.widgets.hovered.bg_stroke = Stroke::NONE;
        vis.widgets.active.bg_fill = Color32::TRANSPARENT;
        vis.widgets.active.weak_bg_fill = Color32::TRANSPARENT;
        vis.widgets.active.bg_stroke = Stroke::NONE;
        vis.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_primary);
        vis.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_primary);
        vis.widgets.active.fg_stroke = Stroke::new(1.0, pal.text_primary);
    }
    let mut dv = egui::DragValue::new(value).range(range).speed(speed);
    if !suffix.is_empty() {
        dv = dv.suffix(suffix);
    }
    let resp = child.add_sized(inner.size(), dv);
    let stroke_col = if resp.has_focus() {
        pal.accent
    } else {
        pal.border_input
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, stroke_col),
        egui::StrokeKind::Inside,
    );
    let _ = id;
    resp.changed()
}

/// 开关行：`Toggle` (37x18) + `10px` + 自适应换行标签 + 可选 `[？]`
pub fn figma_toggle_row(
    ui: &mut Ui,
    id: Id,
    on: &mut bool,
    label: &str,
    help: Option<&str>,
    pal: &Palette,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        changed = figma_toggle(ui, id, on, pal);
        let max_lbl_w = (ui.available_width() - if help.is_some() { 26.0 } else { 4.0 }).max(80.0);
        ui.allocate_ui(Vec2::new(max_lbl_w, 22.0), |ui| {
            let lbl = ui.add(
                egui::Label::new(egui::RichText::new(label).size(13.0).color(pal.text_soft))
                    .wrap()
                    .sense(Sense::click()),
            );
            if lbl.clicked() {
                *on = !*on;
                changed = true;
            }
        });
        if let Some(tip) = help {
            figma_help_badge(ui, tip, pal);
        }
    });
    changed
}

/// 胶囊按钮（带弹簧按压缩放与悬停着色）
pub fn figma_pill_button(
    ui: &mut Ui,
    id: Id,
    label: &str,
    size: Vec2,
    fill: Color32,
    text_color: Color32,
    stroke: Option<Stroke>,
    radius: u8,
) -> Response {
    figma_pill_button_enabled(ui, id, label, size, fill, text_color, stroke, radius, true)
}

pub fn figma_pill_button_enabled(
    ui: &mut Ui,
    id: Id,
    label: &str,
    size: Vec2,
    fill: Color32,
    text_color: Color32,
    stroke: Option<Stroke>,
    radius: u8,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hover_t = anim_spring(
        ui.ctx(),
        id.with("h"),
        if enabled && resp.hovered() { 1.0 } else { 0.0 },
    );
    let press_t = anim_spring(
        ui.ctx(),
        id.with("p"),
        if enabled && resp.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
    );
    let draw_rect = scale_rect_about_center(rect, 1.0 - 0.04 * press_t);
    let is_dark = ui.style().visuals.dark_mode;
    let bg = if enabled {
        let hover_target = if is_dark {
            Color32::from_rgb(0x42, 0x42, 0x46)
        } else {
            Color32::from_rgb(0xDC, 0xDC, 0xE5)
        };
        lerp_color(fill, hover_target, (hover_t * 0.25).clamp(0.0, 0.30))
    } else if is_dark {
        Color32::from_rgb(0x28, 0x28, 0x2B)
    } else {
        Color32::from_rgb(0xF0, 0xF0, 0xF4)
    };

    let p = ui.painter();
    p.rect_filled(draw_rect, CornerRadius::same(radius), bg);
    if let Some(mut st) = stroke {
        if !enabled {
            st.color = if is_dark {
                Color32::from_rgb(0x46, 0x46, 0x4C)
            } else {
                Color32::from_rgb(0xD8, 0xD8, 0xE0)
            };
        }
        p.rect_stroke(
            draw_rect,
            CornerRadius::same(radius),
            st,
            egui::StrokeKind::Inside,
        );
    }
    let tc = if enabled {
        text_color
    } else if is_dark {
        Color32::from_rgb(0x7A, 0x7A, 0x82)
    } else {
        Color32::from_rgb(0x98, 0x98, 0xA2)
    };
    p.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        tc,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub fn figma_auto_pill(
    ui: &mut Ui,
    id: Id,
    label: &str,
    accent: bool,
    enabled: bool,
    pal: &Palette,
) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::proportional(13.0),
        pal.text_primary,
    );
    let w = (galley.size().x + 28.0).max(74.0);
    let (fill, tc, stroke) = if accent {
        (
            pal.pill_dark,
            pal.pill_text(),
            Some(Stroke::new(1.0, pal.accent)),
        )
    } else {
        (
            pal.bg_input,
            pal.text_soft,
            Some(Stroke::new(1.0, pal.border_input)),
        )
    };
    figma_pill_button_enabled(
        ui,
        id,
        label,
        Vec2::new(w, 31.0),
        fill,
        tc,
        stroke,
        9,
        enabled,
    )
}

/// 日志级别 6 段选择器（`309x31 r:5`）
pub fn figma_segmented_log_verbosity(
    ui: &mut Ui,
    id: Id,
    selected: &mut usize,
    labels: &[&str; 6],
    pal: &Palette,
) -> bool {
    let size = Vec2::new(309.0, 31.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut changed = false;

    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), pal.bg_input);

    let pad_x = 5.0;
    let pill_w = (rect.width() - pad_x * 2.0) / 6.0;
    let spring_idx = anim_spring(ui.ctx(), id.with("idx"), *selected as f32).clamp(0.0, 5.0);

    let pill_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad_x + spring_idx * pill_w, rect.top() + 4.0),
        Vec2::new(pill_w - 2.0, 23.0),
    );
    ui.painter()
        .rect_filled(pill_rect, CornerRadius::same(4), pal.pill_dark);

    for (idx, lbl) in labels.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(
                rect.left() + pad_x + (idx as f32) * pill_w,
                rect.top() + 2.0,
            ),
            Vec2::new(pill_w, 27.0),
        );
        let resp = ui.interact(seg_rect, id.with(("seg", idx)), Sense::click());
        if resp.clicked() {
            *selected = idx;
            changed = true;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let closeness = (1.0 - (spring_idx - idx as f32).abs()).clamp(0.0, 1.0);
        let active_tc = if pal.dark {
            Color32::WHITE
        } else {
            pal.text_primary
        };
        let tc = lerp_color(pal.text_soft, active_tc, closeness);
        ui.painter().text(
            seg_rect.center(),
            egui::Align2::CENTER_CENTER,
            *lbl,
            FontId::proportional(11.5),
            tc,
        );
    }
    changed
}

/// 可复用多选 Chip 组
pub fn figma_chip_group(
    ui: &mut Ui,
    id: Id,
    options: &[(&str, bool)],
    pal: &Palette,
) -> Option<usize> {
    let mut clicked_idx = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (idx, &(label, active)) in options.iter().enumerate() {
            let act_t = anim_spring(
                ui.ctx(),
                id.with(("c", idx)),
                if active { 1.0 } else { 0.0 },
            )
            .clamp(0.0, 1.0);
            let bg = lerp_color(pal.bg_input, pal.pill_dark, act_t);
            let stroke = lerp_color(pal.border_input, pal.accent, act_t);
            let active_tc = pal.pill_text();
            let tc = lerp_color(pal.text_muted, active_tc, act_t);
            let galley = ui.painter().layout_no_wrap(
                label.into(),
                FontId::proportional(12.5),
                pal.text_primary,
            );
            let text_w = (galley.size().x + 24.0).max(52.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w, 28.0), Sense::click());
            let press_t = anim_spring(
                ui.ctx(),
                id.with(("cp", idx)),
                if resp.is_pointer_button_down_on() {
                    1.0
                } else {
                    0.0
                },
            );
            let dr = scale_rect_about_center(rect, 1.0 - 0.04 * press_t);
            ui.painter().rect_filled(dr, CornerRadius::same(8), bg);
            ui.painter().rect_stroke(
                dr,
                CornerRadius::same(8),
                Stroke::new(1.0, stroke),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                dr.center(),
                egui::Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.5),
                tc,
            );
            if resp.clicked() {
                clicked_idx = Some(idx);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    });
    clicked_idx
}

/// Figma 圆角卡片容器（带左竖强调条与 20px 标题）
fn paint_title_with_accent_bar(
    ui: &mut Ui,
    title: &str,
    font_size: f32,
    strong: bool,
    bar_h: f32,
    gap: f32,
    pal: &Palette,
) -> Rect {
    let mut rt = egui::RichText::new(title)
        .size(font_size)
        .color(pal.text_primary);
    if strong {
        rt = rt.strong();
    }
    let galley = egui::WidgetText::from(rt).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::FontSelection::Default,
    );
    let (bar_slot, _) =
        ui.allocate_exact_size(Vec2::new(4.0, galley.size().y.max(bar_h)), Sense::hover());
    ui.add_space(gap);
    let label_resp = ui.label(galley.clone());
    // 按实际字形外接框（mesh_bounds）的垂直中心定位竖条，确保 CJK 与西文标题均严格居中对齐
    let visual_cy = if galley.mesh_bounds.height() > 0.0 {
        label_resp.rect.min.y + galley.mesh_bounds.center().y
    } else {
        label_resp.rect.center().y
    };
    let bar = Rect::from_center_size(
        Pos2::new(bar_slot.center().x, visual_cy),
        Vec2::new(4.0, bar_h),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::same(2), pal.accent);
    bar
}

pub fn figma_card<R>(
    ui: &mut Ui,
    title: &str,
    pal: &Palette,
    width: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> (Rect, R) {
    figma_card_with_header_right(ui, title, pal, width, |_| {}, body)
}

pub fn figma_card_with_header_right<R>(
    ui: &mut Ui,
    title: &str,
    pal: &Palette,
    width: f32,
    header_right: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui) -> R,
) -> (Rect, R) {
    let mut inner_ret = None;
    let frame_resp = egui::Frame::NONE
        .fill(pal.bg_card)
        .corner_radius(CornerRadius::same(24))
        .stroke(if pal.dark {
            Stroke::NONE
        } else {
            Stroke::new(1.0, pal.border_sidebar)
        })
        .inner_margin(egui::Margin {
            left: 59,
            right: 59,
            top: 28,
            bottom: 30,
        })
        .show(ui, |ui| {
            let inner_w = width - 118.0;
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.horizontal(|ui| {
                paint_title_with_accent_bar(ui, title, 20.0, false, 18.0, 6.0, pal);
                ui.with_layout(Layout::right_to_left(Align::Center), header_right);
            });
            ui.add_space(18.0);
            inner_ret = Some(body(ui));
        });
    (frame_resp.response.rect, inner_ret.unwrap())
}

/// 右侧硬件监控卡 (`84x55, r:9`)
pub fn figma_rail_metric_card(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    pct_opt: Option<u32>,
    pal: &Palette,
) {
    painter.rect_filled(rect, CornerRadius::same(9), pal.bg_card);
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, pal.border_rail),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 15.0),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        pal.text_soft,
    );
    let (val_str, val_color) = match pct_opt {
        Some(pct) => (
            format!("{pct}%"),
            if pct >= 90 {
                pal.danger_red
            } else {
                pal.text_soft
            },
        ),
        None => ("N/A".to_string(), pal.text_dim),
    };
    painter.text(
        Pos2::new(rect.center().x, rect.top() + 38.0),
        egui::Align2::CENTER_CENTER,
        val_str,
        FontId::proportional(if pct_opt.is_some() { 19.0 } else { 15.0 }),
        val_color,
    );
}

/// 右侧启停卡片 (`84x89, r:9`)
pub fn figma_rail_action_tile(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    service_name: &str,
    running: bool,
    running_label: &str,
    idle_label: &str,
    pal: &Palette,
) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    let run_t =
        anim_spring(ui.ctx(), id.with("run"), if running { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let press_t = anim_spring(
        ui.ctx(),
        id.with("press"),
        if resp.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
    );
    let draw_rect = scale_rect_about_center(rect, 1.0 - 0.035 * press_t);

    let active_base = pal.bg_window;
    let active_comp = Color32::from_rgb(
        ((active_base.r() as u16 * 153 + pal.accent.r() as u16 * 102) / 255) as u8,
        ((active_base.g() as u16 * 153 + pal.accent.g() as u16 * 102) / 255) as u8,
        ((active_base.b() as u16 * 153 + pal.accent.b() as u16 * 102) / 255) as u8,
    );
    let fill = lerp_color(pal.bg_card, active_comp, run_t);

    let p = ui.painter();
    p.rect_filled(draw_rect, CornerRadius::same(9), fill);
    p.rect_stroke(
        draw_rect,
        CornerRadius::same(9),
        Stroke::new(
            1.0,
            if resp.hovered() {
                pal.accent
            } else {
                pal.border_rail
            },
        ),
        egui::StrokeKind::Inside,
    );

    if running {
        let lines: Vec<&str> = running_label.lines().collect();
        if lines.len() >= 2 {
            p.text(
                Pos2::new(draw_rect.center().x, draw_rect.top() + 18.0),
                egui::Align2::CENTER_CENTER,
                lines[0],
                FontId::proportional(13.0),
                pal.text_soft,
            );
            p.text(
                Pos2::new(draw_rect.center().x, draw_rect.top() + 34.0),
                egui::Align2::CENTER_CENTER,
                lines[1],
                FontId::proportional(13.0),
                pal.text_soft,
            );
        } else {
            p.text(
                Pos2::new(draw_rect.center().x, draw_rect.top() + 26.0),
                egui::Align2::CENTER_CENTER,
                running_label,
                FontId::proportional(13.0),
                pal.text_soft,
            );
        }
    } else {
        p.text(
            Pos2::new(draw_rect.left() + 27.0, draw_rect.top() + 25.0),
            egui::Align2::CENTER_CENTER,
            idle_label,
            FontId::proportional(13.5),
            pal.text_soft,
        );
        paint_play_triangle(
            p,
            Pos2::new(draw_rect.right() - 18.0, draw_rect.top() + 25.0),
            11.0,
            pal.text_primary,
        );
    }

    p.text(
        Pos2::new(draw_rect.center().x, draw_rect.bottom() - 20.0),
        egui::Align2::CENTER_CENTER,
        service_name,
        FontId::proportional(16.0),
        pal.text_soft,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 无边框窗口标题栏控制按钮与拖拽区
pub fn paint_window_controls(ui: &mut Ui, full_rect: Rect, pal: &Palette, id_salt: &'static str) {
    let min_rect = Rect::from_min_size(
        Pos2::new(full_rect.right() - 104.0, full_rect.top() + 8.0),
        Vec2::splat(26.0),
    );
    let max_rect = Rect::from_min_size(
        Pos2::new(full_rect.right() - 73.0, full_rect.top() + 8.0),
        Vec2::splat(26.0),
    );
    let cls_rect = Rect::from_min_size(
        Pos2::new(full_rect.right() - 40.0, full_rect.top() + 8.0),
        Vec2::splat(26.0),
    );

    let min_r = ui.interact(min_rect, Id::new((id_salt, "win_min")), Sense::click());
    let max_r = ui.interact(max_rect, Id::new((id_salt, "win_max")), Sense::click());
    let cls_r = ui.interact(cls_rect, Id::new((id_salt, "win_cls")), Sense::click());

    let p = ui.painter();
    let draw_hover = |r: &Response, danger: bool| {
        if r.hovered() {
            let c = if danger {
                Color32::from_rgba_unmultiplied(0xE2, 0x20, 0x35, 190)
            } else if pal.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 26)
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, 22)
            };
            p.rect_filled(r.rect, CornerRadius::same(6), c);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    };
    draw_hover(&min_r, false);
    draw_hover(&max_r, false);
    draw_hover(&cls_r, true);

    let st = Stroke::new(1.3, pal.text_soft);
    p.line_segment(
        [
            min_r.rect.center() + Vec2::new(-6.0, 1.0),
            min_r.rect.center() + Vec2::new(6.0, 1.0),
        ],
        st,
    );
    p.rect_stroke(
        Rect::from_center_size(max_r.rect.center(), Vec2::new(13.0, 11.0)),
        CornerRadius::same(3),
        st,
        egui::StrokeKind::Inside,
    );
    let cc = cls_r.rect.center();
    p.line_segment([cc + Vec2::new(-5.5, -5.0), cc + Vec2::new(5.5, 5.0)], st);
    p.line_segment([cc + Vec2::new(5.5, -5.0), cc + Vec2::new(-5.5, 5.0)], st);

    if min_r.clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
    if max_r.clicked() {
        let is_max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
    }
    if cls_r.clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }

    // 顶部窗口拖拽条
    let drag_rect = Rect::from_min_size(
        full_rect.min + Vec2::new(260.0, 0.0),
        Vec2::new((full_rect.width() - 380.0).max(100.0), 26.0),
    );
    let drag_r = ui.interact(drag_rect, Id::new((id_salt, "win_drag")), Sense::drag());
    if drag_r.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// 细长滚动条（Figma `x=1149`）
pub fn figma_custom_scrollbar(
    ui: &mut Ui,
    id: Id,
    track_rect: Rect,
    scroll_offset: &mut f32,
    content_height: f32,
    viewport_height: f32,
    pal: &Palette,
) {
    let max_scroll = (content_height - viewport_height).max(0.0);
    if max_scroll <= 1.0 {
        // 内容未超出视口时整条滚动条（含轨道底色）都不绘制，避免右侧出现空白滚动条轨道
        return;
    }

    let p = ui.painter();
    p.rect_filled(track_rect, CornerRadius::same(4), pal.bg_card);

    let frac = (viewport_height / content_height.max(1.0)).clamp(0.10, 0.85);
    let thumb_h = (track_rect.height() * frac).max(38.0);
    let travel = (track_rect.height() - thumb_h).max(1.0);
    let pos_frac = (*scroll_offset / max_scroll).clamp(0.0, 1.0);

    let thumb_rect = Rect::from_min_size(
        Pos2::new(
            track_rect.center().x - 6.0,
            track_rect.top() + pos_frac * travel,
        ),
        Vec2::new(12.0, thumb_h),
    );

    let hit_rect =
        Rect::from_center_size(track_rect.center(), Vec2::new(20.0, track_rect.height()));
    let resp = ui.interact(hit_rect, id, Sense::click_and_drag());
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        *scroll_offset = (*scroll_offset + (dy / travel) * max_scroll).clamp(0.0, max_scroll);
    } else if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let target_frac = ((pos.y - track_rect.top() - thumb_h * 0.5) / travel).clamp(0.0, 1.0);
            *scroll_offset = target_frac * max_scroll;
        }
    }

    let thumb_col = if resp.hovered() || resp.dragged() {
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 205)
    } else {
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 125)
    };
    p.rect_filled(thumb_rect, CornerRadius::same(6), thumb_col);
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// 分组展开/折叠小箭头
pub fn paint_dropdown_chevron(painter: &Painter, center: Pos2, open_t: f32, color: Color32) {
    let dir = if open_t > 0.5 {
        ChevronDir::Up
    } else {
        ChevronDir::Down
    };
    paint_chevron(painter, center, 9.0, dir, Stroke::new(1.5, color));
}

/// 统一居中模态弹窗（遮罩 + 居中卡片 + 点击外部/Esc 关闭；返回是否应当关闭）
pub fn figma_dialog(
    ctx: &egui::Context,
    id_salt: &str,
    title: &str,
    width: f32,
    max_height: f32,
    pal: &Palette,
    body: impl FnOnce(&mut Ui, f32),
    footer: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let screen = ctx.content_rect();
    let backdrop_id = Id::new((id_salt, "backdrop"));
    let card_id = Id::new((id_salt, "card"));

    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));

    // 半透明遮罩（Foreground 之下 Middle 层）
    egui::Area::new(backdrop_id)
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(16),
                Color32::from_rgba_unmultiplied(0, 0, 0, 150),
            );
            if resp.clicked() {
                close = true;
            }
        });

    let dialog_w = width.min((screen.width() - 60.0).max(320.0));
    let dialog_max_h = max_height.min((screen.height() - 60.0).max(220.0));

    egui::Area::new(card_id)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(pal.bg_card)
                .corner_radius(CornerRadius::same(18))
                .stroke(Stroke::new(1.0, pal.border_input))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
                })
                .inner_margin(egui::Margin::same(22))
                .show(ui, |ui| {
                    ui.set_min_width(dialog_w);
                    ui.set_max_width(dialog_w);
                    ui.set_max_height(dialog_max_h);

                    // 标题行 + 右上角关闭 ×（显式给定完整 dialog_w 宽度，避免右对齐收缩到中间）
                    ui.allocate_ui_with_layout(
                        Vec2::new(dialog_w, 28.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            paint_title_with_accent_bar(ui, title, 17.0, true, 16.0, 4.0, pal);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (cr, cresp) =
                                    ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                                if cresp.hovered() {
                                    ui.painter().rect_filled(
                                        cr,
                                        CornerRadius::same(6),
                                        pal.bg_hover,
                                    );
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let st = Stroke::new(1.4, pal.text_muted);
                                let c = cr.center();
                                ui.painter().line_segment(
                                    [c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)],
                                    st,
                                );
                                ui.painter().line_segment(
                                    [c + Vec2::new(5.0, -5.0), c + Vec2::new(-5.0, 5.0)],
                                    st,
                                );
                                if cresp.clicked() {
                                    close = true;
                                }
                            });
                        },
                    );
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    let avail_h = (dialog_max_h - 110.0).max(120.0);
                    egui::ScrollArea::vertical()
                        .id_salt((id_salt, "body_scroll"))
                        .max_height(avail_h)
                        .show(ui, |ui| {
                            ui.set_min_width(dialog_w);
                            body(ui, avail_h);
                        });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(dialog_w, 32.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if footer(ui) {
                                close = true;
                            }
                        },
                    );
                });
        });

    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_accent_bar_aligns_with_glyph_mesh_bounds_center() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let pal = Palette::from_config(false, "#E6324B");

        let mut bars = Vec::new();
        let mut expected_cys = Vec::new();

        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (text, sz, strong, bar_h) in [
                ("Server 配置", 20.0, false, 18.0),
                ("网络", 20.0, false, 18.0),
                ("确认删除预设", 17.0, true, 16.0),
            ] {
                ui.horizontal(|ui| {
                    let top_y = ui.cursor().top();
                    let bar = paint_title_with_accent_bar(ui, text, sz, strong, bar_h, 6.0, &pal);
                    let mut rt = egui::RichText::new(text).size(sz).color(pal.text_primary);
                    if strong {
                        rt = rt.strong();
                    }
                    let galley = egui::WidgetText::from(rt).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::FontSelection::Default,
                    );
                    bars.push(bar);
                    expected_cys.push(top_y + galley.mesh_bounds.center().y);
                });
            }
        });
        out.textures_delta.clear();

        for (bar, exp_cy) in bars.iter().zip(expected_cys.iter()) {
            assert!(
                (bar.center().y - exp_cy).abs() < 0.01,
                "bar center {} must match glyph center {}",
                bar.center().y,
                exp_cy
            );
        }
    }
}
