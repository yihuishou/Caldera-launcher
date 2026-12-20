//! 设置页：外观 / 语言 / 日志 / 运行时体检 / 配置迁移 / 关于与更新。

use crate::caldera::runtime::{self, RuntimeInfo};
use crate::config::settings::{AppSettings, LEGACY_CONFIG_FILE};
use crate::theme::Palette;
use crate::ui::common::{muted, tr};
use crate::ui::widgets::{
    figma_auto_pill, figma_card, figma_chip_group, figma_field_header, figma_input_box,
    figma_toggle_row,
};
use egui::{RichText, Sense, Stroke, Ui};

#[derive(Default)]
pub struct SettingsAction {
    pub refresh_runtime: bool,
    pub tops: Vec<f32>,
}

const ACCENT_SWATCHES: [&str; 6] = [
    "#FF2D55", "#2F80FF", "#10B981", "#F59E0B", "#9B51E0", "#06B6D4",
];

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    runtime: &RuntimeInfo,
    card_w: f32,
    zh: bool,
) -> SettingsAction {
    let mut action = SettingsAction::default();

    // ── 外观与语言 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "外观与语言", "Appearance & language"),
        pal,
        card_w,
        |ui| {
            figma_field_header(ui, &tr(zh, "主题模式", "Theme mode"), None, pal);
            ui.add_space(6.0);
            let modes = ["auto", "light", "dark"];
            let labels = [tr(zh, "跟随系统", "Auto"), tr(zh, "浅色", "Light"), tr(zh, "深色", "Dark")];
            let cur_mode = settings.theme_mode.as_str();
            let opts: Vec<(&str, bool)> = labels
                .iter()
                .enumerate()
                .map(|(i, l)| (l.as_str(), modes[i] == cur_mode))
                .collect();
            if let Some(idx) = figma_chip_group(ui, ui.id().with("settings_theme_mode"), &opts, pal)
            {
                settings.theme_mode = modes[idx].to_string();
            }

            ui.add_space(14.0);
            figma_field_header(
                ui,
                &tr(zh, "主题色", "Accent color"),
                Some(if zh {
                    "支持 #RRGGBB；也可点选下方预设色"
                } else {
                    "#RRGGBB or click a swatch below"
                }),
                pal,
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                figma_input_box(
                    ui,
                    ui.id().with("settings_accent_input"),
                    &mut settings.accent_color,
                    110.0,
                    "#FF2D55",
                    pal,
                );
                for hex in ACCENT_SWATCHES {
                    let active = settings.accent_color.trim().eq_ignore_ascii_case(hex);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
                    let c = crate::theme::parse_hex(hex);
                    ui.painter().circle_filled(rect.center(), 9.0, c);
                    if active {
                        ui.painter().circle_stroke(
                            rect.center(),
                            11.0,
                            Stroke::new(1.8, pal.text_primary),
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        settings.accent_color = hex.to_string();
                    }
                }
            });

            ui.add_space(14.0);
            figma_field_header(ui, &tr(zh, "语言", "Language"), None, pal);
            ui.add_space(6.0);
            let is_en = settings.language == "en";
            let opts = [
                ("中文", !is_en),
                ("English", is_en),
            ];
            if let Some(idx) = figma_chip_group(ui, ui.id().with("settings_lang"), &opts, pal) {
                settings.language = if idx == 1 { "en" } else { "zh" }.to_string();
            }

            ui.add_space(14.0);
            figma_field_header(ui, &tr(zh, "默认打开页面", "Default view"), None, pal);
            ui.add_space(6.0);
            let show_server = settings.default_start_view == "server";
            let launch_lbl = tr(zh, "启动页", "Launch");
            let server_lbl = tr(zh, "服务配置", "Server");
            let opts = [
                (launch_lbl.as_str(), !show_server),
                (server_lbl.as_str(), show_server),
            ];
            if let Some(idx) = figma_chip_group(ui, ui.id().with("settings_view"), &opts, pal) {
                settings.default_start_view = if idx == 1 { "server" } else { "launch" }.to_string();
            }

            ui.add_space(14.0);
            figma_toggle_row(
                ui,
                ui.id().with("settings_log_file"),
                &mut settings.log_to_file,
                &tr(zh, "写入程序目录日志文件", "Write log file beside exe"),
                None,
                pal,
            );
            ui.add_space(8.0);
            let _ = &settings.realtime_save;
        },
    );
    action.tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 运行时体检 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "运行时体检", "Runtime check"),
        pal,
        card_w,
        |ui| {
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
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if figma_auto_pill(
                    ui,
                    ui.id().with("settings_recheck"),
                    &tr(zh, "重新体检", "Re-check"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    action.refresh_runtime = true;
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("settings_auto_locate"),
                    &tr(zh, "自动定位 Caldera", "Auto locate Caldera"),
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
            });
        },
    );
    action.tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 配置与迁移 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "配置与迁移", "Config & migration"),
        pal,
        card_w,
        |ui| {
            muted(
                ui,
                pal,
                format!(
                    "{}: caldera_launcher_settings.json",
                    tr(zh, "当前配置", "Current config"),
                ),
            );
            ui.add_space(6.0);
            muted(
                ui,
                pal,
                format!(
                    "{}: {LEGACY_CONFIG_FILE}（{}）",
                    tr(zh, "兼容读取旧配置", "Legacy settings read"),
                    tr(zh, "llama.cpp 启动器配置", "llama.cpp launcher settings"),
                ),
            );
            ui.add_space(6.0);
            muted(
                ui,
                pal,
                format!(
                    "schema_version: {}",
                    settings.schema_version
                ),
            );
        },
    );
    action.tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 关于与更新 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "关于与更新", "About & updates"),
        pal,
        card_w,
        |ui| {
            ui.label(
                RichText::new(format!("Caldera Launcher v{}", env!("CARGO_PKG_VERSION")))
                    .size(14.5)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.add_space(6.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "基于原 llama.cpp 启动器改造：管理 Caldera（basalt serve）进程、.basalt 模型与参数预设；编译/编译日志能力保留。",
                    "Reworked from the llama.cpp launcher: manages Caldera (basalt serve), .basalt models and presets; compile/build logs kept.",
                ),
            );
            ui.add_space(6.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "联网自更新源尚未配置（原仓库更新地址不适用于 Caldera 启动器），当前版本仅保留本地更新等待进程支持。",
                    "Online update source is not configured yet (the old repository feed does not apply); only the local updater-waiter path is kept.",
                ),
            );
        },
    );
    action.tops.push(r.min.y);

    action
}
