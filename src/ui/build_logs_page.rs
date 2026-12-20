//! 编译日志页（保留）：展示 build.rs 的 BuildLog 环形缓冲。

use crate::build::BuildHandle;
use crate::engine::server::LogLevel;
use crate::theme::Palette;
use crate::ui::common::{muted, tr};
use crate::ui::widgets::{figma_auto_pill, figma_card};
use egui::{RichText, Ui};

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    build_handle: &BuildHandle,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let log = build_handle.log();
    let lines = log.snapshot();

    let (r, _) = figma_card(
        ui,
        &tr(zh, "编译日志", "Build logs"),
        pal,
        card_w,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if figma_auto_pill(
                    ui,
                    ui.id().with("build_logs_copy"),
                    &tr(zh, "复制全部", "Copy all"),
                    false,
                    !lines.is_empty(),
                    pal,
                )
                .clicked()
                {
                    let all = lines
                        .iter()
                        .map(|l| l.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.ctx().copy_text(all);
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("build_logs_clear"),
                    &tr(zh, "清空", "Clear"),
                    false,
                    !lines.is_empty(),
                    pal,
                )
                .clicked()
                {
                    log.clear();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    muted(
                        ui,
                        pal,
                        format!("{}: {}", tr(zh, "行数", "Lines"), lines.len()),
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
                    let skip = lines.len().saturating_sub(1500);
                    egui::ScrollArea::vertical()
                        .id_salt("build_logs_scroll")
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .max_height(540.0)
                        .show(ui, |ui| {
                            if lines.is_empty() {
                                muted(ui, pal, tr(zh, "（暂无编译日志）", "(no build logs yet)"));
                            }
                            for entry in lines.iter().skip(skip) {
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
