# llama 残留调研报告

**日期：** 2026-12-26
**范围：** 全仓库 grep 盘点（.rs 217 处 + Cargo.toml 1 处 + 文档 26 处，共约 244 处）
**结论：** 引擎/UI 主链路已零 llama 引用（engine/server.rs 管理 `basalt serve`、app.rs 为 `CalderaApp`、资产为 caldera.ico）；残留分四类：死代码、活但过时文案、合理残留、过时文档。

---

## 一、死代码（零调用方，可安全删除）

| 位置 | 内容 | 证据 |
|---|---|---|
| `src/i18n.rs` | **45+ 个死键**（llama 文本 107 处中的绝大部分）：旧下载组（`BtnDownloadLlamaCpp`、`DlPhase*`、`DlSuccess`、`WarningLlamaCppUpdate*`）、旧服务器页组（`LabelServerPath`、`DialogSelectServer`、`ErrKvServerMissing`、`SettingsBuild`）、Web UI 组（`BtnOpenWebClient`、`CheckboxEnableWebClient`、`LabelWebUiPath`、`HelpWebUiPath`、`BtnOpenWebClient`）、Linux 服务组（`SystemServiceDescription`、`LinuxServiceFile*`）、About 组（`ABOUT_VERSION_TEXT`="llama.cpp launcher v{}"、`AboutDescription`）、旧参数 Help/Adv 帮助组（48 处，参数帮助文案已迁至 `caldera/params.rs` 注册表）、模型分割组（`BtnSplitModel`、`SplitDialogTitle`、:1491/:1494 "未找到 llama-gguf-split" 等） | 逐键 grep `Key::X`，除 i18n.rs 自身定义+映射外零引用；downloader.rs/kv_cache.rs/gguf 工具文件已不存在 |
| `src/config/settings.rs` | `llama_branch`(:2777) + `default_llama_branch()`(:468) + `llama_version`(:2798)：只写不读；`auto_detect_server_path`(:3504，找 llama-server) / `auto_detect_rpc_path`(:3510) / `auto_detect_gguf_split`(:3516)：零调用方（探测已走 `caldera::runtime::auto_detect`）；`find_exe_recursive`(:3444)：仅被上述死函数+自身测试调用；`is_server_binary_name`(:3522，STD 列表为 "llama-server")：仅测试调用 | grep 全 src 确认零生产调用方 |
| `src/updater.rs` | **check/install 整条链是死的**：`UpdaterHandle` 在 app/UI 零引用，仅 main.rs:135 `run_updater_waiter` 与 main.rs:145 `cleanup_leftovers_on_startup` 存活。因此指向 `yihuishou/llama.cpp-launcher` 的 API(:38/:41)、`llama_cpp_launcher_v*` 产物匹配(:287-309)、`llama_cpp_launcher_new` 命名(:408-410)、`extract_linux_binary` 旧名匹配(:564-569) 全在死代码里 | grep `UpdaterHandle\|updater::` 仅命中 updater.rs 自身+文档；README 确认"在线自更新源尚未配置" |
| `src/icons.rs` | `paint_llama_logo`(:725)、`paint_official_wordmark`(:762)、`wordmark_texture`(:686) + wordmark_dark/light 缓存字段(:441-442) | 全 src 无外部调用方，llama.cpp 官方 logo 渲染在品牌切换后无人使用 |
| `src/shortcut.rs` | `create_desktop_shortcut()` 三平台版本（win:16 / linux:38 / macos:371）——含"创建 llama.cpp 启动器 .lnk/.desktop/symlink"逻辑 | grep 全 src 仅 3 处定义、零调用方（pub fn 故无编译告警） |

## 二、活着但命名/文案过时（不是死代码，建议改）

1. **`src/net_proxy.rs:23`** `USER_AGENT = "llama-cpp-launcher"` —— 所有网络请求（模型下载、HF API）都携带此旧 UA。
2. **`src/i18n.rs` HintMcp\* 4 键**（:1106-1113）—— mcp_panel.rs 在用，但文案仍说"随 llama-server 启动""llama.cpp 将跳过"，而 README 明确 MCP **尚未注入** `basalt serve` → 误导用户。
3. **`src/shortcut.rs` 存活迁移逻辑的品牌名**：`get_shortcut_name()`(:4-12) 仍返回"llama.cpp 启动器"，`ensure_linux_integration`（app.rs:96，唯一存活入口）把它当迁移目标名（`ensure_desktop_dir`:264-265）；且 `is_launcher_binary`(:176-180) 只认 `llama_cpp_launcher*`/`llama-cpp-launcher*` 前缀，**不认 `caldera_launcher`** → 该套自愈只服务旧安装迁移，覆盖不到新品牌。
4. **`src/ui/build_panel.rs:981/1047`** 临时目录名 `llama_launcher_can_build_probe`/`llama_launcher_can_build_rocm_probe` —— 纯历史命名。
5. **过时注释**：
   - `src/ui/mcp_panel.rs:18`（说给 llama-server 生成 `--mcp-servers-config`）
   - `src/build.rs:19`（"llama.cpp 编译日志"，现为 Caldera）
   - `Cargo.toml:22`（llama.cpp 下载依赖注释，downloader 已不存在）
   - `src/updater.rs:4` 模块头（描述死流程+旧仓库地址）
6. **settings.rs 旧 llama.cpp 参数字段**（threads/min_p/top_k 等，注释标"llama.cpp b10488+/1.1.0 新增"）—— 抽查确认 `settings.threads/min_p/top_k` 仅出现在 Preset 的 from_settings/apply_to 自引用拷贝（settings.rs:1539/1577/1585/1775/1815/1824），启动命令只消费 `caldera_params`（caldera/command.rs）→ **只写不消费，疑似残留**（未逐字段全查；涉及 Preset JSON 兼容需单独评估）。

## 三、合理残留（不用动）

- `src/caldera/params.rs:341/382` —— basalt 参数确实引用 llama.cpp GGUF 控制向量/KL 散度基线，表述准确。
- `src/ui/settings_page.rs:268-269` —— "基于原 llama.cpp 启动器改造"，刻意历史说明。
- `src/shortcut.rs` 旧二进制名检测（:179/:187）与 autostart 路径 `autostart/llama-cpp-launcher.desktop`（:339）—— 旧安装升级迁移自愈，必要。
- `src/geo.rs:1`、`src/env_check.rs:113-116/992` 注释 —— 历史来源与兼容 id 说明。
- `src/build.rs:1621` 测试 `assert!(!joined.contains("LLAMA_"))` —— 活着，防止旧 LLAMA_ 旗标混入 CMake 参数。
- `README.md`/`README_ZH.md`:111、`doc/parameter-summary.md`:166/216 —— 刻意说明/准确引用。

## 四、文档过时（AGENTS.md 系列，26 处中的大头）

| 文件 | 问题 |
|---|---|
| 根 `AGENTS.md`（16 处） | 整仓仍描述为"llama.cpp 桌面启动器"（LlamaLauncherApp、downloader.rs、llama.ico、llama_cpp_launcher_settings.json、HKCU Run 等），与现状完全脱节 |
| `src/AGENTS.md` | 列出 downloader.rs/kv_cache.rs/spacing_debugger.rs（文件已不存在）、LlamaLauncherApp |
| `src/engine/AGENTS.md` | 仍说管理 llama-server/ggml-rpc-server（现为 basalt serve） |
| `src/ui/AGENTS.md` | server_panel.rs/model_panel.rs 已不存在（现为 server_page.rs 等） |
| `src/config/AGENTS.md` | 引用死函数 auto_detect_server_path/rpc + "GpuLayersMode 映射 llama-server 参数" |

---

## 建议清理方案（未执行，待确认）

1. 删 i18n 死键组（45+ 键及其中英映射）。
2. 删 settings/updater/icons/shortcut 死代码（`llama_branch`/`llama_version`/`auto_detect_*` 三件套/`find_exe_recursive`/`is_server_binary_name`/`UpdaterHandle` 链/`paint_llama_logo` 系/`create_desktop_shortcut` 三平台版）。
3. 修正活文案：USER_AGENT、HintMcp*、临时目录名、过时注释、shortcut 品牌名。
4. 重写 5 份过时 AGENTS.md。
5. 验证：`cargo check --tests` + `cargo test`。

**注意：** 旧 llama.cpp 参数字段那组影响面大（涉及 Preset JSON 兼容），建议单独立项处理。