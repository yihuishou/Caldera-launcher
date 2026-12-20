//! 启动命令预览页：与实际启动共用 `build_full_argv`，`--api-key` 脱敏。

use crate::caldera::command::display_command;
use crate::config::settings::AppSettings;
use crate::theme::Palette;
use crate::ui::common::{muted, tr};
use crate::ui::widgets::{figma_auto_pill, figma_card};
use egui::Ui;

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &AppSettings,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let cmd = display_command(settings);
    let inner_w = (card_w - 118.0).max(320.0);

    let (r, _) = figma_card(
        ui,
        &tr(zh, "启动命令预览", "Launch command preview"),
        pal,
        card_w,
        |ui| {
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "与实际启动使用同一套参数组装逻辑；--api-key 已脱敏。仅单模型模式（不生成 --config 多模型配置）。",
                    "Built by the same argument assembler used to start; --api-key is masked. Single-model only (no --config).",
                ),
            );
            ui.add_space(10.0);
            let mut text = cmd.clone();
            egui::Frame::NONE
                .fill(pal.bg_input)
                .stroke(egui::Stroke::new(1.0, pal.border_input))
                .corner_radius(egui::CornerRadius::same(11))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(inner_w - 24.0);
                    ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .desired_rows(4)
                            .desired_width(inner_w - 24.0)
                            .font(egui::FontId::monospace(12.5))
                            .text_color(pal.text_soft)
                            .frame(egui::Frame::NONE)
                            .interactive(false),
                    );
                });
            ui.add_space(12.0);
            if figma_auto_pill(
                ui,
                ui.id().with("command_copy"),
                &tr(zh, "复制命令", "Copy command"),
                true,
                true,
                pal,
            )
            .clicked()
            {
                ui.ctx().copy_text(cmd.clone());
            }
        },
    );
    tops.push(r.min.y);

    ui.add_space(18.0);
    let (r, _) = figma_card(
        ui,
        &tr(zh, "参数说明", "Notes"),
        pal,
        card_w,
        |ui| {
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "服务端选项（--host/--port/--alias/--max-running/--grammar 等）由 Python 服务解析；未知参数按原样转交给 basalt 引擎。",
                    "Server options (--host/--port/--alias/--max-running/--grammar, etc.) are parsed by the Python server; unknown flags are forwarded to the basalt engine.",
                ),
            );
            ui.add_space(8.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "同名冲突项（--gpu/--gpu-mode/--gpu-share/--kv-pool/--grammar/--vision/--more-samplers/采样默认值）按 serve 形式下发；--no-kv-pool、--no-grammar 为否定形式。",
                    "Overlapping names (--gpu/--gpu-mode/--gpu-share/--kv-pool/--grammar/--vision/--more-samplers/sampling defaults) are passed in serve form; --no-kv-pool and --no-grammar are the negative forms.",
                ),
            );
        },
    );
    tops.push(r.min.y);

    tops
}
