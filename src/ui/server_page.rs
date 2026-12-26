//! 服务配置页：Caldera 根目录/Python、主机/端口/别名、API 安全、运行时体检。
//! 其余服务端参数（并发、KV 池、lazy、Vision、采样默认值等）在「参数」页。

use crate::caldera::runtime::{self, RuntimeInfo};
use crate::config::settings::AppSettings;
use crate::theme::Palette;
use crate::ui::common::{error, muted, tr};
use crate::ui::widgets::{
    self, figma_auto_pill, figma_card, figma_field_header, figma_input_box, figma_password_box,
};
use egui::{RichText, Ui};

#[derive(Default)]
pub struct ServerPageAction {
    pub refresh_runtime: bool,
    pub tops: Vec<f32>,
}

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    runtime: &RuntimeInfo,
    card_w: f32,
    zh: bool,
) -> ServerPageAction {
    let mut action = ServerPageAction::default();
    let inner_w = (card_w - 118.0).max(320.0);

    // ── Caldera 运行时 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "Caldera 运行环境", "Caldera runtime environment"),
        pal,
        card_w,
        |ui| {
            figma_field_header(
                ui,
                &tr(zh, "Caldera 根目录", "Caldera root directory"),
                Some(if zh {
                    "包含 bin/basalt.exe、serve/、models/ 的目录"
                } else {
                    "folder containing bin/basalt, serve/, models/"
                }),
                pal,
            );
            ui.add_space(6.0);
            let mut root = settings.caldera_root.to_string_lossy().to_string();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let input_w = (inner_w - 96.0).clamp(240.0, 560.0);
                if figma_input_box(
                    ui,
                    ui.id().with("server_root_input"),
                    &mut root,
                    input_w,
                    if zh {
                        "例如 J:\\caldera"
                    } else {
                        "e.g. J:\\caldera"
                    },
                    pal,
                ) {
                    settings.caldera_root = std::path::PathBuf::from(root.trim());
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("server_root_browse"),
                    &tr(zh, "浏览…", "Browse…"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        settings.caldera_root =
                            runtime::locate_root(&dir.to_string_lossy()).unwrap_or(dir);
                        action.refresh_runtime = true;
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if figma_auto_pill(
                    ui,
                    ui.id().with("server_root_auto"),
                    &tr(zh, "自动检测", "Auto detect"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(r) = runtime::auto_detect() {
                        settings.caldera_root = r;
                        action.refresh_runtime = true;
                    }
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("server_refresh"),
                    &tr(zh, "重新检查运行环境", "Recheck environment"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    action.refresh_runtime = true;
                }
            });
            ui.add_space(12.0);
            for line in runtime::summary_lines(runtime, zh) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (c, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        c.center(),
                        3.0,
                        if runtime.bin_ok {
                            pal.ok_green
                        } else {
                            pal.danger_red
                        },
                    );
                    ui.label(
                        RichText::new(line)
                            .size(12.5)
                            .color(if runtime.bin_ok {
                                pal.text_soft
                            } else {
                                pal.danger_red
                            }),
                    );
                });
            }
            ui.add_space(8.0);
            egui::CollapsingHeader::new(
                RichText::new(tr(
                    zh,
                    "高级：Python / GPU 设备 / 支持的 flag",
                    "Advanced: Python / devices / supported flags",
                ))
                .size(13.0)
                .color(pal.text_soft),
            )
            .default_open(false)
            .id_salt("rt_adv")
            .show(ui, |ui| {
                ui.add_space(4.0);
                figma_field_header(
                    ui,
                    &tr(zh, "Python 覆盖（--python）", "Python override (--python)"),
                    None,
                    pal,
                );
                ui.add_space(6.0);
                figma_input_box(
                    ui,
                    ui.id().with("server_py_input"),
                    &mut settings.caldera_python,
                    400.0,
                    if zh {
                        "留空 = 自动优先 .venv，其次系统 python"
                    } else {
                        "empty = auto .venv, then system python"
                    },
                    pal,
                );
                if !runtime.devices.is_empty() {
                    ui.add_space(10.0);
                    muted(
                        ui,
                        pal,
                        tr(
                            zh,
                            "GPU 设备（basalt-device --list-devices）：",
                            "GPU devices (basalt-device --list-devices):",
                        ),
                    );
                    ui.label(
                        RichText::new(&runtime.devices)
                            .monospace()
                            .size(11.5)
                            .color(pal.text_soft),
                    );
                }
                if !runtime.flags.is_empty() {
                    ui.add_space(8.0);
                    muted(
                        ui,
                        pal,
                        format!(
                            "--list-flags ({}): {}",
                            runtime.flags.len(),
                            runtime.flags.join(" ")
                        ),
                    );
                }
                ui.add_space(6.0);
                muted(
                    ui,
                    pal,
                    tr(
                        zh,
                        "支持性判定 = --list-flags ∪ 参数注册表；--draft-experts / --no-prompt-skip 文档存在但可能不在 --list-flags 中。",
                        "Support check = --list-flags union registry; --draft-experts / --no-prompt-skip may be absent from --list-flags.",
                    ),
                );
            });
        },
    );
    action.tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 网络 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "网络", "Network"),
        pal,
        card_w,
        |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                ui.vertical(|ui| {
                    ui.set_width(320.0);
                    figma_field_header(ui, &tr(zh, "主机地址（--host）", "Host (--host)"), None, pal);
                    ui.add_space(6.0);
                    figma_input_box(
                        ui,
                        ui.id().with("server_host"),
                        &mut settings.host,
                        300.0,
                        "127.0.0.1",
                        pal,
                    );
                });
                ui.vertical(|ui| {
                    ui.set_width(140.0);
                    figma_field_header(ui, &tr(zh, "端口（--port）", "Port (--port)"), None, pal);
                    ui.add_space(6.0);
                    let mut port_s = settings.port.to_string();
                    if figma_input_box(
                        ui,
                        ui.id().with("server_port"),
                        &mut port_s,
                        120.0,
                        "8080",
                        pal,
                    ) {
                        if let Ok(p) = port_s.trim().parse::<u16>() {
                            settings.port = p;
                        }
                    }
                });
            });
            ui.add_space(14.0);
            figma_field_header(
                ui,
                &tr(zh, "模型别名（--alias）", "Model alias (--alias)"),
                None,
                pal,
            );
            ui.add_space(6.0);
            figma_input_box(
                ui,
                ui.id().with("server_alias"),
                &mut settings.alias,
                300.0,
                if zh {
                    "留空 = 模型文件名"
                } else {
                    "empty = model file name"
                },
                pal,
            );
            ui.add_space(10.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "监听 0.0.0.0 时建议设置 API Key；host / port 对应 --host / --port。",
                    "Set an API key when listening on 0.0.0.0; host/port map to --host/--port.",
                ),
            );
        },
    );
    action.tops.push(r.min.y);
    ui.add_space(18.0);

    // ── API 安全 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "API 安全", "API security"),
        pal,
        card_w,
        |ui| {
            figma_field_header(
                ui,
                &tr(zh, "API Key（--api-key）", "API key (--api-key)"),
                Some(if zh {
                    "命令预览/日志中会脱敏；推荐改用文件形式"
                } else {
                    "masked in command previews/logs; file form is preferred"
                }),
                pal,
            );
            ui.add_space(6.0);
            figma_password_box(
                ui,
                ui.id().with("server_api_key"),
                &mut settings.api_key,
                360.0,
                if zh { "留空 = 不启用鉴权" } else { "empty = no auth" },
                pal,
            );
            ui.add_space(14.0);
            figma_field_header(
                ui,
                &tr(zh, "API Key 文件（--api-key-file）", "API key file (--api-key-file)"),
                None,
                pal,
            );
            ui.add_space(6.0);
            figma_input_box(
                ui,
                ui.id().with("server_api_key_file"),
                &mut settings.api_key_file,
                420.0,
                if zh {
                    "可选，替代明文 key 的文件路径"
                } else {
                    "optional file path replacing the inline key"
                },
                pal,
            );
            ui.add_space(12.0);
            if settings.api_key.trim().is_empty() && settings.api_key_file.trim().is_empty() {
                ui.label(
                    RichText::new(tr(
                        zh,
                        "未设置 API Key：按本地服务使用。",
                        "No API key: local use only.",
                    ))
                    .size(12.5)
                    .color(pal.ok_green),
                );
            } else {
                widgets::figma_field_header(
                    ui,
                    &tr(zh, "请求头示例", "Request header example"),
                    None,
                    pal,
                );
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(pal.bg_input)
                    .corner_radius(egui::CornerRadius::same(9))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Authorization: Bearer ****")
                                .monospace()
                                .size(12.0)
                                .color(pal.text_soft),
                        );
                    });
                ui.add_space(8.0);
                muted(
                    ui,
                    pal,
                    tr(
                        zh,
                        "设置后 /v1/*、/status、/metrics、/api/logs、/load、/unload 需要 Authorization: Bearer（或 x-api-key）；/health 不需要。",
                        "When set, /v1/*, /status, /metrics, /api/logs, /load, /unload require Authorization: Bearer (or x-api-key); /health does not.",
                    ),
                );
            }
            if !runtime.bin_ok {
                ui.add_space(8.0);
                error(
                    ui,
                    pal,
                    tr(
                        zh,
                        "当前未检测到可用的 Caldera 运行时。",
                        "No usable Caldera runtime detected.",
                    ),
                );
            }
        },
    );
    action.tops.push(r.min.y);

    action
}
