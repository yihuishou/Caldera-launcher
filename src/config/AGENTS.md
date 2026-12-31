# src/config/ — 配置与预设目录

## OVERVIEW

`AppSettings` / `Preset` 定义、serde 默认值与配置文件读写入口。不直接参与 UI 渲染或进程管理。

## STRUCTURE

- settings.rs:
  - `AppSettings`（47 个字段）：Caldera 根目录/Python、稀疏参数 `caldera_params` 与高级参数 `caldera_extra_args`、Host/Port/模型路径/模型目录/下载源/别名/API Key、MCP 配置字段、`presets` / `auto_start_preset_name`、日志显示与文件日志开关、主题（`dark_mode` / `theme_mode` / `accent_color`）与语言、编译配置（`build_*` / `env_check_*`）、`default_start_view`
  - `Preset`（15 个字段）：`name`、`caldera_params`、`caldera_extra_args`、`host`、`port`、`api_key`、`api_key_file`、`model_path`、`model_dir`、`alias`、`mcp_enabled`、`mcp_server_states`、`color`、`imported`、`imported_decl`；`Preset::from_settings` / `apply_to`
  - `SettingsManager`：exe 同目录 `caldera_launcher_settings.json` 的 `load` / `save`
  - `McpServerSummary` + `parse_mcp_servers()`：解析 Cursor 兼容的 `mcpServers` JSON 供 MCP 面板展示
  - `AppSettings::normalized_start_view()`：仅 `"launch"` 视为启动页，其余（含空/未知值）归一为 `"server"`
- mod.rs: 导出配置模块

## WHERE TO LOOK

| Task | Location | Notes |
|---|---|---|
| AppSettings 字段与默认值 | settings.rs (`AppSettings` / `Default`) | 默认值函数集中在文件顶部 `default_*` |
| Preset 保存/应用 | settings.rs (`Preset::from_settings` / `apply_to`) | 预设只覆盖其 15 个字段 |
| 配置文件读写 | settings.rs (`SettingsManager`) | `CONFIG_FILE = caldera_launcher_settings.json`，位于 exe 同目录 |
| 默认启动页规范化 | settings.rs (`normalized_start_view`) | 启动与设置页共用 |
| MCP 配置解析 | settings.rs (`parse_mcp_servers`) | 非法 JSON / 顶层非对象等返回错误描述 |
| 测试 | settings.rs (`mod tests`) | MCP 解析、编译默认值、旧配置/旧预设未知字段忽略、启动页规范化 |

## CONVENTIONS

- `AppSettings` / `Preset` 均为 serde `Serialize + Deserialize`；缺失字段用 `#[serde(default = ...)]` 补齐。
- 未加 `#[serde(deny_unknown_fields)]`：旧配置/旧预设中的废弃字段会被静默忽略（有兼容测试）。
- 新增配置字段时同步补充 `Default`、必要的 `Preset` 字段与兼容性测试；保持配置结构精简，旧 llama 参数已全部移除。
- MCP 编辑器的 `mcp_editor_open/text/error` 使用 `#[serde(skip, default)]`，不落盘。

## ANTI-PATTERNS

- 绕过 `AppSettings` / `Preset` 在 UI 或 engine 中硬编码默认值
- 直接修改字段类型而不更新 UI / 启动参数 / 测试
- 重新引入已被移除的旧 llama 参数（`GpuLayersMode`、`*_actual`、自动探测路径等）
