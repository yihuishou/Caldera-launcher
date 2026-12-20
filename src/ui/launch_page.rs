//! 启动页：服务状态、快速启停、预设应用与运行时摘要（参考 Figma 工作台卡片风格）。

use crate::caldera::command::probe_host;
use crate::caldera::runtime::RuntimeInfo;
use crate::config::settings::AppSettings;
use crate::engine::server::{ServerManager, ServerState};
use crate::theme::Palette;
use crate::ui::common::{error, muted, open_url, progress_bar, status_chip, tr};
use crate::ui::widgets::{figma_auto_pill, figma_card, figma_chip_group};
use crate::ui::workbench::ShellState;
use egui::{RichText, Ui};

fn info_row(ui: &mut Ui, pal: &Palette, label: &str, value: &str, danger: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(
            RichText::new(label)
                .size(13.0)
                .color(pal.text_muted),
        );
        ui.label(
            RichText::new(value)
                .size(13.0)
                .color(if danger {
                    pal.danger_red
                } else {
                    pal.text_primary
                }),
        );
    });
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    manager: &mut ServerManager,
    runtime: &RuntimeInfo,
    shell: &mut ShellState,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let snap = manager.snapshot();
    let active = manager.is_active();
    let mut tops = Vec::new();

    // ── 服务状态 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "服务状态", "Server status"),
        pal,
        card_w,
        |ui| {
            let state_color = match &snap.state {
                ServerState::Ready => pal.ok_green,
                ServerState::Loading | ServerState::Starting | ServerState::Swapping => {
                    pal.warn_yellow
                }
                ServerState::Error(_) => pal.danger_red,
                _ => pal.text_muted,
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                status_chip(ui, pal, &snap.state.label(zh), state_color);
                let model = snap
                    .model_name
                    .clone()
                    .or_else(|| {
                        settings
                            .model_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                    })
                    .unwrap_or_else(|| tr(zh, "未选择模型", "No model selected"));
                ui.label(
                    RichText::new(model)
                        .size(15.0)
                        .color(pal.text_soft),
                );
            });

            if let ServerState::Loading = snap.state {
                ui.add_space(10.0);
                let pct = snap.percent.unwrap_or(0.0).clamp(0.0, 100.0);
                progress_bar(
                    ui,
                    pal,
                    pct / 100.0,
                    (ui.available_width() * 0.72).clamp(220.0, 420.0),
                    &format!("{pct:.0}%"),
                );
            }
            if let ServerState::Error(e) = &snap.state {
                ui.add_space(8.0);
                error(ui, pal, e);
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if active {
                    if figma_auto_pill(
                        ui,
                        ui.id().with("launch_stop_btn"),
                        &tr(zh, "停止服务", "Stop server"),
                        true,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        manager.stop();
                    }
                    if figma_auto_pill(
                        ui,
                        ui.id().with("launch_web_ui_active"),
                        &tr(zh, "打开 Web UI", "Open Web UI"),
                        false,
                        manager.is_ready(),
                        pal,
                    )
                    .clicked()
                    {
                        let url =
                            format!("http://{}:{}/", probe_host(&settings.host), settings.port);
                        open_url(&url);
                    }
                } else {
                    if figma_auto_pill(
                        ui,
                        ui.id().with("launch_start_btn"),
                        &tr(zh, "启动服务", "Start server"),
                        true,
                        runtime.bin_ok,
                        pal,
                    )
                    .clicked()
                    {
                        let _ = manager.start(settings);
                    }
                    if figma_auto_pill(
                        ui,
                        ui.id().with("launch_web_ui_idle"),
                        &tr(zh, "打开 Web UI", "Open Web UI"),
                        false,
                        manager.is_ready(),
                        pal,
                    )
                    .clicked()
                    {
                        let url =
                            format!("http://{}:{}/", probe_host(&settings.host), settings.port);
                        open_url(&url);
                    }
                }
            });

            if !runtime.bin_ok {
                ui.add_space(8.0);
                error(
                    ui,
                    pal,
                    tr(
                        zh,
                        "未检测到 Caldera 运行时：请到「服务」页设置根目录（含 bin/basalt、serve/ 的目录）。",
                        "Caldera runtime not detected: set the root directory on the Server page.",
                    ),
                );
            }

            ui.add_space(12.0);
            info_row(
                ui,
                pal,
                &tr(zh, "监听地址", "Endpoint"),
                &format!("http://{}:{}", settings.host, settings.port),
                false,
            );
            let model_path = if settings.model_path.as_os_str().is_empty() {
                tr(zh, "（未选择）", "(none)")
            } else {
                settings.model_path.display().to_string()
            };
            info_row(ui, pal, &tr(zh, "模型", "Model"), &model_path, false);
        },
    );
    tops.push(r.min.y);

    ui.add_space(18.0);

    // ── 快速预设 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "快速预设", "Quick presets"),
        pal,
        card_w,
        |ui| {
            if settings.presets.is_empty() {
                muted(
                    ui,
                    pal,
                    tr(
                        zh,
                        "暂无预设：在「预设」页可保存当前配置为预设。",
                        "No presets yet: save the current settings on the Presets page.",
                    ),
                );
                return;
            }
            let labels: Vec<String> = settings
                .presets
                .iter()
                .map(|p| {
                    let model = p
                        .model_path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if model.is_empty() {
                        p.name.clone()
                    } else {
                        format!("{} · {}", p.name, model)
                    }
                })
                .collect();
            let active_idx = shell.active_preset_index(settings);
            let options: Vec<(&str, bool)> = labels
                .iter()
                .enumerate()
                .map(|(i, l)| (l.as_str(), Some(i) == active_idx))
                .collect();
            if let Some(idx) =
                figma_chip_group(ui, ui.id().with("launch_preset_chips"), &options, pal)
            {
                shell.select_preset(settings, idx);
            }
            ui.add_space(10.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "点击预设即应用 host / port / 模型 / 别名 / API Key / Caldera 参数与高级参数。",
                    "Click a preset to apply host/port/model/alias/API key/Caldera params/extra args.",
                ),
            );
        },
    );
    tops.push(r.min.y);

    ui.add_space(18.0);

    // ── 运行时摘要 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "运行时", "Runtime"),
        pal,
        card_w,
        |ui| {
            let root = if runtime.root.as_os_str().is_empty() {
                tr(zh, "未定位", "not located")
            } else {
                runtime.root.display().to_string()
            };
            info_row(ui, pal, &tr(zh, "根目录", "Root"), &root, runtime.root.as_os_str().is_empty());

            let version = if runtime.bin_ok {
                if runtime.version.is_empty() {
                    "basalt OK".to_string()
                } else {
                    runtime.version.clone()
                }
            } else {
                tr(zh, "缺少 bin/basalt", "bin/basalt missing")
            };
            info_row(ui, pal, &tr(zh, "引擎", "Engine"), &version, !runtime.bin_ok);

            let serve_state = if runtime.serve_ok {
                tr(zh, "就绪", "OK")
            } else {
                tr(zh, "缺少 serve/server.py", "serve/server.py missing")
            };
            info_row(
                ui,
                pal,
                &tr(zh, "serve/ 目录", "serve/ folder"),
                &serve_state,
                !runtime.serve_ok,
            );

            let flags = if runtime.flags.is_empty() {
                tr(zh, "未探测", "not probed")
            } else {
                format!("{} {}", runtime.flags.len(), tr(zh, "个 flag", "flags"))
            };
            info_row(ui, pal, &tr(zh, "引擎 flag", "Engine flags"), &flags, false);

            let python = runtime
                .python
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| tr(zh, "自动（.venv / 系统 python）", "auto (.venv / system python)"));
            info_row(ui, pal, &tr(zh, "Python", "Python"), &python, false);
        },
    );
    tops.push(r.min.y);

    tops
}
