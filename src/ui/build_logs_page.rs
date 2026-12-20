//! 编译日志页（保留）：展示 build.rs 的 BuildLog 环形缓冲。

use crate::build::BuildHandle;
use crate::config::settings::AppSettings;
use crate::theme::Palette;
use crate::ui::common::tr;
use crate::ui::logs_page;
use egui::Ui;

pub fn render(
    ui: &mut Ui,
    pal: &Palette,
    settings: &mut AppSettings,
    build_handle: &BuildHandle,
    card_w: f32,
    zh: bool,
) -> Vec<f32> {
    let log = build_handle.log();
    let lines = log.snapshot();
    let title = tr(zh, "编译日志", "Build Logs");
    let (tops, cleared) = logs_page::render_log_card(
        ui,
        pal,
        settings,
        zh,
        &title,
        &lines,
        0.0,
        "build_log_scroll_area",
        card_w,
    );
    if cleared {
        log.clear();
    }
    tops
}
