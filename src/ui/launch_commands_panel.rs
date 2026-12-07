use crate::engine::rpc::RpcManager;
use crate::engine::server::ServerManager;
use crate::i18n;
use crate::theme::Palette;
use crate::ui::widgets;

/// 启动命令后处理：exe 路径之后，每 6 个逻辑参数以 " /" 换行，末行不补 "/"。
/// 逻辑参数 = 以 "--" 开头的 flag 及其后续值 token 整体（如 `--model a.gguf` 算 1 个参数）；
/// 含空格的值 token 不触发新参数，始终归入当前参数，因此 flag/值成对不被拆散。
fn wrap_launch_command(cmd: &str) -> String {
    let mut tokens = cmd.split_whitespace();
    let Some(exe) = tokens.next() else {
        return String::new();
    };
    let mut args: Vec<String> = Vec::new();
    let mut cur: Option<String> = None;
    for tok in tokens {
        if tok.starts_with("--") {
            if let Some(c) = cur.take() {
                args.push(c);
            }
            cur = Some(tok.to_string());
        } else if let Some(c) = cur.as_mut() {
            c.push(' ');
            c.push_str(tok);
        }
    }
    if let Some(c) = cur {
        args.push(c);
    }
    let groups = args.chunks(6).count().max(1);
    let mut out = String::from(exe);
    for (i, chunk) in args.chunks(6).enumerate() {
        if i > 0 {
            out.push('\n');
        } else {
            out.push(' ');
        }
        out.push_str(&chunk.join(" "));
        if i + 1 < groups {
            out.push_str(" /");
        }
    }
    out
}

fn render_command_block(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    cmd: Option<&String>,
    lang: &i18n::Language,
    pal: &Palette,
) {
    widgets::figma_field_header(ui, label, None, pal);
    ui.add_space(6.0);
    if let Some(raw) = cmd {
        let wrapped = wrap_launch_command(raw);
        egui::Frame::NONE
            .fill(pal.bg_input)
            .corner_radius(egui::CornerRadius::same(11))
            .stroke(egui::Stroke::new(1.0, pal.border_input))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&wrapped)
                            .monospace()
                            .size(12.5)
                            .color(pal.text_soft),
                    )
                    .wrap()
                    .selectable(true),
                );
            });
        ui.add_space(8.0);
        if widgets::figma_auto_pill(
            ui,
            ui.id().with(id_salt),
            i18n::t(i18n::Key::BtnCopyToClipboard, lang),
            false,
            true,
            pal,
        )
        .clicked()
        {
            ui.ctx().copy_text(wrapped);
        }
    } else {
        egui::Frame::NONE
            .fill(pal.bg_input)
            .corner_radius(egui::CornerRadius::same(11))
            .stroke(egui::Stroke::new(1.0, pal.border_input))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::HintNoCommand, lang))
                        .size(13.0)
                        .color(pal.text_muted),
                );
            });
    }
}

pub fn render(
    ui: &mut egui::Ui,
    server: &ServerManager,
    rpc: &RpcManager,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let (r_card, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionLaunchCommands, lang),
        pal,
        card_w,
        |ui| {
            render_command_block(
                ui,
                "cmd_copy_server",
                i18n::t(i18n::Key::LabelServerCommand, lang),
                server.launch_command().as_ref(),
                lang,
                pal,
            );
            ui.add_space(16.0);
            render_command_block(
                ui,
                "cmd_copy_rpc",
                i18n::t(i18n::Key::LabelRpcCommand, lang),
                rpc.launch_command().as_ref(),
                lang,
                pal,
            );
        },
    );
    tops.push(r_card.min.y);
    tops
}

#[cfg(test)]
mod tests {
    use super::wrap_launch_command;

    /// 空串 → 空串
    #[test]
    fn wrap_empty() {
        assert_eq!(wrap_launch_command(""), "");
    }

    /// 仅 exe 无参数 → 原样返回
    #[test]
    fn wrap_exe_only() {
        assert_eq!(wrap_launch_command("llama-server.exe"), "llama-server.exe");
    }

    /// 参数不足 6 个 → 不换行
    #[test]
    fn wrap_fewer_than_six_args() {
        assert_eq!(
            wrap_launch_command("exe --a 1 --b 2 --c 3 --d 4 --e 5"),
            "exe --a 1 --b 2 --c 3 --d 4 --e 5"
        );
    }

    /// 恰好 6 个参数 → 单行不换行（末行不补 /）
    #[test]
    fn wrap_exactly_six_args_no_trailing_slash() {
        assert_eq!(
            wrap_launch_command("exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6"),
            "exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6"
        );
    }

    /// 7 个参数 → 前 6 个后换行
    #[test]
    fn wrap_seven_args_breaks_after_six() {
        assert_eq!(
            wrap_launch_command("exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6 --g 7"),
            "exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6 /\n--g 7"
        );
    }

    /// 12 个参数 → 两组各 6 个，末行无 /
    #[test]
    fn wrap_twelve_args_two_groups() {
        assert_eq!(
            wrap_launch_command(
                "exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6 --g 7 --h 8 --i 9 --j 10 --k 11 --l 12"
            ),
            "exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6 /\n--g 7 --h 8 --i 9 --j 10 --k 11 --l 12"
        );
    }

    /// 13 个参数 → 三组，仅前两行带 /
    #[test]
    fn wrap_thirteen_args_three_groups() {
        assert_eq!(
            wrap_launch_command("exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6 --g 7 --h 8 --i 9 --j 10 --k 11 --l 12 --m 13"),
            "exe --a 1 --b 2 --c 3 --d 4 --e 5 --f 6 /\n--g 7 --h 8 --i 9 --j 10 --k 11 --l 12 /\n--m 13"
        );
    }
}
