# src/engine/ — 引擎目录

## OVERVIEW

管理 Caldera 服务进程（`bin/basalt serve`）的生命周期、状态机、日志聚合与 `/health` 探测。参数拼接见 `src/caldera/command.rs` 与 `src/caldera/params.rs`，UI 见 `src/ui/AGENTS.md`。

## STRUCTURE

- mod.rs: 仅导出 `server`
- server.rs:
  - `ServerManager`：`start(&AppSettings)` / `stop()` / `tick()` / `snapshot()` / `state()` / `is_active()` / `is_ready()` / `logs()` / `clear_logs()`
  - `ServerState`：`Idle → Starting → Loading → Ready / Unloaded / Swapping → Stopping / Error(String)`
  - `ServerSnapshot`：状态、加载百分比、模型名、日志版本 `log_rev`、进程存活
  - `LogEntry` / `LogLevel`（Info/Warn/Error）：stdout/stderr 各一条读取线程写入 `VecDeque` 环形缓冲，`MAX_LOG_LINES = 10_000`
  - 进程树回收：Windows Job Object（`attach`）、Unix 进程组；停止先尝试 `POST /unload` 优雅卸载，超时后强杀进程树
  - 日志等级检测与进度解析辅助函数（按时间戳 / 关键字 / `percent` 字段）

## WHERE TO LOOK

| Task | Location | Notes |
|---|---|---|
| 服务启动 | server.rs (`start`) | 通过 `caldera::command::build_serve_args` 生成参数；已运行则幂等返回 |
| 状态推进 | server.rs (`tick`) | 每帧由 `CalderaApp::logic` 调用：进程退出检测 + 限频 `/health` |
| 就绪判定 | server.rs + `caldera/health.rs` | 以 `loaded` / `loading` / `percent` / `swap` 为准，不依赖 HTTP 200 |
| 日志读取 | server.rs (`logs` / `clear_logs`) | UI 通过 `log_rev` 判断是否变化 |
| 进程树终止 | server.rs (`stop`) | 取消优雅卸载后 `kill_tree` |

## CONVENTIONS

- `std::process::Child` 由 `Arc<Mutex<..>>` 包裹；`Drop` 自动 `stop()`。
- Windows 子进程使用 `caldera::runtime::configure_command` 隐藏控制台窗口（`CREATE_NO_WINDOW`）。
- 日志容量固定 `MAX_LOG_LINES = 10_000`，超出丢弃最旧行。
- 错误原因以字符串返回给 UI，由 UI 层做本地化展示。

## ANTI-PATTERNS

- 在 UI / app 中绕过 `ServerManager` 直接启动或停止 `basalt serve`
- 依赖 HTTP 200 判断服务就绪（加载中也可能返回 200）
- 在 `tick()` 中高频请求 `/health` 或阻塞等待子进程退出
