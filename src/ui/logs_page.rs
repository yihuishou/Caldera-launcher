//! 服务日志页与通用日志卡片：与参考启动器一致的工具栏、按视口自适应的高度与拖选自动滚动。

use crate::config::settings::AppSettings;
use crate::engine::server::{LogEntry, LogLevel, ServerManager, ServerState};
use crate::theme::Palette;
use crate::ui::common::tr;
use crate::ui::widgets::{figma_auto_pill, figma_card, figma_drag_value, figma_toggle_row};
use crate::ui::workbench::ShellState;
use egui::{FontId, Frame, Id, Rect, RichText, ScrollArea, Stroke, TextEdit, Ui};
use std::path::Path;

/// 通用日志卡片（工具栏 + 按窗口高度自适应铺满的日志框）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_log_card(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    zh: bool,
    title: &str,
    logs: &[LogEntry],
    progress: f32,
    scroll_salt: &'static str,
    card_w: f32,
    log_file: Option<&Path>,
) -> (Vec<f32>, bool) {
    let mut tops = Vec::new();
    let mut clear_clicked = false;
    let card_top_y = ui.cursor().top();
    let (r_card, _) = figma_card(ui, title, pal, card_w, |ui| {
        let auto_scroll_before = settings.auto_scroll_logs;

        let slice: &[LogEntry] =
            if settings.max_log_lines > 0 && logs.len() > settings.max_log_lines as usize {
                &logs[logs.len() - settings.max_log_lines as usize..]
            } else {
                logs
            };

        let mut full_text = String::new();
        for entry in slice {
            let prefix = match entry.level {
                LogLevel::Info => "",
                LogLevel::Warn => "[WARN] ",
                LogLevel::Error => "[ERR] ",
            };
            full_text.push_str(prefix);
            full_text.push_str(&entry.text);
            full_text.push('\n');
        }

        let now_t = ui.ctx().input(|i| i.time);
        let copy_flash_id = ui.id().with((scroll_salt, "copy_flash"));
        let copy_flashed = ui
            .ctx()
            .data(|d| d.get_temp::<f64>(copy_flash_id))
            .is_some_and(|until| now_t < until);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
            if figma_auto_pill(
                ui,
                ui.id().with((scroll_salt, "clear")),
                &tr(zh, "清空日志", "Clear Logs"),
                false,
                true,
                pal,
            )
            .clicked()
            {
                clear_clicked = true;
            }

            let copy_lbl = if copy_flashed {
                tr(zh, "已复制", "Copied")
            } else {
                tr(zh, "复制日志", "Copy Logs")
            };
            if figma_auto_pill(
                ui,
                ui.id().with((scroll_salt, "copy_all")),
                &copy_lbl,
                copy_flashed,
                !full_text.is_empty(),
                pal,
            )
            .clicked()
            {
                ui.ctx().copy_text(full_text.clone());
                ui.ctx()
                    .data_mut(|d| d.insert_temp(copy_flash_id, now_t + 1.8));
            }

            ui.label(
                RichText::new(tr(zh, "最大显示行数:", "Max log lines:"))
                    .size(13.0)
                    .color(pal.text_soft),
            );
            let mut max_lines = settings.max_log_lines;
            if figma_drag_value(
                ui,
                ui.id().with((scroll_salt, "max_lines")),
                &mut max_lines,
                -1..=10000,
                1.0,
                88.0,
                "",
                pal,
            ) {
                settings.max_log_lines = max_lines;
            }

            if let Some(path) = log_file {
                if figma_auto_pill(
                    ui,
                    ui.id().with((scroll_salt, "open_log_file")),
                    &tr(zh, "打开日志文件", "Open Log File"),
                    false,
                    path.is_file(),
                    pal,
                )
                .clicked()
                {
                    crate::ui::common::open_path(path);
                }
                if let Some(dir) = path.parent() {
                    if figma_auto_pill(
                        ui,
                        ui.id().with((scroll_salt, "open_log_dir")),
                        &tr(zh, "打开日志目录", "Open Log Folder"),
                        false,
                        dir.is_dir(),
                        pal,
                    )
                    .clicked()
                    {
                        crate::ui::common::open_path(dir);
                    }
                }
                ui.label(
                    RichText::new(tr(
                        zh,
                        "完整日志已同步写入文件",
                        "Full logs are also saved to file",
                    ))
                    .size(12.0)
                    .color(pal.text_muted),
                )
                .on_hover_text(path.display().to_string());
            } else {
                ui.label(
                    RichText::new(tr(
                        zh,
                        "日志仅在当前会话中保留",
                        "Logs are only kept for the current session",
                    ))
                    .size(12.0)
                    .color(pal.text_muted),
                );
            }

            if progress > 0.0 {
                let frac = progress.clamp(0.0, 1.0);
                ui.label(
                    RichText::new(tr(zh, "预填充进度", "Pre-fill progress"))
                        .size(12.5)
                        .color(pal.text_soft),
                );
                let (bar_rect, _) =
                    ui.allocate_exact_size(egui::vec2(130.0, 18.0), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(bar_rect, egui::CornerRadius::same(9), pal.bg_input);
                p.rect_stroke(
                    bar_rect,
                    egui::CornerRadius::same(9),
                    Stroke::new(1.0, pal.border_input),
                    egui::StrokeKind::Inside,
                );
                let fill_w = (bar_rect.width() * frac).max(6.0);
                p.rect_filled(
                    Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, 18.0)),
                    egui::CornerRadius::same(9),
                    pal.accent,
                );
                p.text(
                    bar_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{:.0}%", frac * 100.0),
                    FontId::proportional(11.0),
                    egui::Color32::WHITE,
                );
            }

            figma_toggle_row(
                ui,
                ui.id().with((scroll_salt, "auto_scroll")),
                &mut settings.auto_scroll_logs,
                &tr(zh, "自动滚动到最新日志", "Auto-scroll to latest logs"),
                None,
                pal,
            );
        });

        let should_scroll_to_bottom = !auto_scroll_before && settings.auto_scroll_logs;

        ui.add_space(10.0);

        if settings.max_log_lines != 0 {
            // 按实测卡片顶部/工具栏已占用高度自适应计算日志区高度，保证卡片完整落在窗口内且外层不出现滚动条
            let win_h = ui.ctx().content_rect().height();
            let consumed_above_box = (ui.cursor().top() - card_top_y).max(90.0);
            // 128(顶栏) + 20(底边距) + 24(内框上下边距) + 30(卡片底边距) + 26(余量，覆盖真实字体/样式度量差异)
            // 留足余量确保内容高度严格小于视口，避免外层工作台滚动区出现可滚动量，滚轮在日志框边界连锁时带动整页抖动
            let log_h = (win_h - consumed_above_box - 228.0).max(180.0);
            let mut viewport_rect = Rect::NOTHING;
            let drag_id = Id::new((scroll_salt, "drag_scroll_y"));
            let pending_drag_y = ui.ctx().data(|d| d.get_temp::<f32>(drag_id));
            Frame::NONE
                .fill(pal.bg_input)
                .corner_radius(egui::CornerRadius::same(11))
                .stroke(Stroke::new(1.0, pal.border_input))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    let mut sa = ScrollArea::vertical()
                        .auto_shrink(false)
                        .min_scrolled_height(log_h)
                        .max_height(log_h)
                        .id_salt(scroll_salt)
                        .stick_to_bottom(settings.auto_scroll_logs);
                    if let Some(y) = pending_drag_y {
                        sa = sa.vertical_scroll_offset(y);
                    }
                    let info_col = pal.text_soft;
                    let warn_col = pal.warn_yellow;
                    let err_col = pal.danger_red;
                    let scroll_output = sa.show(ui, |ui| {
                        if should_scroll_to_bottom {
                            ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                        }

                        let mut text_slice: &str = &full_text;
                        let mut layouter =
                            |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                                let mut job = egui::text::LayoutJob::default();
                                job.wrap.max_width = wrap_width;
                                let font = egui::FontId::monospace(12.5);
                                for line in buf.as_str().split_inclusive('\n') {
                                    let col = if line.starts_with("[ERR] ") {
                                        err_col
                                    } else if line.starts_with("[WARN] ") {
                                        warn_col
                                    } else {
                                        info_col
                                    };
                                    job.append(
                                        line,
                                        0.0,
                                        egui::TextFormat::simple(font.clone(), col),
                                    );
                                }
                                ui.fonts_mut(|f| f.layout_job(job))
                            };

                        let resp = ui.add_sized(
                            egui::vec2(ui.available_width(), (log_h - 4.0).max(120.0)),
                            TextEdit::multiline(&mut text_slice)
                                .id_salt((scroll_salt, "editor"))
                                .frame(Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .layouter(&mut layouter),
                        );
                        resp.context_menu(|ui| {
                            if ui
                                .button(if zh {
                                    "复制全部日志"
                                } else {
                                    "Copy All Logs"
                                })
                                .clicked()
                            {
                                ui.ctx().copy_text(full_text.clone());
                                ui.ctx()
                                    .data_mut(|d| d.insert_temp(copy_flash_id, now_t + 1.8));
                                ui.close();
                            }
                        });
                        viewport_rect = ui.clip_rect();
                    });

                    let cur_y = scroll_output.state.clamped_offset().y;
                    let max_y = (scroll_output.content_size.y - viewport_rect.height()).max(0.0);
                    auto_scroll_on_drag(ui.ctx(), drag_id, cur_y, max_y, viewport_rect);
                });
        }
    });
    tops.push(r_card.min.y);
    (tops, clear_clicked)
}

/// 按住左键拖选时，指针接近/越过日志视口上下边缘 → 按比例推进滚动偏移。
fn auto_scroll_on_drag(
    ctx: &egui::Context,
    drag_id: Id,
    current_y: f32,
    max_y: f32,
    viewport: Rect,
) {
    if viewport == Rect::NOTHING {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    }
    let Some(pointer) = ctx.input(|i| i.pointer.interact_pos()) else {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    };
    let dragging = ctx.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging());
    if !dragging {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    }

    const EDGE: f32 = 32.0;
    const SPEED: f32 = 18.0;
    const OVERSHOOT: f32 = 96.0;

    let mut dy = 0.0;
    if pointer.y < viewport.top() + EDGE && pointer.y > viewport.top() - OVERSHOOT {
        let t = ((viewport.top() + EDGE - pointer.y) / EDGE).clamp(0.0, 1.0);
        dy = -SPEED * t;
    } else if pointer.y > viewport.bottom() - EDGE && pointer.y < viewport.bottom() + OVERSHOOT {
        let t = ((pointer.y - (viewport.bottom() - EDGE)) / EDGE).clamp(0.0, 1.0);
        dy = SPEED * t;
    }
    if dy == 0.0 {
        ctx.data_mut(|d| d.remove::<f32>(drag_id));
        return;
    }

    let next_y = (current_y + dy).clamp(0.0, max_y);
    ctx.data_mut(|d| d.insert_temp(drag_id, next_y));
    ctx.request_repaint();
}

/// 服务器日志面板：展示 `basalt serve` stdout/stderr 采集的日志。
pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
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
    let progress = if matches!(snap.state, ServerState::Loading | ServerState::Starting) {
        snap.percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0
    } else {
        0.0
    };
    let title = tr(zh, "服务日志", "Server Logs");
    let (tops, cleared) = render_log_card(
        ui,
        pal,
        settings,
        zh,
        &title,
        &shell.log_cache,
        progress,
        "server_log_scroll_area",
        card_w,
        None,
    );
    if cleared {
        manager.clear_logs();
        shell.log_cache.clear();
        shell.log_rev = manager.snapshot().log_rev;
    }
    tops
}
