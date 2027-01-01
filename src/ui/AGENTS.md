# src/ui/ — Figma 3.0 UI 视图与面板目录

## OVERVIEW

纯 `egui 0.38` 自绘的 Figma 3.0 风格工作台：`workbench` 壳层承载全部页面（左侧导航与预设下拉、顶部标题/搜索/锚点、右侧遥测与启停栏、自定义滚动条、Toast），配合参数搜索索引与共用圆角控件库。业务逻辑委托给 `app` / `config` / `engine` / `caldera`。

## STRUCTURE

- mod.rs: 导出全部页面模块
- workbench.rs: 工作台主壳层；`ShellState`（当前 `NavPage`、锚点、预设下拉、搜索弹窗、Toast 等非持久化状态）、`WorkbenchContext` / `WorkbenchAction`、`draw_workbench()`；按 `NavPage` 分发到各页面
- launch_page.rs: 启动页 —— 服务状态、快速启停、快速预设应用、运行时摘要（3 张卡片）
- server_page.rs: 服务配置页 —— Caldera 根目录/Python、主机/端口/别名、API 安全、运行时体检
- model_page.rs: 模型管理页 —— 模型目录、HuggingFace 下载（官方/镜像源）、可用模型列表、当前模型（4 张卡片）
- params_page.rs: 参数配置页 —— 按 `caldera::params::GROUPS` 渲染分组卡片、校验提示与高级自由参数
- presets_page.rs: 预设管理页 —— 保存当前配置为预设、预设列表（应用/覆盖/删除/JSON 导入导出）、启动行为（3 张卡片）
- logs_page.rs: 服务日志页 —— 日志过滤/自动滚动/清空/复制/字体大小，基于 `ServerManager` 日志缓冲
- command_page.rs: 启动命令预览页 —— 与实际启动共用 `caldera::command`，`--api-key` 脱敏预览与复制
- build_panel.rs: 编译面板 —— 环境检测、源码仓库/分支/Tag（含当前 git 版本信息与「检查更新」按钮）、CMake 选项、命令预览与编译/打包触发（4 张卡片）
- build_logs_page.rs: 编译日志页 —— 展示 `BuildLog` 环形缓冲
- mcp_panel.rs: MCP 配置解析与 server 列表编辑（仅保存配置，尚未注入 `basalt serve` 启动参数）
- settings_page.rs: 设置页 —— 启动器（语言/默认启动页面/日志文件/桌面快捷方式）、外观与主题、运行时体检、配置、关于与更新（5 张卡片）；返回 `SettingsAction`
- search_index.rs: 全局跨模块搜索索引（页面 / 参数分组 / 参数项），支持中英文与 CLI flag 匹配，点击跳转页面与锚点并在参数页高亮
- widgets.rs: Figma 3.0 基础组件（`figma_card`、`figma_toggle`、`figma_toggle_row`、`figma_input_box`、`figma_drag_value`、`figma_chip_group`、`figma_auto_pill`、`figma_dialog`、`figma_custom_scrollbar`、`figma_rail_*`、`paint_window_controls` 等）
- common.rs: 共用小工具（`tr(zh, en)`、`muted`、`error`、`progress_bar`、`status_chip`、`open_url` / `open_path`、`format_size`）

## CONVENTIONS

- 大多数页面导出 `render(...) -> Vec<f32>`，返回卡片顶部屏幕 `y` 坐标供顶部锚点与滚动定位；`settings_page::render` 返回 `SettingsAction`（含 `refresh_runtime` / `toast` / `tops`）。
- 路由与页面切换由 `workbench::ShellState::set_page(NavPage)` 控制，页面本身不持久化状态。
- 文案两套机制：编译 / 环境检测 / MCP 面板用 `i18n::t(Key, lang)`；其余页面用 `common::tr(zh, en)` 内联中英文。
- 进程与后台生命周期严格由 `engine::ServerManager` 与各 Handle 管理；页面仅调用 Handle 方法并每帧读取 `snapshot()`。
- 外部链接/目录统一用 `common::open_url` / `common::open_path`（Windows 走 `cmd /C start` 并隐藏控制台）。

## ANTI-PATTERNS

- 页面内直接 spawn 进程或阻塞 UI 主线程执行网络/构建/探测
- 直接使用已移除的 `fluent_egui::winui` / `iconflow` 或硬编码每帧递归扫盘/spawn 命令
- 绕过 `ServerManager` / ShellState 私自切换页面或启动服务
- 在 `src/ui` 重新引入已清理的 `render_for_dialog` / 未用控件包装
