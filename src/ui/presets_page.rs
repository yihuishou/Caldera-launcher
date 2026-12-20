//! 预设管理页：保存 / 应用 / 覆盖 / 删除 / JSON 导入导出 / 启动自动应用。

use crate::config::settings::{AppSettings, Preset};
use crate::theme::Palette;
use crate::ui::common::{muted, tr};
use crate::ui::widgets::{
    figma_auto_pill, figma_card, figma_chip_group, figma_field_header, figma_input_box,
};
use egui::{CornerRadius, RichText, Stroke, Ui};

#[derive(Default)]
pub struct PresetsUi {
    pub new_name: String,
}

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    state: &mut PresetsUi,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let inner_w = (card_w - 118.0).max(320.0);

    // ── 保存当前配置为预设 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "保存当前配置为预设", "Save current settings as preset"),
        pal,
        card_w,
        |ui| {
            figma_field_header(
                ui,
                &tr(zh, "预设名称", "Preset name"),
                Some(if zh {
                    "预设保存 host/port/模型/别名/API Key/Caldera 参数与高级参数"
                } else {
                    "A preset stores host/port/model/alias/API key/Caldera params and extra args"
                }),
                pal,
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let input_w = (inner_w - 260.0).clamp(200.0, 360.0);
                figma_input_box(
                    ui,
                    ui.id().with("preset_new_name"),
                    &mut state.new_name,
                    input_w,
                    if zh { "输入新预设名称" } else { "new preset name" },
                    pal,
                );
                if figma_auto_pill(
                    ui,
                    ui.id().with("preset_save_btn"),
                    &tr(zh, "保存", "Save"),
                    true,
                    true,
                    pal,
                )
                .clicked()
                {
                    let name = state.new_name.trim().to_string();
                    if !name.is_empty() {
                        let preset = Preset::from_settings(settings, name.clone());
                        if let Some(existing) =
                            settings.presets.iter_mut().find(|p| p.name == name)
                        {
                            let color = existing.color.clone();
                            *existing = preset;
                            existing.color = color;
                        } else {
                            settings.presets.push(preset);
                        }
                        state.new_name.clear();
                    }
                }
                if figma_auto_pill(
                    ui,
                    ui.id().with("preset_import_btn"),
                    &tr(zh, "导入 JSON…", "Import JSON…"),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Preset JSON", &["json"])
                        .pick_file()
                    {
                        if let Ok(text) = std::fs::read_to_string(&path) {
                            match serde_json::from_str::<Preset>(&text) {
                                Ok(mut p) => {
                                    if p.name.trim().is_empty() {
                                        p.name = tr(zh, "导入的预设", "Imported preset");
                                    }
                                    settings.presets.retain(|x| x.name != p.name);
                                    settings.presets.push(p);
                                }
                                Err(e) => log::warn!("[presets] 导入失败: {e}"),
                            }
                        }
                    }
                }
            });
        },
    );
    tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 预设列表 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "预设列表", "Presets"),
        pal,
        card_w,
        |ui| {
            if settings.presets.is_empty() {
                muted(ui, pal, tr(zh, "暂无预设。", "No presets."));
                return;
            }
            enum Action {
                None,
                Apply(usize),
                Overwrite(usize),
                Delete(usize),
                Export(usize),
            }
            let mut action = Action::None;
            for (idx, p) in settings.presets.iter().enumerate() {
                egui::Frame::NONE
                    .fill(pal.bg_input)
                    .stroke(Stroke::new(1.0, pal.border_input))
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 28.0).max(200.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let dot = crate::theme::parse_hex(if p.color.trim().is_empty() {
                                "#FF2D55"
                            } else {
                                p.color.as_str()
                            });
                            let (dr, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            ui.painter().circle_filled(dr.center(), 3.5, dot);
                            ui.label(
                                RichText::new(&p.name)
                                    .size(14.5)
                                    .strong()
                                    .color(pal.text_primary),
                            );
                            if settings.auto_start_preset_name.as_deref() == Some(p.name.as_str())
                            {
                                ui.label(
                                    RichText::new(tr(zh, "启动时自动应用", "auto on start"))
                                        .size(11.0)
                                        .color(pal.accent),
                                );
                            }
                        });
                        ui.add_space(4.0);
                        let model = p
                            .model_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| tr(zh, "（无模型）", "(no model)"));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new(format!("{} · {}:{}", model, p.host, p.port))
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if figma_auto_pill(
                                    ui,
                                    ui.id().with(("preset_del", idx)),
                                    &tr(zh, "删除", "Delete"),
                                    false,
                                    true,
                                    pal,
                                )
                                .clicked()
                                {
                                    action = Action::Delete(idx);
                                }
                                if figma_auto_pill(
                                    ui,
                                    ui.id().with(("preset_over", idx)),
                                    &tr(zh, "覆盖", "Overwrite"),
                                    false,
                                    true,
                                    pal,
                                )
                                .clicked()
                                {
                                    action = Action::Overwrite(idx);
                                }
                                if figma_auto_pill(
                                    ui,
                                    ui.id().with(("preset_export", idx)),
                                    &tr(zh, "导出", "Export"),
                                    false,
                                    true,
                                    pal,
                                )
                                .clicked()
                                {
                                    action = Action::Export(idx);
                                }
                                if figma_auto_pill(
                                    ui,
                                    ui.id().with(("preset_apply", idx)),
                                    &tr(zh, "应用", "Apply"),
                                    true,
                                    true,
                                    pal,
                                )
                                .clicked()
                                {
                                    action = Action::Apply(idx);
                                }
                            });
                        });
                    });
                ui.add_space(8.0);
            }
            match action {
                Action::Apply(i) => {
                    if let Some(p) = settings.presets.get(i).cloned() {
                        p.apply_to(settings);
                    }
                }
                Action::Overwrite(i) => {
                    if let Some(old) = settings.presets.get(i).cloned() {
                        let mut fresh = Preset::from_settings(settings, old.name.clone());
                        fresh.color = old.color;
                        settings.presets[i] = fresh;
                    }
                }
                Action::Delete(i) => {
                    if i < settings.presets.len() {
                        let removed = settings.presets.remove(i);
                        if settings.auto_start_preset_name.as_deref() == Some(removed.name.as_str())
                        {
                            settings.auto_start_preset_name = None;
                        }
                    }
                }
                Action::Export(i) => {
                    if let Some(p) = settings.presets.get(i) {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name(format!("{}.json", p.name))
                            .save_file()
                        {
                            match serde_json::to_string_pretty(p) {
                                Ok(text) => {
                                    if let Err(e) = std::fs::write(&path, text) {
                                        log::warn!("[presets] 导出失败: {e}");
                                    }
                                }
                                Err(e) => log::warn!("[presets] 序列化失败: {e}"),
                            }
                        }
                    }
                }
                Action::None => {}
            }
        },
    );
    tops.push(r.min.y);
    ui.add_space(18.0);

    // ── 启动行为 ──
    let (r, _) = figma_card(
        ui,
        &tr(zh, "启动行为", "Startup"),
        pal,
        card_w,
        |ui| {
            let current = settings.auto_start_preset_name.clone().unwrap_or_default();
            let mut labels: Vec<String> = Vec::with_capacity(settings.presets.len() + 1);
            labels.push(tr(zh, "不自动应用", "Do not apply"));
            for p in &settings.presets {
                labels.push(p.name.clone());
            }
            let options: Vec<(&str, bool)> = labels
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let active = if i == 0 {
                        current.is_empty()
                    } else {
                        settings.presets[i - 1].name == current
                    };
                    (l.as_str(), active)
                })
                .collect();
            if let Some(idx) =
                figma_chip_group(ui, ui.id().with("preset_auto_start"), &options, pal)
            {
                settings.auto_start_preset_name = if idx == 0 {
                    None
                } else {
                    settings.presets.get(idx - 1).map(|p| p.name.clone())
                };
            }
            ui.add_space(10.0);
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "启动器启动时自动应用该预设并启动服务（等价原「开机自启预设」行为）。",
                    "The launcher applies this preset and starts the server at launch.",
                ),
            );
        },
    );
    tops.push(r.min.y);

    tops
}
