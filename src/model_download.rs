//! HuggingFace 模型下载：列出指定作者的 Basalt 模型并流式下载到 models 目录。
//!
//! - 模型列表：`{base}/api/models?author=florian862-art`，按下载量排序；
//! - 变体文件：`{base}/api/models/{repo}/tree/main`，仅取 `.basalt` 单文件；
//! - 下载：`{base}/{repo}/resolve/main/{path}`，官方 huggingface.co 与 hf-mirror.com
//!   按地理位置决定顺序、失败自动回退；
//! - 断点续传：写入 `<file>.part`，再次下载时按已有大小发送 `Range: bytes=N-`，
//!   仅当服务端返回 206 时追加写入（返回 200 则从 0 重下）；完成后原子改名。

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::net_proxy as net;

/// 模型作者
pub const AUTHOR: &str = "florian862-art";
/// 官方源 / 国内镜像源
const BASE_OFFICIAL: &str = "https://huggingface.co";
const BASE_MIRROR: &str = "https://hf-mirror.com";

/// 按地理位置决定源顺序：中文区域优先镜像
fn bases() -> [&'static str; 2] {
    if crate::geo::should_use_mirror_first() {
        [BASE_MIRROR, BASE_OFFICIAL]
    } else {
        [BASE_OFFICIAL, BASE_MIRROR]
    }
}

/// 路径逐字节百分号编码（保留 `/`）
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn fetch_json(url: &str) -> Result<Value, String> {
    let agent = net::build_agent();
    let mut resp = agent
        .get(url)
        .header("User-Agent", net::USER_AGENT)
        .call()
        .map_err(|e| e.to_string())?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

// ======================= 模型列表 =======================

#[derive(Clone, Debug)]
pub struct HfModel {
    /// 形如 `florian862-art/Qwen4-35B-A3B-STQ-Basalt`
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
}

impl HfModel {
    pub fn short_name(&self) -> &str {
        self.id.rsplit('/').next().unwrap_or(&self.id)
    }
}

/// 获取作者全部模型（按下载量降序）
pub fn fetch_models() -> Result<Vec<HfModel>, String> {
    let mut last_err = String::from(net::ERR_NETWORK);
    for base in bases() {
        let url = format!(
            "{}/api/models?author={}&limit=100&sort=downloads&direction=-1",
            base, AUTHOR
        );
        match fetch_json(&url) {
            Ok(v) => match parse_models(&v) {
                Ok(list) if !list.is_empty() => return Ok(list),
                Ok(_) => last_err = "no models returned".to_string(),
                Err(e) => last_err = e,
            },
            Err(e) => {
                log::warn!("[model_dl] 获取模型列表失败 {}: {}", url, e);
                last_err = e;
            }
        }
    }
    Err(last_err)
}

fn parse_models(v: &Value) -> Result<Vec<HfModel>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| "unexpected models response".to_string())?;
    let prefix = format!("{}/", AUTHOR);
    let mut out: Vec<HfModel> = arr
        .iter()
        .filter_map(|m| {
            let id = m.get("id")?.as_str()?.to_string();
            if !id.starts_with(&prefix) {
                return None;
            }
            Some(HfModel {
                id,
                downloads: m.get("downloads").and_then(|x| x.as_u64()).unwrap_or(0),
                likes: m.get("likes").and_then(|x| x.as_u64()).unwrap_or(0),
            })
        })
        .collect();
    out.sort_by_key(|m| std::cmp::Reverse(m.downloads));
    Ok(out)
}

// ======================= 模型文件 =======================

#[derive(Clone, Debug)]
pub struct HfFile {
    pub path: String,
    pub size: u64,
}

impl HfFile {
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
    /// 展示用：去掉 `.basalt` 后缀
    pub fn display_name(&self) -> &str {
        let name = self.file_name();
        name.strip_suffix(".basalt").unwrap_or(name)
    }
}

/// 获取仓库内全部 `.basalt` 文件（按大小升序）
pub fn fetch_files(repo: &str) -> Result<Vec<HfFile>, String> {
    let mut last_err = String::from(net::ERR_NETWORK);
    for base in bases() {
        let url = format!("{}/api/models/{}/tree/main", base, repo);
        match fetch_json(&url) {
            Ok(v) => match parse_files(&v) {
                Ok(list) if !list.is_empty() => return Ok(list),
                Ok(_) => last_err = "no .basalt files in repo".to_string(),
                Err(e) => last_err = e,
            },
            Err(e) => {
                log::warn!("[model_dl] 获取文件列表失败 {}: {}", url, e);
                last_err = e;
            }
        }
    }
    Err(last_err)
}

fn parse_files(v: &Value) -> Result<Vec<HfFile>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| "unexpected tree response".to_string())?;
    let mut out: Vec<HfFile> = arr
        .iter()
        .filter_map(|f| {
            let ty = f.get("type").and_then(|x| x.as_str()).unwrap_or("file");
            if ty != "file" {
                return None;
            }
            let path = f.get("path")?.as_str()?.to_string();
            if !path.to_lowercase().ends_with(".basalt") {
                return None;
            }
            let size = f
                .get("size")
                .and_then(|x| x.as_u64())
                .or_else(|| {
                    f.get("lfs")
                        .and_then(|l| l.get("size"))
                        .and_then(|x| x.as_u64())
                })
                .unwrap_or(0);
            Some(HfFile { path, size })
        })
        .collect();
    out.sort_by(|a, b| a.size.cmp(&b.size).then_with(|| a.path.cmp(&b.path)));
    Ok(out)
}

// ======================= 下载状态 =======================

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadState {
    Idle,
    Downloading,
    Done,
    Cancelled,
    Error(String),
}

#[derive(Clone, Debug)]
pub struct DownloadStatus {
    pub state: DownloadState,
    pub repo: String,
    pub file: String,
    pub dest: PathBuf,
    /// 已写入字节（含之前断点）
    pub done: u64,
    /// 文件总字节（未知为 0）
    pub total: u64,
    /// 实时速度（字节/秒）
    pub speed_bps: f64,
}

impl Default for DownloadStatus {
    fn default() -> Self {
        Self {
            state: DownloadState::Idle,
            repo: String::new(),
            file: String::new(),
            dest: PathBuf::new(),
            done: 0,
            total: 0,
            speed_bps: 0.0,
        }
    }
}

/// 后台下载句柄（Handle 模式，UI 每帧 snapshot()）
pub struct ModelDownloadHandle {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<DownloadStatus>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for ModelDownloadHandle {
    fn default() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(DownloadStatus::default())),
            worker: Mutex::new(None),
        }
    }
}

impl ModelDownloadHandle {
    pub fn snapshot(&self) -> DownloadStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn is_busy(&self) -> bool {
        self.snapshot().state == DownloadState::Downloading
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// 启动（或继续）下载；正在下载时忽略
    pub fn start(&self, repo: String, file: String, size: u64, dir: PathBuf) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        {
            let mut st = match self.status.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            *st = DownloadStatus {
                state: DownloadState::Downloading,
                repo: repo.clone(),
                file: file.clone(),
                dest: PathBuf::new(),
                done: 0,
                total: size,
                speed_bps: 0.0,
            };
        }
        let cancel = Arc::clone(&self.cancel);
        let status = Arc::clone(&self.status);
        let handle = thread::spawn(move || {
            let result = download_worker(&cancel, &status, &repo, &file, size, &dir);
            let mut st = match status.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            st.speed_bps = 0.0;
            if cancel.load(Ordering::SeqCst) {
                st.state = DownloadState::Cancelled;
            } else {
                match result {
                    Ok(path) => {
                        if st.total == 0 {
                            st.total = st.done;
                        }
                        st.done = st.total;
                        st.dest = path;
                        st.state = DownloadState::Done;
                    }
                    Err(e) => st.state = DownloadState::Error(e),
                }
            }
        });
        if let Ok(mut slot) = self.worker.lock() {
            *slot = Some(handle);
        }
    }
}

impl Drop for ModelDownloadHandle {
    fn drop(&mut self) {
        self.request_cancel();
    }
}

enum Attempt {
    /// 已完整读到文件末尾
    Done,
    Cancelled,
    /// 该源失败，可换源重试（`part` 文件保留用于续传）
    Retry(String),
}

fn set_progress(status: &Arc<Mutex<DownloadStatus>>, done: u64, total: u64, speed: f64) {
    if let Ok(mut st) = status.lock() {
        st.done = done;
        if total > 0 || st.total == 0 {
            st.total = total;
        }
        st.speed_bps = speed;
    }
}

/// 单个源的一次下载尝试（支持 Range 续传）
fn attempt_from(
    agent: &ureq::Agent,
    cancel: &AtomicBool,
    status: &Arc<Mutex<DownloadStatus>>,
    url: &str,
    part: &Path,
    existing: u64,
    known_total: u64,
) -> Attempt {
    let mut req = agent.get(url).header("User-Agent", net::USER_AGENT);
    let range = if existing > 0 {
        Some(format!("bytes={}-", existing))
    } else {
        None
    };
    if let Some(r) = &range {
        req = req.header("Range", r);
    }
    let mut response = match req.call() {
        Ok(r) => r,
        Err(e) => return Attempt::Retry(e.to_string()),
    };
    let code = response.status().as_u16();
    let mut done = existing;
    let mut total = known_total;
    let file = match code {
        206 => match OpenOptions::new().create(true).append(true).open(part) {
            Ok(f) => f,
            Err(e) => return Attempt::Retry(format!("open part failed: {}", e)),
        },
        200 => {
            // 服务端忽略了 Range：从头写入
            done = 0;
            total = response
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|_| known_total == 0)
                .unwrap_or(known_total);
            match OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(part)
            {
                Ok(f) => f,
                Err(e) => return Attempt::Retry(format!("open part failed: {}", e)),
            }
        }
        416 => {
            // 请求范围越界：part 已异常，丢弃后由下一个源从头下载
            let _ = fs::remove_file(part);
            return Attempt::Retry("range not satisfiable".to_string());
        }
        other => {
            // 未消费 body，直接返回；交由下一个源重试
            let _ = response.body_mut().read_to_string();
            return Attempt::Retry(format!("HTTP {}", other));
        }
    };

    let mut writer = std::io::BufWriter::with_capacity(256 * 1024, file);
    let mut reader = response.body_mut().as_reader();
    let mut buf = vec![0u8; 256 * 1024];
    let mut last_tick = Instant::now();
    let mut last_bytes = done;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = writer.flush();
            return Attempt::Cancelled;
        }
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                let _ = writer.flush();
                return Attempt::Retry(format!("read failed: {}", e));
            }
        };
        if n == 0 {
            break;
        }
        if let Err(e) = writer.write_all(&buf[..n]) {
            let _ = writer.flush();
            return Attempt::Retry(format!("write failed: {}", e));
        }
        done += n as u64;
        let now = Instant::now();
        if now.duration_since(last_tick) >= Duration::from_millis(400) {
            let dt = now.duration_since(last_tick).as_secs_f64().max(0.001);
            let speed = (done.saturating_sub(last_bytes)) as f64 / dt;
            set_progress(status, done, total, speed);
            last_tick = now;
            last_bytes = done;
        } else if let Ok(mut st) = status.lock() {
            st.done = done;
        }
    }
    if let Err(e) = writer.flush() {
        return Attempt::Retry(format!("flush failed: {}", e));
    }
    if total > 0 && done < total {
        // 连接提前结束（非取消）：保留 part，可换源续传
        return Attempt::Retry(format!(
            "incomplete: {}/{} bytes",
            done, total
        ));
    }
    let _ = done;
    Attempt::Done
}

fn finalize(part: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(part, dest).map_err(|e| format!("rename failed: {}", e))
}

fn download_worker(
    cancel: &Arc<AtomicBool>,
    status: &Arc<Mutex<DownloadStatus>>,
    repo: &str,
    file: &str,
    size: u64,
    dir: &Path,
) -> Result<PathBuf, String> {
    let name = file.rsplit('/').next().unwrap_or(file);
    fs::create_dir_all(dir).map_err(|e| format!("create models dir failed: {}", e))?;
    let dest = dir.join(name);
    let part = dir.join(format!("{}.part", name));

    // 目标文件已存在且大小匹配（或树未给出大小但文件非空）：视为已完成
    if let Ok(meta) = fs::metadata(&dest) {
        if meta.is_file() && (meta.len() == size || size == 0) && meta.len() > 0 {
            if let Ok(mut st) = status.lock() {
                st.done = meta.len();
                st.total = meta.len();
            }
            return Ok(dest);
        }
    }

    let mut existing = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if size > 0 && existing > size {
        let _ = fs::remove_file(&part);
        existing = 0;
    }
    // 断点已完整：无需联网，直接改名
    if size > 0 && existing == size {
        finalize(&part, &dest)?;
        set_progress(status, size, size, 0.0);
        return Ok(dest);
    }
    set_progress(status, existing, size, 0.0);

    let agent = net::build_agent();
    let mut last_err = String::from(net::ERR_NETWORK);
    for base in bases() {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        let url = format!(
            "{}/{}/resolve/main/{}",
            base,
            repo,
            encode_path(file)
        );
        log::info!(
            "[model_dl] 尝试下载 {} (已完成 {} / {} 字节): {}",
            file,
            existing,
            size,
            url
        );
        match attempt_from(&agent, cancel, status, &url, &part, existing, size) {
            Attempt::Done => {
                finalize(&part, &dest)?;
                set_progress(status, size.max(dest_len(&dest)), size.max(dest_len(&dest)), 0.0);
                log::info!("[model_dl] ✓ 下载完成: {}", dest.display());
                return Ok(dest);
            }
            Attempt::Cancelled => return Err("cancelled".to_string()),
            Attempt::Retry(e) => {
                log::warn!("[model_dl] ✗ 源失败 ({}): {}", base, e);
                last_err = e;
                // 记录已落盘的续传进度
                existing = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                if size > 0 && existing > size {
                    let _ = fs::remove_file(&part);
                    existing = 0;
                }
                set_progress(status, existing, size, 0.0);
            }
        }
    }
    Err(last_err)
}

fn dest_len(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_keeps_slash_and_encodes_space() {
        assert_eq!(encode_path("a b/c.basalt"), "a%20b/c.basalt");
        assert_eq!(encode_path("模型/x.basalt"), "%E6%A8%A1%E5%9E%8B/x.basalt");
    }

    #[test]
    fn parse_models_filters_author_and_sorts() {
        let v: Value = serde_json::from_str(
            r#"[
                {"id":"florian862-art/A","downloads":5},
                {"id":"other/B","downloads":99},
                {"id":"florian862-art/C","downloads":50,"likes":2}
            ]"#,
        )
        .unwrap();
        let list = parse_models(&v).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "florian862-art/C");
        assert_eq!(list[0].likes, 2);
        assert_eq!(list[1].short_name(), "A");
    }

    #[test]
    fn parse_files_keeps_basalt_only() {
        let v: Value = serde_json::from_str(
            r#"[
                {"type":"file","path":"README.md","size":100},
                {"type":"file","path":"b.basalt","size":200},
                {"type":"file","path":"a.basalt","size":100},
                {"type":"file","path":"a.basalt.sha256","size":64},
                {"type":"directory","path":"sub"}
            ]"#,
        )
        .unwrap();
        let files = parse_files(&v).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "a.basalt");
        assert_eq!(files[1].size, 200);
    }
}
