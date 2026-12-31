//! 参考原启动器的 Figma 3.0 工作台壳层：
//! 左侧导航与预设下拉 + 顶部渐隐标题/胶囊锚点 + 右侧遥测与启停栏 + 自定义滚动条 + Toast。

use crate::build::{BuildHandle, CloneHandle};
use crate::package::PackageHandle;
use crate::caldera::runtime::RuntimeInfo;
use crate::config::settings::{AppSettings, Preset, SettingsManager};
use crate::engine::server::{LogEntry, ServerManager, ServerState};
use crate::i18n::Language;
use crate::icons::{
    paint_chevron, paint_logs_icon, paint_mascot_badge, paint_model_icon_tex, paint_play_triangle,
    paint_search_icon, paint_service_icon, paint_settings_icon_tex, paint_wrench_icon, ChevronDir,
    IconCache,
};
use crate::motion::{
    anim_spring, lerp, lerp_color, scale_rect_about_center,
};
use crate::telemetry::TelemetrySnapshot;
use crate::theme::{
    paint_vertical_gradient, Palette, ANCHOR_CENTER_X, CARD_W, CARD_X, DESIGN_H, DESIGN_W, RAIL_W,
    RAIL_X, SCROLLBAR_X, SIDEBAR_W,
};
use crate::ui::common::{open_url, tr};
use crate::ui::presets_page::PresetsUi;
use crate::ui::widgets::{
    figma_custom_scrollbar, figma_input_box, figma_rail_action_tile, figma_rail_metric_card,
    paint_window_controls,
};
use crate::ui::{
    build_logs_page, build_panel, command_page, launch_page, logs_page, mcp_panel, model_page,
    params_page, presets_page, search_index, server_page, settings_page,
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum NavPage {
    Launch,
    Server,
    Model,
    Params,
    Presets,
    Logs,
    Command,
    Build,
    BuildLogs,
    Mcp,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ModuleId {
    Launch,
    Service,
    Model,
    Logs,
    Build,
    Settings,
}

impl NavPage {
    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "launch" => Some(Self::Launch),
            "server" => Some(Self::Server),
            "model" | "models" => Some(Self::Model),
            "params" | "parameters" => Some(Self::Params),
            "presets" => Some(Self::Presets),
            "logs" => Some(Self::Logs),
            "command" => Some(Self::Command),
            "build" => Some(Self::Build),
            "build_logs" | "buildlogs" => Some(Self::BuildLogs),
            "mcp" => Some(Self::Mcp),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }

    pub fn as_index(self) -> usize {
        match self {
            Self::Launch => 0,
            Self::Server => 1,
            Self::Model => 2,
            Self::Params => 3,
            Self::Presets => 4,
            Self::Logs => 5,
            Self::Command => 6,
            Self::Build => 7,
            Self::BuildLogs => 8,
            Self::Mcp => 9,
            Self::Settings => 10,
        }
    }

    fn module(self) -> ModuleId {
        match self {
            Self::Launch => ModuleId::Launch,
            Self::Server => ModuleId::Service,
            Self::Model | Self::Params | Self::Presets | Self::Mcp => ModuleId::Model,
            Self::Logs | Self::Command => ModuleId::Logs,
            Self::Build | Self::BuildLogs => ModuleId::Build,
            Self::Settings => ModuleId::Settings,
        }
    }

    pub fn module_title(self, zh: bool) -> &'static str {
        match (self.module(), zh) {
            (ModuleId::Launch, true) => "启动",
            (ModuleId::Launch, false) => "Launch",
            (ModuleId::Service, true) => "服务配置",
            (ModuleId::Service, false) => "Service",
            (ModuleId::Model, true) => "模型配置",
            (ModuleId::Model, false) => "Model Config",
            (ModuleId::Logs, true) => "日志管理",
            (ModuleId::Logs, false) => "Logs",
            (ModuleId::Build, true) => "编译配置",
            (ModuleId::Build, false) => "Build Config",
            (ModuleId::Settings, true) => "设置",
            (ModuleId::Settings, false) => "Settings",
        }
    }

    pub fn anchors(self, zh: bool) -> &'static [&'static str] {
        match (self, zh) {
            (Self::Launch, true) => &["状态", "预设", "运行时"],
            (Self::Launch, false) => &["Status", "Presets", "Runtime"],
            (Self::Server, true) => &["配置", "网络", "API 安全"],
            (Self::Server, false) => &["Config", "Network", "API Security"],
            (Self::Model, true) => &["模型目录", "可用模型", "当前模型"],
            (Self::Model, false) => &["Folder", "Models", "Current"],
            (Self::Params, true) => &[
                "参数概览",
                "上下文与 KV",
                "GPU 与多卡",
                "专家缓存与内存调度",
                "预填充与并发",
                "投机解码",
                "会话缓存",
                "PLE 与 n-gram 表",
                "采样与推理默认值",
                "思考与回答控制",
                "语法与过滤",
                "控制向量",
                "多模态（Vision）",
                "诊断、性能与调试",
                "服务与安全",
                "自由参数",
            ],
            (Self::Params, false) => &[
                "Overview",
                "Context & KV",
                "GPU & Multi-card",
                "Expert Cache & Memory",
                "Prefill & Concurrency",
                "Speculative Decoding",
                "Session Cache",
                "PLE / n-gram Table",
                "Sampling Defaults",
                "Reasoning & Answer",
                "Grammar & Filtering",
                "Control Vector",
                "Vision",
                "Diagnostics & Tuning",
                "Service & Security",
                "Extra Args",
            ],
            (Self::Presets, true) => &["保存预设", "预设列表", "启动行为"],
            (Self::Presets, false) => &["Save", "Presets", "Startup"],
            (Self::Logs, true) => &["服务日志"],
            (Self::Logs, false) => &["Server Logs"],
            (Self::Command, true) => &["启动命令", "参数说明"],
            (Self::Command, false) => &["Command", "Notes"],
            (Self::Build, true) => &["环境检测", "源码拉取", "CMake 选项", "开始编译"],
            (Self::Build, false) => &["Environment", "Source", "CMake Options", "Build"],
            (Self::BuildLogs, true) => &["编译日志"],
            (Self::BuildLogs, false) => &["Build Logs"],
            (Self::Mcp, true) => &["MCP 设置", "MCP 服务器"],
            (Self::Mcp, false) => &["MCP Settings", "MCP Servers"],
            (Self::Settings, true) => &["启动器", "外观与主题", "运行时体检", "配置", "关于与更新"],
            (Self::Settings, false) => &["Launcher", "Appearance", "Runtime", "Config", "About"],
        }
    }

    pub fn sidebar_label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Server, true) => "服务器",
            (Self::Server, false) => "Server",
            (Self::Model, true) => "模型",
            (Self::Model, false) => "Models",
            (Self::Params, true) => "参数",
            (Self::Params, false) => "Parameters",
            (Self::Presets, true) => "预设",
            (Self::Presets, false) => "Presets",
            (Self::Mcp, true) => "MCP 管理",
            (Self::Mcp, false) => "MCP",
            (Self::Logs, true) => "服务器日志",
            (Self::Logs, false) => "Server Logs",
            (Self::Command, true) => "启动命令",
            (Self::Command, false) => "Launch Command",
            (Self::Build, true) => "编译",
            (Self::Build, false) => "Build",
            (Self::BuildLogs, true) => "编译日志",
            (Self::BuildLogs, false) => "Build Logs",
            (Self::Launch, true) => "启动",
            (Self::Launch, false) => "Launch",
            (Self::Settings, true) => "设置",
            (Self::Settings, false) => "Settings",
        }
    }

    pub fn search_entry(self, zh: bool) -> (&'static str, &'static str) {
        match (self, zh) {
            (Self::Launch, true) => ("启动", "服务状态与快速启停"),
            (Self::Launch, false) => ("Launch", "Status & quick start"),
            (Self::Server, true) => ("服务配置 · 服务器", "服务配置"),
            (Self::Server, false) => ("Service · Server", "Service"),
            (Self::Model, true) => ("模型配置 · 模型", "模型配置"),
            (Self::Model, false) => ("Model Config · Models", "Model Config"),
            (Self::Params, true) => ("模型配置 · 参数", "模型配置"),
            (Self::Params, false) => ("Model Config · Parameters", "Model Config"),
            (Self::Presets, true) => ("模型配置 · 预设", "模型配置"),
            (Self::Presets, false) => ("Model Config · Presets", "Model Config"),
            (Self::Mcp, true) => ("模型配置 · MCP 管理", "模型配置"),
            (Self::Mcp, false) => ("Model Config · MCP", "Model Config"),
            (Self::Logs, true) => ("日志管理 · 服务器日志", "日志管理"),
            (Self::Logs, false) => ("Logs · Server Logs", "Logs"),
            (Self::Command, true) => ("日志管理 · 启动命令", "日志管理"),
            (Self::Command, false) => ("Logs · Launch Command", "Logs"),
            (Self::Build, true) => ("编译配置 · 编译", "编译配置"),
            (Self::Build, false) => ("Build Config · Build", "Build Config"),
            (Self::BuildLogs, true) => ("编译配置 · 编译日志", "编译配置"),
            (Self::BuildLogs, false) => ("Build Config · Build Logs", "Build Config"),
            (Self::Settings, true) => ("设置", "外观 / 运行时 / 关于"),
            (Self::Settings, false) => ("Settings", "Appearance / Runtime / About"),
        }
    }
}

pub struct ShellState {
    pub page: NavPage,
    pub active_preset_name: Option<String>,
    pub accordion: [bool; 4],
    pub scroll_offsets: [f32; 11],
    pub active_anchor: usize,
    pub preset_dropdown_open: bool,
    pub search_open: bool,
    pub search_query: String,
    /// 搜索跳转目标卡片索引（下一帧滚动到对应 section）
    pub pending_jump_anchor: Option<usize>,
    pub toast: Option<(String, f64)>,
    pub log_rev: u64,
    pub log_cache: Vec<LogEntry>,
    pub presets_ui: PresetsUi,
    pub model_dl: crate::ui::model_page::ModelDownloadUi,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            page: NavPage::Launch,
            active_preset_name: None,
            accordion: [true, true, true, true],
            scroll_offsets: [0.0; 11],
            active_anchor: 0,
            preset_dropdown_open: false,
            search_open: false,
            search_query: String::new(),
            pending_jump_anchor: None,
            toast: None,
            log_rev: u64::MAX,
            log_cache: Vec::new(),
            presets_ui: PresetsUi::default(),
            model_dl: Default::default(),
        }
    }
}

impl ShellState {
    pub fn push_toast(&mut self, msg: impl Into<String>, now: f64) {
        self.toast = Some((msg.into(), now + 3.2));
    }

    pub fn set_page(&mut self, page: NavPage) {
        if self.page != page {
            self.active_anchor = 0;
        }
        self.page = page;
        self.search_open = false;
        self.preset_dropdown_open = false;
        match page.module() {
            ModuleId::Service => self.accordion[0] = true,
            ModuleId::Model => self.accordion[1] = true,
            ModuleId::Logs => self.accordion[2] = true,
            ModuleId::Build => self.accordion[3] = true,
            ModuleId::Launch | ModuleId::Settings => {}
        }
    }

    pub fn active_preset_index(&self, settings: &AppSettings) -> Option<usize> {
        if let Some(name) = &self.active_preset_name {
            if let Some(i) = settings.presets.iter().position(|p| &p.name == name) {
                return Some(i);
            }
        }
        if let Some(name) = &settings.auto_start_preset_name {
            if let Some(i) = settings.presets.iter().position(|p| &p.name == name) {
                return Some(i);
            }
        }
        settings
            .presets
            .iter()
            .position(|p| !p.model_path.as_os_str().is_empty() && p.model_path == settings.model_path)
            .or(if settings.presets.is_empty() { None } else { Some(0) })
    }

    pub fn select_preset(&mut self, settings: &mut AppSettings, idx: usize) {
        if let Some(p) = settings.presets.get(idx).cloned() {
            self.active_preset_name = Some(p.name.clone());
            p.apply_to(settings);
        }
    }
}

pub struct WorkbenchContext<'a> {
    pub settings: &'a mut AppSettings,
    pub settings_manager: &'a SettingsManager,
    pub shell: &'a mut ShellState,
    pub server_manager: &'a mut ServerManager,
    pub runtime: &'a RuntimeInfo,
    pub env_check: &'a crate::env_check::EnvCheckHandle,
    pub clone_handle: &'a CloneHandle,
    pub build_handle: &'a mut BuildHandle,
    pub package_handle: &'a PackageHandle,
    pub updater: &'a crate::updater::UpdaterHandle,
    pub telemetry: &'a TelemetrySnapshot,
    pub lang: &'a mut Language,
    pub icons: &'a mut IconCache,
}

#[derive(Default)]
pub struct WorkbenchAction {
    pub refresh_runtime: bool,
}

struct WorkbenchLayoutMetrics {
    rail_x: f32,
    scrollbar_x: f32,
    scroll_area_rect: Rect,
    eff_card_w: f32,
    left_pad: f32,
    anchor_center_x: f32,
}

fn clamp_scroll_target(target_y: f32, max_scroll: f32) -> f32 {
    target_y.clamp(0.0, max_scroll.max(0.0))
}

fn resolve_active_anchor(rel_section_offsets: &[f32], scroll: f32, max_scroll: f32) -> usize {
    if rel_section_offsets.is_empty() {
        return 0;
    }
    if rel_section_offsets.len() > 1 && max_scroll > 0.5 && scroll >= max_scroll - 0.5 {
        return rel_section_offsets.len() - 1;
    }
    let lookahead = scroll + 145.0;
    let mut best_idx = 0;
    for (i, &off) in rel_section_offsets.iter().enumerate() {
        if lookahead >= off {
            best_idx = i;
        }
    }
    best_idx
}

fn compute_workbench_layout(full: Rect) -> WorkbenchLayoutMetrics {
    let rail_x = full.right() - (DESIGN_W - RAIL_X);
    let scrollbar_x = rail_x - (RAIL_X - SCROLLBAR_X);
    let scroll_right = (scrollbar_x - 18.0).max(full.left() + SIDEBAR_W + 400.0);
    let scroll_area_rect = Rect::from_min_max(
        Pos2::new(full.left() + SIDEBAR_W, full.top()),
        Pos2::new(scroll_right, full.bottom()),
    );
    let avail_w = scroll_area_rect.width();
    let base_left_pad = (CARD_X - SIDEBAR_W).max(20.0);
    let (eff_card_w, left_pad, anchor_center_x) = if avail_w <= 881.0 {
        let cw = (avail_w - base_left_pad).clamp(580.0, CARD_W);
        let lp = (avail_w - cw).clamp(16.0, base_left_pad);
        let acx = full.left() + SIDEBAR_W + (ANCHOR_CENTER_X - SIDEBAR_W) * (avail_w / 881.0);
        (cw, lp, acx)
    } else {
        let extra_w = avail_w - 881.0;
        let cw = (CARD_W + extra_w * 0.55).min(avail_w - 96.0).min(1180.0);
        let center_span = scrollbar_x - (full.left() + SIDEBAR_W);
        let centered_pad = ((center_span - cw) * 0.5).max(24.0);
        let blend = (extra_w / 160.0).clamp(0.0, 1.0);
        let lp = lerp(base_left_pad, centered_pad, blend);
        let card_center_x = full.left() + SIDEBAR_W + lp + cw * 0.5;
        let acx = lerp(full.left() + ANCHOR_CENTER_X, card_center_x, blend);
        (cw, lp, acx)
    };
    WorkbenchLayoutMetrics {
        rail_x,
        scrollbar_x,
        scroll_area_rect,
        eff_card_w,
        left_pad,
        anchor_center_x,
    }
}

pub fn draw_workbench(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
) -> WorkbenchAction {
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();
    let now = ctx.input(|i| i.time);
    let is_full = ctx.input(|i| {
        i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
    });
    let win_r = CornerRadius::same(if is_full { 0 } else { 16 });
    let mut action = WorkbenchAction::default();

    ui.painter().rect_filled(full, win_r, pal.bg_window);

    let layout = compute_workbench_layout(full);
    let eff_card_w = layout.eff_card_w;
    let scroll_area_rect = layout.scroll_area_rect;
    let scroll_id = Id::new(("cb_scroll", wc.shell.page));

    let max_scroll_key = scroll_id.with("max_y");
    let mut current_scroll = wc.shell.scroll_offsets[wc.shell.page.as_index()];
    if let Some(raw_target) = ctx.data(|d| d.get_temp::<f32>(scroll_id.with("target_y"))) {
        let max_scroll = ctx
            .data(|d| d.get_temp::<f32>(max_scroll_key))
            .unwrap_or(f32::INFINITY);
        let target_y = clamp_scroll_target(raw_target, max_scroll);
        let dt = ctx.input(|i| i.unstable_dt).max(1.0 / 60.0);
        let diff = target_y - current_scroll;
        if diff.abs() < 0.8 {
            current_scroll = target_y;
            ctx.data_mut(|d| d.remove::<f32>(scroll_id.with("target_y")));
        } else {
            current_scroll += diff * (1.0 - (-14.0 * dt).exp());
            ctx.request_repaint();
        }
    }

    let mut section_tops: Vec<f32> = Vec::new();
    let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(scroll_area_rect));
    let is_log_page = matches!(wc.shell.page, NavPage::Logs | NavPage::BuildLogs);
    let mut outer_scroll = ScrollArea::vertical()
        .id_salt(scroll_id)
        .vertical_scroll_offset(current_scroll)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if is_log_page {
        // 日志页卡片高度已按视口自适应铺满，页面本身不应滚动；
        // 禁用外层滚轮/拖拽，避免日志框到达边界后滚轮连锁带动整页（卡片）轻微位移
        outer_scroll = outer_scroll.scroll_source(egui::scroll_area::ScrollSource::NONE);
    }
    let scroll_out = outer_scroll.show(&mut scroll_ui, |ui| {
        ui.set_width(scroll_area_rect.width());
        ui.add_space(128.0);
        ui.horizontal(|ui| {
            ui.add_space(layout.left_pad);
            ui.vertical(|ui| {
                ui.set_width(eff_card_w);
                section_tops = draw_active_page_content(ui, wc, pal, eff_card_w, now, &mut action);
            });
        });
        ui.add_space(if is_log_page { 20.0 } else { 48.0 });
    });
    let content_h = scroll_out.content_size.y;
    let new_scroll = scroll_out.state.clamped_offset().y;
    wc.shell.scroll_offsets[wc.shell.page.as_index()] = new_scroll;
    let max_scroll = (content_h - scroll_area_rect.height()).max(0.0);
    ctx.data_mut(|d| d.insert_temp(max_scroll_key, max_scroll));
    if let Some(target_y) = ctx.data(|d| d.get_temp::<f32>(scroll_id.with("target_y"))) {
        if target_y > max_scroll {
            ctx.data_mut(|d| {
                d.insert_temp(scroll_id.with("target_y"), max_scroll);
            });
        }
    }

    let mut rel_section_offsets: Vec<f32> = section_tops
        .iter()
        .map(|&screen_y| (screen_y - scroll_area_rect.top() + new_scroll - 128.0).max(0.0))
        .collect();
    if rel_section_offsets.is_empty() {
        rel_section_offsets.push(0.0);
    }
    let programmatic = ctx
        .data(|d| d.get_temp::<f32>(scroll_id.with("target_y")))
        .is_some();
    if !programmatic && rel_section_offsets.len() > 1 {
        let best = resolve_active_anchor(&rel_section_offsets, new_scroll, max_scroll);
        wc.shell.active_anchor = best;
    }

    if let Some(sec_idx) = wc.shell.pending_jump_anchor.take() {
        if let Some(&off) = rel_section_offsets.get(sec_idx) {
            ctx.data_mut(|d| {
                d.insert_temp(
                    scroll_id.with("target_y"),
                    clamp_scroll_target(off, max_scroll),
                );
            });
            ctx.request_repaint();
        }
    }

    draw_top_header_overlay(
        ui,
        wc,
        pal,
        full,
        &layout,
        &rel_section_offsets,
        scroll_id,
    );

    draw_left_sidebar(ui, wc, pal, full, win_r, now);

    let sb_rect = Rect::from_min_size(
        Pos2::new(layout.scrollbar_x, full.top() + 134.0),
        Vec2::new(7.0, (full.height() - 160.0).max(120.0)),
    );
    let mut sb_offset = new_scroll;
    figma_custom_scrollbar(
        ui,
        Id::new("cb_custom_scrollbar"),
        sb_rect,
        &mut sb_offset,
        content_h,
        scroll_area_rect.height(),
        pal,
    );
    if (sb_offset - new_scroll).abs() > 0.5 {
        wc.shell.scroll_offsets[wc.shell.page.as_index()] = sb_offset;
        ctx.data_mut(|d| d.remove::<f32>(scroll_id.with("target_y")));
        ctx.request_repaint();
    }

    draw_right_rail(ui, wc, pal, full, layout.rail_x, now);
    paint_window_controls(ui, full, pal, "caldera_wb");
    draw_sidebar_preset_popup(ui, wc, pal, full);
    draw_toast(ui, wc.shell, pal, full, now);

    if !is_full {
        ui.painter().rect_stroke(
            full.shrink(0.5),
            win_r,
            Stroke::new(
                1.0,
                if pal.dark {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 22)
                },
            ),
            egui::StrokeKind::Inside,
        );
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn draw_active_page_content(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    card_w: f32,
    now: f64,
    action: &mut WorkbenchAction,
) -> Vec<f32> {
    let zh = matches!(*wc.lang, Language::Zh);
    // 编译失败时自动跳到「编译日志」页（同一次失败只触发一次）
    let build_failed = matches!(
        wc.build_handle.snapshot().state,
        crate::build::BuildState::Failed(_)
    );
    let fail_flag = Id::new("build_failed_auto_open_logs");
    let was_failed = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(fail_flag).unwrap_or(false));
    if build_failed && !was_failed {
        wc.shell.set_page(NavPage::BuildLogs);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(fail_flag, build_failed));
    let page = wc.shell.page;
    match page {
        NavPage::Launch => launch_page::render(
            ui,
            pal,
            wc.settings,
            wc.server_manager,
            wc.runtime,
            wc.shell,
            card_w,
            zh,
        ),
        NavPage::Server => {
            let out = server_page::render(ui, pal, wc.settings, wc.runtime, card_w, zh);
            if out.refresh_runtime {
                action.refresh_runtime = true;
            }
            out.tops
        }
        NavPage::Model => model_page::render(ui, pal, wc.settings, &mut wc.shell.model_dl, card_w, zh),
        NavPage::Params => {
            let hl = wc.shell.search_query.clone();
            params_page::render(ui, pal, wc.settings, wc.runtime, &hl, card_w, zh)
        }
        NavPage::Presets => {
            let shell = &mut *wc.shell;
            presets_page::render(ui, pal, wc.settings, &mut shell.presets_ui, card_w, zh)
        }
        NavPage::Logs => logs_page::render(
            ui,
            pal,
            wc.settings,
            wc.server_manager,
            wc.shell,
            card_w,
            zh,
        ),
        NavPage::Command => command_page::render(ui, pal, wc.settings, card_w, zh),
        NavPage::Build => {
            let (tops, open_logs) = build_panel::render(
                ui,
                wc.settings,
                &*wc.lang,
                wc.env_check,
                wc.clone_handle,
                wc.build_handle,
                wc.package_handle,
                pal,
                card_w,
            );
            if open_logs {
                wc.shell.set_page(NavPage::BuildLogs);
            }
            tops
        }
        NavPage::BuildLogs => {
            build_logs_page::render(ui, pal, wc.settings, wc.build_handle, card_w, zh)
        }
        NavPage::Mcp => mcp_panel::render(ui, wc.settings, &*wc.lang, pal, card_w),
        NavPage::Settings => {
            let out = settings_page::render(
                ui,
                pal,
                wc.settings,
                wc.runtime,
                wc.updater,
                card_w,
                zh,
            );
            if out.refresh_runtime {
                action.refresh_runtime = true;
            }
            if let Some(msg) = out.toast {
                wc.shell.push_toast(msg, now);
            }
            out.tops
        }
    }
}

// ===========================================================================
// Left Sidebar
// ===========================================================================
fn draw_left_sidebar(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
    win_r: CornerRadius,
    now: f64,
) {
    let ctx = ui.ctx().clone();
    let zh = matches!(*wc.lang, Language::Zh);
    let sb = Rect::from_min_size(full.min, Vec2::new(SIDEBAR_W, full.height()));
    let sy = (full.height() / DESIGN_H).clamp(0.75, 1.35);
    let p_y = |y: f32| full.top() + y * sy;

    let sb_r = CornerRadius {
        nw: win_r.nw,
        sw: win_r.sw,
        ne: 16,
        se: 16,
    };
    ui.painter().rect_filled(sb, sb_r, pal.bg_sidebar);
    ui.painter().rect_stroke(
        sb.shrink(0.5),
        sb_r,
        Stroke::new(1.0, pal.border_sidebar),
        egui::StrokeKind::Inside,
    );

    // 1. Mascot Badge
    let badge_rect =
        Rect::from_min_size(Pos2::new(full.left() + 48.0, p_y(46.0)), Vec2::splat(64.0));
    let badge_resp = ui.interact(badge_rect, Id::new("sb_badge_home"), Sense::click());
    let badge_scale = 1.0
        + 0.03
            * anim_spring(
                &ctx,
                Id::new("sb_bh"),
                if badge_resp.hovered() { 1.0 } else { 0.0 },
            );
    paint_mascot_badge(
        &ctx,
        wc.icons,
        ui.painter(),
        scale_rect_about_center(badge_rect, badge_scale),
        pal.accent,
    );
    if badge_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if badge_resp.clicked() {
        wc.shell.set_page(NavPage::Launch);
    }

    // 2. Brand
    ui.painter().text(
        Pos2::new(full.left() + 48.0, p_y(118.0)),
        Align2::LEFT_TOP,
        "Caldera",
        FontId::proportional(24.0),
        pal.text_primary,
    );
    ui.painter().text(
        Pos2::new(full.left() + 48.0, p_y(148.0)),
        Align2::LEFT_TOP,
        "Launcher",
        FontId::proportional(24.0),
        pal.accent,
    );
    ui.painter().text(
        Pos2::new(full.left() + 48.0, p_y(185.0)),
        Align2::LEFT_TOP,
        concat!("v", env!("CARGO_PKG_VERSION")),
        FontId::proportional(15.5),
        pal.text_dim,
    );

    // 3. Primary Launch
    let launch_rect = Rect::from_min_size(
        Pos2::new(full.left() + 24.0, p_y(222.0)),
        Vec2::new(200.0, 42.0),
    );
    let launch_active = wc.shell.page == NavPage::Launch;
    let launch_resp = ui.interact(launch_rect, Id::new("sb_launch_hdr"), Sense::click());
    paint_play_triangle(
        ui.painter(),
        Pos2::new(full.left() + 36.0, launch_rect.center().y + 1.0),
        16.0,
        if launch_active {
            pal.accent
        } else {
            pal.text_primary
        },
    );
    ui.painter().text(
        Pos2::new(full.left() + 56.0, launch_rect.center().y),
        Align2::LEFT_CENTER,
        NavPage::Launch.module_title(zh),
        FontId::proportional(28.0),
        if launch_active || launch_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_soft
        },
    );
    if launch_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if launch_resp.clicked() {
        wc.shell.set_page(NavPage::Launch);
    }

    // 4. Preset pill + Save
    let drop_rect = Rect::from_min_size(
        Pos2::new(full.left() + 33.0, p_y(279.0)),
        Vec2::new(137.0, 31.0),
    );
    ctx.data_mut(|d| d.insert_temp(Id::new("sb_drop_rect"), drop_rect));
    let drop_resp = ui.interact(drop_rect, Id::new("sb_preset_drop"), Sense::click());
    ui.painter()
        .rect_filled(drop_rect, CornerRadius::same(10), pal.pill_dark);
    if wc.shell.preset_dropdown_open || drop_resp.hovered() || !pal.dark {
        let stroke_col = if wc.shell.preset_dropdown_open || drop_resp.hovered() {
            pal.accent
        } else {
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 145)
        };
        ui.painter().rect_stroke(
            drop_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, stroke_col),
            egui::StrokeKind::Inside,
        );
    }
    let active_idx = wc.shell.active_preset_index(wc.settings);
    let (dot_col, short_name) = match active_idx {
        Some(idx) => {
            let p = &wc.settings.presets[idx];
            let col = if p.color.trim().is_empty() {
                pal.accent
            } else {
                crate::theme::parse_hex(&p.color)
            };
            (col, truncate_chars(&preset_short_label(p), 10))
        }
        None => (
            pal.text_dim,
            truncate_chars(&tr(zh, "暂无预设", "No presets"), 10),
        ),
    };
    ui.painter().circle_filled(
        Pos2::new(drop_rect.left() + 10.0, drop_rect.center().y),
        3.0,
        dot_col,
    );
    let sb_text_col = pal.pill_text();
    ui.painter().text(
        Pos2::new(drop_rect.left() + 18.0, drop_rect.center().y),
        Align2::LEFT_CENTER,
        short_name,
        FontId::proportional(13.0),
        sb_text_col,
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(drop_rect.right() - 12.0, drop_rect.center().y),
        8.5,
        if wc.shell.preset_dropdown_open {
            ChevronDir::Up
        } else {
            ChevronDir::Down
        },
        Stroke::new(1.5, sb_text_col),
    );
    if drop_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if drop_resp.clicked() {
        if wc.settings.presets.is_empty() {
            wc.shell.push_toast(
                tr(zh, "暂无预设，请到「预设」页创建", "No presets yet"),
                now,
            );
        } else {
            wc.shell.preset_dropdown_open = !wc.shell.preset_dropdown_open;
        }
    }

    let save_rect = Rect::from_min_size(
        Pos2::new(full.left() + 178.0, p_y(279.0)),
        Vec2::new(35.0, 31.0),
    );
    let flash_until = ctx
        .data(|d| d.get_temp::<f64>(Id::new("sb_save_flash_until")))
        .unwrap_or(-10.0);
    let save_flashing = now < flash_until;
    let save_fill = if save_flashing {
        pal.ok_green
    } else {
        pal.pill_dark
    };
    let save_resp = ui.interact(save_rect, Id::new("sb_save_btn"), Sense::click());
    ui.painter()
        .rect_filled(save_rect, CornerRadius::same(10), save_fill);
    if save_resp.hovered() || (!pal.dark && !save_flashing) {
        let st_col = if save_resp.hovered() {
            if pal.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 130)
            } else {
                pal.accent
            }
        } else {
            Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 145)
        };
        ui.painter().rect_stroke(
            save_rect,
            CornerRadius::same(10),
            Stroke::new(1.0, st_col),
            egui::StrokeKind::Inside,
        );
    }
    if save_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        save_rect.center(),
        Align2::CENTER_CENTER,
        tr(zh, "保存", "Save"),
        FontId::proportional(11.5),
        if save_flashing {
            Color32::WHITE
        } else {
            pal.pill_text()
        },
    );
    if save_resp.clicked() {
        if let Some(idx) = active_idx {
            let old = &wc.settings.presets[idx];
            let name = old.name.clone();
            let color = old.color.clone();
            let imported = old.imported;
            let imported_decl = old.imported_decl.clone();
            let mut updated = Preset::from_settings(wc.settings, name);
            updated.color = color;
            updated.imported = imported;
            updated.imported_decl = imported_decl;
            wc.settings.presets[idx] = updated;
            let _ = wc.settings_manager.save(wc.settings);
            ctx.data_mut(|d| d.insert_temp(Id::new("sb_save_flash_until"), now + 1.0));
            wc.shell
                .push_toast(tr(zh, "已保存当前配置与预设", "Saved config & preset"), now);
        } else {
            wc.shell
                .push_toast(tr(zh, "暂无预设，请到「预设」页创建", "No presets yet"), now);
        }
    }

    // 5. Accordion tree
    let mut active_dot_y: Option<f32> = None;
    let mut cur_y = p_y(333.0);

    // Group 0: 服务配置
    let exp_svc = anim_spring(
        &ctx,
        Id::new("sb_exp_svc"),
        if wc.shell.accordion[0] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    draw_nav_group_header(
        ui,
        Pos2::new(full.left() + 30.0, cur_y),
        NavPage::Server.module_title(zh),
        wc.shell.accordion[0],
        Id::new("grp_service"),
        pal,
        |p, r| {
            paint_service_icon(
                p,
                Rect::from_min_size(r.min, Vec2::new(22.0, 15.0)),
                pal.text_soft,
            );
        },
        || wc.shell.accordion[0] = !wc.shell.accordion[0],
    );
    cur_y += 30.0;
    let svc_sub_h = 26.0 * exp_svc;
    if exp_svc > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, svc_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_svc * 255.0).round() as u8;
        let items = [NavPage::Server];
        for (k, page) in items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                page.sidebar_label(zh),
                wc.shell.page == *page,
                Id::new(("nav", page.as_index())),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += svc_sub_h + 6.0;

    // Group 1: 模型配置
    let exp_mod = anim_spring(
        &ctx,
        Id::new("sb_exp_mod"),
        if wc.shell.accordion[1] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let mod_icon_pos = Pos2::new(full.left() + 31.0, cur_y);
    paint_model_icon_tex(
        &ctx,
        wc.icons,
        ui.painter(),
        Rect::from_min_size(mod_icon_pos, Vec2::new(19.0, 20.0)),
        pal.text_soft,
    );
    draw_nav_group_header(
        ui,
        mod_icon_pos,
        NavPage::Model.module_title(zh),
        wc.shell.accordion[1],
        Id::new("grp_model"),
        pal,
        |_, _| {},
        || wc.shell.accordion[1] = !wc.shell.accordion[1],
    );
    cur_y += 30.0;
    let mod_items = [NavPage::Model, NavPage::Params, NavPage::Presets, NavPage::Mcp];
    let mod_sub_h = 26.0 * mod_items.len() as f32 * exp_mod;
    if exp_mod > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, mod_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_mod * 255.0).round() as u8;
        for (k, page) in mod_items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                page.sidebar_label(zh),
                wc.shell.page == *page,
                Id::new(("nav", page.as_index())),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += mod_sub_h + 6.0;

    // Group 2: 日志管理
    let exp_logs = anim_spring(
        &ctx,
        Id::new("sb_exp_logs"),
        if wc.shell.accordion[2] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    draw_nav_group_header(
        ui,
        Pos2::new(full.left() + 33.0, cur_y),
        NavPage::Logs.module_title(zh),
        wc.shell.accordion[2],
        Id::new("grp_logs"),
        pal,
        |p, r| {
            paint_logs_icon(
                p,
                Rect::from_min_size(r.min + Vec2::new(0.0, 2.0), Vec2::new(17.0, 15.0)),
                pal.text_soft,
            );
        },
        || wc.shell.accordion[2] = !wc.shell.accordion[2],
    );
    cur_y += 30.0;
    let log_items = [NavPage::Logs, NavPage::Command];
    let logs_sub_h = 26.0 * log_items.len() as f32 * exp_logs;
    if exp_logs > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, logs_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_logs * 255.0).round() as u8;
        for (k, page) in log_items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                page.sidebar_label(zh),
                wc.shell.page == *page,
                Id::new(("nav", page.as_index())),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }
    cur_y += logs_sub_h + 6.0;

    // Group 3: 编译配置
    let exp_build = anim_spring(
        &ctx,
        Id::new("sb_exp_build"),
        if wc.shell.accordion[3] { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let build_hdr_rect = Rect::from_min_size(
        Pos2::new(full.left() + 24.0, cur_y - 4.0),
        Vec2::new(196.0, 28.0),
    );
    let build_hdr_resp = ui.interact(build_hdr_rect, Id::new("grp_build_hdr"), Sense::click());
    paint_wrench_icon(
        &ctx,
        wc.icons,
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(full.left() + 29.0, build_hdr_rect.center().y - 11.5),
            Vec2::splat(23.0),
        ),
        pal.text_soft,
    );
    ui.painter().text(
        Pos2::new(full.left() + 61.0, build_hdr_rect.center().y),
        Align2::LEFT_CENTER,
        NavPage::Build.module_title(zh),
        FontId::proportional(19.5),
        if build_hdr_resp.hovered() {
            pal.text_primary
        } else {
            pal.text_soft
        },
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(full.left() + 160.0, build_hdr_rect.center().y),
        9.5,
        if wc.shell.accordion[3] {
            ChevronDir::Down
        } else {
            ChevronDir::Right
        },
        Stroke::new(1.6, pal.text_muted),
    );
    if build_hdr_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if build_hdr_resp.clicked() {
        wc.shell.accordion[3] = !wc.shell.accordion[3];
    }
    cur_y += 30.0;
    let build_items = [NavPage::Build, NavPage::BuildLogs];
    let build_sub_h = 26.0 * build_items.len() as f32 * exp_build;
    if exp_build > 0.02 {
        let clip_rect = Rect::from_min_size(
            Pos2::new(full.left(), cur_y - 4.0),
            Vec2::new(SIDEBAR_W, build_sub_h + 4.0),
        );
        let mut sub_ui = ui.new_child(egui::UiBuilder::new().max_rect(clip_rect));
        sub_ui.set_clip_rect(clip_rect);
        let alpha = (exp_build * 255.0).round() as u8;
        for (k, page) in build_items.iter().enumerate() {
            let iy = cur_y + (k as f32) * 26.0;
            if draw_nav_subitem_alpha(
                &mut sub_ui,
                Pos2::new(full.left() + 64.0, iy),
                page.sidebar_label(zh),
                wc.shell.page == *page,
                Id::new(("nav", page.as_index())),
                pal,
                alpha,
            ) {
                wc.shell.set_page(*page);
            }
            if wc.shell.page == *page {
                active_dot_y = Some(iy + 10.0);
            }
        }
    }

    // Group 4: Settings
    let set_y = cur_y.max(p_y(771.0)).min(full.bottom() - 44.0);
    let set_rect =
        Rect::from_min_size(Pos2::new(full.left() + 24.0, set_y), Vec2::new(196.0, 34.0));
    let set_resp = ui.interact(set_rect, Id::new("nav_settings"), Sense::click());
    let set_active = wc.shell.page == NavPage::Settings;
    paint_settings_icon_tex(
        &ctx,
        wc.icons,
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(full.left() + 31.0, set_rect.center().y - 9.5),
            Vec2::splat(19.0),
        ),
        if set_active { pal.accent } else { pal.text_soft },
    );
    ui.painter().text(
        Pos2::new(full.left() + 61.0, set_rect.center().y),
        Align2::LEFT_CENTER,
        NavPage::Settings.module_title(zh),
        FontId::proportional(19.5),
        if set_active {
            pal.accent
        } else {
            pal.text_soft
        },
    );
    if set_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if set_resp.clicked() {
        wc.shell.set_page(NavPage::Settings);
    }

    if let Some(target_y) = active_dot_y {
        let dot_y = anim_spring(&ctx, Id::new("sb_active_dot_y"), target_y);
        ui.painter()
            .circle_filled(Pos2::new(full.left() + 50.0, dot_y), 3.0, pal.accent);
    }
}

fn preset_short_label(preset: &Preset) -> String {
    let fname = preset
        .model_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if fname.is_empty() {
        preset.name.clone()
    } else {
        fname
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_nav_group_header(
    ui: &mut Ui,
    pos: Pos2,
    title: &str,
    expanded: bool,
    id: Id,
    pal: &Palette,
    paint_icon: impl FnOnce(&egui::Painter, Rect),
    on_toggle: impl FnOnce(),
) {
    let rect = Rect::from_min_size(pos - Vec2::new(6.0, 4.0), Vec2::new(196.0, 28.0));
    let resp = ui.interact(rect, id, Sense::click());
    paint_icon(
        ui.painter(),
        Rect::from_min_size(pos + Vec2::new(0.0, 2.0), Vec2::new(20.0, 17.0)),
    );
    ui.painter().text(
        Pos2::new(pos.x + 30.0, pos.y + 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(19.5),
        if resp.hovered() {
            pal.text_primary
        } else {
            pal.text_soft
        },
    );
    paint_chevron(
        ui.painter(),
        Pos2::new(pos.x + 128.0, pos.y + 10.0),
        9.5,
        if expanded {
            ChevronDir::Down
        } else {
            ChevronDir::Right
        },
        Stroke::new(1.6, pal.text_muted),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        on_toggle();
    }
}

fn draw_nav_subitem_alpha(
    ui: &mut Ui,
    pos: Pos2,
    title: &str,
    active: bool,
    id: Id,
    pal: &Palette,
    alpha: u8,
) -> bool {
    let rect = Rect::from_min_size(pos - Vec2::new(8.0, 2.0), Vec2::new(160.0, 24.0));
    let resp = ui.interact(rect, id, Sense::click());
    let base = if active {
        pal.accent
    } else if resp.hovered() {
        pal.text_soft
    } else {
        pal.text_muted
    };
    let col = Color32::from_rgba_unmultiplied(
        base.r(),
        base.g(),
        base.b(),
        ((base.a() as u16 * alpha as u16) / 255) as u8,
    );
    ui.painter().text(
        Pos2::new(pos.x, pos.y + 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.5),
        col,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

// ===========================================================================
// Top Header Overlay & Anchor Carousel
// ===========================================================================
fn draw_top_header_overlay(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
    layout: &WorkbenchLayoutMetrics,
    section_offsets: &[f32],
    scroll_id: Id,
) {
    let ctx = ui.ctx().clone();
    let zh = matches!(*wc.lang, Language::Zh);
    let header_rect = Rect::from_min_max(
        Pos2::new(full.left() + SIDEBAR_W, full.top()),
        Pos2::new(layout.scrollbar_x - 4.0, full.top() + 123.0),
    );

    let bg_solid = pal.bg_window;
    let c90 = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 230);
    let c55 = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 140);
    let c18 = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 46);
    let bg_clear = Color32::from_rgba_unmultiplied(bg_solid.r(), bg_solid.g(), bg_solid.b(), 0);
    paint_vertical_gradient(
        ui.painter(),
        header_rect,
        &[
            (0.0, bg_solid),
            (0.68, bg_solid),
            (0.78, c90),
            (0.88, c55),
            (0.95, c18),
            (1.0, bg_clear),
        ],
    );

    let hdr_cy = full.top() + 62.0;
    let mod_title = wc.shell.page.module_title(zh);
    let mod_galley = ui.painter().layout_no_wrap(
        mod_title.into(),
        FontId::proportional(24.0),
        pal.text_primary,
    );
    let title_pos = Pos2::new(full.left() + 306.0, hdr_cy);
    ui.painter().text(
        title_pos,
        Align2::LEFT_CENTER,
        mod_title,
        FontId::proportional(24.0),
        pal.text_primary,
    );

    let search_rect = Rect::from_center_size(
        Pos2::new(title_pos.x + mod_galley.size().x + 22.0, hdr_cy + 1.0),
        Vec2::splat(17.5),
    );
    let search_resp = ui.interact(
        search_rect.expand(5.0),
        Id::new("hdr_search_btn"),
        Sense::click(),
    );
    paint_search_icon(
        ui.painter(),
        search_rect,
        if wc.shell.search_open || search_resp.hovered() {
            pal.accent
        } else {
            pal.text_soft
        },
    );
    if search_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if search_resp.clicked() || ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
        wc.shell.search_open = !wc.shell.search_open;
    }

    // Centered Anchor Carousel
    let anchors = wc.shell.page.anchors(zh);
    let active_idx = wc.shell.active_anchor.min(anchors.len().saturating_sub(1));
    let spring_idx = anim_spring(
        &ctx,
        Id::new(("hdr_carousel_idx", wc.shell.page)),
        active_idx as f32,
    )
    .clamp(0.0, (anchors.len().saturating_sub(1)) as f32);

    let center_x = layout.anchor_center_x;
    let ul_rect = Rect::from_min_size(
        Pos2::new(center_x - 11.0, hdr_cy + 19.0),
        Vec2::new(22.0, 3.0),
    );
    ui.painter()
        .rect_filled(ul_rect, CornerRadius::same(2), pal.accent);

    let mut item_widths: Vec<f32> = Vec::with_capacity(anchors.len());
    let mut item_sizes: Vec<f32> = Vec::with_capacity(anchors.len());
    for (i, &lbl) in anchors.iter().enumerate() {
        let closeness = (1.0 - (spring_idx - i as f32).abs()).clamp(0.0, 1.0);
        let fsize = lerp(12.0, 24.0, closeness);
        let g = ui
            .painter()
            .layout_no_wrap(lbl.into(), FontId::proportional(fsize), pal.text_primary);
        item_widths.push(g.size().x);
        item_sizes.push(fsize);
    }

    const ANCHOR_GAP: f32 = 26.0;
    let mut raw_centers = vec![0.0_f32; anchors.len()];
    for i in 1..anchors.len() {
        raw_centers[i] =
            raw_centers[i - 1] + 0.5 * item_widths[i - 1] + ANCHOR_GAP + 0.5 * item_widths[i];
    }
    let idx_lo = (spring_idx.floor() as usize).min(anchors.len().saturating_sub(1));
    let idx_hi = (spring_idx.ceil() as usize).min(anchors.len().saturating_sub(1));
    let frac = spring_idx - idx_lo as f32;
    let anchor_shift = lerp(raw_centers[idx_lo], raw_centers[idx_hi], frac);

    for (i, &lbl) in anchors.iter().enumerate() {
        let cx = center_x + (raw_centers[i] - anchor_shift);
        if cx < title_pos.x + mod_galley.size().x + 58.0 || cx > layout.scrollbar_x - 24.0 {
            continue;
        }
        let closeness = (1.0 - (spring_idx - i as f32).abs()).clamp(0.0, 1.0);
        let cy = lerp(hdr_cy + 2.0, hdr_cy, closeness);
        let fsize = item_sizes[i];
        let col = lerp_color(pal.text_muted, pal.text_primary, closeness);

        let hit = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(item_widths[i] + 18.0, 32.0));
        let resp = ui.interact(
            hit,
            Id::new(("hdr_anchor", wc.shell.page, i)),
            Sense::click(),
        );
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            wc.shell.active_anchor = i;
            if let Some(&off) = section_offsets.get(i) {
                ctx.data_mut(|d| d.insert_temp(scroll_id.with("target_y"), off));
                ctx.request_repaint();
            }
        }
        ui.painter().text(
            Pos2::new(cx, cy),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(fsize),
            col,
        );
    }

    if wc.shell.search_open {
        draw_header_search_popup(
            ui,
            wc,
            pal,
            Pos2::new(title_pos.x, full.top() + 92.0),
            search_rect.expand(6.0),
        );
    }
}

fn draw_header_search_popup(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    origin: Pos2,
    search_btn_rect: Rect,
) {
    let ctx = ui.ctx().clone();
    let zh = matches!(*wc.lang, Language::Zh);
    let mut query = wc.shell.search_query.clone();
    let results = search_index::search(wc.lang, &query);

    let mut clicked: Option<(NavPage, usize, String)> = None;
    let area_out = egui::Area::new(Id::new("hdr_search_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(origin)
        .show(&ctx, |ui| {
            egui::Frame::NONE
                .fill(pal.bg_card)
                .stroke(Stroke::new(1.0, pal.accent))
                .corner_radius(CornerRadius::same(14))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                })
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(480.0);
                    figma_input_box(
                        ui,
                        Id::new("hdr_search_input"),
                        &mut query,
                        480.0,
                        tr(zh, "搜索页面 / 参数 / --flag…", "Search pages / params / --flag…")
                            .as_str(),
                        pal,
                    );
                    ui.add_space(8.0);
                    let row_h = 30.0;
                    let spacing_y = ui.spacing().item_spacing.y;
                    // 最多显示 10 项，超出才出现滚动条
                    let max_h = 10.0 * row_h + 9.0 * spacing_y;
                    ScrollArea::vertical()
                        .id_salt("hdr_search_scroll")
                        .max_height(max_h)
                        .show(ui, |ui| {
                            if results.is_empty() {
                                ui.label(
                                    egui::RichText::new(tr(zh, "无匹配结果", "No results"))
                                        .size(12.5)
                                        .color(pal.text_muted),
                                );
                                return;
                            }
                            for item in &results {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(470.0, row_h), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(7),
                                        pal.pill_dark,
                                    );
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let title_col = if resp.hovered() {
                                    pal.pill_text()
                                } else {
                                    pal.text_primary
                                };
                                let sub_col = if resp.hovered() {
                                    if pal.dark {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 210)
                                    } else {
                                        pal.text_soft
                                    }
                                } else {
                                    pal.text_muted
                                };
                                let sub_font = FontId::proportional(10.5);
                                let sub_galley = ui.painter().layout_no_wrap(
                                    item.module_sub.clone(),
                                    sub_font,
                                    sub_col,
                                );
                                let sub_w = sub_galley.size().x;
                                let title_max_w = (r.width() - 18.0 - sub_w - 16.0).max(80.0);
                                let title_font = FontId::proportional(12.5);
                                let clipped_title = fit_text_to_width(
                                    ui.painter(),
                                    &item.title,
                                    &title_font,
                                    title_max_w,
                                );
                                let row_painter =
                                    ui.painter().with_clip_rect(r.shrink2(Vec2::new(4.0, 0.0)));
                                row_painter.text(
                                    Pos2::new(r.left() + 10.0, r.center().y),
                                    Align2::LEFT_CENTER,
                                    clipped_title,
                                    title_font,
                                    title_col,
                                );
                                row_painter.galley(
                                    Pos2::new(
                                        r.right() - 8.0 - sub_w,
                                        r.center().y - sub_galley.size().y * 0.5,
                                    ),
                                    sub_galley,
                                    sub_col,
                                );
                                if resp.clicked() {
                                    clicked = Some((
                                        item.page,
                                        item.section_idx,
                                        item.highlight_query.clone(),
                                    ));
                                }
                            }
                        });
                });
        });

    if query != wc.shell.search_query {
        wc.shell.search_query = query;
    }
    if let Some((page, section_idx, highlight)) = clicked {
        wc.shell.set_page(page);
        let anchor_count = wc.shell.page.anchors(zh).len();
        wc.shell.active_anchor = section_idx.min(anchor_count.saturating_sub(1));
        wc.shell.pending_jump_anchor = Some(section_idx);
        if !highlight.is_empty() {
            wc.shell.search_query = highlight;
        }
        return;
    }
    let clicked_outside = ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            return true;
        }
        if i.pointer.primary_pressed() {
            if let Some(pos) = i.pointer.interact_pos() {
                return !area_out.response.rect.contains(pos) && !search_btn_rect.contains(pos);
            }
        }
        false
    });
    if clicked_outside {
        wc.shell.search_open = false;
    }
}

// ===========================================================================
// Right Telemetry & Action Rail
// ===========================================================================
fn draw_right_rail(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
    x: f32,
    now: f64,
) {
    let sy = (full.height() / DESIGN_H).clamp(0.75, 1.35);
    let zh = matches!(*wc.lang, Language::Zh);

    let cpu = Some(wc.telemetry.cpu_percent.round().clamp(0.0, 100.0) as u32);
    let ram = Some(wc.telemetry.ram_percent.round().clamp(0.0, 100.0) as u32);
    let gpu = wc
        .telemetry
        .gpu_percent
        .map(|v| v.round().clamp(0.0, 100.0) as u32);
    let vram = wc
        .telemetry
        .vram_percent
        .map(|v| v.round().clamp(0.0, 100.0) as u32);

    let metrics = [("CPU", cpu), ("RAM", ram), ("GPU", gpu), ("VRAM", vram)];
    for (idx, &(lbl, val)) in metrics.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(x, full.top() + (79.0 + (idx as f32) * 62.0) * sy),
            Vec2::new(RAIL_W, 55.0),
        );
        figma_rail_metric_card(ui.painter(), rect, lbl, val, pal);
    }

    let running_stacked = tr(zh, "运行中\n点击查看", "Running\nView");
    let idle_lbl = tr(zh, "启动", "Start");

    // Web UI tile
    let web_rect =
        Rect::from_min_size(Pos2::new(x, full.bottom() - 221.0), Vec2::new(RAIL_W, 89.0));
    if figma_rail_action_tile(
        ui,
        Id::new("rail_web_btn"),
        web_rect,
        "WebUI",
        false,
        &running_stacked,
        &tr(zh, "打开", "Open"),
        pal,
    ) {
        if wc.server_manager.is_ready() {
            let url = format!(
                "http://{}:{}/",
                crate::caldera::command::probe_host(&wc.settings.host),
                wc.settings.port
            );
            open_url(&url);
        } else {
            wc.shell
                .push_toast(tr(zh, "服务尚未就绪", "Server is not ready yet"), now);
        }
    }

    // Server tile
    let srv_rect =
        Rect::from_min_size(Pos2::new(x, full.bottom() - 110.0), Vec2::new(RAIL_W, 89.0));
    let srv_state = wc.server_manager.state();
    let srv_active = !matches!(srv_state, ServerState::Idle | ServerState::Error(_));
    if figma_rail_action_tile(
        ui,
        Id::new("rail_srv_btn"),
        srv_rect,
        "Server",
        srv_active,
        &running_stacked,
        &idle_lbl,
        pal,
    ) {
        if srv_active {
            wc.shell.set_page(NavPage::Launch);
        } else if wc.settings.model_path.as_os_str().is_empty() {
            wc.shell
                .push_toast(tr(zh, "请先选择模型", "Select a model first"), now);
            wc.shell.set_page(NavPage::Model);
        } else if !wc.runtime.bin_ok {
            wc.shell
                .push_toast(tr(zh, "未检测到 Caldera 运行时", "Caldera runtime not detected"), now);
            wc.shell.set_page(NavPage::Server);
        } else {
            let _ = wc.server_manager.start(wc.settings);
            wc.shell.set_page(NavPage::Launch);
        }
    }
}

// ===========================================================================
// Sidebar Preset Dropdown Popup
// ===========================================================================
fn draw_sidebar_preset_popup(
    ui: &mut Ui,
    wc: &mut WorkbenchContext<'_>,
    pal: &Palette,
    full: Rect,
) {
    if !wc.shell.preset_dropdown_open {
        return;
    }
    if wc.settings.presets.is_empty() {
        wc.shell.preset_dropdown_open = false;
        return;
    }
    let ctx = ui.ctx().clone();
    let sy = (full.height() / DESIGN_H).clamp(0.75, 1.35);
    let pos = Pos2::new(full.left() + 33.0, full.top() + 314.0 * sy);
    let drop_rect = ctx
        .data(|d| d.get_temp::<Rect>(Id::new("sb_drop_rect")))
        .unwrap_or(Rect::NOTHING);

    let labels: Vec<String> = wc
        .settings
        .presets
        .iter()
        .map(|p| truncate_chars(&format!("{} · {}", p.name, preset_short_label(p)), 26))
        .collect();
    let max_w = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap(l.clone(), FontId::proportional(12.5), pal.text_primary)
                .size()
                .x
        })
        .fold(136.0_f32, f32::max);
    let menu_w = (max_w + 42.0).clamp(192.0, 320.0);
    let active_idx = wc.shell.active_preset_index(wc.settings);
    let avail_h = (full.bottom() - pos.y - 8.0).max(120.0);
    let mut picked: Option<usize> = None;

    let area_out = egui::Area::new(Id::new("sb_preset_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(&ctx, |ui| {
            ui.set_max_width(menu_w + 16.0);
            ui.set_max_height(avail_h);
            egui::Frame::NONE
                .fill(pal.bg_card)
                .stroke(Stroke::new(1.0, pal.accent))
                .corner_radius(CornerRadius::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                })
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(menu_w);
                    ScrollArea::vertical()
                        .id_salt("sb_preset_menu_scroll")
                        .max_height((avail_h - 12.0).max(80.0))
                        .show(ui, |ui| {
                            for (i, label) in labels.iter().enumerate() {
                                let sel = active_idx == Some(i);
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(menu_w, 28.0), Sense::click());
                                if sel {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(7),
                                        pal.pill_dark,
                                    );
                                } else if resp.hovered() {
                                    ui.painter()
                                        .rect_filled(r, CornerRadius::same(7), pal.bg_hover);
                                }
                                let p = &wc.settings.presets[i];
                                let dot_col = if p.color.trim().is_empty() {
                                    pal.accent
                                } else {
                                    crate::theme::parse_hex(&p.color)
                                };
                                ui.painter().circle_filled(
                                    Pos2::new(r.left() + 12.0, r.center().y),
                                    3.5,
                                    dot_col,
                                );
                                ui.painter().text(
                                    Pos2::new(r.left() + 22.0, r.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    FontId::proportional(12.5),
                                    if sel {
                                        pal.pill_text()
                                    } else {
                                        pal.text_primary
                                    },
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    picked = Some(i);
                                }
                            }
                        });
                });
        });

    if let Some(i) = picked {
        wc.shell.select_preset(wc.settings, i);
        wc.shell.preset_dropdown_open = false;
        return;
    }
    let close_menu = ctx.input(|i| {
        if i.key_pressed(egui::Key::Escape) {
            return true;
        }
        if i.pointer.primary_pressed() {
            if let Some(pt) = i.pointer.interact_pos() {
                return !area_out.response.rect.contains(pt) && !drop_rect.contains(pt);
            }
        }
        false
    });
    if close_menu {
        wc.shell.preset_dropdown_open = false;
    }
}

fn draw_toast(ui: &mut Ui, shell: &mut ShellState, pal: &Palette, full: Rect, now: f64) {
    if let Some((ref msg, until)) = shell.toast {
        if now < until {
            let toast_pos = Pos2::new(
                (full.center().x - 190.0).max(full.left() + 20.0),
                full.bottom() - 56.0,
            );
            egui::Area::new(Id::new("cb_toast"))
                .order(egui::Order::Tooltip)
                .fixed_pos(toast_pos)
                .show(ui.ctx(), |ui| {
                    ui.set_max_width(380.0);
                    egui::Frame::NONE
                        .fill(if pal.dark { pal.pill_dark } else { pal.bg_card })
                        .stroke(Stroke::new(1.0, pal.accent))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(16, 8))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(msg).size(13.0).color(if pal.dark {
                                    Color32::WHITE
                                } else {
                                    pal.text_primary
                                }),
                            );
                        });
                });
            ui.ctx().request_repaint();
        } else {
            shell.toast = None;
        }
    }
}

fn fit_text_to_width(painter: &egui::Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    if g.size().x <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().chain(std::iter::once(&'…')).collect();
        let w = painter
            .layout_no_wrap(cand, font.clone(), Color32::WHITE)
            .size()
            .x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "…".to_string()
    } else {
        chars[..lo].iter().chain(std::iter::once(&'…')).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_workbench_layout_preserves_design() {
        let design = compute_workbench_layout(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(DESIGN_W, DESIGN_H),
        ));
        assert!((design.rail_x - RAIL_X).abs() < 0.01);
        assert!((design.scrollbar_x - SCROLLBAR_X).abs() < 0.01);
        assert!((design.eff_card_w - CARD_W).abs() < 0.01);
        assert!((design.left_pad - (CARD_X - SIDEBAR_W)).abs() < 0.01);
        assert!((design.anchor_center_x - ANCHOR_CENTER_X).abs() < 0.01);
    }

    #[test]
    fn scroll_target_and_anchor_handle_last_section() {
        let offsets = [0.0, 300.0, 620.0, 900.0];
        let max_scroll = 640.0;
        assert_eq!(clamp_scroll_target(900.0, max_scroll), max_scroll);
        assert_eq!(clamp_scroll_target(-8.0, max_scroll), 0.0);
        assert_eq!(resolve_active_anchor(&offsets, max_scroll, max_scroll), 3);
        assert_eq!(resolve_active_anchor(&offsets, 300.0, max_scroll), 1);
    }

    #[test]
    fn anchors_are_non_empty() {
        for p in [
            NavPage::Launch,
            NavPage::Server,
            NavPage::Model,
            NavPage::Params,
            NavPage::Presets,
            NavPage::Logs,
            NavPage::Command,
            NavPage::Build,
            NavPage::BuildLogs,
            NavPage::Mcp,
            NavPage::Settings,
        ] {
            assert!(!p.anchors(true).is_empty());
            assert!(!p.anchors(false).is_empty());
        }
    }
}
