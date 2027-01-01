//! Caldera 源码获取 —— 后台执行 `git clone`（首次拉取）与 `git fetch/checkout`（更新），
//! 落到程序同级目录 `caldera-source-code/`。
//!
//! 模式对齐 `downloader::DownloadHandle` / `env_check::EnvCheckHandle`：`Arc<AtomicBool>`
//! 取消标志 + `Arc<Mutex<Status>>` 共享状态 + worker 线程；UI 每帧 `snapshot()` 轮询，
//! 关闭时 `request_cancel()`。git 是长驻子进程，故另持 `Arc<Mutex<Option<Child>>>`，
//! 取消时直接 kill。
//!
//! 进度：给 git 传 `--progress`，独立线程抽干 stderr 并按 `\r` / `\n` 切段解析百分比
//! （git 用回车原地刷新进度），取已见最大值写入 [`CloneStatus::percent`]，UI 据此画进度条；
//! 抽干同时避免管道写满导致 git 阻塞，并保留失败信息。
//!
//! 克隆命令：`git clone --progress [--branch <ref>] <repo> <dest>`，`<ref>` 取 Tag（非空时
//! 优先）否则分支。目标目录固定为「程序所在目录 / `caldera-source-code`」，已存在且非空则拒绝。
//! 更新在既有源码目录内执行 [`update_steps`]：有 Tag → `fetch --tags --force` + `checkout <tag>`；
//! 无 Tag → `checkout <branch>` + `pull --ff-only`。
//!
//! 日志：worker 把每条 git 命令与 stderr 输出追加进 [`BuildLog`]（VecDeque 环形缓冲，
//! 容量 [`MAX_LOG_LINES`]，与 server 日志同规格），供「编译日志」面板展示；
//! 后续 CMake 配置/构建阶段复用同一缓冲。
//!
//! 版本与检查更新：启动 / 克隆或更新完成后后台读取当前检出的短哈希、分支或 Tag、
//! 最近提交主题与日期（[`GitVersion`]）；「检查更新」只 fetch 并比较远端与本地提交
//! （[`UpdateCheckState`]），不修改工作区，结果供 UI 提示是否可更新。

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::settings::{default_build_generator, AppSettings};
use crate::engine::server::{LogEntry, LogLevel, MAX_LOG_LINES};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::i18n::Key;

/// 源码目录名（位于程序同级目录下）
pub const SOURCE_DIR_NAME: &str = "caldera-source-code";

/// 操作类型：决定结果文案（克隆 / 更新）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceOp {
    /// 首次克隆
    Clone,
    /// 更新既有源码目录
    Update,
}

/// 克隆 / 更新状态
#[derive(Clone, Debug, PartialEq, Default)]
pub enum CloneState {
    /// 空闲（初始 / 已取消）
    #[default]
    Idle,
    /// 进行中
    Running,
    /// 成功，携带源码目录
    Done(PathBuf),
    /// 失败：英文错误串（UI 层拼 i18n 前缀）
    Failed(String),
}

/// 当前源码目录检出的 git 版本信息
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GitVersion {
    /// 短提交哈希（如 `a1b2c3d`）
    pub short_hash: String,
    /// 当前分支名（分离头指针时为 None）
    pub branch: Option<String>,
    /// 分离头指针恰好在某个 Tag 上时的 Tag 名
    pub tag: Option<String>,
    /// 最近一次提交的主题
    pub subject: String,
    /// 最近一次提交日期（`YYYY-MM-DD`）
    pub date: String,
}

/// 「检查更新」结果状态
#[derive(Clone, Debug, PartialEq, Default)]
pub enum UpdateCheckState {
    /// 尚未检查 / 已取消
    #[default]
    Idle,
    /// 正在检查
    Checking,
    /// 上游无新提交
    UpToDate,
    /// 上游有更新：落后提交数与最新提交摘要
    Available {
        behind: usize,
        latest_hash: String,
        latest_subject: String,
    },
    /// 失败：英文错误串（UI 层拼 i18n 前缀）
    Failed(String),
}

/// 克隆 / 更新状态快照（UI 每帧轮询）
#[derive(Clone, Debug, Default)]
pub struct CloneStatus {
    pub state: CloneState,
    /// 进度百分比（0..=100，来自 git `--progress` 输出；尚未解析出时为 None）
    pub percent: Option<u8>,
    /// 当前 / 最近一次操作（决定进度与结果的文案）
    pub op: Option<SourceOp>,
    /// 源码目录当前检出的 git 版本信息（尚未克隆 / 读取失败时为 None）
    pub version: Option<GitVersion>,
    /// 最近一次「检查更新」的结果
    pub update_check: UpdateCheckState,
}

/// 日志等级前缀（UI 与落盘文件共用）
fn log_prefix(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Info => "",
        LogLevel::Warn => "[WARN] ",
        LogLevel::Error => "[ERR] ",
    }
}

/// 构建日志缓冲（克隆/更新与 CMake 配置/构建共用一份）
///
/// 内存为 VecDeque 环形缓冲，容量 [`MAX_LOG_LINES`]，超限丢弃最旧行（同 server/rpc）；
/// 克隆句柄与编译句柄各持一个克隆，指向同一缓冲，因此「编译日志」面板能看到两条链路的输出。
/// 编译开始后额外同步写入 `<caldera-source-code>/build-logs/build-*.log` 完整文件（不受内存行数上限限制）。
#[derive(Clone, Default)]
pub struct BuildLog {
    inner: Arc<Mutex<BuildLogInner>>,
}

#[derive(Default)]
struct BuildLogInner {
    lines: VecDeque<LogEntry>,
    /// 当前正在写入的日志文件句柄（仅编译阶段激活）
    file: Option<std::fs::File>,
    /// 当前 / 最近一次日志文件路径
    path: Option<PathBuf>,
}

impl BuildLog {
    /// 追加一行日志；超出容量时丢弃最旧行，并同步写入当前日志文件
    pub fn push(&self, level: LogLevel, text: impl Into<String>) {
        let text = text.into();
        let mut inner = self.inner.lock().unwrap();
        if inner.lines.len() >= MAX_LOG_LINES {
            inner.lines.pop_front();
        }
        inner.lines.push_back(LogEntry {
            text: text.clone(),
            level,
        });
        if let Some(file) = inner.file.as_mut() {
            let _ = writeln!(file, "{}{}", log_prefix(level), text);
        }
    }

    /// 拍摄当前日志快照（UI 每帧轮询）
    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.inner
            .lock()
            .unwrap()
            .lines
            .iter()
            .cloned()
            .collect()
    }

    /// 清空内存日志（不删除已写入的日志文件）
    pub fn clear(&self) {
        self.inner.lock().unwrap().lines.clear();
    }

    /// 开始写入日志文件：创建/截断文件，并把当前内存缓冲先写入（避免丢失已有内容），
    /// 之后每条 `push` 同步追加到文件。
    pub fn start_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
        }
        let mut file = std::fs::File::create(path)
            .map_err(|e| format!("cannot create {}: {}", path.display(), e))?;
        let mut inner = self.inner.lock().unwrap();
        for entry in &inner.lines {
            let _ = writeln!(file, "{}{}", log_prefix(entry.level), entry.text);
        }
        inner.file = Some(file);
        inner.path = Some(path.to_path_buf());
        Ok(())
    }

    /// 结束写入并关闭文件句柄（保留路径供「打开日志文件」使用）
    pub fn finish_file(&self) {
        self.inner.lock().unwrap().file = None;
    }

    /// 当前 / 最近一次日志文件路径
    pub fn file_path(&self) -> Option<PathBuf> {
        self.inner.lock().unwrap().path.clone()
    }

    /// 把历史日志文件载入内存缓冲（仅保留最后 [`MAX_LOG_LINES`] 行）供启动后查看
    pub fn load_file(&self, path: &Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut lines: VecDeque<LogEntry> = VecDeque::new();
        for raw in text.lines() {
            if raw.is_empty() {
                continue;
            }
            let (level, body) = if let Some(rest) = raw.strip_prefix("[ERR] ") {
                (LogLevel::Error, rest)
            } else if let Some(rest) = raw.strip_prefix("[WARN] ") {
                (LogLevel::Warn, rest)
            } else {
                (LogLevel::Info, raw)
            };
            if lines.len() >= MAX_LOG_LINES {
                lines.pop_front();
            }
            lines.push_back(LogEntry {
                text: body.to_string(),
                level,
            });
        }
        let mut inner = self.inner.lock().unwrap();
        inner.lines = lines;
        inner.file = None;
        inner.path = Some(path.to_path_buf());
        true
    }
}

/// 后台克隆 / 更新控制句柄（模式对齐 downloader::DownloadHandle）
pub struct CloneHandle {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<CloneStatus>>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Arc<Mutex<Option<JoinHandle<()>>>>,
    log: BuildLog,
}

impl Default for CloneHandle {
    fn default() -> Self {
        Self::new(BuildLog::default())
    }
}

impl CloneHandle {
    /// `log` 与 [`BuildHandle`] 共享同一缓冲时，两个面板看到同一份构建日志
    pub fn new(log: BuildLog) -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(CloneStatus::default())),
            child: Arc::new(Mutex::new(None)),
            worker: Arc::new(Mutex::new(None)),
            log,
        }
    }

    /// 构建日志缓冲（与 [`BuildHandle`] 共享同一缓冲，日志面板据此渲染）
    pub fn log(&self) -> &BuildLog {
        &self.log
    }

    /// 启动后台克隆；进行中时忽略（防重复点击）
    pub fn start_clone(&self, repo: String, branch: String, tag: String) {
        self.spawn_worker(SourceOp::Clone, repo, branch, tag);
    }

    /// 启动后台更新（在既有源码目录内切到指定 Tag / 分支）
    pub fn start_update(&self, branch: String, tag: String) {
        self.spawn_worker(SourceOp::Update, String::new(), branch, tag);
    }

    /// 启动后台「检查更新」：仅 fetch 并比较远端与本地提交，不修改工作区
    pub fn start_check_update(&self, branch: String, tag: String) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        {
            let mut st = self.status.lock().unwrap();
            st.update_check = UpdateCheckState::Checking;
        }
        let cancel = Arc::clone(&self.cancel);
        let status = Arc::clone(&self.status);
        let child = Arc::clone(&self.child);
        let log = self.log.clone();
        let handle = thread::spawn(move || {
            let result = run_check_update(&cancel, &child, &log, &branch, &tag);
            let cancelled = cancel.load(Ordering::SeqCst);
            let version = source_code_dir().and_then(|dir| read_git_version(&dir));
            let mut st = status.lock().unwrap();
            st.version = version;
            st.update_check = if cancelled {
                UpdateCheckState::Idle
            } else {
                result
            };
        });
        *self.worker.lock().unwrap() = Some(handle);
    }

    /// 后台读取当前源码目录的 git 版本信息（启动 / 克隆或更新完成后刷新）
    pub fn refresh_version(&self) {
        let status = Arc::clone(&self.status);
        thread::spawn(move || {
            let version = source_code_dir().and_then(|dir| read_git_version(&dir));
            if let Ok(mut st) = status.lock() {
                st.version = version;
            }
        });
    }

    fn spawn_worker(&self, op: SourceOp, repo: String, branch: String, tag: String) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        {
            let mut st = self.status.lock().unwrap();
            st.state = CloneState::Running;
            st.percent = None;
            st.op = Some(op);
            st.update_check = UpdateCheckState::Idle;
        }

        let cancel = Arc::clone(&self.cancel);
        let status = Arc::clone(&self.status);
        let child = Arc::clone(&self.child);
        let log = self.log.clone();
        let handle = thread::spawn(move || {
            let state = match op {
                SourceOp::Clone => run_clone(&cancel, &child, &status, &log, &repo, &branch, &tag),
                SourceOp::Update => run_update(&cancel, &child, &status, &log, &branch, &tag),
            };
            let cancelled = cancel.load(Ordering::SeqCst);
            let done = !cancelled && matches!(&state, CloneState::Done(_));
            let version = if done {
                source_code_dir().and_then(|dir| read_git_version(&dir))
            } else {
                None
            };
            let mut st = status.lock().unwrap();
            // 被取消则回到 Idle，而非展示半份结果
            st.state = if cancelled { CloneState::Idle } else { state };
            st.percent = None;
            if done {
                st.version = version;
            }
        });
        *self.worker.lock().unwrap() = Some(handle);
    }

    /// 返回当前状态快照
    pub fn snapshot(&self) -> CloneStatus {
        self.status.lock().unwrap().clone()
    }

    /// 是否正在克隆 / 更新 / 检查更新（UI 禁用按钮用）
    pub fn is_busy(&self) -> bool {
        let st = self.snapshot();
        matches!(st.state, CloneState::Running)
            || matches!(st.update_check, UpdateCheckState::Checking)
    }

    /// Drop / 关窗调用：置取消标志并结束子进程树
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.child.lock() {
            if let Some(child) = slot.as_mut() {
                kill_tree(child);
            }
        }
    }
}

impl Drop for CloneHandle {
    fn drop(&mut self) {
        self.request_cancel();
    }
}

/// 程序所在目录下的源码目录（程序同级 `caldera-source-code/`）
pub fn source_code_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(SOURCE_DIR_NAME))
}

/// 源码目录是否已是 git 仓库（`.git` 存在）
pub fn source_git_ready() -> bool {
    source_code_dir()
        .map(|dir| dir.join(".git").exists())
        .unwrap_or(false)
}

/// 克隆 / 更新共用的 ref 选择：Tag 非空优先，否则分支
fn resolve_ref<'a>(branch: &'a str, tag: &'a str) -> &'a str {
    if tag.trim().is_empty() {
        branch.trim()
    } else {
        tag.trim()
    }
}

/// 组装 `git clone` 参数：Tag 非空按 Tag 克隆（优先于分支），否则按分支。
/// `--progress` 强制 git 在 stderr 非终端时也输出进度。
fn clone_args(repo: &str, branch: &str, tag: &str, dest: &Path) -> Vec<String> {
    let mut args = vec!["clone".to_string(), "--progress".to_string()];
    let ref_name = resolve_ref(branch, tag);
    if !ref_name.is_empty() {
        args.push("--branch".to_string());
        args.push(ref_name.to_string());
    }
    args.push(repo.trim().to_string());
    args.push(dest.to_string_lossy().into_owned());
    args
}

/// 组装「更新」要依次执行的 git 参数：有 Tag → 取回标签并切到该 tag；无 Tag → 切到分支并快进拉取
fn update_steps(dest: &Path, branch: &str, tag: &str) -> Vec<Vec<String>> {
    let dir = dest.to_string_lossy().into_owned();
    let git_in = |rest: &[&str]| {
        let mut v = vec!["-C".to_string(), dir.clone()];
        v.extend(rest.iter().map(|s| s.to_string()));
        v
    };

    let tag = tag.trim();
    if tag.is_empty() {
        let mut steps = Vec::new();
        if !branch.trim().is_empty() {
            steps.push(git_in(&["checkout", branch.trim()]));
        }
        steps.push(git_in(&["pull", "--ff-only"]));
        steps
    } else {
        vec![
            git_in(&["fetch", "--tags", "--force"]),
            git_in(&["checkout", tag]),
        ]
    }
}

/// 读取源码目录当前的 git 版本信息（短哈希 / 分支或 Tag / 最近提交主题与日期）
pub fn read_git_version(dir: &Path) -> Option<GitVersion> {
    if !dir.join(".git").exists() {
        return None;
    }
    let log_text = git_stdout(dir, &["log", "-1", "--format=%h%x1f%cs%x1f%s", "HEAD"])?;
    let (short_hash, date, subject) = parse_version_fields(&log_text)?;
    let branch = git_stdout(dir, &["symbolic-ref", "--short", "-q", "HEAD"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let tag = if branch.is_none() {
        git_stdout(dir, &["describe", "--tags", "--exact-match", "HEAD"])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    };
    Some(GitVersion {
        short_hash,
        branch,
        tag,
        subject,
        date,
    })
}

/// 解析 `git log -1 --format=%h%x1f%cs%x1f%s` 输出为 (短哈希, 日期, 主题)
fn parse_version_fields(text: &str) -> Option<(String, String, String)> {
    let line = text.lines().next().unwrap_or("").trim();
    let mut parts = line.splitn(3, '\x1f');
    let hash = parts.next()?.trim().to_string();
    if hash.is_empty() {
        return None;
    }
    let date = parts.next().unwrap_or("").trim().to_string();
    let subject = parts.next().unwrap_or("").trim().to_string();
    Some((hash, date, subject))
}

/// 解析 `git log -1 --format=%h%x1f%s` 输出为 (短哈希, 提交主题)
fn parse_commit_line(text: &str) -> (String, String) {
    let line = text.lines().next().unwrap_or("").trim();
    let mut parts = line.splitn(2, '\x1f');
    let hash = parts.next().unwrap_or("").trim().to_string();
    let subject = parts.next().unwrap_or("").trim().to_string();
    (hash, subject)
}

/// 同步执行一条短 git 查询并返回 stdout（隐藏控制台窗口；失败返回 None）
fn git_stdout(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// 检查上游更新：仅 fetch 获取远端引用并比较提交，不改工作区
fn run_check_update(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    log: &BuildLog,
    branch: &str,
    tag: &str,
) -> UpdateCheckState {
    let Some(dest) = source_code_dir() else {
        return check_failed(log, "cannot resolve program directory".to_string());
    };
    check_update_in(&dest, cancel, child_slot, log, branch, tag)
}

/// 在指定仓库目录内执行检查更新（便于测试）
fn check_update_in(
    dest: &Path,
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    log: &BuildLog,
    branch: &str,
    tag: &str,
) -> UpdateCheckState {
    if !dest.join(".git").exists() {
        return check_failed(
            log,
            format!("not a git repository (clone first): {}", dest.display()),
        );
    }

    let head = match run_git_capture(cancel, child_slot, log, Some(dest), &["rev-parse", "HEAD"]) {
        Ok(text) => text.trim().to_string(),
        Err(e) => return check_failed(log, e),
    };

    let tag = tag.trim();
    let branch = branch.trim();
    let tag_mode = !tag.is_empty();

    let remote_hash = if tag_mode {
        if let Err(e) = run_git_capture(
            cancel,
            child_slot,
            log,
            Some(dest),
            &["fetch", "--tags", "--force"],
        ) {
            return check_failed(log, e);
        }
        let spec = format!("{}^{{commit}}", tag);
        match run_git_capture(cancel, child_slot, log, Some(dest), &["rev-parse", &spec]) {
            Ok(text) => text.trim().to_string(),
            Err(_) => return check_failed(log, format!("tag not found: {}", tag)),
        }
    } else {
        let branch_name = if !branch.is_empty() {
            branch.to_string()
        } else {
            match run_git_capture(
                cancel,
                child_slot,
                log,
                Some(dest),
                &["symbolic-ref", "--short", "-q", "HEAD"],
            ) {
                Ok(text) if !text.trim().is_empty() => text.trim().to_string(),
                _ => {
                    return check_failed(
                        log,
                        "detached HEAD: set a branch or tag first".to_string(),
                    )
                }
            }
        };
        if let Err(e) = run_git_capture(
            cancel,
            child_slot,
            log,
            Some(dest),
            &["fetch", "origin", &branch_name],
        ) {
            return check_failed(log, e);
        }
        match run_git_capture(
            cancel,
            child_slot,
            log,
            Some(dest),
            &["rev-parse", "FETCH_HEAD"],
        ) {
            Ok(text) => text.trim().to_string(),
            Err(e) => return check_failed(log, e),
        }
    };

    if remote_hash == head {
        return UpdateCheckState::UpToDate;
    }

    let range = format!("HEAD..{}", remote_hash);
    let behind = run_git_capture(
        cancel,
        child_slot,
        log,
        Some(dest),
        &["rev-list", "--count", &range],
    )
    .ok()
    .and_then(|text| text.trim().parse::<usize>().ok())
    .unwrap_or(0);

    if !tag_mode && behind == 0 {
        // 本地已领先远端，没有上游新提交
        return UpdateCheckState::UpToDate;
    }

    let (latest_hash, latest_subject) = match run_git_capture(
        cancel,
        child_slot,
        log,
        Some(dest),
        &["log", "-1", "--format=%h%x1f%s", &remote_hash],
    ) {
        Ok(text) => parse_commit_line(&text),
        Err(_) => (String::new(), String::new()),
    };

    UpdateCheckState::Available {
        behind,
        latest_hash,
        latest_subject,
    }
}

/// 记一条错误日志并生成检查更新失败状态
fn check_failed(log: &BuildLog, msg: String) -> UpdateCheckState {
    log.push(LogLevel::Error, msg.clone());
    UpdateCheckState::Failed(msg)
}

/// 运行一条 git 命令并捕获 stdout（stderr 逐行写入构建日志，失败时用于诊断）
fn run_git_capture(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    log: &BuildLog,
    dir: Option<&Path>,
    args: &[&str],
) -> Result<String, String> {
    let mut full: Vec<String> = Vec::with_capacity(args.len() + 2);
    if let Some(dir) = dir {
        full.push("-C".to_string());
        full.push(dir.to_string_lossy().into_owned());
    }
    full.extend(args.iter().map(|s| s.to_string()));

    log.push(LogLevel::Info, format!("$ git {}", full.join(" ")));

    let mut cmd = Command::new("git");
    cmd.args(&full);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start git: {}", e))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader = stdout_pipe.map(|pipe| {
        thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut bytes = Vec::new();
            let _ = reader.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    });
    let log_err = log.clone();
    let stderr_reader = stderr_pipe.map(|pipe| {
        thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut all = String::new();
            let mut buf: Vec<u8> = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&buf);
                        let line = text.trim_end_matches(['\r', '\n']);
                        if !line.is_empty() {
                            log_err.push(LogLevel::Info, line.to_string());
                            all.push_str(line);
                            all.push('\n');
                        }
                    }
                }
            }
            all
        })
    });

    *child_slot.lock().unwrap() = Some(child);
    let waited = wait_for_exit(cancel, child_slot);
    if let Ok(mut slot) = child_slot.lock() {
        *slot = None;
    }
    let stdout = stdout_reader
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_reader
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let exit = waited?;
    if exit.success() {
        Ok(stdout)
    } else {
        Err(describe_failure(&stderr, &exit))
    }
}

/// 从 git 进度行里取 `%` 前的数字（如 `Receiving objects:  37% (…)` → 37）
fn parse_percent(line: &str) -> Option<u8> {
    let idx = line.find('%')?;
    let digits: String = line[..idx]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse::<u8>().ok().filter(|&v| v <= 100)
}

/// 准备目标目录：不存在则创建；已存在且非空则返回错误串。
fn prepare_dir(dest: &Path) -> Option<String> {
    if dest.exists() {
        let nonempty = std::fs::read_dir(dest)
            .map(|mut it| it.next().is_some())
            .unwrap_or(true);
        if nonempty {
            return Some(format!(
                "destination already exists and is not empty: {}",
                dest.display()
            ));
        }
        None
    } else {
        std::fs::create_dir_all(dest)
            .err()
            .map(|e| format!("cannot create {}: {}", dest.display(), e))
    }
}

/// 首次克隆：准备目录 → `git clone` → 终态
fn run_clone(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    status: &Arc<Mutex<CloneStatus>>,
    log: &BuildLog,
    repo: &str,
    branch: &str,
    tag: &str,
) -> CloneState {
    let Some(dest) = source_code_dir() else {
        return failed(log, "cannot resolve program directory".to_string());
    };
    if let Some(msg) = prepare_dir(&dest) {
        return failed(log, msg);
    }

    let steps = [clone_args(repo, branch, tag, &dest)];
    run_steps(cancel, child_slot, status, log, steps, &dest)
}

/// 更新：校验既有源码目录 → 依次执行 `update_steps` → 终态
fn run_update(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    status: &Arc<Mutex<CloneStatus>>,
    log: &BuildLog,
    branch: &str,
    tag: &str,
) -> CloneState {
    let Some(dest) = source_code_dir() else {
        return failed(log, "cannot resolve program directory".to_string());
    };
    if !dest.join(".git").exists() {
        return failed(
            log,
            format!("not a git repository (clone first): {}", dest.display()),
        );
    }

    let steps = update_steps(&dest, branch, tag);
    run_steps(cancel, child_slot, status, log, steps, &dest)
}

/// 记一条错误日志并生成失败终态（避免每个失败点重复两行）
fn failed(log: &BuildLog, msg: String) -> CloneState {
    log.push(LogLevel::Error, msg.clone());
    CloneState::Failed(msg)
}

/// 依次执行若干 git 命令，任一失败即中止；全部成功则返回 `Done(dest)`
fn run_steps(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    status: &Arc<Mutex<CloneStatus>>,
    log: &BuildLog,
    steps: impl IntoIterator<Item = Vec<String>>,
    dest: &Path,
) -> CloneState {
    for args in steps {
        match run_git(cancel, child_slot, status, log, &args) {
            Ok((exit, _)) if exit.success() => {}
            Ok((exit, text)) => return failed(log, describe_failure(&text, &exit)),
            Err(e) => return failed(log, e),
        }
    }
    CloneState::Done(dest.to_path_buf())
}

/// 跑一条 git 命令并等待结束，返回 (退出状态, stderr 文本)
fn run_git(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    status: &Arc<Mutex<CloneStatus>>,
    log: &BuildLog,
    args: &[String],
) -> Result<(ExitStatus, String), String> {
    let mut cmd = Command::new("git");
    cmd.args(args);
    cmd.stdout(Stdio::null());
    cmd.stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start git: {}", e))?;

    log.push(LogLevel::Info, format!("$ git {}", args.join(" ")));

    // 独立线程抽干 stderr：逐段解析进度（顺带防止管道写满阻塞 git）并留存失败信息
    let stderr_reader = child.stderr.take().map(|pipe| {
        let status = Arc::clone(status);
        let log = log.clone();
        thread::spawn(move || read_progress(pipe, &status, &log))
    });

    *child_slot.lock().unwrap() = Some(child);

    let waited = wait_for_exit(cancel, child_slot);

    // 收尾：清空子进程槽
    if let Ok(mut slot) = child_slot.lock() {
        *slot = None;
    }
    let stderr_text = stderr_reader
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    waited.map(|exit| (exit, stderr_text))
}

/// 读取 git stderr：按 `\r` / `\n` 切段，逐段解析百分比并刷新进度；返回完整文本供失败诊断
fn read_progress(pipe: impl Read, status: &Arc<Mutex<CloneStatus>>, log: &BuildLog) -> String {
    let mut reader = BufReader::new(pipe);
    let mut buf = [0u8; 4096];
    let mut pending: Vec<u8> = Vec::new();
    let mut all: Vec<u8> = Vec::new();
    let mut max_percent: Option<u8> = None;

    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        pending.extend_from_slice(&buf[..n]);
        while let Some(idx) = pending.iter().position(|&b| b == b'\r' || b == b'\n') {
            let mut segment: Vec<u8> = pending.drain(..=idx).collect();
            segment.pop(); // 去掉分隔符
            record_segment(&segment, &mut all, &mut max_percent, status, log);
        }
    }
    record_segment(&pending, &mut all, &mut max_percent, status, log);

    String::from_utf8_lossy(&all).into_owned()
}

/// 记录一段 stderr：追加构建日志 + 累积文本 + 取更大百分比写入共享状态
fn record_segment(
    segment: &[u8],
    all: &mut Vec<u8>,
    max_percent: &mut Option<u8>,
    status: &Arc<Mutex<CloneStatus>>,
    log: &BuildLog,
) {
    if segment.is_empty() {
        return;
    }
    all.extend_from_slice(segment);
    all.push(b'\n');

    let text = String::from_utf8_lossy(segment);
    log.push(LogLevel::Info, text.to_string());
    if let Some(pct) = parse_percent(&text) {
        if max_percent.is_none_or(|m| pct > m) {
            *max_percent = Some(pct);
            if let Ok(mut st) = status.lock() {
                st.percent = Some(pct);
            }
        }
    }
}

/// 轮询等待子进程退出；取消时 kill 之
pub(crate) fn wait_for_exit(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
) -> Result<ExitStatus, String> {
    loop {
        if cancel.load(Ordering::SeqCst) {
            if let Ok(mut slot) = child_slot.lock() {
                if let Some(child) = slot.as_mut() {
                    kill_tree(child);
                }
            }
        }
        let waited = {
            let mut slot = child_slot
                .lock()
                .map_err(|_| "process state poisoned".to_string())?;
            slot.as_mut()
                .ok_or_else(|| "process lost".to_string())?
                .try_wait()
        };
        match waited {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(format!("process wait failed: {}", e)),
        }
    }
}

/// 结束子进程及其子孙进程（CMake → Ninja → 编译器链 / git 的辅助进程）。
/// Windows 上 `Child::kill` 只杀直接子进程，忍者与编译器会残留并继续占 CPU，
/// 故优先用 `taskkill /T /F` 整树终止；其他平台退回 kill。
pub(crate) fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = child.id().to_string();
        let _ = Command::new("taskkill")
            .args(["/PID", &pid, "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
}

/// 失败时取 stderr 最后一行非空文本，兜底用退出码
fn describe_failure(stderr: &str, status: &ExitStatus) -> String {
    last_nonempty_line(stderr).unwrap_or_else(|| format!("git exited with {}", status))
}

fn last_nonempty_line(s: &str) -> Option<String> {
    s.lines()
        .map(str::trim)
        .rev()
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// `BASALT_MODELS` 的全部内置架构 id（cmake-options.md §1.2，`all` 展开为这 11 项）
pub const BASALT_BUILTIN_MODELS: &[&str] = &[
    "qwen4exp",
    "deepseek41",
    "qwen35",
    "qwen35moe",
    "hy4flash",
    "inkling2",
    "ernie55",
    "gemma4",
    "glm5next",
    "mistral5",
    "museglimmer",
];

/// `BASALT_MODELS` 是否取字面量 `all`（大小写不敏感）
pub fn models_is_all(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("all")
}

/// 解析 `BASALT_MODELS` 中已选的已知架构 id（按内置顺序；`all` 或空返回空列表）
pub fn selected_models(value: &str) -> Vec<&'static str> {
    if models_is_all(value) {
        return Vec::new();
    }
    let chosen: Vec<String> = value
        .split([';', ','])
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect();
    BASALT_BUILTIN_MODELS
        .iter()
        .copied()
        .filter(|model| chosen.iter().any(|c| c == model))
        .collect()
}

/// 芯片组中某架构是否点亮（`all` 视为全选）
pub fn is_model_selected(value: &str, model: &str) -> bool {
    models_is_all(value) || selected_models(value).contains(&model)
}

/// 点击芯片切换架构选择：`all` 先展开为全部内置架构再增删；至少保留一项；全选归一为 `all`
pub fn toggle_model_selection(value: &mut String, model: &str) {
    if !BASALT_BUILTIN_MODELS.contains(&model) {
        return;
    }
    let mut current: Vec<&'static str> = if models_is_all(value) {
        BASALT_BUILTIN_MODELS.to_vec()
    } else {
        selected_models(value)
    };
    if let Some(pos) = current.iter().position(|m| *m == model) {
        if current.len() <= 1 {
            return;
        }
        current.remove(pos);
    } else {
        current = BASALT_BUILTIN_MODELS
            .iter()
            .copied()
            .filter(|m| *m == model || current.contains(m))
            .collect();
    }
    if current.len() == BASALT_BUILTIN_MODELS.len() {
        *value = "all".to_string();
    } else {
        *value = current.join(";");
    }
}

/// HIP 目标架构快捷选项（cmake-options.md 预设中出现的 AMD gfx 目标）
pub const BASALT_HIP_ARCH_OPTIONS: &[&str] = &[
    "gfx1030",
    "gfx1031",
    "gfx1032",
    "gfx1100",
    "gfx1101",
    "gfx1102",
    "gfx1103",
    "gfx1150",
    "gfx1151",
    "gfx1200",
    "gfx1201",
];

/// `BASALT_HIP_ARCHES` 中某目标架构是否已选（分号/逗号分隔，大小写不敏感）
pub fn is_hip_arch_selected(value: &str, arch: &str) -> bool {
    value
        .split([';', ','])
        .map(str::trim)
        .any(|part| part.eq_ignore_ascii_case(arch))
}

/// `BASALT_HIP_ARCHES` 是否已包含全部内置快捷目标
pub fn hip_arches_all_selected(value: &str) -> bool {
    BASALT_HIP_ARCH_OPTIONS
        .iter()
        .all(|arch| is_hip_arch_selected(value, arch))
}

/// 全部内置 HIP 目标架构的分号拼接值（点击「全部」时写入）
pub fn all_hip_arches_value() -> String {
    BASALT_HIP_ARCH_OPTIONS.join(";")
}

/// 点击芯片切换 HIP 目标架构：至少保留一项；已知目标按内置顺序排列，未知自定义目标保留在末尾
pub fn toggle_hip_arch_selection(value: &mut String, arch: &str) {
    if !BASALT_HIP_ARCH_OPTIONS.contains(&arch) {
        return;
    }
    let mut current: Vec<String> = Vec::new();
    for token in value.split([';', ',']).map(str::trim).filter(|t| !t.is_empty()) {
        if !current.iter().any(|c| c.eq_ignore_ascii_case(token)) {
            current.push(token.to_string());
        }
    }
    if let Some(pos) = current.iter().position(|t| t.eq_ignore_ascii_case(arch)) {
        if current.len() <= 1 {
            return;
        }
        current.remove(pos);
    } else {
        current.push(arch.to_string());
    }
    let mut ordered: Vec<String> = Vec::new();
    for &known in BASALT_HIP_ARCH_OPTIONS {
        if current.iter().any(|t| t.eq_ignore_ascii_case(known)) {
            ordered.push(known.to_string());
        }
    }
    for token in current {
        if !BASALT_HIP_ARCH_OPTIONS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&token))
        {
            ordered.push(token);
        }
    }
    *value = ordered.join(";");
}

/// HIP 后端可用的构建开关：(`-D` 后面的参数, 说明 i18n 键)。上游默认 OFF，勾选即拼 `-D<NAME>=ON`。
/// 上游的 `PEER_ADA` / `PEER_AMPERE` / `BASALT_NVTX` 仅对 CUDA 后端生效，HIP 下不提供（见 cmake-options.md §1.3）
pub const CMAKE_OPTIONS: &[(&str, Key)] = &[
    ("BUILD_TESTING", Key::BuildOptBuildTesting),
    ("BASALT_BUILD_BENCH", Key::BuildOptBasaltBuildBench),
    ("WERROR", Key::BuildOptWerror),
];

/// 指定开关是否已勾选
pub fn is_option_selected(selected: &[String], option: &str) -> bool {
    selected.iter().any(|e| e == option)
}

/// 勾选 / 取消勾选一个开关（重复勾选不会重复入列）
pub fn set_option_selected(selected: &mut Vec<String>, option: &str, on: bool) {
    if on {
        if !is_option_selected(selected, option) {
            selected.push(option.to_string());
        }
    } else {
        selected.retain(|e| e != option);
    }
}

/// 开关清单里的 spec 去掉 `=值` 后缀后的选项名，用于界面显示
pub fn option_label(spec: &str) -> &str {
    spec.split_once('=').map_or(spec, |(name, _)| name)
}

/// 单个 spec 对应的 CMake 参数：布尔项补 `=ON`，含 `=` 的原样
fn cmake_arg(spec: &str) -> String {
    if spec.contains('=') {
        format!("-D{}", spec)
    } else {
        format!("-D{}=ON", spec)
    }
}

/// 把勾选的开关按清单顺序拼成 CMake 参数（清单外名字忽略，兼容旧配置里残留的开关名）
pub fn selected_cmake_args(selected: &[String]) -> Vec<String> {
    CMAKE_OPTIONS
        .iter()
        .map(|(spec, _)| *spec)
        .filter(|spec| is_option_selected(selected, spec))
        .map(cmake_arg)
        .collect()
}

/// 源码树根目录：编译输出（`bin/`）、打包脚本与 `dist/` 都相对此目录
pub fn build_root(settings: &AppSettings) -> PathBuf {
    let configured = settings.build_work_dir.trim();
    if !configured.is_empty() {
        return PathBuf::from(configured);
    }
    source_code_dir().unwrap_or_else(|| PathBuf::from(SOURCE_DIR_NAME))
}

fn resolve_source_dir(settings: &AppSettings) -> String {
    build_root(settings).display().to_string()
}

/// 源码目录是否已就绪（存在且非空）：与 [`cmake_command_preview`] 的 `-S` 同源解析，
/// 保证按钮可用性判定与真正参与编译的目录一致。
pub fn source_dir_ready(settings: &AppSettings) -> bool {
    std::fs::read_dir(resolve_source_dir(settings))
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false)
}

fn quote_if_needed(value: &str) -> String {
    if value.contains(' ') {
        format!("\"{}\"", value)
    } else {
        value.to_string()
    }
}

/// 「开始编译」实际执行的两条命令：`[配置, 构建]`。参数保持未加引号的原始值，直接交给
/// [`Command::args`]；预览文本由 [`cmake_command_preview`] 按需加引号渲染，两者同源，
/// 避免预览与真正执行的参数漂移。
///
/// 配置命令按 `cmake-options.md` §0 的顺序拼接：
/// `cmake -S <src> -B <build> -G Ninja -DCMAKE_BUILD_TYPE=Release`
/// `-DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++`（启用 clang 时）
/// `-DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100`，
/// 再追加勾选的构建开关与用户自定义参数。启动器固定使用 HIP 后端（Caldera 面向 AMD Radeon）。
pub fn cmake_commands(settings: &AppSettings) -> [Vec<String>; 2] {
    let source = resolve_source_dir(settings);
    let build_dir = {
        let configured = settings.build_output_dir.trim();
        if configured.is_empty() {
            Path::new(&source).join("build").display().to_string()
        } else {
            configured.to_string()
        }
    };

    let mut configure = vec![
        "cmake".to_string(),
        "-S".to_string(),
        source,
        "-B".to_string(),
        build_dir.clone(),
    ];
    let generator = {
        let configured = settings.build_generator.trim();
        if configured.is_empty() {
            default_build_generator()
        } else {
            configured.to_string()
        }
    };
    configure.push("-G".to_string());
    configure.push(generator);
    let build_type = settings.build_type.trim();
    if !build_type.is_empty() {
        configure.push(format!("-DCMAKE_BUILD_TYPE={}", build_type));
    }
    // HIP 构建下 C/C++ 必须与 HIP Clang 一致，避免 CMake 4.3 拒绝 MSVC + Clang 混编
    if settings.build_use_clang {
        configure.push("-DCMAKE_C_COMPILER=clang".to_string());
        configure.push("-DCMAKE_CXX_COMPILER=clang++".to_string());
    }
    configure.push("-DBASALT_BACKEND=HIP".to_string());
    // BASALT_MODELS 为必填项，始终透传（留空时由 CMake 报必填错误）
    configure.push(format!(
        "-DBASALT_MODELS={}",
        settings.build_basalt_models.trim()
    ));
    let arches = settings.build_basalt_hip_arches.trim();
    if !arches.is_empty() {
        configure.push(format!("-DBASALT_HIP_ARCHES={}", arches));
    }
    configure.extend(selected_cmake_args(&settings.build_cmake_options));
    configure.extend(
        settings
            .build_cmake_args
            .split_whitespace()
            .map(str::to_string),
    );

    let mut build = vec!["cmake".to_string(), "--build".to_string(), build_dir];
    if !build_type.is_empty() {
        build.push("--config".to_string());
        build.push(build_type.to_string());
    }
    let targets: Vec<&str> = settings.build_targets.split_whitespace().collect();
    if !targets.is_empty() {
        build.push("--target".to_string());
        build.extend(targets.into_iter().map(str::to_string));
    }
    if settings.build_jobs > 0 {
        build.push("-j".to_string());
        build.push(settings.build_jobs.to_string());
    }

    [configure, build]
}

/// 「开始编译」的命令预览：路径含空格时加引号，便于直接粘到终端；
/// 内容与 [`cmake_commands`] 同源，首行为配置步骤，次行为构建步骤。
pub fn cmake_command_preview(settings: &AppSettings) -> String {
    cmake_commands(settings)
        .iter()
        .map(|args| {
            args.iter()
                .map(|arg| quote_if_needed(arg))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 编译阶段：配置（`cmake -S/-B` 生成构建系统）→ 编译（`cmake --build`）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildPhase {
    Configure,
    Compile,
}

/// 编译状态
#[derive(Clone, Debug, PartialEq, Default)]
pub enum BuildState {
    /// 空闲（初始 / 被取消）
    #[default]
    Idle,
    /// 进行中
    Running,
    /// 配置与编译均成功
    Done,
    /// 失败：英文错误串（UI 层拼 i18n 前缀）
    Failed(String),
}

/// 编译状态快照（UI 每帧轮询）
#[derive(Clone, Debug, Default)]
pub struct BuildStatus {
    pub state: BuildState,
    /// 进行中的阶段；非进行中为 None
    pub phase: Option<BuildPhase>,
    /// 本次编译日志文件路径（`<caldera-source-code>/build-logs/build-*.log`；创建失败时为 None）
    pub log_path: Option<PathBuf>,
}

/// 后台编译控制句柄（Handle 模式，对齐 [`CloneHandle`]）
pub struct BuildHandle {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<BuildStatus>>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Arc<Mutex<Option<JoinHandle<()>>>>,
    log: BuildLog,
}

impl Default for BuildHandle {
    fn default() -> Self {
        Self::new(BuildLog::default())
    }
}

impl BuildHandle {
    pub fn new(log: BuildLog) -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(BuildStatus::default())),
            child: Arc::new(Mutex::new(None)),
            worker: Arc::new(Mutex::new(None)),
            log,
        }
    }

    /// 启动后台编译；进行中时忽略（防重复点击）。
    /// 设置在此刻快照，构建过程中改界面不影响本次命令。
    pub fn start(&self, settings: &AppSettings) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);

        // 每次编译开启新的日志会话：清空内存缓冲并新建 <caldera-source-code>/build-logs/build-*.log
        self.log.clear();
        let log_path = match build_log_file_path() {
            Some(path) => match self.log.start_file(&path) {
                Ok(()) => Some(path),
                Err(err) => {
                    self.log
                        .push(LogLevel::Warn, format!("cannot create build log file: {err}"));
                    None
                }
            },
            None => {
                self.log
                    .push(LogLevel::Warn, "cannot resolve build log directory");
                None
            }
        };
        self.log.push(
            LogLevel::Info,
            format!(
                "===== build started {} =====",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
            ),
        );
        {
            let mut st = self.status.lock().unwrap();
            st.state = BuildState::Running;
            st.phase = Some(BuildPhase::Configure);
            st.log_path = log_path;
        }

        let cancel = Arc::clone(&self.cancel);
        let status = Arc::clone(&self.status);
        let child = Arc::clone(&self.child);
        let log = self.log.clone();
        let settings = settings.clone();
        let handle = thread::spawn(move || {
            let state = run_build(&cancel, &child, &status, &log, &settings);
            log.finish_file();
            let mut st = status.lock().unwrap();
            // 被取消则回到 Idle，而非展示半份结果
            st.state = if cancel.load(Ordering::SeqCst) {
                BuildState::Idle
            } else {
                state
            };
            st.phase = None;
        });
        *self.worker.lock().unwrap() = Some(handle);
    }

    /// 返回当前状态快照
    pub fn snapshot(&self) -> BuildStatus {
        self.status.lock().unwrap().clone()
    }

    /// 构建日志缓冲（与 [`CloneHandle`] 共享同一缓冲）
    pub fn log(&self) -> &BuildLog {
        &self.log
    }

    /// 是否正在编译（UI 禁用按钮用）
    pub fn is_busy(&self) -> bool {
        matches!(self.snapshot().state, BuildState::Running)
    }

    /// Drop / 关窗调用：置取消标志并结束整棵编译进程树
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.child.lock() {
            if let Some(child) = slot.as_mut() {
                kill_tree(child);
            }
        }
    }
}

impl Drop for BuildHandle {
    fn drop(&mut self) {
        self.request_cancel();
    }
}

/// 编译日志文件路径：`<程序目录>/caldera-source-code/build-logs/build-YYYYMMDD-HHMMSS.log`
fn build_log_file_path() -> Option<PathBuf> {
    let dir = source_code_dir()?.join("build-logs");
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    Some(dir.join(format!("build-{stamp}.log")))
}

/// 把 UTF-16LE 解码为字符串（`cmd /u` 输出）
#[cfg(windows)]
fn decode_utf16le(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    let text = String::from_utf16_lossy(&units);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
}

/// 解析 `set` 输出的 `KEY=VALUE` 行（跳过 `=C:` 等伪变量与空键）
#[cfg(windows)]
fn parse_env_lines(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            if key.is_empty() || key.starts_with('=') {
                return None;
            }
            Some((key.to_string(), value.to_string()))
        })
        .collect()
}

/// 加载 Visual Studio 开发者环境（INCLUDE / LIB / PATH / Windows SDK 等），供 cmake 子进程注入。
///
/// - 当前进程已有 `INCLUDE` + `LIB`：直接沿用（无需修改子进程环境）；
/// - 否则定位本机最新 VS（`vswhere` + `VC.Tools.x86.x64`），执行 `vcvars64.bat` 并捕获 `set` 输出。
#[cfg(windows)]
fn load_vs_dev_env() -> Result<Vec<(String, String)>, String> {
    let non_empty = |name: &str| {
        std::env::var(name)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    };
    if non_empty("INCLUDE") && non_empty("LIB") {
        return Ok(Vec::new());
    }

    let vs = crate::env_check::locate_vs_install().ok_or_else(|| {
        "Visual Studio (MSVC x64 toolchain) not found: install VS with C++ tools or launch from a Developer Command Prompt".to_string()
    })?;
    if !vs.vcvars64.is_file() {
        return Err(format!(
            "vcvars64.bat not found: {}",
            vs.vcvars64.display()
        ));
    }

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!("\"\"{}\" >nul && set\"", vs.vcvars64.display());
    let output = Command::new("cmd")
        .args(["/u", "/s", "/c"])
        .raw_arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("cannot run vcvars64.bat: {e}"))?;
    if !output.status.success() {
        let detail = decode_utf16le(&output.stderr);
        let detail = detail.trim();
        let detail = if detail.is_empty() {
            String::new()
        } else {
            format!(": {detail}")
        };
        return Err(format!("vcvars64.bat failed ({}){detail}", output.status));
    }
    let text = decode_utf16le(&output.stdout);
    let env = parse_env_lines(&text);
    if env.is_empty() {
        return Err("vcvars64.bat produced no environment variables".to_string());
    }
    Ok(env)
}

/// 依次执行「配置」「编译」两条命令；任一失败即中止
fn run_build(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    status: &Arc<Mutex<BuildStatus>>,
    log: &BuildLog,
    settings: &AppSettings,
) -> BuildState {
    // Windows：编译前加载 VS 开发者环境（vcvars64），确保 rc.exe / crt/h 头与 lib 可用
    #[cfg(windows)]
    let vs_env = match load_vs_dev_env() {
        Ok(env) => {
            if !env.is_empty() {
                log.push(
                    LogLevel::Info,
                    "loaded Visual Studio developer environment (vcvars64.bat)",
                );
            }
            env
        }
        Err(msg) => {
            log.push(LogLevel::Error, msg.clone());
            return BuildState::Failed(msg);
        }
    };
    #[cfg(not(windows))]
    let vs_env: Vec<(String, String)> = Vec::new();

    let phases = [BuildPhase::Configure, BuildPhase::Compile];
    for (args, phase) in cmake_commands(settings).iter().zip(phases) {
        if let Ok(mut st) = status.lock() {
            st.phase = Some(phase);
        }
        let stage = match phase {
            BuildPhase::Configure => "configure",
            BuildPhase::Compile => "build",
        };
        log.push(LogLevel::Info, format!("===== {stage} ====="));
        if let Err(msg) = run_step(cancel, child_slot, log, args, &vs_env) {
            if cancel.load(Ordering::SeqCst) {
                return BuildState::Idle;
            }
            log.push(LogLevel::Error, msg.clone());
            return BuildState::Failed(msg);
        }
        if cancel.load(Ordering::SeqCst) {
            return BuildState::Idle;
        }
    }
    BuildState::Done
}

/// 跑一条命令：stdout / stderr 逐行进构建日志，非零退出返回错误串
fn run_step(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    log: &BuildLog,
    args: &[String],
    env: &[(String, String)],
) -> Result<(), String> {
    let Some((program, program_args)) = args.split_first() else {
        return Err("empty build command".to_string());
    };
    log.push(LogLevel::Info, format!("$ {}", args.join(" ")));

    let mut cmd = Command::new(program);
    cmd.args(program_args);
    if !env.is_empty() {
        cmd.envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    }
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start {}: {}", program, e))?;

    // 两路输出各起一个线程抽干：ninja 的编译进度在 stdout，CMake 警告/错误在 stderr
    let mut readers = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        let log = log.clone();
        readers.push(thread::spawn(move || stream_lines(pipe, &log)));
    }
    if let Some(pipe) = child.stderr.take() {
        let log = log.clone();
        readers.push(thread::spawn(move || stream_lines(pipe, &log)));
    }

    *child_slot.lock().unwrap() = Some(child);
    let waited = wait_for_exit(cancel, child_slot);
    if let Ok(mut slot) = child_slot.lock() {
        *slot = None;
    }
    for reader in readers {
        let _ = reader.join();
    }

    let exit = waited?;
    if exit.success() {
        Ok(())
    } else {
        Err(format!("{} failed ({})", program, exit))
    }
}

/// 逐行读取子进程输出写入构建日志（读取线程同时负责排空管道，避免写满阻塞）
fn stream_lines(pipe: impl Read, log: &BuildLog) {
    let mut reader = BufReader::new(pipe);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let text = String::from_utf8_lossy(&buf);
                let line = text.trim_end_matches(['\r', '\n']);
                if !line.is_empty() {
                    log.push(LogLevel::Info, line.to_string());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_log_file_lives_in_caldera_source_build_logs_dir() {
        let log_path = build_log_file_path().expect("应能生成日志路径");
        let parent = log_path.parent().expect("日志路径应有父目录");
        assert_eq!(parent.file_name().unwrap(), "build-logs");
        assert_eq!(parent.parent().unwrap().file_name().unwrap(), SOURCE_DIR_NAME);
        let name = log_path.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("build-") && name.ends_with(".log"), "{name}");
    }

    #[test]
    fn build_log_writes_and_reloads_file() {
        let dir = std::env::temp_dir().join(format!(
            "caldera_build_log_file_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("logs").join("build-test.log");

        let log = BuildLog::default();
        log.push(LogLevel::Info, "before file activation");
        log.clear();
        log.push(LogLevel::Info, "=== start ===");
        log.start_file(&path).expect("创建日志文件应成功");
        log.push(LogLevel::Warn, "warn line");
        log.push(LogLevel::Error, "err line");
        log.finish_file();

        let content = std::fs::read_to_string(&path).unwrap();
        assert_eq!(content, "=== start ===\n[WARN] warn line\n[ERR] err line\n");
        assert_eq!(log.file_path().as_deref(), Some(path.as_path()));

        let reloaded = BuildLog::default();
        assert!(reloaded.load_file(&path));
        let snap = reloaded.snapshot();
        assert_eq!(snap.len(), 3);
        assert_eq!(snap[0].text, "=== start ===");
        assert_eq!(snap[1].level, LogLevel::Warn);
        assert_eq!(snap[2].text, "err line");
        assert_eq!(reloaded.file_path().as_deref(), Some(path.as_path()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn parse_env_lines_skips_pseudo_vars() {
        let text = "INCLUDE=C:\\a;D:\\b\r\nLIB=C:\\lib\r\n=ExitCode=0\r\nEMPTY=\r\n";
        let env = parse_env_lines(text);
        assert_eq!(
            env,
            vec![
                ("INCLUDE".to_string(), "C:\\a;D:\\b".to_string()),
                ("LIB".to_string(), "C:\\lib".to_string()),
                ("EMPTY".to_string(), String::new()),
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn decode_utf16le_handles_bom_and_text() {
        let mut bytes = Vec::new();
        for unit in "\u{feff}A=1\r\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_utf16le(&bytes), "A=1\r\n");
    }

    #[cfg(windows)]
    #[test]
    fn load_vs_dev_env_yields_include_and_lib_or_inherits() {
        if crate::env_check::locate_vs_install().is_none() {
            return;
        }
        let env = load_vs_dev_env().expect("vcvars64.bat 应能加载开发者环境");
        let has = |key: &str| {
            env.iter()
                .any(|(k, v)| k.eq_ignore_ascii_case(key) && !v.trim().is_empty())
        };
        if env.is_empty() {
            // 当前进程已带 INCLUDE/LIB，直接沿用继承环境
            let non_empty = |name: &str| {
                std::env::var(name)
                    .map(|v| !v.trim().is_empty())
                    .unwrap_or(false)
            };
            assert!(non_empty("INCLUDE") && non_empty("LIB"));
        } else {
            assert!(has("INCLUDE"), "vcvars 环境缺少 INCLUDE");
            assert!(has("LIB"), "vcvars 环境缺少 LIB");
            assert!(has("PATH"), "vcvars 环境缺少 PATH");
        }
    }

    #[test]
    fn build_log_keeps_order_and_caps_at_max_lines() {
        let log = BuildLog::default();
        log.push(LogLevel::Info, "$ git clone --progress repo dest");
        log.push(LogLevel::Warn, "warning: something");

        let lines = log.snapshot();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "$ git clone --progress repo dest");
        assert_eq!(lines[1].level, LogLevel::Warn);

        for i in 0..MAX_LOG_LINES {
            log.push(LogLevel::Info, format!("line {i}"));
        }
        let lines = log.snapshot();
        assert_eq!(lines.len(), MAX_LOG_LINES);
        assert_eq!(lines[0].text, "line 0");

        log.clear();
        assert!(log.snapshot().is_empty());
    }

    #[test]
    fn selected_cmake_args_follows_catalog_order_and_skips_unknown() {
        let selected = vec![
            "BASALT_NVTX=OFF".to_string(),
            "GGML_RPC".to_string(),
            "WERROR".to_string(),
            "BUILD_TESTING".to_string(),
            "PEER_ADA".to_string(),
            "BASALT_BUILD_BENCH".to_string(),
            "PEER_AMPERE".to_string(),
        ];
        assert_eq!(
            selected_cmake_args(&selected),
            [
                "-DBUILD_TESTING=ON",
                "-DBASALT_BUILD_BENCH=ON",
                "-DWERROR=ON",
            ]
        );
        assert!(selected_cmake_args(&[]).is_empty());
    }

    #[test]
    fn set_option_selected_avoids_duplicates() {
        let mut selected = Vec::new();
        set_option_selected(&mut selected, "BUILD_TESTING", true);
        set_option_selected(&mut selected, "BUILD_TESTING", true);
        assert_eq!(selected, ["BUILD_TESTING"]);
        assert!(is_option_selected(&selected, "BUILD_TESTING"));

        set_option_selected(&mut selected, "BUILD_TESTING", false);
        assert!(selected.is_empty());
        assert!(!is_option_selected(&selected, "BUILD_TESTING"));
    }

    #[test]
    fn cmake_option_names_are_unique_and_catalog_populated() {
        assert!(!CMAKE_OPTIONS.is_empty());
        assert_eq!(BASALT_BUILTIN_MODELS.len(), 11);

        let mut names: Vec<&str> = CMAKE_OPTIONS.iter().map(|(spec, _)| *spec).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total);
    }

    #[test]
    fn clone_args_uses_branch_when_no_tag() {
        let args = clone_args("https://x/y.git", "master", "", Path::new("C:/d"));
        assert_eq!(
            args,
            [
                "clone",
                "--progress",
                "--branch",
                "master",
                "https://x/y.git",
                "C:/d"
            ]
        );
    }

    #[test]
    fn clone_args_prefers_tag_over_branch() {
        let args = clone_args("https://x/y.git", "master", "b4000", Path::new("C:/d"));
        assert_eq!(
            args,
            [
                "clone",
                "--progress",
                "--branch",
                "b4000",
                "https://x/y.git",
                "C:/d"
            ]
        );
    }

    #[test]
    fn clone_args_trims_and_omits_blank_ref() {
        let args = clone_args("  https://x/y.git  ", "", "   ", Path::new("C:/d"));
        assert_eq!(args, ["clone", "--progress", "https://x/y.git", "C:/d"]);
    }

    #[test]
    fn update_steps_fetch_tags_then_checkout_tag() {
        let steps = update_steps(Path::new("C:/d"), "master", "b4000");
        assert_eq!(
            steps,
            [
                vec!["-C", "C:/d", "fetch", "--tags", "--force"],
                vec!["-C", "C:/d", "checkout", "b4000"],
            ]
        );
    }

    #[test]
    fn update_steps_checkout_branch_then_ff_pull_when_no_tag() {
        let steps = update_steps(Path::new("C:/d"), " dev ", "  ");
        assert_eq!(
            steps,
            [
                vec!["-C", "C:/d", "checkout", "dev"],
                vec!["-C", "C:/d", "pull", "--ff-only"],
            ]
        );
    }

    #[test]
    fn update_steps_only_pull_when_both_blank() {
        let steps = update_steps(Path::new("C:/d"), "", "");
        assert_eq!(steps, [vec!["-C", "C:/d", "pull", "--ff-only"]]);
    }

    #[test]
    fn parse_version_fields_splits_hash_date_subject() {
        assert_eq!(
            parse_version_fields("a1b2c3d\x1f2026-01-01\x1ffix: subject\n"),
            Some((
                "a1b2c3d".to_string(),
                "2026-01-01".to_string(),
                "fix: subject".to_string()
            ))
        );
        assert_eq!(parse_version_fields("\x1f2026-01-01\x1fsubject"), None);
        assert_eq!(parse_version_fields(""), None);
    }

    #[test]
    fn parse_commit_line_splits_hash_and_subject() {
        assert_eq!(
            parse_commit_line("a1b2c3d\x1fgit: fix thing\n"),
            ("a1b2c3d".to_string(), "git: fix thing".to_string())
        );
        assert_eq!(parse_commit_line(""), (String::new(), String::new()));
    }

    #[test]
    fn clone_status_defaults_version_and_update_check_to_empty() {
        let status = CloneStatus::default();
        assert!(status.version.is_none());
        assert_eq!(status.update_check, UpdateCheckState::Idle);
    }

    #[test]
    fn read_git_version_returns_none_outside_git_repo() {
        let dir = std::env::temp_dir().join(format!(
            "caldera_read_git_version_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_git_version(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_git_version_and_check_update_work_on_temp_repos() {
        let base = std::env::temp_dir().join(format!(
            "caldera_git_ops_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let git = |dir: &Path, args: &[&str]| -> bool {
            Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };

        let seed = base.join("seed");
        let remote = base.join("remote.git");
        let clone = base.join("clone");
        std::fs::create_dir_all(&seed).unwrap();
        // 无 git 时直接跳过
        if !git(&seed, &["init", "-q"]) {
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        let _ = git(&seed, &["checkout", "-q", "-b", "main"]);
        let _ = git(&seed, &["config", "user.email", "test@example.com"]);
        let _ = git(&seed, &["config", "user.name", "Test"]);
        std::fs::write(seed.join("a.txt"), "one").unwrap();
        assert!(git(&seed, &["add", "a.txt"]));
        assert!(git(
            &seed,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "first commit"
            ]
        ));
        let remote_str = remote.to_string_lossy().into_owned();
        assert!(git(&base, &["init", "--bare", "-q", &remote_str]));
        assert!(git(&remote, &["symbolic-ref", "HEAD", "refs/heads/main"]));
        assert!(git(&seed, &["remote", "add", "origin", &remote_str]));
        assert!(git(&seed, &["push", "-q", "-u", "origin", "main"]));
        let clone_str = clone.to_string_lossy().into_owned();
        let cloned = Command::new("git")
            .args(["clone", "-q", &remote_str, &clone_str])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(cloned, "clone 临时仓库应成功");

        let version = read_git_version(&clone).expect("应能读取 clone 版本");
        assert_eq!(version.branch.as_deref(), Some("main"));
        assert_eq!(version.subject, "first commit");
        assert!(!version.short_hash.is_empty());
        assert_eq!(version.date.len(), 10);
        assert!(version.tag.is_none());

        let cancel = AtomicBool::new(false);
        let slot: Mutex<Option<Child>> = Mutex::new(None);
        let log = BuildLog::default();
        assert_eq!(
            check_update_in(&clone, &cancel, &slot, &log, "main", ""),
            UpdateCheckState::UpToDate
        );

        // 上游新增一个提交后应报告落后 1 个提交
        std::fs::write(seed.join("b.txt"), "two").unwrap();
        assert!(git(&seed, &["add", "b.txt"]));
        assert!(git(
            &seed,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "second commit"
            ]
        ));
        assert!(git(&seed, &["push", "-q", "origin", "main"]));

        match check_update_in(&clone, &cancel, &slot, &log, "main", "") {
            UpdateCheckState::Available {
                behind,
                latest_hash,
                latest_subject,
            } => {
                assert_eq!(behind, 1);
                assert!(!latest_hash.is_empty());
                assert_eq!(latest_subject, "second commit");
            }
            other => panic!("应发现 1 个上游新提交，实际: {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn parse_percent_reads_git_progress_lines() {
        assert_eq!(
            parse_percent("Receiving objects:  37% (370/1000), 1.2 MiB | 1.5 MiB/s"),
            Some(37)
        );
        assert_eq!(
            parse_percent("Resolving deltas: 100% (200/200), done."),
            Some(100)
        );
        assert_eq!(
            parse_percent("remote: Counting objects:   5% (5/100)"),
            Some(5)
        );
        assert_eq!(parse_percent("Cloning into 'caldera-source-code'..."), None);
        assert_eq!(parse_percent(""), None);
    }

    #[test]
    fn source_code_dir_is_named_caldera_source_code() {
        let dir = source_code_dir().expect("exe 路径应可解析");
        assert_eq!(dir.file_name().unwrap().to_string_lossy(), SOURCE_DIR_NAME);
    }

    #[test]
    fn handle_starts_idle_and_not_busy() {
        let handle = CloneHandle::default();
        assert!(!handle.is_busy());
        assert_eq!(handle.snapshot().state, CloneState::Idle);
        assert_eq!(handle.snapshot().percent, None);
        assert_eq!(handle.snapshot().op, None);
    }

    #[test]
    fn build_handle_starts_idle_and_shares_clone_log() {
        let log = BuildLog::default();
        let clone = CloneHandle::new(log.clone());
        let build = BuildHandle::new(log);

        assert!(!build.is_busy());
        assert_eq!(build.snapshot().state, BuildState::Idle);
        assert_eq!(build.snapshot().phase, None);

        clone.log().push(LogLevel::Info, "shared line");
        let lines = build.log().snapshot();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "shared line");
    }

    #[test]
    fn option_label_strips_value_suffix() {
        assert_eq!(option_label("BUILD_TESTING=ON"), "BUILD_TESTING");
        assert_eq!(option_label("WERROR"), "WERROR");
    }

    #[test]
    fn cmake_preview_matches_documented_hip_command() {
        let settings = AppSettings {
            build_work_dir: ".".to_string(),
            build_output_dir: "build".to_string(),
            ..AppSettings::default()
        };
        let preview = cmake_command_preview(&settings);
        let mut lines = preview.lines();

        assert_eq!(
            lines.next().expect("缺少配置行"),
            "cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release \
             -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ \
             -DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100"
        );
        assert_eq!(lines.next().expect("缺少构建行"), "cmake --build build --config Release");
        assert_eq!(lines.count(), 0, "只应有配置与构建两行");
    }

    #[test]
    fn cmake_commands_hip_excludes_old_options_and_ignores_legacy_selection() {
        let settings = AppSettings {
            build_cmake_options: vec![
                "GGML_RPC".to_string(),
                "GGML_CUDA".to_string(),
                "WERROR".to_string(),
            ],
            ..AppSettings::default()
        };
        let [configure, _] = cmake_commands(&settings);
        let joined = configure.join(" ");

        assert!(joined.contains("-DWERROR=ON"));
        assert!(!joined.contains("GGML_"));
        assert!(!joined.contains("LLAMA_"));
        assert!(!joined.contains("CMAKE_CUDA_ARCHITECTURES"));
    }

    #[test]
    fn model_selection_helpers_parse_all_lists_and_missing() {
        assert!(models_is_all(" all "));
        assert!(!models_is_all("qwen4exp"));
        assert!(selected_models("all").is_empty());
        assert_eq!(
            selected_models("gemma4; qwen4exp,gemma4;unknown"),
            vec!["qwen4exp", "gemma4"]
        );
        assert!(is_model_selected("all", "qwen4exp"));
        assert!(!is_model_selected("", "qwen4exp"));
        assert!(is_model_selected("qwen4exp;gemma4", "gemma4"));
        assert!(!is_model_selected("qwen4exp;gemma4", "qwen35"));
    }

    #[test]
    fn toggle_model_selection_expands_all_and_keeps_builtin_order() {
        let mut value = "all".to_string();
        // 从 all 取消一项 → 展开为其余 10 项（保持内置顺序）
        toggle_model_selection(&mut value, "qwen4exp");
        assert_eq!(
            value,
            "deepseek41;qwen35;qwen35moe;hy4flash;inkling2;ernie55;gemma4;glm5next;mistral5;museglimmer"
        );
        // 加回后全选归一为 all
        toggle_model_selection(&mut value, "qwen4exp");
        assert_eq!(value, "all");

        // 最后一项不可取消
        let mut single = "gemma4".to_string();
        toggle_model_selection(&mut single, "gemma4");
        assert_eq!(single, "gemma4");

        // 新增项按内置顺序插入
        let mut few = "glm5next;qwen4exp".to_string();
        toggle_model_selection(&mut few, "gemma4");
        assert_eq!(few, "qwen4exp;gemma4;glm5next");
        toggle_model_selection(&mut few, "gemma4");
        assert_eq!(few, "qwen4exp;glm5next");
    }

    #[test]
    fn hip_arch_helpers_parse_and_select_all() {
        assert!(is_hip_arch_selected("gfx1100;gfx1201", "gfx1201"));
        assert!(is_hip_arch_selected(" gfx1100 , GFX1201 ", "gfx1201"));
        assert!(!is_hip_arch_selected("gfx1100", "gfx1201"));
        assert!(!hip_arches_all_selected("gfx1100"));
        assert!(hip_arches_all_selected(&all_hip_arches_value()));
        assert_eq!(
            all_hip_arches_value(),
            "gfx1030;gfx1031;gfx1032;gfx1100;gfx1101;gfx1102;gfx1103;gfx1150;gfx1151;gfx1200;gfx1201"
        );
    }

    #[test]
    fn toggle_hip_arch_selection_keeps_one_orders_and_preserves_custom() {
        let mut single = "gfx1100".to_string();
        // 最后一项不可取消
        toggle_hip_arch_selection(&mut single, "gfx1100");
        assert_eq!(single, "gfx1100");

        // 新增项按内置顺序插入
        toggle_hip_arch_selection(&mut single, "gfx1201");
        assert_eq!(single, "gfx1100;gfx1201");
        toggle_hip_arch_selection(&mut single, "gfx1030");
        assert_eq!(single, "gfx1030;gfx1100;gfx1201");
        toggle_hip_arch_selection(&mut single, "gfx1100");
        assert_eq!(single, "gfx1030;gfx1201");

        // 未知自定义目标保留在末尾
        let mut custom = "gfx1100;gfx942".to_string();
        toggle_hip_arch_selection(&mut custom, "gfx1101");
        assert_eq!(custom, "gfx1100;gfx1101;gfx942");
        toggle_hip_arch_selection(&mut custom, "gfx1100");
        assert_eq!(custom, "gfx1101;gfx942");
    }

    #[test]
    fn cmake_commands_always_emit_hip_and_filter_cuda_only_switches() {
        let settings = AppSettings {
            build_cmake_options: vec![
                "PEER_ADA".to_string(),
                "PEER_AMPERE".to_string(),
                "BASALT_NVTX=OFF".to_string(),
                "WERROR".to_string(),
            ],
            ..AppSettings::default()
        };
        let [configure, _] = cmake_commands(&settings);
        let joined = configure.join(" ");

        assert!(joined.contains("-DBASALT_BACKEND=HIP"));
        assert!(joined.contains("-DBASALT_HIP_ARCHES=gfx1100"));
        assert!(joined.contains("-DWERROR=ON"));
        assert!(!joined.contains("CUDA"));
        assert!(!joined.contains("PEER_"));
        assert!(!joined.contains("NVTX"));
    }

    #[test]
    fn cmake_preview_quotes_spaced_values_and_appends_extra_args() {
        let settings = AppSettings {
            build_work_dir: "C:/my source/caldera".to_string(),
            build_generator: "Visual Studio 17 2022".to_string(),
            build_cmake_args: "-DBUILD_TESTING=ON -DFOO=1".to_string(),
            build_targets: "basalt basalt-bench basalt-device".to_string(),
            build_jobs: 8,
            ..AppSettings::default()
        };

        let preview = cmake_command_preview(&settings);
        let build_dir = Path::new("C:/my source/caldera").join("build");

        assert!(preview.contains("-S \"C:/my source/caldera\""));
        assert!(preview.contains(&format!("-B \"{}\"", build_dir.display())));
        assert!(preview.contains("-G \"Visual Studio 17 2022\""));
        assert!(preview.contains("-DBUILD_TESTING=ON -DFOO=1"));
        assert!(preview.contains("--target basalt basalt-bench basalt-device"));
        assert!(preview.ends_with("-j 8"));
    }

    #[test]
    fn cmake_preview_prefers_configured_output_dir() {
        let settings = AppSettings {
            build_output_dir: "D:/builds/caldera".to_string(),
            ..AppSettings::default()
        };
        let preview = cmake_command_preview(&settings);

        assert!(preview.contains("-B D:/builds/caldera"));
        assert!(!preview.contains("D:/builds/caldera/build"));
    }

    #[test]
    fn cmake_preview_forces_ninja_when_generator_cleared() {
        let settings = AppSettings {
            build_generator: String::new(),
            ..AppSettings::default()
        };

        assert!(cmake_command_preview(&settings).contains("-G Ninja"));
    }

    #[test]
    fn cmake_commands_stay_unquoted_and_match_preview() {
        let settings = AppSettings {
            build_work_dir: "C:/my source/caldera".to_string(),
            ..AppSettings::default()
        };
        let [configure, build] = cmake_commands(&settings);

        assert!(configure.contains(&"C:/my source/caldera".to_string()));
        assert_eq!(build[0], "cmake");
        assert_eq!(build[1], "--build");

        let preview = cmake_command_preview(&settings);
        assert!(preview.contains("-S \"C:/my source/caldera\""), "{preview}");
    }

    #[test]
    fn clang_compilers_can_be_disabled_on_hip() {
        let settings = AppSettings {
            build_use_clang: false,
            ..AppSettings::default()
        };
        let [configure, _] = cmake_commands(&settings);
        assert!(!configure.join(" ").contains("-DCMAKE_C_COMPILER"));
    }

}
