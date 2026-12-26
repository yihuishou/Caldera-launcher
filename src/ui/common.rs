//! Caldera 启动器界面共用小工具（文字、进度条、外部链接、格式化）。

use crate::theme::Palette;
use egui::{Color32, CornerRadius, RichText, Stroke, Ui};
use std::path::Path;

pub fn tr(zh: bool, zh_s: &str, en_s: &str) -> String {
    if zh {
        zh_s.to_string()
    } else {
        en_s.to_string()
    }
}

pub fn muted(ui: &mut Ui, pal: &Palette, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .size(12.0)
            .color(pal.text_muted),
    );
}

pub fn warn(ui: &mut Ui, pal: &Palette, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .size(12.5)
            .color(pal.warn_yellow),
    );
}

pub fn error(ui: &mut Ui, pal: &Palette, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .size(12.5)
            .color(pal.danger_red),
    );
}

/// 圆角进度条（强调色填充 + 居中百分比）
pub fn progress_bar(ui: &mut Ui, pal: &Palette, frac: f32, width: f32, label: &str) {
    let frac = frac.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
    let r = CornerRadius::same(9);
    ui.painter().rect_filled(rect, r, pal.bg_input);
    if frac > 0.0 {
        let fill_w = (rect.width() * frac).max(6.0);
        let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        ui.painter().rect_filled(fill_rect, r, pal.accent);
    }
    ui.painter().rect_stroke(
        rect,
        r,
        Stroke::new(1.0, pal.border_input),
        egui::StrokeKind::Inside,
    );
    if !label.is_empty() {
        let tc = if frac > 0.55 {
            pal.pill_text()
        } else {
            pal.text_primary
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.5),
            tc,
        );
    }
}

/// 胶囊状态标签（圆点 + 文本）
pub fn status_chip(ui: &mut Ui, pal: &Palette, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), egui::FontId::proportional(12.5), pal.text_primary);
    let w = galley.size().x + 38.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::hover());
    let r = CornerRadius::same(14);
    ui.painter().rect_filled(rect, r, pal.bg_input);
    ui.painter()
        .rect_stroke(rect, r, Stroke::new(1.0, pal.border_input), egui::StrokeKind::Inside);
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 3.5, color);
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(12.5),
        pal.text_primary,
    );
}

/// 打开浏览器（无控制台弹窗）。
pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", "", url]);
        crate::caldera::runtime::configure_command(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
}

/// 用系统默认程序打开文件或目录（无控制台弹窗）。
pub fn open_path(path: &Path) {
    let target = path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/C", "start", "", target.as_str()]);
        crate::caldera::runtime::configure_command(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(&target).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
    {
        let _ = std::process::Command::new("open").arg(&target).spawn();
    }
}

pub fn format_size(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GIB {
        format!("{:.2} GiB", bytes as f64 / GIB)
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB)
    }
}
