//! 模型管理页：扫描 `.basalt`（单模型），无路由/多模型配置。

use crate::config::settings::AppSettings;
use crate::model_download::{self, DownloadState, HfFile, HfModel, ModelDownloadHandle};
use crate::theme::Palette;
use crate::ui::common::{error, format_size, muted, progress_bar, tr};
use crate::ui::widgets::{
    figma_auto_pill, figma_card, figma_chip_group, figma_field_header, figma_input_box,
};
use egui::{Align2, CornerRadius, FontId, Pos2, RichText, Sense, Stroke, Ui};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `(请求使用的来源是否镜像, 模型列表状态)`；来源用于丢弃切换前的过期结果
type ModelsSlot = Arc<Mutex<(Option<bool>, Load<Vec<HfModel>>)>>;
/// `(仓库 id + 来源是否镜像, 文件列表状态)`；用于丢弃过期请求结果
type FilesSlot = Arc<Mutex<(Option<(String, bool)>, Load<Vec<HfFile>>)>>;

/// 模型目录页的下载区运行时状态（不持久化，挂在 ShellState 上）
pub struct ModelDownloadUi {
    pub handle: ModelDownloadHandle,
    models: ModelsSlot,
    files: FilesSlot,
    selected_repo: Option<String>,
    selected_file: Option<String>,
    last_done_dest: Option<PathBuf>,
}

impl Default for ModelDownloadUi {
    fn default() -> Self {
        Self {
            handle: ModelDownloadHandle::default(),
            models: Arc::new(Mutex::new((None, Load::NotLoaded))),
            files: Arc::new(Mutex::new((None, Load::NotLoaded))),
            selected_repo: None,
            selected_file: None,
            last_done_dest: None,
        }
    }
}

#[derive(Clone)]
enum Load<T> {
    NotLoaded,
    Loading,
    Ready(T),
    Failed(String),
}

fn spawn_models_fetch(slot: &ModelsSlot, use_mirror: bool) {
    if let Ok(mut g) = slot.lock() {
        *g = (Some(use_mirror), Load::Loading);
    }
    let slot = Arc::clone(slot);
    std::thread::spawn(move || {
        let res = model_download::fetch_models(use_mirror);
        if let Ok(mut g) = slot.lock() {
            if g.0 == Some(use_mirror) {
                g.1 = match res {
                    Ok(v) => Load::Ready(v),
                    Err(e) => Load::Failed(e),
                };
            }
        }
    });
}

fn spawn_files_fetch(slot: &FilesSlot, repo: &str, use_mirror: bool) {
    let key = (repo.to_string(), use_mirror);
    if let Ok(mut g) = slot.lock() {
        *g = (Some(key.clone()), Load::Loading);
    }
    let slot = Arc::clone(slot);
    std::thread::spawn(move || {
        let res = model_download::fetch_files(&key.0, use_mirror);
        if let Ok(mut g) = slot.lock() {
            if g.0.as_ref() == Some(&key) {
                g.1 = match res {
                    Ok(v) => Load::Ready(v),
                    Err(e) => Load::Failed(e),
                };
            }
        }
    });
}

fn fmt_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// 有效模型目录：优先 model_dir；否则 caldera_root/models；再否则 exe 同级 models
fn models_dir(settings: &AppSettings) -> PathBuf {
    if !settings.model_dir.as_os_str().is_empty() {
        settings.model_dir.clone()
    } else if !settings.caldera_root.as_os_str().is_empty() {
        settings.caldera_root.join("models")
    } else {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.to_path_buf()))
            .unwrap_or_default()
            .join("models")
    }
}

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
    dl: &mut ModelDownloadUi,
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
            let dir = models_dir(settings);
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
                    let models = models_dir(settings);
                    if !models.as_os_str().is_empty() {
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

    // ── 下载模型 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "下载模型", "Download models"),
        pal,
        card_w,
        |ui| {
            render_download_card(ui, pal, settings, dl, inner_w, zh);
        },
    );
    tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 可用模型 ──
    let dir = models_dir(settings);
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

fn render_download_card(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    dl: &mut ModelDownloadUi,
    inner_w: f32,
    zh: bool,
) {
    figma_field_header(
        ui,
        &tr(zh, "模型来源", "Model source"),
        Some(if zh {
            "作者 florian862-art 的 Basalt 模型；切换来源后模型列表、文件信息与下载均使用所选源"
        } else {
            "Basalt models by florian862-art; switching source applies to model list, files and downloads"
        }),
        pal,
    );
    ui.add_space(6.0);
    let use_mirror = settings.model_download_use_mirror;
    let source_opts = [
        (model_download::BASE_OFFICIAL, !use_mirror),
        (model_download::BASE_MIRROR, use_mirror),
    ];
    if let Some(idx) = figma_chip_group(
        ui,
        ui.id().with("model_dl_source_chips"),
        &source_opts,
        pal,
    ) {
        let next = idx == 1;
        if next != use_mirror {
            settings.model_download_use_mirror = next;
            if dl.handle.is_busy() {
                dl.handle.request_cancel();
            }
            dl.selected_repo = None;
            dl.selected_file = None;
            dl.last_done_dest = None;
            if let Ok(mut g) = dl.files.lock() {
                *g = (None, Load::NotLoaded);
            }
        }
    }
    let use_mirror = settings.model_download_use_mirror;
    ui.add_space(10.0);

    let need_models_fetch = dl
        .models
        .lock()
        .map(|g| g.0 != Some(use_mirror))
        .unwrap_or(false);
    if need_models_fetch {
        spawn_models_fetch(&dl.models, use_mirror);
    }
    let models_state = dl
        .models
        .lock()
        .map(|g| g.1.clone())
        .unwrap_or(Load::NotLoaded);
    let mut selected: Option<HfFile> = None;

    match models_state {
        Load::NotLoaded | Load::Loading => {
            if matches!(&models_state, Load::NotLoaded) {
                spawn_models_fetch(&dl.models, use_mirror);
            }
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0).color(pal.accent));
                ui.label(
                    RichText::new(tr(zh, "正在获取模型列表…", "Loading models…"))
                        .size(12.5)
                        .color(pal.text_muted),
                );
            });
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        Load::Failed(e) => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                error(
                    ui,
                    pal,
                    format!(
                        "{}: {}",
                        tr(zh, "获取模型列表失败", "Failed to load models"),
                        e
                    ),
                );
                if figma_auto_pill(
                    ui,
                    ui.id().with("model_dl_retry_models"),
                    &tr(zh, "重试", "Retry"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    spawn_models_fetch(&dl.models, use_mirror);
                }
            });
        }
        Load::Ready(list) => {
            // 保证始终有选中的仓库
            let repo_valid = dl
                .selected_repo
                .as_ref()
                .map(|r| list.iter().any(|m| &m.id == r))
                .unwrap_or(false);
            if !repo_valid {
                dl.selected_repo = list.first().map(|m| m.id.clone());
                dl.selected_file = None;
                dl.last_done_dest = None;
            }

            // 模型列表（完整显示，不使用滚动条）
            let row_h = 34.0;
            for m in &list {
                let is_sel = dl.selected_repo.as_deref() == Some(m.id.as_str());
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(inner_w, row_h), Sense::click());
                let draw = if is_sel {
                    pal.pill_dark
                } else if resp.hovered() {
                    pal.bg_hover
                } else {
                    pal.bg_input
                };
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(9), draw);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(9),
                    Stroke::new(
                        1.0,
                        if is_sel {
                            pal.accent
                        } else {
                            pal.border_input
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                let tc = if is_sel {
                    pal.pill_text()
                } else {
                    pal.text_primary
                };
                p.text(
                    Pos2::new(rect.left() + 12.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    m.short_name(),
                    FontId::proportional(13.0),
                    tc,
                );
                let meta = if zh {
                    format!("{} 次下载 · {} 赞", fmt_count(m.downloads), fmt_count(m.likes))
                } else {
                    format!("{} downloads · {} likes", fmt_count(m.downloads), fmt_count(m.likes))
                };
                p.text(
                    Pos2::new(rect.right() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    meta,
                    FontId::proportional(11.5),
                    if is_sel {
                        pal.pill_text()
                    } else {
                        pal.text_muted
                    },
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && !is_sel {
                    dl.selected_repo = Some(m.id.clone());
                    dl.selected_file = None;
                    dl.last_done_dest = None;
                }
                ui.add_space(6.0);
                }

            // 文件（变体）列表
            if let Some(repo) = dl.selected_repo.clone() {
                ui.add_space(10.0);
                figma_field_header(
                    ui,
                    &tr(zh, "模型文件（变体）", "Model file (variant)"),
                    None,
                    pal,
                );
                ui.add_space(6.0);
                let files_state = dl
                    .files
                    .lock()
                    .ok()
                    .and_then(|g| {
                        if g.0
                            .as_ref()
                            .map(|(r, m)| r == &repo && *m == use_mirror)
                            .unwrap_or(false)
                        {
                            Some(g.1.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap_or(Load::NotLoaded);
                match files_state {
                    Load::NotLoaded => {
                        spawn_files_fetch(&dl.files, &repo, use_mirror);
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(14.0).color(pal.accent));
                            ui.label(
                                RichText::new(tr(zh, "正在获取文件列表…", "Loading files…"))
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.ctx().request_repaint_after(Duration::from_millis(150));
                    }
                    Load::Loading => {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(14.0).color(pal.accent));
                            ui.label(
                                RichText::new(tr(zh, "正在获取文件列表…", "Loading files…"))
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.ctx().request_repaint_after(Duration::from_millis(150));
                    }
                    Load::Failed(e) => {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            error(
                                ui,
                                pal,
                                format!(
                                    "{}: {}",
                                    tr(zh, "获取文件列表失败", "Failed to load files"),
                                    e
                                ),
                            );
                            if figma_auto_pill(
                                ui,
                                ui.id().with("model_dl_retry_files"),
                                &tr(zh, "重试", "Retry"),
                                false,
                                true,
                                pal,
                            )
                            .clicked()
                            {
                                spawn_files_fetch(&dl.files, &repo, use_mirror);
                            }
                        });
                    }
                    Load::Ready(files) => {
                        if let Some(sel_f) = &dl.selected_file {
                            if !files.iter().any(|f| &f.path == sel_f) {
                                dl.selected_file = None;
                            }
                        }
                        let sel_now = dl.selected_file.clone();
                        for f in &files {
                            let is_sel =
                                sel_now.as_deref() == Some(f.path.as_str());
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(inner_w, 32.0),
                                Sense::click(),
                            );
                            let draw = if is_sel {
                                pal.pill_dark
                            } else if resp.hovered() {
                                pal.bg_hover
                            } else {
                                pal.bg_input
                            };
                            let p = ui.painter();
                            p.rect_filled(rect, CornerRadius::same(8), draw);
                            p.rect_stroke(
                                rect,
                                CornerRadius::same(8),
                                Stroke::new(
                                    1.0,
                                    if is_sel {
                                        pal.accent
                                    } else {
                                        pal.border_input
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            p.text(
                                Pos2::new(rect.left() + 12.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                f.display_name(),
                                FontId::proportional(12.5),
                                if is_sel {
                                    pal.pill_text()
                                } else {
                                    pal.text_primary
                                },
                            );
                            p.text(
                                Pos2::new(rect.right() - 12.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                format_size(f.size),
                                FontId::proportional(11.5),
                                if is_sel {
                                    pal.pill_text()
                                } else {
                                    pal.text_muted
                                },
                            );
                            if resp.hovered() {
                                ui.ctx()
                                    .set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                dl.selected_file = Some(f.path.clone());
                            }
                            ui.add_space(6.0);
                            }
                        selected = files
                            .iter()
                            .find(|f| dl.selected_file.as_deref() == Some(f.path.as_str()))
                            .cloned();
                    }
                }
            }
        }
    }

    // 下载按钮 / 进度条
    ui.add_space(12.0);
    let snap = dl.handle.snapshot();
    let busy = snap.state == DownloadState::Downloading;
    if busy {
        let frac = if snap.total > 0 {
            (snap.done as f64 / snap.total as f64) as f32
        } else {
            0.0
        };
        let label = if snap.total > 0 {
            format!(
                "{:.1}% · {} / {}",
                frac * 100.0,
                format_size(snap.done),
                format_size(snap.total)
            )
        } else {
            format_size(snap.done)
        };
        progress_bar(ui, pal, frac, inner_w.clamp(260.0, 560.0), &label);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            muted(
                ui,
                pal,
                format!(
                    "{}: {} · {}/s",
                    tr(zh, "正在下载", "Downloading"),
                    snap.file.rsplit('/').next().unwrap_or(&snap.file),
                    format_size(snap.speed_bps.max(0.0) as u64)
                ),
            );
            if figma_auto_pill(
                ui,
                ui.id().with("model_dl_cancel"),
                &tr(zh, "取消", "Cancel"),
                false,
                true,
                pal,
            )
            .clicked()
            {
                dl.handle.request_cancel();
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let can_dl = selected.is_some() && dl.selected_repo.is_some();
            if figma_auto_pill(
                ui,
                ui.id().with("model_dl_start"),
                &tr(zh, "下载", "Download"),
                true,
                can_dl,
                pal,
            )
            .clicked()
            {
                if let (Some(repo), Some(f)) = (dl.selected_repo.clone(), selected.clone()) {
                    let dir = models_dir(settings);
                    let _ = std::fs::create_dir_all(&dir);
                    dl.last_done_dest = None;
                    dl.handle.start(repo, f.path.clone(), f.size, dir, use_mirror);
                }
            }
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "下载到模型目录；支持断点续传，取消或失败后再次点击下载即可继续",
                    "Saved to the model folder; resumable — click Download again after cancel/failure",
                ),
            );
        });
        match &snap.state {
            DownloadState::Done => {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        tr(zh, "下载完成", "Download complete"),
                        snap.dest.display()
                    ))
                    .size(12.5)
                    .color(pal.ok_green),
                );
                if dl.last_done_dest.as_deref() != Some(snap.dest.as_path()) {
                    dl.last_done_dest = Some(snap.dest.clone());
                    if snap.dest.is_file() {
                        settings.model_path = snap.dest.clone();
                    }
                }
            }
            DownloadState::Cancelled => {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{} {} · {}",
                        tr(zh, "已取消，已下载", "Cancelled, downloaded"),
                        format_size(snap.done),
                        tr(zh, "再次点击下载将从断点继续", "click Download again to resume")
                    ))
                    .size(12.0)
                    .color(pal.warn_yellow),
                );
            }
            DownloadState::Error(e) => {
                ui.add_space(6.0);
                error(
                    ui,
                    pal,
                    format!(
                        "{}: {}（{}）",
                        tr(zh, "下载失败", "Download failed"),
                        e,
                        tr(
                            zh,
                            "已下载部分已保留，再次点击下载可续传",
                            "partial data kept, click Download to resume"
                        )
                    ),
                );
            }
            _ => {}
        }
    }
}
