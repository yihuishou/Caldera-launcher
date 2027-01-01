# Caldera Launcher — Root

**Updated:** 2026-12-31
**Branch:** main

## OVERVIEW

Caldera（`basalt serve`）桌面启动器。Rust + eframe/egui 0.38 纯 egui 自绘（Figma 3.0 风格工作台），管理 `basalt serve` 进程（`/health` 状态机）、`.basalt` 模型与 HuggingFace 下载、参数注册表与预设、Caldera 源码克隆 / CMake（HIP）编译 / 内嵌 Python 打包、应用自更新（GitHub Releases）与桌面快捷方式。单 binary，无 Cargo workspace。

## STRUCTURE

```
root/
├── Cargo.toml              # 单 binary v0.1.3 → caldera_launcher(.exe)
├── build.rs                # winres 图标/版本信息（Windows，主动定位 rc.exe，失败仅告警）+ 图标复制（Linux）
├── caldera-launcher.png    # 窗口图标（main.rs include_bytes!）
├── assets/                 # caldera.ico（exe 资源图标）、NotoSansSC-Regular.ttf（内嵌 CJK 字体）
├── doc/                    # build-environment.md / cmake-options.md / parameter-summary.md / parameter.txt
├── .github/workflows/release.yml  # tag v* → Windows x64/arm64 + Linux x86_64/aarch64 → GitHub Release（macOS job 已注释）
└── src/
    ├── main.rs             # 入口: logger / --updater-switch / --check / --minimized / viewport / 字体
    ├── app.rs              # CalderaApp: 启动流程、状态同步、自动保存、Drop 清理
    ├── build.rs            # CloneHandle / BuildHandle / BuildLog：git 源码获取 + CMake 配置/构建
    ├── package.rs          # PackageHandle：内嵌便携 Python + wheels 打包为 zip
    ├── env_check.rs        # EnvCheckHandle：编译环境探测（按 doc/build-environment.md）
    ├── model_download.rs   # ModelDownloadHandle：HuggingFace / hf-mirror 模型列表与断点续传下载
    ├── updater.rs          # UpdaterHandle + --updater-switch 等待者：GitHub Releases 自更新
    ├── geo.rs              # should_use_mirror_first()：区域 → 镜像源优先级
    ├── net_proxy.rs        # build_agent()：ureq Agent（连接超时 + 系统代理 + UA）
    ├── shortcut.rs         # 桌面快捷方式（.lnk/.desktop）、Linux 集成自愈
    ├── telemetry.rs        # TelemetryHandle：CPU/RAM/GPU/VRAM 采样（Win32 / ADLX / nvidia-smi；Linux /proc）
    ├── theme.rs            # Palette / AccentTheme / 字体安装 / apply_theme / 渐变绘制
    ├── motion.rs           # anim_spring / lerp / lerp_color / scale_rect_about_center
    ├── icons.rs            # SVG 路径光栅 + 矢量图标（IconCache / 火山徽章 / 侧栏与导航图标）
    ├── i18n.rs             # Key + Language(Zh/En) + t()（编译 / 环境检测 / MCP 面板使用）
    ├── caldera/            # Caldera 领域层：params（注册表/校验/argv）、command（启动命令）、health、runtime
    ├── config/             # AppSettings / Preset / SettingsManager
    ├── engine/             # ServerManager：basalt serve 生命周期 + 日志 + /health
    └── ui/                 # 工作台壳层 + 页面 + widgets（见 src/ui/AGENTS.md）
```

## WHERE TO LOOK

| Task | Location | Notes |
|---|---|---|
| src 根散模块（app/build/package/updater 等） | src/AGENTS.md | Handle 模式、入口流程、主题/图标 |
| UI 页面、壳层与控件 | src/ui/AGENTS.md | `draw_workbench` 按 `NavPage` 分发 |
| `basalt serve` 生命周期、日志 | src/engine/AGENTS.md | `ServerManager` 状态机 + `/health` |
| AppSettings / Preset / 读写 | src/config/AGENTS.md | `caldera_launcher_settings.json` |
| 参数注册表 / 校验 / argv | src/caldera/params.rs | `SPECS` / `GROUPS` / `build_param_args` / `validate` |
| 启动命令组装与脱敏预览 | src/caldera/command.rs | `build_serve_args` / `display_command` |
| `/health` 字段解析 | src/caldera/health.rs | `loaded` / `loading` / `percent` / `swap` |
| 根目录/版本/flag/设备探测 | src/caldera/runtime.rs | `auto_detect` / `probe` |
| 自更新 | src/updater.rs | 仓库 `yihuishou/Caldera-launcher` Releases |
| 模型下载 | src/model_download.rs | 支持官方源与 hf-mirror，`.part` 断点续传 |
| 编译环境检测 | src/env_check.rs | 依据 `doc/build-environment.md` |
| CMake 选项与命令 | src/build.rs + src/ui/build_panel.rs | 依据 `doc/cmake-options.md` |
| 打包 | src/package.rs | 由编译面板触发 |
| 桌面快捷方式 | src/shortcut.rs | 设置页「启动器」卡片调用 |
| 参数参考文档 | doc/parameter-summary.md / doc/parameter.txt | 以 `basalt serve` 实际参数为准 |

## CODE MAP (核心符号)

| Symbol | Location | Role |
|---|---|---|
| main | src/main.rs | logger、`--updater-switch`、`--check`、`--minimized`、无边框透明窗口、字体安装 |
| CalderaApp | src/app.rs | 应用根：settings / manager / env_check / clone / build / package / updater / telemetry / shell |
| ServerManager | src/engine/server.rs | `basalt serve` 启停、日志缓冲、`/health` 状态机 |
| AppSettings / Preset | src/config/settings.rs | 全局配置（47 字段）/ 预设（15 字段）；`normalized_start_view()` |
| SettingsManager | src/config/settings.rs | exe 同目录 `caldera_launcher_settings.json` load/save |
| EnvCheckHandle | src/env_check.rs | 环境检测后台任务 |
| CloneHandle / BuildHandle | src/build.rs | 源码 clone/update、CMake 构建（含进程树终止） |
| PackageHandle | src/package.rs | 内嵌 Python 打包 |
| ModelDownloadHandle | src/model_download.rs | 模型下载后台任务 |
| UpdaterHandle / run_updater_waiter | src/updater.rs | 检查/下载/替换自身 + `--updater-switch` 等待者 |
| create_desktop_shortcut | src/shortcut.rs | Windows `.lnk` / Linux `.desktop` 创建 |
| draw_workbench | src/ui/workbench.rs | 工作台壳层与页面路由（`NavPage`） |
| build_agent | src/net_proxy.rs | 共享 ureq Agent：30s 连接超时 + 系统代理 |

## 启动流程 (高层)

1. `main`：`init_logger()` 读取 exe 同目录配置的 `log_to_file`，决定写 `caldera_launcher_<ts>.log` 还是 NoOp。
2. `--updater-switch <pid> <exe_path>` → `run_updater_waiter()` 无 UI 等待旧进程退出后换入新版本并退出；否则 `cleanup_leftovers_on_startup()` 清理残留。
3. `--check`：无界面打印运行时摘要、将生成的启动命令与参数校验问题后退出（供脚本/排障）。
4. eframe 启动：`app_id = com.yihuishou.caldera_launcher`，无边框透明窗口 `1301x830`（最小 `1120x720`），`theme::install_fonts()` 内嵌 Noto Sans SC，创建 `CalderaApp`。
5. `CalderaApp::new`：读配置 → 校正环境检测必需项 → 自动定位 Caldera 根目录 → 语言（配置优先，其次系统区域）→ 若 `auto_start_preset_name` 命中则应用预设 → 应用主题 / 日志开关 / 启动 Linux 集成自愈 → 回显上次编译日志 → 规范化 `default_start_view` 并选初始 `NavPage`（launch / server）→ 初始化 `ShellState` 与各 Handle。
6. `logic()`：`ServerManager::tick()` 探测进程与 `/health`；`auto` 主题 1.5s 节流检测；同步环境检测与编译日志路径；自动启动预设触发首帧启动并跳到启动页；更新进入 `Installing` 时保存配置并关闭窗口交给等待者；配置序列化结果变化即写盘。
7. `Drop`：停止服务、取消各后台 Handle、保存配置。

## 全局约束

- 单 binary；Windows 为主（Linux 保留可编译：Wayland feature、`.desktop` 集成与解压自更新）。
- 进程管理：`std::process::Child` + `Arc<Mutex<..>>` + `Drop` 自动停止；`basalt serve` 仅由 `ServerManager` 启动。
- 后台任务统一 Handle 模式：`Arc<AtomicBool>` 取消 + `Arc<Mutex<Status>>` + worker 线程，UI 每帧 `snapshot()`。
- 网络请求统一走 `net_proxy::build_agent()`（连接超时 30s、不设总超时；Windows 读取系统代理）；镜像回退由 `geo::should_use_mirror_first()` 决定。
- i18n：编译 / 环境检测 / MCP 面板走 `i18n::Key` + `i18n::t()`；其余页面多为内联 `tr(zh, en)`。后台日志/错误串为英文，UI 层拼本地化前缀。
- 参数默认不下发：`caldera_params` 为稀疏 map，只保存用户显式设置项（见 `caldera/params.rs`）。

## ANTI-PATTERNS

- 在 UI / app 中直接 spawn `basalt serve`（必须经 `ServerManager`）。
- 绕过 `net_proxy::build_agent()` 自建 HTTP client。
- 在 UI 或 engine 中硬编码默认值而不经过 `AppSettings/Preset`。
- 在 UI 主线程执行阻塞式网络/构建/探测。
- 引入额外图标字体导致内存上涨（CJK 仅内嵌 `assets/NotoSansSC-Regular.ttf`）。
- 新增顶层模块未在 `main.rs` 注册 `pub mod`。

## COMMANDS

```
cargo build --release   # → target/release/caldera_launcher.exe（配置读写 exe 同目录）
cargo test --offline    # 内联 #[cfg(test)] 测试
cargo run -- --check    # 无界面输出运行时摘要 / 启动命令 / 参数校验
cargo run -- --minimized
Release: git tag v* → .github/workflows/release.yml（Windows x64 + arm64）→ GitHub Release
```

## NOTES

- `doc/` 在仓库根目录，不在 `src/`；`docs/`（上游 Caldera 文档）仅作为外部参考。
- MCP 面板（`src/ui/mcp_panel.rs`）目前只保存配置，尚未注入 `basalt serve` 启动参数。
- 自更新资产名与发布工作流一致：`caldera_launcher_v*.exe` / `caldera_launcher_v*_arm64.exe`（Linux 支持 `_linux_{arch}.tar.gz`）。
- 配置结构未启用 `deny_unknown_fields`，反序列化时未知字段自动忽略。
