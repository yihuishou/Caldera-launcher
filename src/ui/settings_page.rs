//! 设置页：外观 / 语言 / 日志 / 运行时体检 / 配置迁移 / 关于与更新。

use crate::caldera::runtime::{self, RuntimeInfo};
use crate::config::settings::{AppSettings, LEGACY_CONFIG_FILE};
use crate::theme::{AccentTheme, Palette};
use crate::ui::common::{muted, tr};
use crate::ui::widgets::{
    figma_auto_pill, figma_card, figma_chip_group, figma_field_header, figma_toggle_row,
};
use egui::{Color32, RichText, Sense, Stroke, Ui};

#[derive(Default)]
pub struct SettingsAction {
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
) -> SettingsAction {
    let mut action = SettingsAction::default();

    // ── 启动器 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "启动器", "Launcher"),
        pal,
        card_w,
        |ui| {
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
            figma_field_header(ui, &tr(zh, "默认启动页面", "Default start view"), None, pal);
            ui.add_space(6.0);
            let is_launch = settings.default_start_view == "launch";
            let lbl_server = tr(zh, "服务配置", "Server");
            let lbl_launch = tr(zh, "启动页", "Launch");
            let opts = [
                (lbl_server.as_str(), !is_launch),
                (lbl_launch.as_str(), is_launch),
            ];
            if let Some(idx) = figma_chip_group(ui, ui.id().with("settings_view"), &opts, pal) {
                settings.default_start_view = if idx == 1 { "launch" } else { "server" }.to_string();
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

    // ── 外观与主题 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "外观与主题", "Appearance & theme"),
        pal,
        card_w,
        |ui| {
            figma_field_header(ui, &tr(zh, "主题颜色", "Accent color"), None, pal);
            ui.add_space(8.0);
            let cur_theme = AccentTheme::from_hex(&settings.accent_color);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(12.0, 10.0);
                for theme in AccentTheme::ALL {
                    let selected = theme == cur_theme;
                    let col = theme.primary();
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::click());
                    let p = ui.painter();
                    if selected {
                        p.circle_stroke(
                            rect.center(),
                            16.0,
                            Stroke::new(2.0, if pal.dark { Color32::WHITE } else { col }),
                        );
                    } else if resp.hovered() {
                        p.circle_stroke(rect.center(), 15.5, Stroke::new(1.5, pal.border_input));
                    }
                    p.circle_filled(rect.center(), 12.5, col);
                    if selected {
                        let c = rect.center();
                        let chk_st = Stroke::new(2.0, Color32::WHITE);
                        p.line_segment(
                            [c + egui::vec2(-4.5, 0.2), c + egui::vec2(-1.0, 3.8)],
                            chk_st,
                        );
                        p.line_segment(
                            [c + egui::vec2(-1.0, 3.8), c + egui::vec2(5.2, -3.5)],
                            chk_st,
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.on_hover_text(theme.name(zh)).clicked() {
                        settings.accent_color = theme.hex().to_string();
                    }
                }
            });

            ui.add_space(14.0);
            figma_field_header(ui, &tr(zh, "颜色模式", "Color mode"), None, pal);
            ui.add_space(6.0);
            let lbl_light = tr(zh, "浅色", "Light");
            let lbl_dark = tr(zh, "深色", "Dark");
            let lbl_system = tr(zh, "跟随系统", "System");
            let theme_opts = [
                (lbl_light.as_str(), settings.theme_mode == "light"),
                (lbl_dark.as_str(), settings.theme_mode == "dark"),
                (
                    lbl_system.as_str(),
                    settings.theme_mode != "light" && settings.theme_mode != "dark",
                ),
            ];
            if let Some(idx) =
                figma_chip_group(ui, ui.id().with("settings_theme_mode"), &theme_opts, pal)
            {
                settings.theme_mode = match idx {
                    0 => "light".to_string(),
                    1 => "dark".to_string(),
                    _ => "auto".to_string(),
                };
            }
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
