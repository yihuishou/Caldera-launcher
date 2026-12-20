# llama.cpp 启动器 → Caldera 启动器 改造计划

> 依据：现有项目 `I:\RustroverProjects\Caldera-launcher`（Rust/eframe/egui 的 llama.cpp 启动器，约 4 万行）、`J:\caldera`（Caldera 预构建发行包，`basalt v0.7.3`）、`doc/parameter.txt`（basalt / Caldera 参数参考）与 `doc/parameter-summary.md`（含默认值速查）。
> 目标：把启动器的管理对象从 `llama-server` / `ggml-rpc-server` / `.gguf` 完整切换到 Caldera 运行时（`bin/basalt.exe serve` + `serve/` Python 服务 + `.basalt` 模型）。

---

## 1. 现状与差距

### 1.1 Caldera 运行时事实（来自 J:\caldera 实测）

```
J:\caldera\
├── bin\basalt.exe            # 引擎 + serve 入口（v0.7.3）
├── bin\basalt-vision.exe     # 外部视觉侧车（--vision-external 用）
├── bin\basalt-device.exe     # --list-devices / --link-rates / --selftest
├── bin\basalt-bench.exe      # 基准测试
├── serve\                    # Python HTTP 服务（OpenAI/Anthropic 兼容 API + 内置 Web UI）
│   ├── server.py / config.py / handler.py / router.py / service.py ...
│   ├── web\  docs_api.py  prometheus.py  monitor.py  frontend.py
├── models\*.basalt           # 单文件模型包（含权重、分词器、模板、drafter、vision 投影）
├── data\{profiles,bench,draft-vocab}
├── tools\                    # 转换器 tools/convert/convert.py、model_file.py、质量/基准工具
├── docs\                     # architecture / configuration / models / running / precision ...
├── scripts\install.ps1|install.sh
├── .venv\                    # Python 虚拟环境（Windows 为 .venv\Scripts\python.exe）
└── requirements*.txt
```

### 1.2 调用与参数边界

- 入口一：`basalt.exe serve MODEL.basalt --python PY [server args...]`（简短单模型模式）
- 入口二：`basalt.exe serve --config FILE [--python PY] [server args...]`（多模型，`version: 2` 的 JSON：`{"server": {...}, "engine": {...}, "models": [{"model": "x.basalt", "alias": "...", ...}]}`，文件内支持 `//` 注释）——**本次改造不启用，仅作运行时事实记录（见 §7）**
- `basalt --version` 打印引擎版本；`basalt --list-flags` 列出引擎接受的 flag（供服务端校验与转发）；`basalt serve --help` 列出 Python 服务自身的参数。
- **两类参数**：
  - **Server options（Python 服务）**：如 `--model`、`--alias`、`--host`（默认 127.0.0.1）、`--port`（默认 8080）、`--max-running`（1..64，默认 1）、`--kv-pool/--no-kv-pool`（默认 on）、`--vision`、`--vision-exe`、`--api-key`、`--api-key-file`、`--allowed-host`、`--cors-origin`、`--session-headers`、`--max-payload-mib`（默认 256）、`--debug`、`--request-lines`、`--lazy`、`--idle-unload`、`--idle-sleep`、`--model-cache-mib`、`--grammar/--no-grammar`（默认 on）、`--more-samplers`、`--gbnf-grammar`、`--open`、采样/推理默认值（`--temperature/--top-p/--top-k/--min-p/--presence-penalty/--frequency-penalty/--repetition-penalty/--penalty-last-n/--seed/--tfs/--typical/--top-a/--xtc-*/--dynatemp-*/--smoothing-*/--thinking-temperature`）、`--reasoning-effort`、`--reasoning-budget-tokens`、`--thinking-loop-tokens`（默认 256）、`--thinking-max-codeblocks`（默认 0）、`--force-call-on-reopen`、`--answer-room`（默认 auto）、`--video-max-tokens`、`--fit-max-tokens`、`--min-free-vram-mib`、`--totals-file`、`--totals-reset`、`--health-loading`（默认 200，可设 503）、`--cost-in/--cost-out/--cost-cache-write/--cost-cache-hit`、`--mock-engine`（无模型脚本引擎，适合联调）。
  - **Engine flags（转发给 basalt 引擎）**：`doc/parameter.txt` 与 `doc/parameter-summary.md` 所列全部（`--kv`、`--kv-resident`、`--max-context`、`--gpu`、`--gpu-mode`、`--gpu-share`、`--prefill`、`--expert-cache`、`--resident-experts`、`--adapt-*`、`--spec`、`--drafter`、`--suffix-draft`、`--relaxed-drafting`、`--route-*`、`--prompt-cache*`、`--conversation-cache-*`、`--ple-io`、`--control-vector-*`、`--script-filter`、诊断类 `--decode-timing` / `--trace-ring` 等）。未知参数（不在 serve 选项表内）会被 Python 服务按原样转交引擎（`--flag=VALUE` 会拆成 `--flag VALUE`）。
- **HTTP 端点**：内置 Web UI（`/`）、OpenAI 兼容 `/v1/chat/completions`、`/v1/completions`、`/v1/responses`、`/v1/models`（含 `loaded/loading/unloaded/failed`、`context_length`、`status`）、Anthropic 兼容 `/v1/messages`、`/v1/status`（`startup: state/total/checked/failed`）、`/health`、`/metrics`、`/api/logs`（最近日志）、`/api/logs/stream`、`/api/state/stream`、`/load`、`/unload`、`/v1/vram`、`/v1/trace`、`/api/pricing`、`/api/totals-reset`、`/api/docs/*`。
- **`/health` 实测字段与状态码**：`GET /health` **无需鉴权**，返回 `{"status":"ok","model":...,"loaded":bool,"loading":bool,"percent":number|null,"swap":...,"api_key":bool,...}`；加载中默认仍返回 **200** 且 `loaded:false`，只有 `--health-loading 503` 时加载中才返回 503（附 `progress`/`message`/`Retry-After`）；启动注册阶段返回 503 `{"status":"starting",...}` + `Retry-After`。`/v1/models`、`/v1/status`、`/metrics`、`/api/logs`、`/load`、`/unload` 在设置 `--api-key` 后需带 `Authorization: Bearer <key>` 或 `x-api-key`。文档写的 `load.percent` 与 v0.7.3 实际字段 `percent` 不一致，解析需兼容。
- **参数同名冲突（重要）**：`--gpu`、`--gpu-mode`、`--gpu-share`、`--grammar`、`--kv-pool`、`--max-running`、`--model`、`--more-samplers`、`--seed`、`--temperature`、`--top-k`、`--top-p`、`--vision` 同时存在于 Python 服务选项与引擎 flag 列表。在 `basalt serve` 下这些名字**先由 Python 服务消费**，不会被当作未知参数转发给引擎：例如 `--kv-pool`/`--no-kv-pool`、`--grammar`/`--no-grammar` 是无值布尔，传 `--kv-pool off` 或 `--grammar on` 会被服务端拒绝；`--more-samplers on|off` 由服务端接收后按需转发 `--more-samplers on` 给引擎。
- **`--list-flags` 与文档差异**：`basalt --list-flags` 在 v0.7.3 返回 141 个 flag，包含未写入 `doc/parameter.txt` 的 `--diag-*` 等约 20 个；而 `doc/parameter.txt` 与 `docs/configuration` 明确存在的 `--draft-experts`、`--no-prompt-skip` 不在 `--list-flags` 输出中。因此不能只以 `--list-flags` 做硬拒绝。
- **优雅退出**：`serve/server.py` 捕获 SIGINT/SIGTERM → `KeyboardInterrupt` → 关闭引擎（QUIT）并写盘；Windows 的 `TerminateProcess`/Job Object 强杀不会走这条路径，`--expert-profile-save` 的 QUIT 保存与磁盘会话落盘可能丢失（周期保存仍生效）。
- 从任意工作目录执行 `J:\caldera\bin\basalt.exe serve --help` 均可用（能定位到同包 `serve/`）；但建议子进程 `cwd` 设为 Caldera 根目录（`data/profiles`、`basalt-traces`、配置文件相对路径等依赖它）。
- `--python` 默认：源码树 `.venv/bin/python`，否则 `python3`；Windows `.venv\Scripts\python.exe`，否则 `python`。
- 额外观测：`basalt.exe serve` 是「Python 服务 → 拉起 `bin\basalt.exe --serve <engine args>` 子进程」的两级进程结构，停止时必须杀**进程树**。

### 1.3 现有启动器模块概况

- 体量：`config/settings.rs`（4183 行，`AppSettings` 326 个字段、`Preset` 251 个字段），`ui/params_panel.rs`（4298 行，15+1 张参数卡片），`engine/server.rs`（2166 行，llama-server 命令构造/日志/状态），`i18n.rs`（3294 行），总计约 3.99 万行。
- 页面（`NavPage`）：`Presets`、`Server`、`RemoteRpc`、`Model`、`Params`、`Mcp`、`ServerLogs`、`RpcLogs`、`LaunchCommand`、`Build`、`BuildLogs`、`Settings`；另有 `launch_screen` 启动页与 `workbench` 工作台壳层。
- 配置文件 `llama_cpp_launcher_settings.json`；预设分享码前缀 `LCP1-` / `LCP2-`。

### 1.4 差距清单（要点）

| 维度 | llama.cpp 启动器现状 | Caldera 目标 |
|---|---|---|
| 可执行 | `llama-server.exe`（含 KVMem 分支）、`llama-rpc-server.exe` | `bin\basalt.exe`（`serve` 子命令）+ `basalt-vision.exe` / `basalt-device.exe` / `basalt-bench.exe`；依赖 Python 服务 `serve/` |
| 模型 | `.gguf`（含分片 `.partNofM`）、`mmproj` 独立文件、Router 用 `--models-dir` | 单文件 `.basalt`（vision/分词器/模板/drafter 全内置）；Caldera 无 llama.cpp 式 Router，本计划不做多模型路由，仅单模型启动（`serve MODEL.basalt`） |
| 参数 | llama.cpp 参数 326/251 个字段，15+1 卡片 | Caldera 有「Python 服务参数 + 引擎 flag」双层、100+ 引擎 flag、语义差异大（如 `--parallel` → `--max-running`，`--cache-type-k/v`+`--flash-attn` → `--kv`/`--kv-resident`） |
| 能力 | RPC 分布式、GGUF 分片/合并、KV 缓存估算、源码编译、llama.cpp 下载、Router INI 预设 | 无 RPC、无 Router（路由功能移除）、无 GGUF 工具；**编译 / 编译日志功能保留**（后续适配 Caldera 源码构建）；新增专家缓存/自适应层、PLE、MTP/DSpark 投机、控制向量、会话缓存/磁盘层、MoE 路由近似、诊断测量、多模态、`/v1/vram` 弹性显存 |
| 就绪/状态 | 解析 stdout `llama_server: listening on` + 预填充进度 | 轮询 `/health`（`load.percent`）+ `/v1/models`（`loaded/loading/...`）+ `/v1/status`；日志走 stdout 或 `/api/logs` |
| 进程停止 | 直接子进程 kill | 两级进程（Python → basalt 引擎），需杀进程树 / Windows Job Object |
| 品牌 | llama.cpp-launcher / `llama_cpp_launcher` | Caldera Launcher |

---

## 2. 改造总原则

1. **参数零漂移**：参数预览（LaunchCommand）与实际启动用**同一个** `build_args()` 函数；未设置（默认）的 flag 一律不下发，交由引擎/服务端默认值决定。
2. **双层参数显式区分**：UI 与数据结构中把 Server options 与 Engine flags 分开（`ParamScope::Server | Engine`），避免把引擎参数写到服务端或反之。
3. **模板化参数注册表**：不再在 `AppSettings`/`Preset` 上手工硬编码 300+ 字段，改用「静态 `ParamSpec` 注册表 + 稀疏 `values: BTreeMap<String, ParamValue>`」；新增/删除 flag 只改注册表与 i18n。
4. **默认值可展示但不落盘**：每项参数在注册表中声明 `default` 仅用于 UI 占位/提示与「恢复默认」，落盘只保存用户显式启用或覆盖的项。
5. **能力探测而非硬编码**：启动时运行 `basalt --version` 与 `basalt --list-flags`（缓存结果），引擎不支持的 flag 在 UI 置灰/隐藏并在校验时报错。
6. **有序迁移**：旧的 `llama_cpp_launcher_settings.json` 与 `LCP1-/LCP2-` 预设可读取，能映射的映射、不能映射的保留为只读「旧版预设」，绝不静默改坏用户数据。
7. **先瘦身再长出**：先删/停 llama.cpp 专属模块（RPC、llama.cpp 下载、GGUF 工具、KV 估算），再接入 Caldera 专属模块；**编译 / 编译日志功能保留**（`src/build.rs`、`src/env_check.rs`、`build_panel.rs` 与 `Build/BuildLogs` 页面不删除、不隐藏），后续可适配 Caldera 源码构建。保持 UI 框架、主题、遥测、预设分享编解码、自更新、MCP 等通用资产不动或小改。
8. **编译能力后置适配**：本阶段编译器/构建流程沿用现有实现，仅随品牌做必要路径/文案调整；待明确是否需要支持 Caldera 源码构建后，再在现有面板上扩展构建目标（见 §11）。

---

## 3. 模块级改造清单

| 现有模块/文件 | 处置 | 说明 |
|---|---|---|
| `src/main.rs`、`app.rs` | 改造 | 标题/窗口/app_id/配置迁移入口；`--detect-caldera` 可选；保持 `--updater-switch`、`--minimized`、字体三阶段 |
| `src/ui/launch_screen.rs` | 改造 | 模型下拉改为 `.basalt`；状态徽标改读新状态机；打开 Web UI 仍打开 `http://host:port/` |
| `src/ui/server_panel.rs` | 改造 | 服务配置页：Caldera 根目录/`basalt` 路径、Python 路径（可选 `--python`）、host/port、alias、并发（`--max-running`/`--kv-pool`）、API 安全（`--api-key*`/`--allowed-host`/`--cors-origin`/`--session-headers`/`--max-payload-mib`）、多模态（`--vision*`/`--image-*`/`--video-max-tokens`）、调试（`--debug`/`--request-lines`）、计费/统计（`--totals-file`/`--cost-*`） |
| `src/ui/params_panel.rs` | **重写** | 改为按注册表渲染分组卡片，见 §4.3；保留启用勾选 + 输入控件的交互习惯 |
| `src/ui/model_panel.rs` | 改造 | 扫描 `.basalt`；移除分片/合并按钮；详情改为文件大小 + 运行中查 `/v1/models` 元数据（或读 64 KiB 头 `BASALTMF` v2） |
| `src/engine/server.rs` | **重写命令与状态机** | 进程创建、工作目录、Job Object 杀树、`/health` 轮询、日志来源、错误信息（详见 §6） |
| `src/engine/router.rs`、`src/config/router_preset.rs`、`src/ui/router_panel.rs`、`preset_share.rs` 中 Router 卡片 | **移除** | Caldera 不支持 llama.cpp Router（`--models-dir`/`--models-max`/`--models-preset` INI、`/models/load` 等）；路由功能整体移除（见 §7） |
| `src/engine/rpc.rs`、`src/ui/rpc_panel.rs`、`NavPage::RemoteRpc/RpcLogs` | **移除** | Caldera 无 rpc-server；多卡用 `--gpu` + `--gpu-mode peer/split/tensor` |
| `src/build.rs`（源码克隆/CMake）、`src/env_check.rs`、`src/ui/build_panel.rs`、`NavPage::Build/BuildLogs` | **保留**（后续适配） | 编译 / 编译日志页面与流程不删除；后续如需支持 Caldera 源码构建（`docs/building.md`：CMake + Ninja、`-DBASALT_MODELS=<ids>`、HIP/ROCm 工具链、`ctest`），在现有面板上扩展构建目标/预设，而非另起炉灶 |
| `src/downloader.rs`、`src/geo.rs` 中 llamacpp 镜像逻辑 | 移除或替换 | 不再下载 llama.cpp；若未来支持下载 Caldera 发行包再另起模块（见 §11 开放问题） |
| `src/gguf_tools.rs`、`src/kv_cache.rs`、Cargo 依赖 `gguf-rs` | 移除或替换 | GGUF 分片合并不适用；KV 估算改为只显示 `--max-context` 与模型信息；可选：封装 `tools/convert/convert.py` 做 GGUF→`.basalt` 转换向导 |
| `src/ui/log_panel.rs` | 改造 | Server 日志来源改为 `basalt serve` 子进程 stdout/stderr（+ 可选 `/api/logs`）；移除 `llama_server` 专属进度正则；进度改 `load.percent`；**编译日志独立缓冲保留** |
| `src/ui/launch_commands_panel.rs` | 改造 | 预览单模型 `basalt.exe serve ...` 命令（不生成 `--config` 多模型配置） |
| `src/ui/mcp_panel.rs`、`settings_panel.rs`、`presets_panel.rs`、`preset_share.rs`、`widgets.rs`、`theme.rs`、`motion.rs`、`icons.rs`、`telemetry.rs`、`updater.rs`、`shortcut.rs` | 小改/保留 | MCP 不动；设置页改路径/更新源；预设分享保留编解码框架但换 schema（见 §5）；遥测保留（AMD ADLX 已有）；更新/快捷方式改品牌与仓库地址 |
| `src/config/settings.rs` | **重构核心** | 新增 `schema_version`、运行时路径、`ParamValues` 稀疏映射、预设 v2；保留旧结构反序列化做迁移（见 §5） |
| `src/i18n.rs` | 大量改动 | 删除 llama.cpp 专属 key，新增 Caldera 参数标签/提示/分组 key；保持 `t(Key, lang)` 机制不变 |
| `Cargo.toml`、`build.rs`、`assets/` | 小改 | 包名/二进制名 `caldera_launcher`（见 §10 决策）、winres 版本信息/图标、清理无用依赖（`gguf-rs`、`zip/tar/flate2` 若仅下载器使用、`regex` 视情况） |
| 新模块 `src/caldera/`（建议） | **新增** | `runtime.rs`（定位根目录/版本/Python/设备列表）、`params.rs`（注册表与校验）、`health.rs`（HTTP 探测） |

---

## 4. 参数体系重构设计

### 4.1 数据模型（建议）

```rust
enum ParamScope {
    Server,          // Python 服务选项
    Engine,          // 转发给 basalt 引擎的 flag
    ServeFronted,    // 与 Server 同名、须以 serve 形式传入的引擎相关选项（gpu / gpu-mode / gpu-share / kv-pool / vision / grammar / more-samplers 等，见 §1.2）
}
enum ParamKind {
    Bool,                                  // 无值开关；支持否定形式 --no-<flag>
    Enum(&'static [&'static str]),
    Int { min: i64, max: i64 },
    Float { min: f64, max: f64 },
    Str,
    OptionalValue(Box<ParamKind>),         // 值可省略：--vision [MODE|GPU]、--relaxed-drafting [P]、--route-tail-skip [R]、--route-prior [LAMBDA]、--gap-warnings [N|all]
    Repeatable(&'static str),              // 可重复出现：--allowed-host / --cors-origin / --image-dir / --image-url-host / --exp
    CommaList,                             // 逗号分隔：--gpu 0,1 / --gpu-share 3,1 / --control-vector-scaled FILE:SCALE,...
}
struct ParamSpec {
    id: &'static str,          // 如 "kv"、"conversation-cache-mib"
    flag: &'static str,        // 如 "--kv"（或 "kv" 用于 config.json key）
    scope: ParamScope,
    group: GroupId,            // 卡片分组
    values: ParamKind,
    default: Option<&'static str>, // 仅 UI 提示 / 恢复默认；None 表示不下发即引擎默认
    notes_key: Key,            // i18n 说明键
    conflicts: &'static [&'static str], // 互斥检查，如 kv_resident × (kv=k8v4/k8v5)
    requires: ...              // 依赖检查，如 kv-pool=off 需 max-running>=2
}
```

- 可选值参数若用户未填值，argv 只输出裸 `--flag`（不能输出空字符串参数）。
- 负数与含 `=` 的值（`--tail-role-token -1`、`--yarn-ext-factor -1`、`--exp k=v`）按两段式 `--flag value` 传递；全程用 argv 数组、不经 shell；预览/复制才加引号。
- 同名冲突项（`ServeFronted`）在 UI 只出现一次、按 Server 形式生成（如 `--no-kv-pool`），不提供引擎形式 `--kv-pool on|off`。

- `AppSettings` 保留运行环境字段（caldera 根目录、python 路径、host、port、alias、model、preset 等），原 326 个 llama.cpp 参数字段收缩为 `param_values: BTreeMap<String, ParamValue>`（或按组 `BTreeMap`，保持 JSON 稳定键序）。
- 落盘格式：`caldera_launcher_settings.json`，`"schema_version": 2`。
- `ParamValue`：`Bool(bool)`、`Str(String)`、`Num(f64)`、`List(Vec<String>)`；序列化与 `deny_unknown_fields` 可选。
- 开关型参数沿用「启用勾选 + 值」的既有 UX 语义：未启用 = 不写入 map = 不下发；布尔开关启用 = 出现 `--flag`。

### 4.2 参数来源与校验

| 来源 | 取值方式 | 校验 |
|---|---|---|
| `basalt --version` | 启动/刷新时缓存版本 | 展示于设置页 |
| `basalt --list-flags` | 运行时探测引擎支持的 flag 集合（v0.7.3 共 141 个） | 支持性判定 = `--list-flags` ∪ 注册表（`doc/parameter.txt` / `docs/configuration`）：两者都没有才置灰/报错；`--list-flags` 有而注册表没有的（如 `--diag-*`）归入「其他引擎参数」；`--draft-experts`、`--no-prompt-skip` 文档存在但不在 `--list-flags`，按注册表放行（M0 实测引擎是否接受） |
| `basalt serve --help` / `serve/config.py` | 静态枚举 Server options（v0.7.3 共 76 项，见 §1.2） | 同名冲突名单（§1.2）一律以 serve 形式下发：`--no-kv-pool`、`--no-grammar` 等无值布尔；禁止把引擎形式 `--kv-pool on\|off`、`--grammar on\|off` 写入 serve 命令行 |
| 可选值 / 可重复 / 分隔符 | `ParamKind`（§4.1） | `--vision [MODE\|GPU]`、`--relaxed-drafting [P]`、`--route-tail-skip [R]`、`--route-prior [LAMBDA]`、`--gap-warnings [N\|all]` 为可选值；`--allowed-host`/`--cors-origin`/`--image-dir`/`--image-url-host`/`--exp` 可重复；`--gpu`/`--gpu-share` 为逗号分隔 |
| `basalt-device --list-devices` | 刷新 GPU 列表（含是否可运行） | `--gpu` 取值下拉/校验 |
| `--gpu-mode` 依赖 | 2 张及以上卡必填 | 少于 2 卡禁止设置 |
| 互斥/依赖 | 注册表 `conflicts`/`requires` | `k8v4/k8v5` × `--kv-resident`；`--gpu-share` × 单卡；`--kv-pool off` 需 `--max-running≥2`；`--control-vector-layer-range` 需控制向量；`--draft-experts` 仅 DSpark 等（提示级） |

### 4.3 分组（与 `doc/parameter-summary.md` 对齐）

参数卡片按「用户心智」而非文档顺序组织；每组卡片下列注册表项，未在表中出现的冷门 flag 统一进「高级引擎参数」自由输入区（可添加任意 `--flag [value]`，仍走同一校验与预览）：

1. **上下文与 KV**：`--max-context`、`--kv`、`--kv-resident`、`--kv-pool`（Server 形式，见 §4.2）、`--rope-scaling`、`--rope-scale`、`--rope-freq-base`、`--rope-freq-scale`、`--yarn-orig-ctx`、`--yarn-ext-factor`、`--yarn-attn-factor`、`--yarn-beta-fast`、`--yarn-beta-slow`、`--mtp-window`（可归投机）
2. **GPU 与多卡**：`--gpu`、`--gpu-mode`、`--gpu-share`、`--gpu-plan`（诊断）；设备列表来自 `basalt-device`；`--no-pool`
3. **专家缓存与内存调度**：`--expert-cache`、`--vram-reserve-mib`、`--vram-elastic`（默认关，配合 `POST /v1/vram`）、`--vram-segment-mib`（默认 512）、`--adapt-every`、`--adapt-decay`、`--adapt-swaps`、`--peer-exclusive`、`--peer-reserve-mib`、`--peer-adapt-swaps`、`--prefill-cpu-share`、`--pool-workers`、`--pool-affinity`、`--mmap-experts`、`--shared-expert-arena`、`--resident-cpu-experts`、`--resident-experts`、`--resident-budget-gib`、`--expert-profile`、`--expert-profile-save`、`--expert-profile-save-every`、`--ram-reserve-mib`
4. **预填充与并发**：`--prefill`、`--max-running`（Server）、`--short-read`、`--no-prompt-skip`、`--prompt-cache-root`
5. **投机解码**：`--spec`、`--drafter`、`--draft-experts`、`--suffix-draft`、`--mtp-window`、`--mtp-max-t`、`--relaxed-drafting`
6. **会话缓存**：`--prompt-cache`、`--prompt-cache-every`、`--checkpoint-pool-mib`、`--conversation-cache-mib`、`--conversation-cache-prefault-mib`、`--conversation-cache-slots`、`--conversation-cache-min-free-mib`、`--conversation-cache-min-tokens`、`--conversation-cache-eviction`、`--conversation-cache-disk-mib`、`--conversation-cache-disk-min-tokens`、`--conversation-cache-disk-queue-mib`、`--conversation-cache-dir`、`--turn-token`、`--tail-role-token`、`--stall-seconds`
7. **PLE 与专家表**：`--ple-io`、`--ple-row-cache`、`--ple-inflight`、`--ple-delay-us`（诊断）
8. **采样与推理默认值**（Server）：`--temperature`、`--top-p`、`--top-k`、`--min-p`、`--presence-penalty`、`--frequency-penalty`、`--repetition-penalty`、`--penalty-last-n`、`--seed`、`--tfs`、`--typical`、`--top-a`、`--xtc-threshold`、`--xtc-probability`、`--dynatemp-min`、`--dynatemp-max`、`--dynatemp-exponent`、`--smoothing-factor`、`--smoothing-curve`、`--thinking-temperature`（注：这些为服务端默认采样；generate 专用 `--greedy` 等归组 15，不在 serve 界面出现）
9. **思考与回答控制**（Server）：`--reasoning-effort`、`--reasoning-budget-tokens`、`--thinking-loop-tokens`、`--thinking-max-codeblocks`、`--force-call-on-reopen`、`--answer-room`
10. **语法与过滤**：`--grammar`/`--no-grammar`（Server，无值布尔，默认 on；**不要**传 `--grammar on|off`，那是引擎 generate 形式且会被服务端拒绝）、`--gbnf-grammar on|off`（Server）、`--more-samplers on|off`（Server）、`--script-filter`（Engine）、`--route-tail-skip`、`--route-prior`（有损，默认关，加警示徽标）
11. **控制向量**：`--control-vector-scaled`（含 `--control-vector`）、`--control-vector-layer-range`、`--cvec-mode`、`--cvec-dir`
12. **多模态（Vision）**（Server）：`--vision`（可选值：off/dynamic/cpu/GPU 编号或裸 `--vision`）、`--vision-exe`、`--vision-external`（Engine）、`--media-cache`、`--image-url-host`、`--image-dir`、`--image-remote-only`、`--video-max-tokens`、`--fit-max-tokens`
13. **诊断、性能与调试**（Engine）：`--decode-timing`、`--wait-stats`、`--profile`、`--stats`、`--stage-timing`、`--gpu-only-full`、`--graph-only`、`--gpu-stages`、`--gap-warnings`、`--trace-ring`、`--trace-dir`、`--trace-gap-ms`、`--draft-log`、`--reproducible`、`--force-zero-doorbell`（TEST 警示）、`--ppl-base`、`--ppl-out`、`--dump-residual`、`--dump-routing`、`--dump-mixed`、`--no-capture`、`--exp`；Server：`--debug`、`--request-lines`、`--health-loading`、`--totals-file`、`--totals-reset`、`--cost-*`
14. **服务与安全**（Server）：`--host`、`--port`、`--alias`、`--api-key`、`--api-key-file`、`--allowed-host`、`--cors-origin`、`--session-headers`、`--max-payload-mib`、`--lazy`、`--idle-unload`、`--idle-sleep`、`--model-cache-mib`、`--min-free-vram-mib`（单模型启动；不提供多模型路由配置）
15. **高级（自由参数）**：任意 `--flag` / `--flag value` 列表；实时按 `--list-flags` ∪ 注册表与 server 选项表校验；标注「generate 模式专用，serve 不使用、不纳入界面」的项：`--tokens`、`--tokens-file`、`--max-new`、`--stop-eos`、`--eos-ids`、`--greedy`；`--tokenizer`（仅 mock 引擎用，默认 pack 路径）不进入界面。

### 4.4 旧参数 → Caldera 参数映射参考（用于迁移与界面提示）

| 旧概念（llama.cpp） | Caldera 对等（新） | 备注 |
|---|---|---|
| `--host` / `--port` | `--host` / `--port`（Server） | 默认 `127.0.0.1`:8080 |
| `--model *.gguf` | `basalt serve MODEL.basalt` 或 config.json `models[].model` | `.basalt` 单文件内置视觉/分词器/模板 |
| `--alias` | `--alias`（Server） | 缺省为模型文件内名称 |
| `--ctx-size` | `--max-context`（Engine，默认 8192） | 按模型 `max-context` 上限校验 |
| `--parallel` | `--max-running`（Server，默认 1，1..64） | 语义从“槽位数”变为“并发请求数”；`--kv-pool off` 需 ≥2 |
| `--batch-size` / `--ubatch-size` | `--prefill auto\|CHUNK`（Engine） | 无 ubatch 概念 |
| `--gpu-layers` / `--main-gpu` / `--device` | `--gpu`、`--gpu-mode`、`--gpu-share` | 不再有 n-gpu-layers 卸载；专家分层由引擎自动调度 |
| `--cache-type-k/v`、`--flash-attn` | `--kv fp16\|int8\|nvfp4\|q4_0\|k8v4\|k8v5\|fp8`、`--kv-resident` | 压缩注意力模型默认 `fp8` |
| `--threads` / `--threads-batch` | `--pool-workers`、`--pool-affinity` | 面向 CPU 专家池；模型计算线程自动 |
| `mmproj` / `--mmproj-offload`、`--image-min/max-tokens` | `--vision`、`--vision-external`、`--vision-exe`、`--video-max-tokens` | 投影在 `.basalt` 内 |
| `--mmap` / `--mlock` / `--load-mode` / `--no-mmap` | `--resident-experts`（默认）/`--mmap-experts`、`--resident-cpu-experts`、`--resident-budget-gib`、`--shared-expert-arena` | |
| KV/计算 offload（`--kv-offload` 等） | `--kv-resident`、`--expert-cache`、`--vram-reserve-mib`、`--vram-elastic`（默认关）/`--vram-segment-mib`（默认 512） | 弹性 KV/VRAM 互斥关系见 engine 校验 |
| `--cache-prompt` / `--cache-reuse` / `--context-shift` / `--ctx-checkpoints` | `--kv-pool`、`--prompt-cache*`、`--conversation-cache-*` | 会话缓存更细粒度（RAM + 磁盘层） |
| `--reasoning` / `--reasoning-format` / `--reasoning-effort` / `--reasoning-budget` | `--reasoning-effort`、`--reasoning-budget-tokens`、`--thinking-loop-tokens`、`--thinking-max-codeblocks`、`--answer-room`、`--force-call-on-reopen`（均 Server） | |
| `--grammar` / `--json-schema` | Server：`--grammar`/`--no-grammar`（无值布尔，默认 on）、`--gbnf-grammar on\|off`（默认 off）+ 请求级 grammar；引擎 `--grammar on\|off` 由服务按需自动传给引擎，启动器不要作为额外参数传 | 传 `--grammar on` 会被 serve 拒绝 |
| `--more-samplers` | Server：`--more-samplers on\|off`（默认 off）；on 时由服务转发给引擎 | 与引擎同名，以 serve 形式为准 |
| 采样参数（`--min-p`/`--top-n-sigma`/`--xtc-*`/`--typical-p`/`--mirostat*`/`--dynatemp-*`/`--sampler-seq` 等） | Server 采样默认值（`--min-p`、`--xtc-*`、`--typical`、`--tfs`、`--top-a`、`--dynatemp-*`、`--smoothing-*`、`--thinking-temperature`）+ `--more-samplers on\|off` | kobold 风格扩展采样器需 `--more-samplers on` 才允许请求携带 |
| `--timeout`（会话超时） | `--stall-seconds`（Engine，默认 60）、`--idle-unload`、`--idle-sleep`（Server） | 语义不同：卡死重启 / 空闲回收 |
| `--rpc` / `ggml-rpc-server` | **无对应** | 删除；多卡走 `--gpu` + `--gpu-mode` |
| Router（`--models-dir`/`--models-max`/`--models-preset` INI、`/models/load`） | **无对应（移除）** | Caldera 不支持 llama.cpp Router；本次改造删除路由功能与相关设置/页面/导出（见 §7） |
| `--api-key`、`--allowed-host`、`--cors-origin` 等 | 保留同名 Server 参数（+ `--api-key-file`、`--session-headers`、`--max-payload-mib`、`--allowed-host`） | |
| `/metrics`/`--props`/进度 | `/health`、`/metrics`、`/v1/status`、`/api/logs`、`/api/state/stream` | |
| KVMem 分支专属 `--kvmem-*` | 无对应 | 删除 `LlamaCppType` / KVMem 卡片 |
| 下载 / GGUF 工具 | **无对应**（删除）；保留 `basalt-device` 体检 | 可选做 GGUF→basalt 转换器入口 |
| 编译 / 编译日志 | **保留** | 现有源码构建面板、环境检测、编译日志继续保留；后续可扩展目标为 Caldera 源码构建（CMake + Ninja、`-DBASALT_MODELS`） |

---

## 5. 配置与预设数据迁移

1. **设置文件**：启动时优先读 `caldera_launcher_settings.json`；不存在则尝试读旧 `llama_cpp_launcher_settings.json` → 字段映射（`server_path` 改为 Caldera 根目录/`basalt.exe` 路径、`host/port/alias/model_path` 保留；`.gguf` 路径若同目录存在同名 `.basalt` 则替换，否则清空提示重新选择；其余 llama.cpp 参数丢弃并记录迁移报告）。
2. **预设**：`Preset` 拆为「公共字段（name、color、host、port、model、runtime 路径等）+ `param_values` 稀疏表」。旧预设迁移：能直接映射的（host/port/context→max-context/alias/model 等）转写；其余丢弃。旧预设以只读徽标标注「由 llama.cpp 预设迁移」。
3. **分享码**：保留 gzip+Base64URL 框架；新前缀 `LCP3-`（schema v2）；解码端保留 `LCP1-`/`LCP2-` 解析 → 走迁移函数导入并提示已转换项；无法识别时明确报错不崩溃。
4. **迁移必须幂等、可回滚**：旧文件不覆盖（或备份 `*.bak`）；迁移结果写新文件。
5. **配置导出/导入**：保留「导出预设 JSON」；Router INI 导出随路由功能一并移除，不再提供。

---

## 6. 进程生命周期与状态机

### 6.1 命令生成

- 仅单模型：`<root>\bin\basalt.exe serve <model.basalt 绝对路径> [--python <py>] --host H --port P [--alias A] [server opts...] [engine flags...]`（`--python` 仅在用户显式覆盖时下发，位置以 M0 实测为准）
- 不生成、不管理 `--config` 多模型配置（路由功能已移除，见 §7）。
- 子进程属性：`cwd = <caldera root>`；Windows `CREATE_NO_WINDOW`（避免黑窗）；stdout/stderr 管道接日志线程；同时抓取 PID 用于状态与终止。
- 子进程环境：`PYTHONUNBUFFERED=1`、`PYTHONUTF8=1`、`PYTHONIOENCODING=utf-8`（避免管道缓冲导致日志延迟与 Windows 代码页乱码）。
- 端口预检：启动前对目标 host:port 尝试 TCP 连接，已被占用则直接提示；同时解析服务启动失败输出（`port N is in use`）与退出码。
- 凭证：`--api-key` / `--api-key-file` 等按 Server 参数处理，日志/预览中**脱敏**（只显示 `--api-key ****`）；探测 `/v1/models`、`/v1/status`、`/metrics`、`/api/logs` 时若设置了 key 需带 `Authorization: Bearer <key>`（`/health` 不需要）。

### 6.2 状态机（替换现有 `ServerState`）

`Idle → Starting(进程已起/等待端口) → Loading(percent) → Ready(loaded) ⇄ Unloaded / Swapping / Asleep → Stopping → Idle | Error(ErrorInfo)`

- **判定依据（v0.7.3 `GET /health`，无需鉴权）**：
  - `loaded == true && loading == false` → `Ready`；
  - `loading == true` → `Loading`，进度读 `percent`（文档写作 `load.percent`，解析时两种字段都兼容）；
  - `loaded == false && loading == false` → `Unloaded`（`--lazy` 启动后、`--idle-unload` 空闲卸载后的正常状态，仍可接收请求并触发加载）；
  - `swap` 字段非空 → `Swapping`；`--idle-sleep`（Linux）休眠态记为 `Asleep`，下次请求以 `load kind=wake` 唤醒；
  - 启动注册期 `/health` 返回 503 `{"status":"starting",...}` + `Retry-After` → 继续等待；**不能以 HTTP 200 判定就绪**（默认 `--health-loading 200` 时加载中也返回 200 且 `loaded:false`；设为 503 时加载中返回 503 + `Retry-After`）。
- `/v1/models`、`/v1/status`、`/metrics`、`/api/logs` 在 `--api-key` 设置后需带 `Authorization: Bearer <key>`（或 `x-api-key`）；就绪探测优先只用 `/health`，需要模型列表/状态时才带鉴权头。若绑定 `0.0.0.0`/`::`，探测地址用 `127.0.0.1`（Host 为 IP 通过校验）。
- 启动期进程提前退出 → `Error`：取 stderr 尾部 + 退出码（退出码 2 = 无模型通过校验；加载失败退出码 1）；端口占用等启动错误映射为 `ErrorInfo`。
- 启动页/服务器页的“打开 Web UI”按钮以 `Ready || Unloaded`（服务已监听）为准。
- 进度解析旧正则（`llama_server: listening on`、预填充百分比）全部废弃。

### 6.3 停止

- 启动器直接子进程是 `basalt.exe serve`（不是 Python）：Windows 用 **Job Object**（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）绑定该子进程，Python 服务与 `bin\basalt.exe --serve` 引擎作为后代自动继承同一 Job；停止时 `TerminateJobObject`，启动器崩溃退出时 Job 关闭也会连带回收。
- Linux：`setsid` 启动子进程 → 停止时 `kill(-pgid, SIGTERM)`，超时再 `SIGKILL`。
- **先优雅后强杀**：`serve/server.py` 捕获 SIGINT/SIGTERM → `KeyboardInterrupt` → 关闭引擎（QUIT）并落盘；Windows 的 `TerminateProcess` 不触发该路径，`--expert-profile-save` 的 QUIT 保存与磁盘会话写盘可能丢失（周期保存默认每 10 分钟仍生效）。停止顺序：① 尝试优雅（POSIX 发 SIGINT/SIGTERM；Windows 先 `POST /unload` 或控制台 Ctrl+Break，可行性在 M0 实测）→ ② 等待 3–5 秒 → ③ Job Object / 进程组强杀。
- `Drop` 时同样走停止流程（保持现有「退出即停服」约束）。

### 6.4 日志

- Server 日志面板数据源：`basalt serve` 的 stdout/stderr 逐行读取（Python 服务与引擎的混合输出，行首常见 `[server]`/`[engine]` 前缀）；统一按 UTF-8 解码（`from_utf8_lossy`），并给子进程设置 `PYTHONUNBUFFERED=1`、`PYTHONUTF8=1`、`PYTHONIOENCODING=utf-8`，否则 Windows 管道缓冲会延迟输出、代码页可能乱码；`--request-lines` 会把引擎每请求摘要回显到 stdout。
- 可选增量拉取 `GET /api/logs`、`/api/logs/stream`（设置 `--api-key` 后需带鉴权头）做结构化日志（调试等级着色沿用现有 `LogLevel`）。
- 预填充/加载进度不再从日志解析，改用 `/health` 的 `percent`（或 `--health-loading 503` 的 `progress`）。
- 保留 `MAX_LOG_LINES = 10_000` 环形缓冲与增量渲染机制。

---

## 7. 路由（Router）功能移除

- **结论**：Caldera 不支持 llama.cpp 启动器的 Router 模式（`--models-dir` 目录扫描、`--models-max`、`--models-preset` INI、`--no-models-autoload` 及 `/models/load` 等动态加载接口均无对应实现），因此本计划**移除路由功能**，启动器只做**单模型启动**（`basalt.exe serve MODEL.basalt ...`）。
- **说明**：Caldera 服务端自身有基于 `--config config.json`（`version: 2`，`models[]` 为静态列表）的多模型切换机制（按请求 `model` 字段切换、一次只加载一个、`/load`、`/unload`、`/v1/status`），但它不是 llama.cpp 的 Router 模式；本次不将其纳入启动器功能范围（见 §11 第 12 条）。
- **移除范围**：
  - 代码：删除 `src/engine/router.rs`、`src/config/router_preset.rs`、`src/ui/router_panel.rs`；
  - 数据：从 `AppSettings` / `Preset` 删除 `router_mode`、`router_models_max`、`router_no_autoload`、`router_preset_path` 字段；旧配置迁移时直接丢弃并记录；
  - 导出：移除 `preset_share.rs` 中的 Router 配置卡片与 INI 导出；不再提供「导出 Router INI」；
  - 命令：`collect_server_args` 不再生成 `--models-dir`、`--models-preset`、`--models-max`、`--no-models-autoload`、`--rpc`；
  - UI/i18n：移除 Router 相关文案 key 与入口。
- **验收**：全仓无 Router/路由入口与 `--config` 生成逻辑；`cargo build` 通过。

---

## 8. UI 信息架构调整

| 新导航 | 来源 | 内容 |
|---|---|---|
| 启动页（Launch） | 现有 `launch_screen.rs` | 预设/模型选择、启停、状态与加载进度、打开 Web UI |
| 服务（Server） | 改造 `server_panel.rs` | 运行时路径（Caldera 根、Python）、host/port、并发与 KV 池、API 安全、Vision、调试/统计计费 |
| 模型（Model） | 改造 `model_panel.rs` | `.basalt` 列表/选择/详情（大小、运行中 `/v1/models` 元数据）；仅单模型，无路由/多模型子页 |
| 参数（Params） | 重写 `params_panel.rs` | §4.3 分组卡片 + 高级自由参数；每卡片带默认值提示与校验 |
| 日志（Logs） | `log_panel.rs` | Server 日志（单模型）；**保留编译日志**（原独立缓冲；删除 RPC 日志） |
| 启动命令（Launch Command） | `launch_commands_panel.rs` | 最终命令/配置预览与复制（脱敏） |
| MCP | 原样保留 | |
| 编译 / 编译日志（Build / BuildLogs） | **原样保留** `build_panel.rs` / `env_check.rs` / `src/build.rs` | 保留编译环境检测、CMake 选项、构建执行与日志；后续可扩展 Caldera 源码构建目标 |
| 设置（Settings） | `settings_panel.rs` | 外观/语言/更新/运行时体检（版本、设备列表、Python、serve/ 完整性）/数据迁移状态 |
| ~~远程 RPC / RPC 日志~~ | **移除** | 相关 Rust 模块（`engine/rpc.rs`、`rpc_panel.rs`）删除或归档 |
| ~~路由 / Router~~ | **移除** | 删除 `engine/router.rs`、`router_panel.rs`、`config/router_preset.rs` 与 Router 设置项（见 §7） |

- `shell_state.rs` 的 `NavPage`、`workbench.rs` 侧栏、`search_index.rs` 全局搜索、`icons.rs` 图标均需同步调整。
- 所有新文案进入 `i18n.rs`（zh/en 双份），旧 llama.cpp key 清理。

---

## 9. 分阶段实施计划

### M0 基线固化（先做，不改产品代码）
- 归档测试夹具：`basalt.exe --version`、`basalt.exe --list-flags`（记录 141 个及与 parameter.txt 差异：`--draft-experts`/`--no-prompt-skip` 缺失、`--diag-*` 等约 20 个多出）、`basalt.exe serve --help` 输出（带版本号）；`basalt-device --list-devices` 输出。
- 用 `basalt.exe serve --mock-engine --port 18080` 采样 `/health`、`/v1/models`、`/v1/status`、`/api/logs`、`/metrics` 响应，覆盖：加载中（`loaded:false`）、就绪、`--lazy`（未加载就绪）、`--health-loading 503`、设置 `--api-key`（`/health` 无鉴权 vs `/v1/models` 需 `Authorization: Bearer`）。
- 实测同名参数行为：`--kv-pool`/`--no-kv-pool`、`--grammar`/`--no-grammar`（传 `on/off` 是否报错）、`--gpu`/`--gpu-mode`/`--gpu-share`、`--vision`（裸值与带值）、`--more-samplers`、采样默认值（`--temperature` 等）在 serve 下的接受形式与是否转发引擎；实测 `--python` 位置、端口占用报错文本/退出码、`--draft-experts`/`--no-prompt-skip` 引擎是否接受。
- 实测 Windows 停止链路：`basalt.exe serve` → python → engine 进程树、Job Object 归属、`POST /unload` 是否触发引擎 QUIT/保存、强杀后是否残留及 `--expert-profile-save` 落盘情况。
- 用 `J:\caldera` 的真实模型（如 `Qwen4-35B-A3B-STQ-4bpw-24GB.basalt`）跑一次完整启动/停止，记录日志前缀/编码/加载时间线。
- **验收**：状态机、日志、参数探测、停止/清理所需的外部接口行为全部有样本可依；同名参数与 `--list-flags` 差异有明确结论。

### M1 品牌与骨架清理
- 改名：包名/二进制 `caldera_launcher`、app_id、窗口标题、配置文件名、README/关于页、快捷方式/自启动名称、winres 版本信息。
- `NavPage` 仅移除 `RemoteRpc/RpcLogs`；`Build/BuildLogs` 与 `src/build.rs`、`env_check.rs`、`build_panel.rs` **保留**；归档/删除 `src/engine/rpc.rs`、`rpc_panel.rs`、`src/engine/router.rs`、`src/ui/router_panel.rs`、`src/config/router_preset.rs`、`downloader.rs`、`gguf_tools.rs`、`kv_cache.rs`（先移出编译，稳定后删文件）；清理 `Cargo.toml` 无用依赖（保留编译功能所需依赖）。
- 删除 Router 相关字段/卡片/导出（§7）；旧设置迁移骨架：`schema_version`、旧配置读取与迁移报告。
- **验收**：`cargo build` 通过；应用以 Caldera 品牌启动、无旧 RPC / Router 页面入口；`编译 / 编译日志` 页面仍可进入；旧设置文件可安全读取并生成新配置。

### M2 运行时定位与进程管理
- 新增 `src/caldera/runtime.rs`：定位根目录（扫 `bin\basalt.exe`）、`basalt --version`、Python 探测（`.venv\Scripts\python.exe` / 系统 python）、`basalt-device --list-devices`。
- 重写 `ServerManager` 的命令构造/启动/停止/日志/状态机（§6）：优雅停止 → 超时强杀；Job Object（Windows，绑定 `basalt.exe serve`）/ 进程组（Linux）；子进程环境变量；HTTP 探测封装 `caldera/health.rs`（用现有 `ureq`，按 `loaded/loading/percent/swap` 字段解析）。
- `launch_commands_panel` 接入新命令生成。
- **验收**：能通过界面用 `--mock-engine` 启动/停止（含杀树与优雅路径），状态 Loading→Ready、`--lazy` 下 Unloaded 正确；`--api-key` 下探测正常；端口占用/缺少 Python 有明确错误；真实模型启动与进度显示正常；启动命令与预览一致。

### M3 参数注册表与预设 schema
- 新增 `src/caldera/params.rs`：`ParamSpec` 注册表覆盖 §4.3 全部条目（Server 与 Engine 分列，含默认值、取值范围、互斥/依赖、i18n 键）；默认值来自 `doc/parameter-summary.md`。
- `AppSettings`/`Preset` 重构为稀疏 `param_values`；`schema_version: 2`；旧预设/旧设置迁移函数；分享码升级 `LCP3-` 并兼容 `LCP1-/LCP2-`。
- 校验器：范围、枚举、冲突、依赖、支持性判定 = `--list-flags` ∪ 注册表（§4.2）；同名冲突名单按 Server 形式下发并单测（`--no-kv-pool`、`--no-grammar` 等）；可选值（`--vision`、`--relaxed-drafting`）、可重复（`--allowed-host` 等）、负数（`--tail-role-token -1`、`--yarn-ext-factor -1`）往返测试。
- **验收**：结构体与预设 JSON 往返一致；迁移单测覆盖典型旧预设；冲突/同名参数单测通过；预览命令与 `build_args()` 逐字一致；`--draft-experts`、`--no-prompt-skip` 不会因 `--list-flags` 缺失被误判不支持。

### M4 模型管理（单模型）
- `.basalt` 扫描与选择；移除分片/合并与 GGUF 相关 UI；详情改大小 + 运行中 `/v1/models` 元数据（可选读 64 KiB 头 `BASALTMF` v2）。
- 可选：封装 `tools/convert/convert.py`（GGUF→`.basalt` 转换向导，依赖 `.venv`）。
- **验收**：单模型（`serve MODEL.basalt`）能正常启停；模型列表仅显示 `.basalt`，`--config` 多模型模式不出现、不生成。

### M5 UI 重写与 i18n
- 重写 `params_panel`（分组卡片 + 高级自由参数 + 默认值提示 + 校验徽标）；改造 `server_panel`、`model_panel`、`launch_screen`、`settings_panel`（运行时体检页）、`log_panel`、`search_index`。
- `i18n.rs`：新增/清理 key；zh/en 对齐。
- **验收**：核心链路全部可经 GUI 完成；中英文切换无缺失 key；无 llama.cpp 残留文案（`llama`、`gguf`、`rpc`、`kvmem` 等，除致谢/迁移说明）。

### M6 收尾、测试与发布
- README/README_EN、AGENTS.md、doc 更新；`updater.rs` 仓库/文件名/更新源更新；`shortcut.rs` 名称；遥测 GPU 列表可并入 `basalt-device` 结果。
- 测试：`cargo test`、`cargo clippy`、`cargo fmt`；新增迁移/命令构造/校验/解析单测；手动烟测清单（mock + 真模型 + `--lazy` + `--api-key` + 端口占用 + 启停残留进程/进程树检查 + 编译/编译日志页可用性）。
- **验收**：release 构建可在 `J:\caldera` 环境完成「选模型 → 设参 → 启动 → 查看进度/日志 → 打开 Web UI → 停止」全流程且无遗留进程。

---

## 10. 关键决策点（建议默认值）

| 议题 | 建议 |
|---|---|
| 包名/二进制名 | `caldera_launcher`（配置 `caldera_launcher_settings.json`、app_id `com.yihuishou.caldera_launcher`）；旧名文件仅用于一次性迁移 |
| llama.cpp 专属模块（不含编译页） | 从 UI 与编译中移除（RPC、下载器、GGUF 工具、KV 估算）；如需保守可先 `cfg(feature="legacy-llama")` 隐藏一版再删；`src/build.rs`/`env_check.rs`/`build_panel.rs` 与 `Build/BuildLogs` 页面保留 |
| 源码编译页 | **保留**（不删除）；设置页仍提供「运行时体检」（版本/设备/Python/serve 完整性）；后续可按需为编译面板增加 Caldera 源码构建目标 |
| llama.cpp 下载器 | 删除；是否做 Caldera 发行包下载待定（见 §11） |
| 自更新 | `updater.rs` 指向新仓库/发布源；若暂无发布仓库，先禁用联网检查并保留本地更新 |
| Router（路由） | **移除**：Caldera 不支持 llama.cpp Router；不提供多模型路由/切换；删除 `engine/router.rs`、`router_preset.rs`、`router_panel.rs` 及 Router 设置/导出（§7）；仅单模型启动 |
| 参数存储 | 稀疏 `BTreeMap<String, ParamValue>`（id 与 flag 同名，去掉 `--`），不下发默认值 |

---

## 11. 风险与开放问题

1. **更新仓库地址未定**：`updater.rs`/README 中现有 GitHub 链接需替换为 Caldera 启动器实际发布仓库；若暂无，先关闭自动更新提示。
2. **Caldera 发行包获取方式**：是否要内置「下载/解压 Caldera 发行包」（替代原 llama.cpp 下载器）？目前默认只做本地目录检测（`J:\caldera`）。
3. **Windows Python 依赖**：`basalt serve` 依赖 Python 与 `serve/`；需在体检页明确提示 `.venv`/`python` 缺失与安装指引（`scripts/install.ps1`）。
4. **进程树终止**：必须以 Job Object 验证（Python 退出但引擎残留会占住 GPU）；纳入烟测项。
5. **GPU 厂商**：Caldera 面向 AMD RDNA（ROCm/HIP），遥测已有 ADLX；保留 nvidia-smi 路径兼容但主路径以 `basalt-device --list-devices` 为准。
6. **模型元数据**：放弃 GGUF 解析后，模型详情在未运行状态下只有文件大小/名称；如需更丰富信息，后续实现 `.basalt` 64 KiB 头解析（magic `BASALTMF`, version 2, 最多 511 section）或调用 `tools/model_file.py`。
7. **预设分享兼容**：`LCP2-` 旧码大量存在，需保证解码旧码时不崩溃、给出「已按新参数迁移」提示。
8. **引擎 flag 随版本变化**：不同 `basalt` 版本 flag 集合可能变化，所有引擎 flag 均以运行时 `--list-flags` 探测结果为准，注册表只做 UI 元数据。
9. **`--open` 与内置 Web UI**：启动器统一用系统浏览器打开 `http://host:port/`，不向子进程传 `--open`，避免重复弹窗。
10. **`--api-key` 脱敏**：命令预览、日志、错误提示中不得明文显示；`--api-key-file` 优先推荐。
11. **编译模块保留但不阻塞主线**：`src/build.rs`/`env_check.rs`/`build_panel.rs` 当前面向 llama.cpp 源码构建；保留并按原样工作（仅随品牌微调文案）即可。若后续要支持 Caldera 源码构建，需另评估其工具链与构建流程（CMake + Ninja、`-DBASALT_MODELS=<ids>`、HIP/ROCm/HIP SDK、`ctest`），再在现有编译面板上增加目标选项。
12. **Caldera `--config` 多模型不在本次范围**：Caldera 服务端虽支持 `--config config.json`（`version: 2`）静态多模型列表与 `/load`、`/unload` 切换，但这不是 llama.cpp 的 Router 模式；本次启动器仅做单模型启动，如未来需要多模型切换能力，作为独立需求另行评估。
13. **`/health` 语义与文档差异**：加载中默认仍 200 且 `loaded:false`，进度字段为 `percent`（文档写 `load.percent`）；`/health` 无需鉴权，但 `/v1/models`、`/v1/status`、`/metrics`、`/api/logs` 在 `--api-key` 下需要 `Authorization: Bearer`。状态机必须按 JSON 字段判定，且要接受 `--lazy`/`--idle-unload`/`--idle-sleep` 合法回到 Unloaded/Asleep 态。
14. **参数同名冲突与 `--list-flags` 漏报**：13 个名字同时存在于 Server 选项与引擎 flag，serve 下以服务端形式为准（`--no-kv-pool`、`--no-grammar` 等无值布尔，不能传 `--kv-pool on|off`/`--grammar on|off`）；`--draft-experts`/`--no-prompt-skip` 在 v0.7.3 `--list-flags` 中缺失但文档与引擎侧存在，校验须用 `--list-flags` ∪ 注册表，否则误禁用/误报错。
15. **强杀与优雅退出**：Windows 上 `TerminateJobObject` 不走 Python SIGINT/SIGTERM 清理路径，`--expert-profile-save` 的 QUIT 保存与磁盘会话写盘可能丢失；采用“先优雅（POSIX 信号 / Windows `POST /unload` 或 Ctrl+Break 实测）→ 超时再强杀”，周期保存（`--expert-profile-save-every` 默认 10 分钟）兜底。
16. **Windows 日志编码/缓冲**：Python 子进程走管道时必须设置 `PYTHONUNBUFFERED=1`、`PYTHONUTF8=1`、`PYTHONIOENCODING=utf-8` 并按 UTF-8 `from_utf8_lossy` 解码，否则日志延迟/乱码。

---

## 12. 评审记录（v0.7.3 实测修正）

| 发现的问题 | 影响 | 已在计划中修正 |
|---|---|---|
| `doc/parameter.txt` 的 `--vram-elastic`、`--vram-segment-mib` 未进入任何参数分组 | 缺少 VRAM 弹性缩容入口（`POST /v1/vram` 依赖） | §4.3 组 3、§4.4 补充 |
| YaRN 7 个细项、`--dynatemp-exponent`/`--max`、`--smoothing-curve` 等只写“系列/斜杠缩写”，精确 flag 名缺失 | 注册表实现易漏项 | §4.3 组 1、组 8 补全全名 |
| 13 个参数与 Python 服务选项同名（`gpu/gpu-mode/gpu-share/grammar/kv-pool/max-running/model/more-samplers/seed/temperature/top-k/top-p/vision`）被忽略 | 按引擎形式传参会失败或被改写（`--kv-pool off`、`--grammar on`） | §1.2 增同名冲突说明；§4.1 增 `ServeFronted`/`ParamKind`；§4.2/§4.4/§9 M3 增映射与单测 |
| 以 `--list-flags` 硬校验会误拒 `--draft-experts`、`--no-prompt-skip`（v0.7.3 未列出但文档存在）；另有 `--diag-*` 等约 20 个未写入 parameter.txt | 误报不支持或新 flag 不可用 | §1.2/§4.2/§9 M3/§11-14 改为 `--list-flags` ∪ 注册表，未知项进「其他引擎参数」 |
| 把 `/health` HTTP 200 当就绪；文档字段 `load.percent` 与实际 `percent` 不一致；忽略 `--lazy`/`--idle-unload`/`--idle-sleep` 的 Unloaded/Asleep 状态 | 提前打开 Web UI 或误报错、`--lazy` 下永远等 Ready | §6.2 重写状态机与字段判定（`loaded/loading/percent/swap`） |
| `--api-key` 下 `/v1/models`、`/v1/status`、`/metrics`、`/api/logs` 需鉴权（`/health` 不需要） | 探测/日志拉取 401 | §1.2/§6.1/§6.2/§6.4 补充鉴权头 |
| Job Object 绑定对象写错（直接子进程是 `basalt.exe serve` 而非 Python）；强杀不走 Python 优雅清理 | 进程树残留或保存丢失 | §6.3 改写（优雅优先 + 超时强杀） |
| 子进程日志编码/缓冲、端口占用预检、负数/可选值/可重复参数类型未覆盖 | Windows 乱码/日志延迟、参数解析失败 | §4.1/§6.1/§6.4/§9 M0 补充 |
| generate 专用参数（`--tokens`/`--tokens-file`/`--max-new`/`--stop-eos`/`--eos-ids`/`--greedy`）与 `--tokenizer` 未明确范围 | 实现范围不清 | §4.3 组 15 注明不在 serve 改造范围 |

---

## 13. 实施记录（首轮落地）

已完成并可编译/测试通过（`cargo build`、`cargo test` 72 passed、`cargo clippy` 仅剩保留旧控件的 too_many_arguments 提示）：

- **新增 `src/caldera/`**：`params.rs`（约 150 条参数注册表，`Bool/Int/Float/Str/Enum/Optional/Repeat/Pair`，稀疏 map，`--no-grammar`/`--no-kv-pool` 否定形式，`--list-flags ∪ 注册表` 校验，互斥/依赖检查与单测）；`command.rs`（`build_serve_args`/`build_full_argv`/`display_command`，单模型、api-key 脱敏、预览与启动同一真源）；`health.rs`（`/health` JSON 字段解析：`loaded/loading/percent/swap` 与 `load.percent` 兼容）；`runtime.rs`（根目录定位/自动检测、`--version`、`--list-flags`、`basalt-device --list-devices`、Python 探测）。
- **配置与迁移**：`config/settings.rs` 增加 `schema_version`、`caldera_root`、`caldera_python`、`caldera_params`、`caldera_extra_args`；`Preset` 增加 `caldera_params`/`caldera_extra_args` 并纳入 `from_settings`/`apply_to`；配置文件改为 `caldera_launcher_settings.json`，首次读取旧 `llama_cpp_launcher_settings.json` 自动迁移写新文件；默认端口对齐 Caldera `8080`。
- **进程管理**：重写 `src/engine/server.rs` —— `basalt serve <model>` 启动（cwd=根目录、`PYTHONUNBUFFERED/PYTHONUTF8/PYTHONIOENCODING`、CREATE_NO_WINDOW、Unix 进程组）；Windows Job Object（KILL_ON_JOB_CLOSE，绑定直接子进程）、`taskkill /T /F` 兜底；日志线程（UTF-8 lossy，10k 环形）；`tick()` 探测 `/health`，状态机 `Idle/Starting/Loading/Ready/Unloaded/Swapping/Stopping/Error`；停止先 `POST /unload` → POSIX SIGTERM → 强杀；`Drop` 停服。
- **界面重建（`src/ui/`）**：`launch_page`（状态/进度/启停/Web UI/预设应用/运行时摘要）、`server_page`（根目录/体检/Python/host/port/alias/API Key）、`model_page`（`.basalt` 扫描与选择）、`params_page`（分组卡片 + 默认值提示 + 校验 + 高级自由参数）、`presets_page`（应用/覆盖/删除/JSON 导入导出/启动自动应用）、`logs_page`（日志/清空/复制/自动滚动）、`command_page`（命令预览/复制/说明）、`build_logs_page`、`settings_page`（主题/语言/日志/体检/配置迁移说明/更新说明）；保留 `build_panel.rs`、`mcp_panel.rs`、`widgets.rs` 原样接入。
- **移除**：Router/RPC/GGUF 工具/KV 估算/llama.cpp 下载器/源码编译之外的旧面板代码与对应模块文件（`engine/router.rs`、`engine/rpc.rs`、`config/router_preset.rs`、`ui/*旧面板*`、`downloader.rs`、`gguf_tools.rs`、`kv_cache.rs`、`spacing_debugger.rs`）；Cargo 包名改 `caldera_launcher`，移除 `gguf-rs`/`zip`/`regex`/`arboard`，windows-sys 增加 `Win32_System_JobObjects` + `Win32_Security`；winres 品牌信息更新；`--minimized`/`--updater-switch`/`--check`（无界面自检）保留或新增。
- **验证**：`--check` 实测自动定位 `J:\caldera`、`v0.7.3`、Python、141 个 flag、生成命令；`basalt serve --mock-engine --port 18089` 实测 `/health` 字段与 `health.rs` 解析一致。

尚待后续（本轮未做/有意简化）：

1. 预设分享码 `LCP3-` 压缩交换与 `LCP1-/LCP2-` 解码兼容：当前提供 JSON 导入/导出替代，LCP 编解码尚未移植。
2. 在线自更新：`updater.rs` 仍指向旧仓库，本轮设置页禁用联网更新入口，仅保留 `--updater-switch` 等待者进程；待确定新发布仓库后恢复。
3. 遥测（CPU/RAM/GPU）与 DWM 标题栏主题同步：旧遥测模块保留编译但未接入新界面。
4. 旧设置字段仍保留在 `AppSettings` 结构中以兼容编译面板/MCP，旧 UI 已不再使用；后续可继续精简。
5. `--open` 不向子进程传递（统一由启动器打开浏览器）；多模型 `--config` 不在范围（见 §7）。
