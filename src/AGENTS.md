# src/ 根散模块

## OVERVIEW

src 根下包含应用外壳与核心子系统：Caldera 进程/配置/领域层、编译与打包、环境检测、模型下载、自更新、主题与动效、图标、遥测、网络/区域、快捷方式。面板与壳层见 `ui/`，服务进程见 `engine/`，配置见 `config/`，Caldera 领域模型见 `caldera/`。

## STRUCTURE

- main.rs: 入口（`windows_subsystem = "windows"`）：`init_logger`（按配置 `log_to_file` 选 FileLogger 写 `caldera_launcher_<ts>.log` 或 NoOp）、`--updater-switch <pid> <exe_path>` waiter、`cleanup_leftovers_on_startup`、`--check` 无界面自检、`--minimized`、无边框透明 `1301x830`（最小 `1120x720`）窗口、`theme::install_fonts`、`load_window_icon`
- app.rs: `CalderaApp`（`settings`/`settings_manager`/`manager`/`runtime`/`env_check`/`clone_handle`/`build_handle`/`package_handle`/`updater`/`telemetry`/`shell`/`lang`/`icons`）+ 启动初始化、`logic()` 每帧同步（服务 tick、主题 1.5s 检测、环境检测/编译日志落盘、自动启动预设、更新重启、配置变更即保存）+ `Drop` 清理
- build.rs: `CloneHandle`（git clone/fetch/checkout 到程序同级 `caldera-source-code/`；当前版本信息 `GitVersion`、只 fetch 不改工作区的「检查更新」`UpdateCheckState`）+ `BuildHandle`（CMake 配置/构建，`kill_tree` 终止）+ `BuildLog`（环形缓冲，供编译日志页）+ CMake 选项清单 `CMAKE_OPTIONS` 与命令拼接（依据 `doc/cmake-options.md`，固定 HIP 后端）
- package.rs: `PackageHandle`：把 `bin/` 与便携 Python 3.12（embeddable + wheels）打包为 `dist/caldera-<tag>-windows-x64-hip.zip`；仅 wheel 收集调用本机 Python/pip
- env_check.rs: `EnvCheckHandle` + 编译环境探测（依据 `doc/build-environment.md`：CPU AVX2、CMake ≥3.24、Ninja、Clang；Windows MSVC/SDK/VS env；Linux GCC ≥13；ROCm/Git/Python 为必需；版本过低为 `Probe::Outdated`）+ `EnvCheckEntry` 落盘 / `normalize_required_entries` / `all_required_found_entries`
- model_download.rs: `ModelDownloadHandle`：HuggingFace / hf-mirror 模型列表与 `.basalt` 文件下载，`.part` 断点续传
- updater.rs: `UpdaterHandle`（check/install/snapshot/request_cancel）+ `run_updater_waiter` / `cleanup_leftovers_on_startup`：从 `yihuishou/Caldera-launcher` Releases 下载并自替换重启
- geo.rs: `should_use_mirror_first()`：按系统区域决定是否优先 gh-proxy 镜像（仅 updater 使用）
- net_proxy.rs: `build_agent()`：共享 ureq Agent（30s 连接超时、Windows 系统代理、UA `caldera-launcher`）；`USER_AGENT` / `ERR_NETWORK` / `CHUNK_SIZE`
- shortcut.rs: `create_desktop_shortcut()`（Windows `.lnk` / Linux `.desktop`）、`ensure_linux_integration()` Linux 迁移与 autostart 自愈
- telemetry.rs: `TelemetryHandle` / `TelemetrySnapshot`：1.5s 后台采样 CPU/RAM/GPU/VRAM（Win32、`nvidia-smi`、ADLX；Linux `/proc` + `/sys/class/drm`）；窗口最小化时停采
- theme.rs: `Palette::from_config`、`AccentTheme`（6 套强调色）、`parse_hex` / `accent_color`、`install_fonts`（内嵌 Noto Sans SC）、`apply_theme`、`paint_vertical_gradient`、布局常量（`DESIGN_W/H` 等）
- motion.rs: `anim_spring`（解析阻尼弹簧，egui temp data 存储）、`SpringState`、`lerp` / `lerp_color` / `scale_rect_about_center`
- icons.rs: SVG 路径光栅与矢量图标（`IconCache`、火山徽章 `paint_mascot_badge`、导航图标、`paint_chevron` 等）
- i18n.rs: `Key` enum + `Language(Zh/En)` + `t()`；当前仅保留编译/打包、环境检测、MCP 面板与复制按钮等实际使用的键；其它页面使用 `ui::common::tr(zh, en)`

## CONVENTIONS

- 字体仅通过 `theme::install_fonts` 静态嵌入一次 `assets/NotoSansSC-Regular.ttf`；无 fluent-egui / iconflow 依赖。
- 后台任务统一 Handle 模式（`env_check` / `clone` / `build` / `package` / `model_download` / `updater` / `telemetry`）：`Arc<AtomicBool>` 取消 + `Arc<Mutex<Status>>` + worker 线程，UI 每帧 `snapshot()`。
- 网络请求统一经 `net_proxy::build_agent()`；子进程统一经 `ServerManager`、`build`、`package`、`telemetry` 或 `caldera::runtime::configure_command`（隐藏控制台窗口）。
- 新增顶层模块必须在 `main.rs` 注册 `pub mod`。
- 错误统一 `Result<T, String>`；后台任务错误信息记录原因，UI 层负责本地化前缀。

## ANTI-PATTERNS

- 在 `app.rs` / `ui/` 中绕过 `engine::server::ServerManager` 直接 spawn `basalt serve`
- 绕过 `net_proxy::build_agent()` 自建 HTTP client
- 引入额外大体积 UI 图标字体导致内存暴涨
- 在 `src/i18n.rs` 新增无人引用的键（页面文案优先用 `tr(zh, en)`）
