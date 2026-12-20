//! 服务日志页：展示 `basalt serve` stdout/stderr 采集的日志（保留编译日志独立缓冲）。

use crate::engine::server::{LogLevel, ServerManager};
use crate::theme::Palette;
use crate::ui::common::{muted, tr};
use crate::ui::widgets::{figma_auto_pill, figma_card, figma_toggle};
use crate::ui::workbench::ShellState;
use egui::{RichText, Ui};

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    manager: &mut ServerManager,
    shell: &mut ShellState,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let snap = manager.snapshot();
    if snap.log_rev != shell.log_rev {
        shell.log_cache = manager.logs();
        shell.log_rev = snap.log_rev;
    }

    let (r, _) = figma_card(
        ui,
        &tr(zh, "服务日志", "Server logs"),
        pal,
        card_w,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let mut auto = shell.auto_scroll_logs;
                if figma_toggle(ui, ui.id().with("logs_autoscroll"), &mut auto, pal) {
                    shell.auto_scroll_logs = auto;
                }
                ui.label(
                    RichText::new(tr(zh, "自动滚动", "Auto scroll"))
                        .size(13.0)
                        .color(pal.text_soft),
                );
                if figma_auto_pill(
                    ui,
                    ui.id().with("logs_copy_all"),
                    &tr(zh, "复制全部", "Copy all"),
                    false,
                    !shell.log_cache.is_empty(),
                    pal,
                )
                .clicked()
                {
                    let all = shell
                        .log_cache
                        .iter()
                        .map(|l| l.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.ctx().copy_text(all);
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("logs_clear"),
                    &tr(zh, "清空", "Clear"),
                    false,
                    !shell.log_cache.is_empty(),
                    pal,
                )
                .clicked()
                {
                    manager.clear_logs();
                    shell.log_cache.clear();
                    shell.log_rev = manager.snapshot().log_rev;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    muted(
                        ui,
                        pal,
                        format!("{}: {}", tr(zh, "行数", "Lines"), shell.log_cache.len()),
                    );
                });
            });
            ui.add_space(10.0);

            let inner_w = (card_w - 118.0).max(320.0);
            egui::Frame::NONE
                .fill(pal.bg_input)
                .stroke(egui::Stroke::new(1.0, pal.border_input))
                .corner_radius(egui::CornerRadius::same(11))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(inner_w - 24.0);
                    let max_lines = 1500usize;
                    let skip = shell.log_cache.len().saturating_sub(max_lines);
                    egui::ScrollArea::vertical()
                        .id_salt("server_logs_scroll")
                        .stick_to_bottom(shell.auto_scroll_logs)
                        .auto_shrink([false, false])
                        .max_height(520.0)
                        .show(ui, |ui| {
                            if shell.log_cache.is_empty() {
                                muted(ui, pal, tr(zh, "（暂无日志）", "(no logs yet)"));
                            }
                            for entry in shell.log_cache.iter().skip(skip) {
                                let color = match entry.level {
                                    LogLevel::Info => pal.text_soft,
                                    LogLevel::Warn => pal.warn_yellow,
                                    LogLevel::Error => pal.danger_red,
                                };
                                ui.label(
                                    RichText::new(&entry.text)
                                        .monospace()
                                        .size(12.0)
                                        .color(color),
                                );
                            }
                        });
                });
        },
    );
    vec![r.min.y]
}
