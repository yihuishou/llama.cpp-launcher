//! Figma 3.0 帮助徽标辅助入口（零外部图标字体依赖）

use crate::theme::Palette;
use crate::ui::widgets;

pub fn help_button_inline(ui: &mut egui::Ui, tooltip: &str, pal: &Palette) {
    widgets::figma_help_badge(ui, tooltip, pal);
}
