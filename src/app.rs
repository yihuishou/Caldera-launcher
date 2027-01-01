//! Caldera Launcher 应用根：路由、状态同步、配置持久化。
//! 界面采用参考启动器的 Figma 3.0 工作台壳层（左侧栏 / 顶部锚点 / 右侧遥测栏）。

use crate::build::{BuildHandle, BuildLog, CloneHandle};
use crate::package::PackageHandle;
use crate::caldera::runtime::{self, RuntimeInfo};
use crate::config::settings::{AppSettings, SettingsManager};
use crate::engine::server::{ServerManager, ServerState};
use crate::env_check::EnvCheckHandle;
use crate::i18n::Language;
use crate::icons::IconCache;
use crate::telemetry::TelemetryHandle;
use crate::theme::Palette;
use crate::ui::workbench::{draw_workbench, NavPage, ShellState, WorkbenchContext};

pub struct CalderaApp {
    settings: AppSettings,
    settings_manager: SettingsManager,
    manager: ServerManager,
    runtime: RuntimeInfo,
    shell: ShellState,
    lang: Language,
    env_check: EnvCheckHandle,
    clone_handle: CloneHandle,
    build_handle: BuildHandle,
    package_handle: PackageHandle,
    updater: crate::updater::UpdaterHandle,
    telemetry: TelemetryHandle,
    icons: IconCache,
    auto_start_pending: bool,
    refresh_runtime_pending: bool,
    start_minimized: bool,
    theme_applied: Option<(bool, String)>,
    last_saved: Vec<u8>,
    last_system_dark: Option<bool>,
    last_system_theme_check: f64,
    notified_srv_err: bool,
    update_close_sent: bool,
}

impl CalderaApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_minimized: bool) -> Self {
        let settings_manager = SettingsManager::new();
        let mut settings = settings_manager.load().unwrap_or_default();
        // 环境检测清单变更（Git / ROCm / Python 改为必需）后校正旧配置中的必需标记
        crate::env_check::normalize_required_entries(&mut settings.env_check_result);

        // 未配置根目录时尝试自动定位 Caldera 包
        if settings.caldera_root.as_os_str().is_empty() {
            if let Some(root) = runtime::auto_detect() {
                settings.caldera_root = root;
            }
        }

        // 语言：配置优先，其次系统区域
        let locale = sys_locale::get_locale().unwrap_or_default();
        let default_lang = if locale.starts_with("zh") {
            Language::Zh
        } else {
            Language::En
        };
        let lang = match settings.language.as_str() {
            "en" => Language::En,
            "zh" => Language::Zh,
            _ => default_lang,
        };
        if settings.language.is_empty() {
            settings.language = match default_lang {
                Language::Zh => "zh".to_string(),
                Language::En => "en".to_string(),
            };
        }

        // 启动时自动应用预设（可选）
        let mut auto_start_pending = false;
        if let Some(name) = settings.auto_start_preset_name.clone() {
            if let Some(preset) = settings.presets.iter().find(|p| p.name == name).cloned() {
                preset.apply_to(&mut settings);
                auto_start_pending = true;
            }
        }

        let runtime = runtime::probe(&settings.caldera_root);
        cc.egui_ctx.set_zoom_factor(1.0);

        // 首次主题检测与兜底
        let detected_sys_dark = detect_system_dark(&cc.egui_ctx);
        let last_system_dark = Some(detected_sys_dark);
        if settings.theme_mode == "auto" {
            settings.dark_mode = detected_sys_dark;
        } else {
            settings.dark_mode = settings.theme_mode == "dark";
        }
        let accent = crate::theme::parse_hex(&settings.accent_color);
        crate::theme::apply_theme(&cc.egui_ctx, settings.dark_mode, accent);

        crate::set_log_to_file(settings.log_to_file);
        std::thread::spawn(crate::shortcut::ensure_linux_integration);

        let build_log = BuildLog::default();
        let clone_handle = CloneHandle::new(build_log.clone());
        // 启动时后台读取源码目录当前 git 版本（分支 / 提交哈希），供编译面板显示
        clone_handle.refresh_version();
        let build_handle = BuildHandle::new(build_log.clone());
        let package_handle = PackageHandle::new(build_log);
        // 启动时回显上次编译日志文件（完整日志仍在文件内，可点「打开日志文件」查看）
        let last_log = settings.build_last_log_path.trim().to_string();
        if !last_log.is_empty() {
            build_handle
                .log()
                .load_file(std::path::Path::new(&last_log));
        }

        // 默认启动页面：只认 "launch" / "server"，异常值统一回退并写回规范值
        settings.default_start_view = settings.normalized_start_view().to_string();
        let initial_page = if settings.default_start_view == "launch" {
            NavPage::Launch
        } else {
            NavPage::Server
        };
        let active_preset_name = settings
            .auto_start_preset_name
            .clone()
            .filter(|n| settings.presets.iter().any(|p| &p.name == n))
            .or_else(|| {
                settings
                    .presets
                    .iter()
                    .find(|p| {
                        !p.model_path.as_os_str().is_empty()
                            && p.model_path == settings.model_path
                    })
                    .map(|p| p.name.clone())
            })
            .or_else(|| settings.presets.first().map(|p| p.name.clone()));
        let shell = ShellState {
            page: initial_page,
            active_preset_name,
            ..Default::default()
        };

        let last_saved = serde_json::to_vec(&settings).unwrap_or_default();
        let theme_applied = Some((settings.dark_mode, settings.accent_color.clone()));

        Self {
            settings,
            settings_manager,
            manager: ServerManager::new(),
            runtime,
            shell,
            lang,
            env_check: EnvCheckHandle::new(),
            clone_handle,
            build_handle,
            package_handle,
            updater: crate::updater::UpdaterHandle::new(),
            telemetry: TelemetryHandle::new(),
            icons: IconCache::default(),
            auto_start_pending,
            refresh_runtime_pending: false,
            start_minimized,
            theme_applied,
            last_saved,
            last_system_dark,
            last_system_theme_check: 0.0,
            notified_srv_err: false,
            update_close_sent: false,
        }
    }

    fn refresh_runtime(&mut self) {
        let root_text = self.settings.caldera_root.to_string_lossy().to_string();
        if !root_text.trim().is_empty() {
            if let Some(root) = runtime::locate_root(&root_text) {
                if root != self.settings.caldera_root {
                    self.settings.caldera_root = root;
                }
            }
        }
        self.runtime = runtime::probe(&self.settings.caldera_root);
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings_manager.save(&self.settings) {
            log::error!("保存配置失败: {}", e);
        }
    }

    /// 编译开始后记录本次日志文件路径到设置
    fn sync_build_log_path(&mut self) {
        if let Some(path) = self.build_handle.snapshot().log_path {
            let path = path.display().to_string();
            if self.settings.build_last_log_path != path {
                self.settings.build_last_log_path = path;
            }
        }
    }

    /// 环境检测完成后：落盘结果条目、更新时间与必需项汇总
    fn sync_env_check(&mut self) {
        if let crate::env_check::EnvCheckState::Done(results) = self.env_check.snapshot().state {
            let entries = crate::env_check::to_entries(&results);
            if self.settings.env_check_result != entries {
                self.settings.env_check_all_required_ok =
                    crate::env_check::all_required_found_entries(&entries);
                self.settings.env_check_checked_at =
                    Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
                self.settings.env_check_result = entries;
            }
        }
    }
}

impl eframe::App for CalderaApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let now = ctx.input(|i| i.time);

        // 服务进程 tick（进程退出 + /health 限频探测）
        self.manager.tick();

        // 遥测线程仅在窗口未最小化时采样
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.telemetry.set_active(!minimized);

        // 运行时体检请求（下一帧执行）
        if self.refresh_runtime_pending {
            self.refresh_runtime_pending = false;
            self.refresh_runtime();
        }

        // 开机最小化（仅首帧）
        if self.start_minimized {
            self.start_minimized = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        // 语言
        self.lang = match self.settings.language.as_str() {
            "en" => Language::En,
            "zh" => Language::Zh,
            _ => self.lang,
        };

        // 主题（auto 跟随系统，1.5s 节流检测）
        if self.settings.theme_mode == "auto" {
            if self.last_system_dark.is_none() || (now - self.last_system_theme_check) >= 1.5 {
                self.last_system_theme_check = now;
                self.last_system_dark = Some(detect_system_dark(ctx));
            }
            self.settings.dark_mode = self.last_system_dark.unwrap_or(false);
        } else {
            self.settings.dark_mode = self.settings.theme_mode == "dark";
        }
        let sig = (self.settings.dark_mode, self.settings.accent_color.clone());
        if self.theme_applied.as_ref() != Some(&sig) {
            let accent = crate::theme::parse_hex(&self.settings.accent_color);
            crate::theme::apply_theme(ctx, self.settings.dark_mode, accent);
            self.theme_applied = Some(sig);
        }

        // 日志开关同步
        crate::set_log_to_file(self.settings.log_to_file);

        // 环境检测结果同步（结果落盘 / 编译开关随工具包可用性校正）
        self.sync_env_check();
        // 编译日志文件路径同步（供「打开日志文件/目录」与下次启动回显）
        self.sync_build_log_path();

        // 首帧自动启动（由 auto_start_preset_name 触发）
        if self.auto_start_pending {
            self.auto_start_pending = false;
            let _ = self.manager.start(&self.settings);
            self.shell.set_page(NavPage::Launch);
        }

        // 错误 Toast（防止每帧重复弹）
        match self.manager.state() {
            ServerState::Error(err) => {
                if !self.notified_srv_err {
                    self.notified_srv_err = true;
                    let hint = if matches!(self.lang, Language::Zh) {
                        "请到「服务器日志」查看原因"
                    } else {
                        "check Server Logs for details"
                    };
                    self.shell.push_toast(format!("{} · {}", err, hint), now);
                }
            }
            _ => self.notified_srv_err = false,
        }

        // 自更新：新版本已换入正式名并启动等待者，关闭主窗口退出（Drop 停服务/存配置）
        if self.updater.snapshot().state == crate::updater::UpdateState::Installing
            && !self.update_close_sent
        {
            self.update_close_sent = true;
            self.save_settings();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // 配置变更持久化（变更即写盘，避免丢失）
        if let Ok(snapshot) = serde_json::to_vec(&self.settings) {
            if snapshot != self.last_saved {
                self.save_settings();
                self.last_saved = snapshot;
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::TRANSPARENT))
            .show(ui, |ui| {
                let pal = Palette::from_config(self.settings.dark_mode, &self.settings.accent_color);
                let telemetry_snap = self.telemetry.snapshot();
                let action = {
                    let mut wc = WorkbenchContext {
                        settings: &mut self.settings,
                        settings_manager: &self.settings_manager,
                        shell: &mut self.shell,
                        server_manager: &mut self.manager,
                        runtime: &self.runtime,
                        env_check: &self.env_check,
                        clone_handle: &self.clone_handle,
                        build_handle: &mut self.build_handle,
                        package_handle: &self.package_handle,
                        updater: &self.updater,
                        telemetry: &telemetry_snap,
                        lang: &mut self.lang,
                        icons: &mut self.icons,
                    };
                    draw_workbench(ui, &mut wc, &pal)
                };
                if action.refresh_runtime {
                    self.refresh_runtime_pending = true;
                }
            });
    }

    /// 透明窗口依赖全透明清屏色，避免无边框 16px 圆角外缘透出不透明边角。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }
}

impl Drop for CalderaApp {
    fn drop(&mut self) {
        self.manager.stop();
        self.env_check.request_cancel();
        self.clone_handle.request_cancel();
        self.build_handle.request_cancel();
        self.package_handle.request_cancel();
        self.updater.request_cancel();
        self.save_settings();
    }
}

/// 零子进程查询系统深/浅色主题偏好（Windows 直读 `AppsUseLightTheme`，其余平台回退 egui system_theme）
fn detect_system_dark(ctx: &egui::Context) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::{c_void, OsStr};
        use std::os::windows::ffi::OsStrExt;
        const HKEY_CURRENT_USER: isize = (0x8000_0001_u32 as i32) as isize;
        const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

        #[link(name = "advapi32", kind = "dylib")]
        extern "system" {
            fn RegGetValueW(
                hkey: isize,
                lp_sub_key: *const u16,
                lp_value: *const u16,
                dw_flags: u32,
                pdw_type: *mut u32,
                pv_data: *mut c_void,
                pcb_data: *mut u32,
            ) -> i32;
        }

        let subkey: Vec<u16> =
            OsStr::new("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
                .encode_wide()
                .chain(Some(0))
                .collect();
        let val_name: Vec<u16> = OsStr::new("AppsUseLightTheme")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut data: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                val_name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut data as *mut u32).cast::<c_void>(),
                &mut size,
            )
        };
        if rc == 0 {
            return data == 0;
        }
    }
    ctx.input(|i| i.raw.system_theme) == Some(egui::Theme::Dark)
}
