//! Caldera 服务进程管理：启动 `basalt serve`、日志采集、`/health` 状态机、优雅停止 + 进程树回收。
//!
//! 设计对应 doc/caldera-migration-plan.md §6：
//! - 直接子进程是 `bin/basalt(.exe) serve ...`，其后代（Python 服务、引擎）继承同一
//!   Windows Job Object 或在 Unix 同一进程组；
//! - 就绪判定读取 `/health` 的 `loaded` / `loading` / `percent` / `swap` 字段，而非
//!   HTTP 200（加载中默认仍返回 200 且 `loaded:false`）；
//! - 停止先尝试优雅（`POST /unload`，POSIX 再发 SIGTERM），超时后强杀进程树。

use crate::caldera::command::{binary_path, build_serve_args, probe_host};
use crate::caldera::health::{self, ProbeOutcome};
use crate::caldera::runtime::configure_command;
use crate::config::settings::AppSettings;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const MAX_LOG_LINES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub text: String,
    pub level: LogLevel,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerState {
    Idle,
    Starting,
    Loading,
    Ready,
    Unloaded,
    Swapping,
    Stopping,
    Error(String),
}

impl ServerState {
    pub fn label(&self, zh: bool) -> String {
        match self {
            ServerState::Idle => {
                if zh { "已停止" } else { "Stopped" }.to_string()
            }
            ServerState::Starting => {
                if zh { "启动中" } else { "Starting" }.to_string()
            }
            ServerState::Loading => {
                if zh { "加载中" } else { "Loading" }.to_string()
            }
            ServerState::Ready => {
                if zh { "运行中" } else { "Ready" }.to_string()
            }
            ServerState::Unloaded => {
                if zh { "已监听（模型未加载）" } else { "Listening (unloaded)" }.to_string()
            }
            ServerState::Swapping => {
                if zh { "切换模型中" } else { "Swapping" }.to_string()
            }
            ServerState::Stopping => {
                if zh { "停止中" } else { "Stopping" }.to_string()
            }
            ServerState::Error(e) => {
                if zh {
                    format!("错误：{}", e)
                } else {
                    format!("Error: {}", e)
                }
            }
        }
    }

    /// 进程是否处于活动状态（含加载中/未加载等仍可接收请求的状态）。
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            ServerState::Starting
                | ServerState::Loading
                | ServerState::Ready
                | ServerState::Unloaded
                | ServerState::Swapping
                | ServerState::Stopping
        )
    }
}

#[derive(Debug, Clone)]
pub struct ServerSnapshot {
    pub state: ServerState,
    pub percent: Option<f32>,
    pub model_name: Option<String>,
    pub log_rev: u64,
    /// 进程存活（用于区分 Idle 与 Error 下的按钮状态）
    pub alive: bool,
}

struct Runtime {
    state: ServerState,
    percent: Option<f32>,
    model_name: Option<String>,
    started_at: Option<Instant>,
    host: String,
    port: u16,
    api_key: String,
}

pub struct ServerManager {
    inner: Arc<Mutex<Runtime>>,
    logs: Arc<Mutex<VecDeque<LogEntry>>>,
    log_rev: Arc<AtomicU64>,
    child: Option<Child>,
    #[cfg(target_os = "windows")]
    job: Option<job::Job>,
    last_probe: Option<Instant>,
}

impl Default for ServerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Runtime {
                state: ServerState::Idle,
                percent: None,
                model_name: None,
                started_at: None,
                host: "127.0.0.1".to_string(),
                port: 8080,
                api_key: String::new(),
            })),
            logs: Arc::new(Mutex::new(VecDeque::new())),
            log_rev: Arc::new(AtomicU64::new(0)),
            child: None,
            #[cfg(target_os = "windows")]
            job: None,
            last_probe: None,
        }
    }

    pub fn snapshot(&self) -> ServerSnapshot {
        let rt = self.inner.lock().unwrap();
        ServerSnapshot {
            state: rt.state.clone(),
            percent: rt.percent,
            model_name: rt.model_name.clone(),
            log_rev: self.log_rev.load(Ordering::Relaxed),
            alive: self.child.is_some(),
        }
    }

    pub fn state(&self) -> ServerState {
        self.inner.lock().unwrap().state.clone()
    }

    pub fn is_active(&self) -> bool {
        self.child.is_some()
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state(), ServerState::Ready | ServerState::Unloaded)
    }

    pub fn logs(&self) -> Vec<LogEntry> {
        self.logs.lock().unwrap().iter().cloned().collect()
    }

    pub fn clear_logs(&mut self) {
        self.logs.lock().unwrap().clear();
        self.log_rev.fetch_add(1, Ordering::Relaxed);
    }

    fn set_state(&self, state: ServerState) {
        let mut rt = self.inner.lock().unwrap();
        rt.state = state;
        if !matches!(rt.state, ServerState::Loading) {
            rt.percent = None;
        }
    }

    fn set_error(&mut self, msg: String) {
        self.cleanup_handles();
        {
            let mut rt = self.inner.lock().unwrap();
            rt.state = ServerState::Error(msg);
            rt.percent = None;
        }
    }

    fn cleanup_handles(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        #[cfg(target_os = "windows")]
        {
            self.job = None;
        }
    }

    fn spawn_reader<R: std::io::Read + Send + 'static>(
        reader: R,
        logs: Arc<Mutex<VecDeque<LogEntry>>>,
        rev: Arc<AtomicU64>,
    ) {
        thread::spawn(move || {
            let mut buf = BufReader::new(reader);
            let mut raw = Vec::new();
            loop {
                raw.clear();
                match buf.read_until(b'\n', &mut raw) {
                    Ok(0) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&raw);
                        let text = line.trim_end_matches(['\r', '\n']).to_string();
                        if text.trim().is_empty() {
                            continue;
                        }
                        let lower = text.to_lowercase();
                        let level = if lower.contains("traceback")
                            || lower.contains("error")
                            || lower.contains("fatal")
                            || lower.contains("failed")
                            || lower.contains("refused")
                        {
                            LogLevel::Error
                        } else if lower.contains("warn") {
                            LogLevel::Warn
                        } else {
                            LogLevel::Info
                        };
                        if let Ok(mut q) = logs.lock() {
                            if q.len() >= MAX_LOG_LINES {
                                q.pop_front();
                            }
                            q.push_back(LogEntry { text, level });
                        }
                        rev.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(_) => break,
                }
            }
        });
    }

    /// 启动 Caldera 服务。参数不完整/可执行文件缺失时写入 Error 状态并返回 Err。
    pub fn start(&mut self, settings: &AppSettings) -> Result<(), String> {
        if self.child.is_some() {
            return Ok(());
        }
        let zh = settings.language != "en";
        let bin = binary_path(settings);
        if !bin.is_file() {
            let msg = if zh {
                format!(
                    "找不到 Caldera 可执行文件：{}（请先在「服务」页设置 Caldera 根目录）",
                    bin.display()
                )
            } else {
                format!("Caldera executable not found: {}", bin.display())
            };
            self.set_error(msg.clone());
            return Err(msg);
        }
        if settings.model_path.as_os_str().is_empty() {
            let msg = if zh {
                "尚未选择模型文件（.basalt）".to_string()
            } else {
                "No model file (.basalt) selected".to_string()
            };
            self.set_error(msg.clone());
            return Err(msg);
        }
        if !settings.model_path.is_file() {
            let msg = if zh {
                format!("模型文件不存在：{}", settings.model_path.display())
            } else {
                format!("Model file not found: {}", settings.model_path.display())
            };
            self.set_error(msg.clone());
            return Err(msg);
        }

        let args = build_serve_args(settings);
        let mut cmd = Command::new(&bin);
        cmd.arg("serve").args(&args);
        cmd.current_dir(&settings.caldera_root);
        cmd.env("PYTHONUNBUFFERED", "1")
            .env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8");
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_command(&mut cmd);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }

        self.logs.lock().unwrap().clear();
        self.log_rev.fetch_add(1, Ordering::Relaxed);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = if zh {
                    format!("启动进程失败：{e}")
                } else {
                    format!("Failed to spawn process: {e}")
                };
                self.set_error(msg.clone());
                return Err(msg);
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        if let Some(out) = stdout {
            Self::spawn_reader(out, Arc::clone(&self.logs), Arc::clone(&self.log_rev));
        }
        if let Some(err) = stderr {
            Self::spawn_reader(err, Arc::clone(&self.logs), Arc::clone(&self.log_rev));
        }
        #[cfg(target_os = "windows")]
        {
            self.job = job::attach(&child);
            if self.job.is_none() {
                log::warn!("[server] 无法将子进程加入 Job Object，将退回 taskkill 兜底");
            }
        }

        {
            let mut rt = self.inner.lock().unwrap();
            rt.state = ServerState::Starting;
            rt.percent = None;
            rt.model_name = if settings.alias.trim().is_empty() {
                settings
                    .model_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            } else {
                Some(settings.alias.trim().to_string())
            };
            rt.started_at = Some(Instant::now());
            rt.host = settings.host.clone();
            rt.port = settings.port;
            rt.api_key = settings.api_key.clone();
        }
        self.child = Some(child);
        self.last_probe = Some(Instant::now() - Duration::from_secs(1));
        Ok(())
    }

    /// 不阻塞的周期任务：进程退出检测 + 限频 `/health` 探测。应在 UI update 中调用。
    pub fn tick(&mut self) {
        // 1) 子进程退出检测
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let code = status
                        .code()
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "?".to_string());
                    let tail = self
                        .logs
                        .lock()
                        .ok()
                        .and_then(|q| {
                            q.iter()
                                .rev()
                                .find(|l| matches!(l.level, LogLevel::Error))
                                .or_else(|| q.back())
                                .map(|l| l.text.clone())
                        })
                        .unwrap_or_default();
                    let msg = format!("服务进程已退出（退出码 {code}）：{tail}");
                    // 若用户主动停止过程中进程退出，不视为错误
                    let stopping = {
                        let rt = self.inner.lock().unwrap();
                        rt.state == ServerState::Stopping
                    };
                    if stopping {
                        self.finish_stop();
                    } else {
                        self.set_error(msg);
                    }
                    return;
                }
                Ok(None) => {}
                Err(_) => {}
            }
        } else {
            return;
        }

        // 2) 限频健康探测（~350ms）
        let now = Instant::now();
        if let Some(last) = self.last_probe {
            if now.duration_since(last) < Duration::from_millis(350) {
                return;
            }
        }
        self.last_probe = Some(now);
        let (host, port) = {
            let rt = self.inner.lock().unwrap();
            (rt.host.clone(), rt.port)
        };
        let outcome = health::probe(&host, port);
        let mut rt = self.inner.lock().unwrap();
        // 探测期间进程可能已被 stop
        if self.child.is_none() || rt.state == ServerState::Stopping {
            return;
        }
        match outcome {
            ProbeOutcome::Info(info) => {
                rt.percent = info.percent;
                if let Some(m) = info.model {
                    if !m.trim().is_empty() {
                        rt.model_name = Some(m);
                    }
                }
                rt.state = if info.swapping {
                    ServerState::Swapping
                } else if info.loading {
                    ServerState::Loading
                } else if info.loaded {
                    ServerState::Ready
                } else {
                    ServerState::Unloaded
                };
            }
            ProbeOutcome::Starting => {
                if matches!(rt.state, ServerState::Starting | ServerState::Loading) {
                    rt.state = ServerState::Starting;
                    rt.percent = None;
                }
            }
            ProbeOutcome::Unreachable => {
                let elapsed = rt
                    .started_at
                    .map(|t| t.elapsed())
                    .unwrap_or(Duration::ZERO);
                if elapsed > Duration::from_secs(120)
                    && matches!(rt.state, ServerState::Starting | ServerState::Loading)
                {
                    drop(rt);
                    let msg = "启动超时：120 秒内未能访问 /health".to_string();
                    self.set_error(msg);
                }
            }
        }
    }

    fn try_unload(host: &str, port: u16, api_key: &str) -> bool {
        let p_host = probe_host(host);
        let host_part = if p_host.contains(':') && !p_host.starts_with('[') {
            format!("[{p_host}]")
        } else {
            p_host.to_string()
        };
        let url = format!("http://{}:{}/unload", host_part, port);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(500)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut req = agent.post(&url).header("Content-Type", "application/json");
        if !api_key.trim().is_empty() {
            req = req.header("Authorization", &format!("Bearer {}", api_key.trim()));
        }
        matches!(req.send("{}"), Ok(r) if r.status().is_success())
    }

    fn terminate_tree(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if let Some(job) = &self.job {
                job.terminate();
            } else if let Some(child) = &self.child {
                let pid = child.id();
                let mut cmd = Command::new("taskkill");
                cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
                configure_command(&mut cmd);
                let _ = cmd.status();
            }
        }
        #[cfg(unix)]
        {
            if let Some(child) = &self.child {
                let pid = child.id();
                let mut cmd = Command::new("kill");
                cmd.args(["-KILL", &format!("-{pid}")]);
                let _ = cmd.status();
            }
        }
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
        }
    }

    fn signal_term_unix(&self) {
        #[cfg(unix)]
        {
            if let Some(child) = &self.child {
                let pid = child.id();
                let mut cmd = Command::new("kill");
                cmd.args(["-TERM", &format!("-{pid}")]);
                let _ = cmd.status();
            }
        }
    }

    /// 停止服务：优雅（/unload → POSIX SIGTERM）→ 等待 → 强杀进程树 → Idle。
    pub fn stop(&mut self) {
        if self.child.is_none() {
            self.set_state(ServerState::Idle);
            return;
        }
        self.set_state(ServerState::Stopping);
        let (host, port, api_key) = {
            let rt = self.inner.lock().unwrap();
            (rt.host.clone(), rt.port, rt.api_key.clone())
        };
        // ① 优雅：/unload（需服务已监听）
        let _ = Self::try_unload(&host, port, &api_key);
        if self.wait_exit(Duration::from_millis(1200)) {
            self.finish_stop();
            return;
        }
        // ② POSIX 再发 SIGTERM
        self.signal_term_unix();
        if self.wait_exit(Duration::from_millis(1200)) {
            self.finish_stop();
            return;
        }
        // ③ 强杀进程树
        self.terminate_tree();
        if let Some(mut c) = self.child.take() {
            let _ = c.wait();
        }
        #[cfg(target_os = "windows")]
        {
            self.job = None;
        }
        self.finish_stop();
    }

    fn wait_exit(&mut self, total: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < total {
            if let Some(child) = self.child.as_mut() {
                if let Ok(Some(_)) = child.try_wait() {
                    return true;
                }
            } else {
                return true;
            }
            thread::sleep(Duration::from_millis(80));
        }
        false
    }

    fn finish_stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.try_wait();
        }
        #[cfg(target_os = "windows")]
        {
            self.job = None;
        }
        let mut rt = self.inner.lock().unwrap();
        rt.state = ServerState::Idle;
        rt.percent = None;
        rt.started_at = None;
    }
}

impl Drop for ServerManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(target_os = "windows")]
mod job {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    pub struct Job {
        handle: HANDLE,
    }
    unsafe impl Send for Job {}

    pub fn attach(child: &std::process::Child) -> Option<Job> {
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            let pid = child.id();
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                CloseHandle(job);
                return None;
            }
            let ok = AssignProcessToJobObject(job, h);
            CloseHandle(h);
            if ok == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Job { handle: job })
        }
    }

    impl Job {
        pub fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.handle, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}
