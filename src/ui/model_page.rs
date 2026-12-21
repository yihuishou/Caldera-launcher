//! 模型管理页：扫描 `.basalt`（单模型），无路由/多模型配置。

use crate::config::settings::AppSettings;
use crate::theme::Palette;
use crate::ui::common::{format_size, muted, tr};
use crate::ui::widgets::{
    figma_auto_pill, figma_card, figma_field_header, figma_input_box,
};
use egui::{Align2, CornerRadius, FontId, Pos2, RichText, Sense, Stroke, Ui};
use std::path::PathBuf;

fn scan_dir(dir: &std::path::Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_basalt = path
            .extension()
            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("basalt"))
            .unwrap_or(false);
        if !is_basalt {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push((path, size));
    }
    out.sort_by(|a, b| a.0.file_name().cmp(&b.0.file_name()));
    out
}

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let inner_w = (card_w - 118.0).max(320.0);

    // ── 模型目录 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "模型目录", "Model folder"),
        pal,
        card_w,
        |ui| {
            let dir = if settings.model_dir.as_os_str().is_empty() {
                settings.caldera_root.join("models")
            } else {
                settings.model_dir.clone()
            };
            let mut dir_s = dir.to_string_lossy().to_string();
            figma_field_header(
                ui,
                &tr(zh, "扫描目录", "Scan folder"),
                Some(if zh {
                    "仅扫描 .basalt 单文件模型；视觉/分词器/模板/drafter 均内置于模型文件"
                } else {
                    "Scans .basalt single-file models only; vision/tokenizer/template/drafter are built in"
                }),
                pal,
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let input_w = (inner_w - 310.0).clamp(180.0, 420.0);
                if figma_input_box(
                    ui,
                    ui.id().with("model_dir_input"),
                    &mut dir_s,
                    input_w,
                    if zh {
                        "包含 .basalt 文件的目录"
                    } else {
                        "folder with .basalt files"
                    },
                    pal,
                ) {
                    settings.model_dir = PathBuf::from(dir_s.trim());
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("model_dir_browse"),
                    &tr(zh, "浏览…", "Browse…"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        settings.model_dir = d;
                    }
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("model_dir_create"),
                    &tr(zh, "创建模型目录", "Create folder"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    // 程序主目录（未配置 caldera_root 时用 exe 所在目录）下创建 models
                    let root = if settings.caldera_root.as_os_str().is_empty() {
                        std::env::current_exe()
                            .ok()
                            .and_then(|e| e.parent().map(|p| p.to_path_buf()))
                            .unwrap_or_default()
                    } else {
                        settings.caldera_root.clone()
                    };
                    if !root.as_os_str().is_empty() {
                        let models = root.join("models");
                        if !models.is_dir() {
                            let _ = std::fs::create_dir_all(&models);
                        }
                        if models.is_dir() && settings.model_dir.as_os_str().is_empty() {
                            settings.model_dir = models;
                        }
                    }
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("model_pick_file"),
                    &tr(zh, "手动选文件…", "Pick file…"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(f) = rfd::FileDialog::new()
                        .add_filter("Caldera model", &["basalt"])
                        .pick_file()
                    {
                        settings.model_path = f;
                    }
                }
            });
        },
    );
    tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 可用模型 ──
    let dir = if settings.model_dir.as_os_str().is_empty() {
        settings.caldera_root.join("models")
    } else {
        settings.model_dir.clone()
    };
    let files = scan_dir(&dir);
    let (r, _) = figma_card(
        ui,
        &tr(zh, "可用模型", "Available models"),
        pal,
        card_w,
        |ui| {
            if files.is_empty() {
                muted(
                    ui,
                    pal,
                    format!(
                        "{}: {}",
                        tr(zh, "目录中没有 .basalt 文件", "No .basalt files in"),
                        dir.display()
                    ),
                );
                return;
            }
            for (idx, (path, size)) in files.iter().enumerate() {
                let selected = &settings.model_path == path;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(inner_w, 60.0), Sense::click());
                let draw = if selected {
                    pal.pill_dark
                } else if resp.hovered() {
                    pal.bg_hover
                } else {
                    pal.bg_input
                };
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(11), draw);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(11),
                    Stroke::new(
                        1.0,
                        if selected {
                            pal.accent
                        } else {
                            pal.border_input
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let title_col = if selected && pal.dark {
                    egui::Color32::WHITE
                } else {
                    pal.text_primary
                };
                let sub_col = if selected && pal.dark {
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 165)
                } else {
                    pal.text_muted
                };
                p.text(
                    Pos2::new(rect.left() + 14.0, rect.top() + 20.0),
                    Align2::LEFT_CENTER,
                    &name,
                    FontId::proportional(14.0),
                    title_col,
                );
                p.text(
                    Pos2::new(rect.left() + 14.0, rect.top() + 42.0),
                    Align2::LEFT_CENTER,
                    path.display().to_string(),
                    FontId::proportional(11.0),
                    sub_col,
                );
                p.text(
                    Pos2::new(rect.right() - 14.0, rect.top() + 20.0),
                    Align2::RIGHT_CENTER,
                    format_size(*size),
                    FontId::proportional(12.0),
                    sub_col,
                );
                let tag = if selected {
                    tr(zh, "已选择", "Selected")
                } else {
                    tr(zh, "选择", "Select")
                };
                p.text(
                    Pos2::new(rect.right() - 14.0, rect.top() + 42.0),
                    Align2::RIGHT_CENTER,
                    tag,
                    FontId::proportional(12.0),
                    if selected { pal.accent } else { pal.text_soft },
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    settings.model_path = path.clone();
                }
                let _ = idx;
                ui.add_space(8.0);
            }
        },
    );
    tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 当前模型 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "当前模型", "Current model"),
        pal,
        card_w,
        |ui| {
            if settings.model_path.as_os_str().is_empty() {
                muted(ui, pal, tr(zh, "（未选择模型）", "(no model selected)"));
                return;
            }
            let exists = settings.model_path.is_file();
            let size = std::fs::metadata(&settings.model_path)
                .map(|m| m.len())
                .unwrap_or(0);
            egui::Frame::NONE
                .fill(pal.bg_input)
                .corner_radius(CornerRadius::same(11))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(inner_w - 28.0);
                    ui.label(
                        RichText::new(settings.model_path.display().to_string())
                            .size(13.0)
                            .color(if exists {
                                pal.text_primary
                            } else {
                                pal.danger_red
                            }),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr(zh, "大小", "Size"),
                                format_size(size)
                            ))
                            .size(12.0)
                            .color(pal.text_muted),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr(zh, "状态", "State"),
                                if exists {
                                    tr(zh, "文件存在", "exists")
                                } else {
                                    tr(zh, "文件不存在", "missing")
                                }
                            ))
                            .size(12.0)
                            .color(if exists {
                                pal.ok_green
                            } else {
                                pal.danger_red
                            }),
                        );
                    });
                });
            ui.add_space(10.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "运行中可在「启动」页或 /v1/models 查看 context_length 等元数据。",
                    "When running, metadata such as context_length is listed by /v1/models.",
                ),
            );
        },
    );
    tops.push(r.min.y);

    tops
}
