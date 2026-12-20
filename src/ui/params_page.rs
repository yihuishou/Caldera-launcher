//! 参数配置页：按参数注册表渲染分组卡片（未启用=不下发引擎默认值），附校验与高级自由参数。

use crate::caldera::params::{
    self, ParamKind, ParamScope, ParamSpec, ParamValue, Severity, GROUPS, SPECS,
};
use crate::caldera::runtime::RuntimeInfo;
use crate::config::settings::AppSettings;
use crate::theme::Palette;
use crate::ui::common::{error, muted, tr, warn};
use crate::ui::widgets::{
    figma_auto_pill, figma_card, figma_chip_group, figma_drag_value, figma_input_box,
    figma_multiline_box, figma_toggle,
};
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};
use std::collections::HashSet;

/// 搜索高亮：当参数行的关键字命中搜索词时，用主题色淡底 + 描边包裹（效果与参考启动器一致）。
fn searchable<R>(
    ui: &mut Ui,
    keywords: &[&str],
    external_query: &str,
    pal: &Palette,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let q = external_query.trim().to_lowercase();
    let matched = !q.is_empty() && keywords.iter().any(|k| k.to_lowercase().contains(&q));
    if !matched {
        return content(ui);
    }
    let fill = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 28);
    let frame = egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 140),
        ))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, content);
    frame.inner
}

fn default_value(spec: &ParamSpec) -> ParamValue {
    match spec.kind {
        ParamKind::Bool => ParamValue::Bool(true),
        ParamKind::Int => {
            let d = spec
                .default
                .split(|c: char| !(c.is_ascii_digit() || c == '-'))
                .find_map(|w| w.parse::<i64>().ok());
            ParamValue::Int(d.unwrap_or(0))
        }
        ParamKind::Float => {
            let d = spec
                .default
                .split_whitespace()
                .next()
                .and_then(|w| w.parse::<f64>().ok());
            ParamValue::Float(d.unwrap_or(0.0))
        }
        ParamKind::Str | ParamKind::Optional => ParamValue::Str(String::new()),
        ParamKind::Enum(allowed) => {
            ParamValue::Str(allowed.first().map(|s| s.to_string()).unwrap_or_default())
        }
        ParamKind::Repeat => ParamValue::List(Vec::new()),
        ParamKind::Pair => ParamValue::List(vec![String::new(), String::new()]),
    }
}

fn edit_value(
    ui: &mut Ui,
    pal: &Palette,
    spec: &ParamSpec,
    value: &mut ParamValue,
    zh: bool,
    inner_w: f32,
) {
    let id = ui.id().with(("param_edit", spec.id));
    match spec.kind {
        ParamKind::Bool => {}
        ParamKind::Int => {
            if let ParamValue::Int(n) = value {
                let w = 180.0_f32.min(inner_w);
                figma_drag_value(
                    ui,
                    id,
                    n,
                    -1_000_000_000_i64..=1_000_000_000_i64,
                    1.0,
                    w,
                    "",
                    pal,
                );
            }
        }
        ParamKind::Float => match value {
            ParamValue::Float(f) => {
                figma_drag_value(ui, id, f, -1.0e9_f64..=1.0e9_f64, 0.05, 180.0, "", pal);
            }
            ParamValue::Int(i) => {
                let mut f = *i as f64;
                if figma_drag_value(ui, id, &mut f, -1.0e9_f64..=1.0e9_f64, 0.05, 180.0, "", pal)
                {
                    *value = ParamValue::Float(f);
                }
            }
            _ => {}
        },
        ParamKind::Str => {
            if let ParamValue::Str(s) = value {
                let w = 340.0_f32.min(inner_w);
                figma_input_box(ui, id, s, w, "", pal);
            }
        }
        ParamKind::Optional => {
            if let ParamValue::Str(s) = value {
                let w = 260.0_f32.min(inner_w);
                figma_input_box(
                    ui,
                    id,
                    s,
                    w,
                    tr(zh, "留空 = 仅输出开关", "empty = bare flag").as_str(),
                    pal,
                );
            }
        }
        ParamKind::Enum(allowed) => {
            let cur = value.as_str().unwrap_or("").to_string();
            let options: Vec<(&str, bool)> = allowed
                .iter()
                .map(|a| (*a, *a == cur.as_str()))
                .collect();
            if let Some(idx) = figma_chip_group(ui, id, &options, pal) {
                if let Some(sel) = allowed.get(idx) {
                    *value = ParamValue::Str((*sel).to_string());
                }
            }
        }
        ParamKind::Repeat => {
            let mut text = match value {
                ParamValue::List(items) => items.join("\n"),
                ParamValue::Str(s) => s.clone(),
                _ => String::new(),
            };
            let w = (inner_w * 0.72).clamp(220.0, 520.0);
            if figma_multiline_box(
                ui,
                id,
                &mut text,
                egui::vec2(w, 58.0),
                if zh { "每行一项" } else { "one per line" },
                false,
                pal,
            ) {
                *value = ParamValue::List(
                    text.lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect(),
                );
            }
        }
        ParamKind::Pair => {
            let mut items = match value {
                ParamValue::List(v) => v.clone(),
                _ => Vec::new(),
            };
            while items.len() < 2 {
                items.push(String::new());
            }
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                changed |= figma_input_box(
                    ui,
                    id.with("from"),
                    &mut items[0],
                    84.0,
                    if zh { "起" } else { "from" },
                    pal,
                );
                changed |= figma_input_box(
                    ui,
                    id.with("to"),
                    &mut items[1],
                    84.0,
                    if zh { "止" } else { "to" },
                    pal,
                );
            });
            if changed {
                *value = ParamValue::List(items);
            }
        }
    }
}

fn known_flags(runtime: &RuntimeInfo) -> HashSet<String> {
    let mut set: HashSet<String> = runtime.flags.iter().cloned().collect();
    for s in SPECS {
        set.insert(s.flag());
        if let Some(n) = s.neg_flag() {
            set.insert(n);
        }
    }
    set
}

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    runtime: &RuntimeInfo,
    search_highlight: &str,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let inner_w = (card_w - 118.0).max(320.0);
    let known = known_flags(runtime);
    let issues = params::validate(&settings.caldera_params, &settings.caldera_extra_args, &known);
    let enabled_count = settings.caldera_params.len();

    // ── 参数概览 ──
    let (r, _) = figma_card(
        ui,
        &format!(
            "{} · {} {}",
            tr(zh, "参数概览", "Parameters"),
            enabled_count,
            tr(zh, "项已启用", "enabled")
        ),
        pal,
        card_w,
        |ui| {
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "未启用的参数不会出现在启动命令中，交由引擎/服务端默认值决定；默认值仅作提示。",
                    "Disabled parameters are omitted from the command line; engine/server defaults apply. Shown defaults are hints only.",
                ),
            );
            ui.add_space(10.0);
            if issues.is_empty() {
                ui.label(
                    RichText::new(tr(zh, "校验通过", "Validation OK"))
                        .size(12.5)
                        .color(pal.ok_green),
                );
            } else {
                for issue in &issues {
                    if issue.severity == Severity::Error {
                        error(ui, pal, format!("✗ {}", issue.text(zh)));
                    } else {
                        warn(ui, pal, format!("! {}", issue.text(zh)));
                    }
                }
            }
            ui.add_space(12.0);
            // 清空全部参数（仅当有内容时可点）
            ui.horizontal(|ui| {
                if enabled_count > 0 || !settings.caldera_extra_args.is_empty() {
                    if figma_auto_pill(
                        ui,
                        ui.id().with("params_clear_all"),
                        &tr(zh, "清空全部参数", "Clear all parameters"),
                        true,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        settings.caldera_params.clear();
                        settings.caldera_extra_args.clear();
                    }
                } else {
                    muted(ui, pal, tr(zh, "尚未启用任何参数。", "No parameters enabled yet."));
                }
            });
        },
    );
    tops.push(r.min.y);

    // ── 分组卡片 ──
    for group in GROUPS {
        let specs: Vec<&ParamSpec> = SPECS.iter().filter(|s| s.group == *group).collect();
        if specs.is_empty() {
            continue;
        }
        let active = specs
            .iter()
            .filter(|s| settings.caldera_params.contains_key(s.id))
            .count();
        ui.add_space(18.0);
        let title = if active > 0 {
            format!("{}  ·  {}", group.title(zh), active)
        } else {
            group.title(zh).to_string()
        };
        let (r, _) = figma_card(ui, &title, pal, card_w, |ui| {
            for (si, spec) in specs.iter().enumerate() {
                if si > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(8.0);
                }
                let toggle_id = ui.id().with(("param_toggle", spec.id));
                let mut on = settings.caldera_params.contains_key(spec.id);
                let mut toggled = false;
                let flag = spec.flag();
                let keywords = [
                    spec.zh,
                    spec.en,
                    flag.as_str(),
                    spec.id,
                    spec.desc_zh,
                    spec.desc_en,
                ];
                searchable(ui, &keywords, search_highlight, pal, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if figma_toggle(ui, toggle_id, &mut on, pal) {
                            toggled = true;
                        }
                        ui.vertical(|ui| {
                            ui.set_width((inner_w - 48.0).max(220.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new(spec.label(zh))
                                        .size(13.5)
                                        .color(if on { pal.text_primary } else { pal.text_soft }),
                                );
                                ui.label(
                                    RichText::new(format!("--{}", spec.id))
                                        .monospace()
                                        .size(11.0)
                                        .color(pal.text_dim),
                                );
                                if spec.scope == ParamScope::ServeFronted {
                                    ui.label(
                                        RichText::new(tr(zh, "serve 形式", "serve form"))
                                            .size(10.5)
                                            .color(pal.accent),
                                    );
                                }
                                if spec.scope == ParamScope::Server {
                                    ui.label(
                                        RichText::new(tr(zh, "服务端", "server"))
                                            .size(10.5)
                                            .color(pal.text_muted),
                                    );
                                }
                            });
                            if on {
                                if let Some(v) = settings.caldera_params.get_mut(spec.id) {
                                    ui.add_space(6.0);
                                    edit_value(ui, pal, spec, v, zh, inner_w - 48.0);
                                }
                            }
                            ui.add_space(4.0);
                            muted(
                                ui,
                                pal,
                                format!(
                                    "{}  ·  {}: {}",
                                    spec.desc(zh),
                                    tr(zh, "默认", "Default"),
                                    spec.default
                                ),
                            );
                        });
                    });
                });
                if toggled {
                    if on {
                        settings
                            .caldera_params
                            .insert(spec.id.to_string(), default_value(spec));
                    } else {
                        settings.caldera_params.remove(spec.id);
                    }
                }
            }
        });
        tops.push(r.min.y);
    }

    // ── 高级：自由参数 ──
    ui.add_space(18.0);
    let extra_text = settings.caldera_extra_args.join("\n");
    let mut edited = extra_text.clone();
    let (r, _) = figma_card(
        ui,
        &tr(zh, "高级：自由参数", "Advanced: free-form arguments"),
        pal,
        card_w,
        |ui| {
            muted(
                ui,
                pal,
                tr(
                    zh,
                    "每行一个参数，例如 --expert-cache 8 或 --diag-dump out；按 --list-flags ∪ 注册表校验。generate 专用参数（--tokens / --tokens-file / --max-new / --stop-eos / --eos-ids / --greedy）不适用于 serve。",
                    "One argument per line, e.g. --expert-cache 8 or --diag-dump out; validated against --list-flags union registry. generate-only flags (--tokens / --tokens-file / --max-new / --stop-eos / --eos-ids / --greedy) do not apply to serve.",
                ),
            );
            ui.add_space(10.0);
            if figma_multiline_box(
                ui,
                ui.id().with("params_extra_args"),
                &mut edited,
                egui::vec2(inner_w, 96.0),
                "--diag-dump out",
                true,
                pal,
            ) {
                settings.caldera_extra_args = params::parse_extra_args(&edited);
            }
        },
    );
    tops.push(r.min.y);
    tops
}
