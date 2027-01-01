<div align="center">

# Caldera Launcher

[![English](https://img.shields.io/badge/English-blue)](README.md) [![中文](https://img.shields.io/badge/中文-red)](README_ZH.md)

</div>

❓ **这是什么？**

Caldera Launcher 是一个用 Rust 构建的轻量级桌面启动器，用于管理 **Caldera（Basalt 推理引擎，AMD Radeon / HIP 后端）**：启动与停止 `basalt serve` 服务、管理 `.basalt` 模型、可视化配置引擎参数与预设、下载模型，以及从源码拉取、编译并打包 Caldera。

界面基于 eframe/egui 0.38 自绘（Figma 3.0 工作台风格：左侧导航 + 顶部胶囊锚点 + 右侧遥测与启停栏），支持服务生命周期与 `/health` 健康状态机、参数注册表驱动的可视化配置、预设管理、实时硬件监控、实时日志与中英文界面。

✨ **有什么特点？**

- 🎨 **Figma 3.0 风格自绘 GUI**：工作台壳层（左侧模块导航 + 预设下拉、顶部渐隐标题与胶囊锚点、右侧遥测与启停栏、自定义滚动条、Toast）；深色/浅色/跟随系统主题；6 套主题色；弹簧过渡动效；SVG 矢量图标（不依赖图标字体）
- 🖥️ **页面模块**：启动、服务器、模型、参数、预设、MCP 管理、服务器日志、启动命令、编译、编译日志、设置；默认启动页可配置
- 🔎 **全局模糊搜索**（`Ctrl+F`）：搜索页面、参数分组与 CLI 参数，点击跳转到对应卡片锚点并高亮匹配参数
- 🧭 **Caldera 运行环境体检**：自动定位 Caldera 根目录（`CALDERA_ROOT`、当前目录及 exe 祖先目录）或手动浏览；检查 `bin/basalt(.exe)`、`serve/`、`models/`、Python、引擎版本、`--list-flags` 支持的参数与 `basalt-device --list-devices` 设备列表；可选覆盖 `--python`
- ⚙️ **服务全生命周期管理**：按 `basalt serve <模型> --host --port --alias --api-key/--api-key-file [参数]` 启动；基于 `/health` 的 `loaded` / `loading` / `percent` / `swap` 字段判定状态（已停止 / 启动中 / 加载中 / 监听未加载 / 运行中 / 切换模型中 / 停止中 / 错误），加载进度可视化；停止时先 `POST /unload`，再 SIGTERM，最后回收进程树（Windows Job Object / Unix 进程组）；120 秒启动超时提示
- 🎛️ **可视化参数配置**：参数注册表驱动 14 个分组 + 参数概览 + 自由参数（上下文与 KV、GPU 与多卡、专家缓存与内存调度、预填充与并发、投机解码、会话缓存、PLE 与 n-gram 表、采样与推理默认值、思考与回答控制、语法与过滤、控制向量、多模态 Vision、诊断/性能/调试、服务与安全）；仅启用并下发的参数会拼入命令（未启用 = 使用引擎默认值）；支持 bool/整数/浮点/枚举/可选值/可重复/成对参数控件，并按引擎 `--list-flags` 校验
- 📁 **模型管理**：扫描模型目录中的 `.basalt` 文件（优先自定义模型目录，否则 `Caldera 根目录/models` 或 exe 同级 `models`）；支持创建模型目录、手动选文件、查看模型大小与状态
- ⬇️ **HuggingFace 模型下载**：浏览作者 `florian862-art` 的 Basalt 模型（按下载量排序），列出仓库内 `.basalt` 变体；支持官方源 `huggingface.co` / 国内镜像 `hf-mirror.com` 一键切换；流式下载进度、取消与断点续传（`.part` + `Range`，仅 206 时续写，完成后原子改名）
- 💾 **预设系统**：保存/应用/覆盖/删除预设，JSON 导入导出，色标标识；侧边栏预设下拉快速切换；可设置启动时自动应用某个预设；预设保存 host/port/模型/别名/API Key/Caldera 参数与自由参数
- 📊 **实时日志**：实时采集 `basalt serve` 的 stdout/stderr，日志等级着色、加载进度解析、清空/复制、右键菜单复制全部、拖选到边缘自动滚动、自动滚动开关、最大行数限制；可选在程序目录写入 `caldera_launcher_<时间戳>.log`
- 📋 **启动命令预览**：与实际启动共用同一套参数组装逻辑，只读展示完整命令（`--api-key` 已脱敏），支持一键复制，并附参数传递说明
- 📈 **实时硬件监控**：右侧遥测栏显示 CPU / RAM / GPU / VRAM；Windows 使用 Win32 API + `nvidia-smi` + AMD ADLX（`adlx-lite`，无驱动时自动降级），Linux 读取 `/proc` 与 `/sys` 并兼容 `nvidia-smi`；窗口最小化时暂停采样
- 🛠️ **Caldera 源码编译**：
  - **环境检测**：必需项为 x86-64 AVX2（AVX-512 自动启用）、CMake ≥ 3.24、Ninja、Clang/Clang++；Windows 另需 VS MSVC C++ 工具链、Windows SDK（`rc.exe`）与 VS 开发者环境；Linux 另需 GCC/G++ ≥ 13；以及 ROCm/HIP SDK（`hipcc`）、Git、Python ≥ 3.12。结果落盘，必需项未齐全时禁用编译
  - **源码拉取**：默认仓库 `https://github.com/yassinsolim/caldera`、分支 `main`，可填 Tag；克隆/更新到程序同级 `caldera-source-code/`（或自定义源码工作目录），`git --progress` 进度条
  - **CMake 选项**：固定 HIP 后端（`-DBASALT_BACKEND=HIP`）、Ninja、Release、默认启用 `clang`/`clang++`；11 个内置模型架构点击式多选（`BASALT_MODELS`：qwen4exp、deepseek41、qwen35、qwen35moe、hy4flash、inkling2、ernie55、gemma4、glm5next、mistral5、museglimmer，或 `all`）；HIP 目标架构点击式多选（`gfx1030`–`gfx1201`）；开关 `BUILD_TESTING` / `BASALT_BUILD_BENCH` / `WERROR`；支持追加自定义 CMake 参数、目标与并行数；编译前自动加载 VS 开发者环境（`vcvars64.bat`）
  - **编译日志**：编译与克隆共用日志缓冲，同步落盘到源码树 `build-logs/build-*.log`；编译失败自动跳转编译日志页，支持复制、清空、打开日志文件/目录，下次启动回显上次日志
- 📦 **内嵌 Python 打包（Windows）**：当 `bin/` 下 `basalt.exe`、`basalt-bench.exe`、`basalt-vision.exe` 齐全后，一键生成 `dist/caldera-<tag>-windows-x64-hip.zip`：包含发布树（`serve/`、`tools/`、`data/`、`docs/`、`requirements.txt` 等，自动跳过测试/资源/缓存）、HIP 运行时 DLL（`amdhip64_*`、`rocblas`、`hipblaslt` 等）、VC++ 运行库，以及官方 Python 3.12 embeddable（SHA-256 校验、多镜像回退）+ 由 `pip download` 收集的 wheels（解包到 `site-packages`）
- 🌐 **中英文界面**：自动检测系统语言，设置页实时切换
- 🔐 **API 安全**：支持 `--api-key` / `--api-key-file` 配置与命令预览脱敏
- 🧩 **MCP 管理页**：Cursor 兼容 `mcpServers` JSON 的可视化编辑、启用/禁用与校验
- 🧪 **无界面自检**：`--check` 定位 Caldera、探测版本/flag/设备，打印启动命令与参数校验问题数后退出

📸 **界面预览**

<div align="center">

<img src="screenshot/screenshot_server.jpg" alt="服务器页" width="900" />
<p><i>服务器页：Caldera 根目录、运行时体检与主机 / 端口 / 别名 / API Key 配置</i></p>

<img src="screenshot/screenshot_model.jpg" alt="模型页" width="900" />
<p><i>模型页：.basalt 模型扫描、HuggingFace 下载与当前模型选择</i></p>

<img src="screenshot/screenshot_parm.jpg" alt="参数页" width="900" />
<p><i>参数页：参数注册表驱动的 14 个分组可视化配置</i></p>

<img src="screenshot/screenshot_server_log.jpg" alt="服务器日志页" width="900" />
<p><i>服务器日志页：basalt serve 实时日志与加载进度</i></p>

<img src="screenshot/screenshot_build.jpg" alt="编译页" width="900" />
<p><i>编译页：环境检测、源码拉取与 CMake 构建选项</i></p>

</div>

🚀 **如何安装？**

### 下载预构建版本（推荐）

从 [GitHub Releases](https://github.com/yihuishou/Caldera-launcher/releases) 下载预构建二进制：
- Windows：x64 `caldera_launcher_v<版本>.exe`，ARM64 `caldera_launcher_v<版本>_arm64.exe`
- Linux：x64 `caldera_launcher_v<版本>_linux_x86_64.tar.gz`，ARM64 `caldera_launcher_v<版本>_linux_aarch64.tar.gz`（解压后运行 `caldera-launcher`）

### 从源码构建

```bash
# 克隆仓库
git clone https://github.com/yihuishou/Caldera-launcher.git
cd Caldera-launcher

# 构建发布版本
cargo build --release

# 可执行文件位于
# target/release/caldera_launcher.exe（Linux 为 target/release/caldera_launcher）
```

### 依赖要求

- Rust 稳定版工具链（edition 2021，建议使用较新的 stable）
- Windows: 需要 Visual Studio Build Tools（MSVC）或 MinGW
- Linux: 需要 X11 开发库（文件对话框走 xdg-portal，无需 GTK）
- 运行时图形环境: 需要支持 **OpenGL 2.0 及以上** 的显卡驱动（Windows 未安装显卡驱动时系统仅提供 OpenGL 1.1，程序无法启动）

> 💡 **双击后没有反应 / 界面无法打开？** 本程序基于 eframe/egui（OpenGL 渲染），要求显卡驱动支持 OpenGL 2.0+。若在虚拟机、远程桌面或未安装显卡驱动的 Windows 上无法启动，请先安装显卡厂商驱动（或在虚拟机中开启 3D 加速）。实在无法安装驱动时，可将 [mesa-dist-win](https://github.com/pal1000/mesa-dist-win) 中的 `opengl32.dll` 与 `libgallium_wgl.dll`（x64，llvmpipe 软件渲染）复制到程序所在目录后再启动。

⚡ **快速使用？**

1. 准备 Caldera 运行环境：可在「编译」页从源码拉取并编译（需先通过环境检测），或解压 Caldera 发布包（包含 `bin/basalt.exe`、`serve/`、`models/` 等）
2. 启动 Caldera Launcher，进入「服务器」页，设置或「自动检测」Caldera 根目录；确认运行时体检显示 `basalt` 可用
3. 进入「模型」页：扫描模型目录（可一键创建 `models` 文件夹），或在「下载模型」中选择 HuggingFace 官方/镜像源，挑选并下载 `.basalt` 模型文件，然后选中它
4. 在「服务器」页配置主机、端口、别名、API Key 等；在「参数」页按需开启并填写引擎参数（未开启的项目不会下发，使用引擎默认值）
5. 可选：到「预设」页保存当前配置，并设置启动时自动应用
6. 回到「启动」页点击启动；等待服务进入「运行中」，即可点击「打开 Web UI」
7. 需要排查问题时查看「服务器日志」或「启动命令」页

📖 **详细文档在哪里？**

- 📚 [Caldera 编译环境要求与实机验证](doc/build-environment.md)
- 📚 [Caldera CMake 构建参数说明](doc/cmake-options.md)
- 📚 [basalt 启动参数速查（含默认值）](doc/parameter-summary.md)
- 📚 [basalt 原始参数清单](doc/parameter.txt)
- 🐛 [问题反馈](https://github.com/yihuishou/Caldera-launcher/issues)
- 💬 [讨论区](https://github.com/yihuishou/Caldera-launcher/discussions)

🧭 **说明与已知限制**

- 在线自更新读取 GitHub Releases（`yihuishou/Caldera-launcher`）最新版本，匹配 `caldera_launcher_v*.exe`（Windows x64 / `_arm64`）或 `caldera_launcher_v*_linux_{x86_64,aarch64}.tar.gz`（Linux）下载并自替换重启
- MCP 管理页目前用于 `mcpServers` 配置的编辑与持久化，尚未注入 `basalt serve` 启动参数
- 仅支持单模型启动（不生成 `--config` 多模型配置）
- 模型下载列表固定为 HuggingFace 作者 `florian862-art` 的 Basalt 模型
- 内嵌 Python 打包仅支持 Windows（官方发布工作流仍会构建 Windows x64 / ARM64 与 Linux x86_64 / aarch64 预构建产物）
- 配置文件默认保存在程序同目录的 `caldera_launcher_settings.json`，配置变更实时写盘

🤝 **如何贡献？**

1. Fork 项目
2. 创建功能分支 (`git checkout -b feature/AmazingFeature`)
3. 提交更改 (`git commit -m 'Add some AmazingFeature'`)
4. 推送到分支 (`git push origin feature/AmazingFeature`)
5. 创建 Pull Request

### 开发设置

```bash
# 构建
cargo build

# 运行测试
cargo test

# 代码格式化
cargo fmt

# 代码检查
cargo clippy
```

📄 **用什么许可证？**

本项目采用 [MIT 许可证](LICENSE) - 查看 LICENSE 文件了解详情。

---

**项目结构：**

```
src/
├── main.rs            # 入口：logger、--updater-switch、--check、--minimized、无边框透明窗口、内嵌图标
├── app.rs             # CalderaApp：配置加载、预设自动应用、主题跟随系统、路由、日志落盘、自检/更新/退出
├── theme.rs           # Figma 3.0 调色板（深/浅色）、6 套主题色、字体安装、渐变绘制
├── motion.rs          # 动画原语：临界阻尼弹簧、三次贝塞尔缓动、颜色插值
├── icons.rs           # SVG 路径解析与光栅化图标缓存（零图标字体依赖）
├── telemetry.rs       # 后台硬件监控：CPU/RAM/GPU/VRAM（Win32 + nvidia-smi + ADLX / Linux /proc /sys）
├── build.rs           # Caldera 源码克隆/更新、CMake 配置与构建执行、VS 开发者环境加载、编译日志落盘
├── env_check.rs       # 编译环境检测（AVX2/CMake/Ninja/Clang/MSVC/SDK/VS env/GCC/ROCm/Git/Python）
├── package.rs         # 内嵌 Python 打包（发布树 + HIP/VC 运行时 + Python 3.12 embeddable + wheels → zip）
├── model_download.rs  # HuggingFace 模型列表/变体查询与断点续传下载（官方/镜像）
├── caldera/           # Caldera（Basalt）集成
│   ├── runtime.rs     # 根目录定位/自动探测、运行时体检（basalt 版本、serve/、Python、flag、设备）
│   ├── command.rs     # 启动参数组装（serve 命令、API Key 脱敏预览）
│   ├── params.rs      # 参数注册表（14 分组 + 默认值/类型/范围/校验）与命令行拼接
│   └── health.rs      # /health 响应解析与状态探测（loaded/loading/percent/swap）
├── config/
│   └── settings.rs    # AppSettings、Preset、配置读写与默认值
├── engine/
│   └── server.rs      # ServerManager：basalt serve 生命周期、日志采集、/health 状态机、优雅停止/进程树回收
├── ui/                # GUI 视图与面板（Figma 3.0 自绘）
│   ├── workbench.rs            # 工作台壳层：侧边栏模块导航、预设下拉、顶部锚点、全局搜索、遥测栏、Toast
│   ├── launch_page.rs          # 启动页：服务状态、加载进度、快速启停、打开 Web UI、运行时摘要
│   ├── server_page.rs          # 服务配置页：Caldera 根目录/运行时体检/Python/主机/端口/别名/API 安全
│   ├── model_page.rs           # 模型页：模型目录、.basalt 扫描、HuggingFace 下载、当前模型
│   ├── params_page.rs          # 参数页：概览/校验/清空 + 14 分组卡片 + 自由参数
│   ├── presets_page.rs         # 预设页：保存/应用/覆盖/删除/JSON 导入导出、启动自动应用
│   ├── mcp_panel.rs            # MCP 管理页：mcpServers JSON 可视化编辑与启用/禁用
│   ├── logs_page.rs            # 服务器日志页与通用日志卡片组件
│   ├── command_page.rs         # 启动命令预览与参数说明
│   ├── build_panel.rs          # 编译页：环境检测、源码拉取、CMake 选项、编译与打包入口
│   ├── build_logs_page.rs      # 编译日志页
│   ├── settings_page.rs        # 设置页：启动器/外观与主题/运行时体检/配置/关于与更新
│   ├── search_index.rs         # 全局跨页模糊搜索索引
│   ├── common.rs               # 公共文本/进度条/状态标签/打开链接等绘制辅助
│   ├── widgets.rs              # Figma 3.0 基础控件库（输入框/开关/芯片组/卡片/滚动条等）
│   └── mod.rs                  # 模块声明
├── config/mod.rs      # 模块声明
├── engine/mod.rs      # 模块声明
├── i18n.rs            # 国际化（中英文键值映射）
├── net_proxy.rs       # ureq Agent（连接超时 + 系统代理）与 User-Agent
├── geo.rs             # 地理位置检测（镜像源优先级）
├── shortcut.rs        # 桌面快捷方式（.lnk / .desktop）与 Linux 集成自愈
└── updater.rs         # 自更新模块（检查/下载 GitHub Releases 资产、自替换重启、等待者进程与残留清理）
```

**技术栈：**
- 🦀 Rust 2021（eframe/egui 0.38，glow OpenGL 后端，Linux 使用 X11）
- 🎨 自绘 Figma 3.0 风格控件库 + SVG 路径光栅图标（不依赖 fluent-egui / iconflow）
- 📦 serde / serde_json（配置与预设序列化、HuggingFace JSON 解析）
- 📁 rfd 0.17（文件对话框，Linux 走 xdg-portal）
- ⬇️ ureq 3（gzip）/ tar / flate2 / zip 9 / sha2（下载、归档、SHA-256 校验）
- 🔄 poll-promise（异步任务）、chrono、dirs、sys-locale、log
- 🖼️ image（ico/png 窗口图标）
- 🪟 Windows: windows-sys（DWM/GDI/Job Object/进程等）、adlx-lite（AMD GPU 监控）、shortcuts-rs、raw-window-handle
- 🧪 开发依赖: tempfile；构建依赖: winres（Windows 图标/版本资源）

**支持的平台：**
- ✅ Windows 10/11（x64 / arm64，官方预构建产物覆盖）
- 🟡 Linux（X11，x64 / aarch64）：源码包含 Linux 适配（GCC 检测、`/proc` 遥测、进程组回收、`.desktop` 集成），但发布工作流当前未启用 Linux 产物；内嵌 Python 打包仅限 Windows

**相关链接：**
- [Caldera](https://github.com/yassinsolim/caldera) — 推理引擎（Basalt，AMD HIP）
- [egui](https://github.com/emilk/egui) — GUI 框架
- [eframe](https://github.com/emilk/egui/tree/master/crates/eframe) — 原生应用框架
