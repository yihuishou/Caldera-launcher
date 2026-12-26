//! 内嵌 Python 打包 —— 参考 `package_release_ex.py` 的逻辑，改用 Rust 原生实现：
//! 把已编译好的 Caldera 树（`bin/` 可执行文件 + 源码树运行文件 + HIP / VC 运行时）
//! 与便携 Python 3.12（官方 embeddable + requirements.txt 对应 wheels）打进
//! `caldera-<tag>-windows-x64-hip.zip`，输出目录固定为源码树下的 `dist/`。
//!
//! 触发条件：`bin/` 目录内容已完成（`basalt(.exe)` / `basalt-bench(.exe)` /
//! `basalt-vision(.exe)` 均存在，对应 `package_release.py::members` 的要求）。
//!
//! 实现拆分：
//! - 归档清单 / 运行时文件收集 / rocm 定位 / zip 读写 / sha256 / wheel 解包均在本模块内完成；
//! - **仅 wheel 收集**（`pip download --platform win_amd64 --python-version 3.12 ...`）
//!   仍调用本机 Python 3.12+（带 pip）执行，因为 wheel 依赖解析与仅二进制下载由 pip 负责；
//! - 输出逐行写入与编译共享的 [`BuildLog`]，关闭时 [`PackageHandle::request_cancel`]
//!   置取消标志并结束 pip 进程树。

use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::build::{build_root, kill_tree, wait_for_exit, BuildLog};
use crate::config::settings::AppSettings;
use crate::engine::server::LogLevel;

/// 打包输出目录名（相对源码树根目录）
pub const DIST_DIR_NAME: &str = "dist";

/// `tools/package_release.py::members` 要求的可执行文件名（决定「bin 目录内容完成」判定）
#[cfg(target_os = "windows")]
pub const REQUIRED_BINARIES: &[&str] = &["basalt.exe", "basalt-bench.exe", "basalt-vision.exe"];
#[cfg(not(target_os = "windows"))]
pub const REQUIRED_BINARIES: &[&str] = &["basalt", "basalt-bench", "basalt-vision"];

/// 归档顶层目录名（`caldera-<tag>-windows-x64-hip`；归档文件名再加 `.zip`）
const ARCHIVE_PREFIX: &str = "caldera";

const ROCM_RUNTIME_DLLS: &[&str] = &[
    "amd_comgr.dll", // must sit next to amdhip64_*.dll: HIP looks for it in its own directory
    "rocm_kpack.dll",
    "libhipblaslt.dll",
    "libtensilelite-host.dll",
    "origami.dll",
    "rocblas.dll",
];
/// kernel-library data, loaded relative to the DLL directory
const ROCM_RUNTIME_DIRS: &[&str] = &["hipblaslt", "rocblas"];
const VC_RUNTIME_DLLS: &[&str] = &[
    "MSVCP140.dll",
    "MSVCP140_ATOMIC_WAIT.dll",
    "VCRUNTIME140.dll",
    "VCRUNTIME140_1.dll",
];

// The official Windows embeddable distribution (python.org). Mirrors first: the archive is verified against the
// same SHA-256 wherever it came from. Update version, hash and PYTHON_PTH's zip name together.
const PYTHON_VERSION: &str = "3.12.10";
const PYTHON_EMBED_SHA256: &str = "4acbed6dd1c744b0376e3b1cf57ce906f9dc9e95e68824584c8099a63025a3c3";
const PYTHON_EMBED_URLS: &[&str] = &[
    "https://mirrors.huaweicloud.com/python/{v}/python-{v}-embed-amd64.zip",
    "https://registry.npmmirror.com/-/binary/python/{v}/python-{v}-embed-amd64.zip",
    "https://www.python.org/ftp/python/{v}/python-{v}-embed-amd64.zip",
];
const WHEEL_TAGS: &[&str] = &[
    "--platform",
    "win_amd64",
    "--python-version",
    "3.12",
    "--implementation",
    "cp",
    "--abi",
    "cp312",
];
// The distributed python312._pth lists only the executable's directory. Add the install root (for serve/ and
// tools/) and the site-packages directory this module fills. No `import site`: that would also put the user's
// %APPDATA%\Python site-packages on sys.path, and the packages here import straight from the listed directory.
const PYTHON_PTH: &str = "python312.zip\n.\n..\\..\nLib\\site-packages\n";

// 来自 tools/package_release.py（普通归档的文件清单规则）
const EXECUTABLES: &[&str] = &["basalt", "basalt-bench", "basalt-vision"];
const TOOLS: &[&str] = &[
    "tools/tokenizer.py",
    "tools/model_file.py",
    "tools/migrations/config_v1_to_v2.py",
];
const FILES: &[&str] = &[
    "requirements.txt",
    "LICENSE",
    "THIRD_PARTY_LICENSES",
    "README.md",
];
const TREES: &[&str] = &[
    "serve",
    "data/profiles",
    "data/draft-vocab",
    "data/bench",
    "docs",
];
/// docs/img, docs/community, docs/assets are web-only
const SKIP_DIRS: &[&str] = &["__pycache__", "tests", "img", "community", "assets"];
const SKIP_SUFFIXES: &[&str] = &[".pyc"];

/// 打包状态
#[derive(Clone, Debug, PartialEq, Default)]
pub enum PackageState {
    /// 空闲（初始 / 被取消）
    #[default]
    Idle,
    /// 进行中
    Running,
    /// 成功：归档文件路径
    Done(PathBuf),
    /// 失败：错误串（脚本/环境错误，UI 直接展示）
    Failed(String),
}

/// 打包状态快照（UI 每帧轮询）
#[derive(Clone, Debug, Default)]
pub struct PackageStatus {
    pub state: PackageState,
    /// 输出目录（`<源码树>/dist`）
    pub out_dir: PathBuf,
}

/// 「bin 目录内容完成」判定：三个必需的 Caldera 可执行文件齐全
pub fn bin_complete_in(root: &Path) -> bool {
    REQUIRED_BINARIES
        .iter()
        .all(|name| root.join("bin").join(name).is_file())
}

/// 按当前设置解析源码树并判断 bin 目录内容是否完成
pub fn bin_complete(settings: &AppSettings) -> bool {
    bin_complete_in(&build_root(settings))
}

/// 打包输出目录 `<源码树>/dist`
pub fn dist_dir(settings: &AppSettings) -> PathBuf {
    build_root(settings).join(DIST_DIR_NAME)
}

/// 从 CMakeLists.txt 读取 `project(basalt VERSION X.Y.Z ...)`
fn parse_cmake_version(cmake_text: &str) -> Option<String> {
    const NEEDLE: &str = "project(basalt VERSION ";
    let rest = cmake_text.split_once(NEEDLE)?.1;
    let token: String = rest
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != ')' && *c != '(')
        .collect();
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some(token)
}

/// 解析打包用 tag：优先使用与 CMake 版本匹配的已填 Tag，否则按版本生成 `vX.Y.Z`
pub fn resolve_tag(root: &Path, settings: &AppSettings) -> Result<String, String> {
    let cmake_path = root.join("CMakeLists.txt");
    let text = fs::read_to_string(&cmake_path)
        .map_err(|e| format!("cannot read {}: {}", cmake_path.display(), e))?;
    let version = parse_cmake_version(&text)
        .ok_or_else(|| format!("project(basalt VERSION ...) not found in {}", cmake_path.display()))?;
    let configured = settings.build_tag.trim();
    if let Some(rest) = configured.strip_prefix('v') {
        if rest.split('-').next() == Some(version.as_str()) {
            return Ok(configured.to_string());
        }
    }
    Ok(format!("v{version}"))
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{:02x}", byte);
    }
    hex
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot open {}: {}", path.display(), e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{:02x}", byte);
    }
    Ok(hex)
}

fn default_cache_dir() -> PathBuf {
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(base).join("caldera").join("package-cache")
    } else {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join(".cache").join("caldera").join("package-cache")
    }
}

fn default_vc_dir() -> PathBuf {
    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    system_root.join("System32")
}

/// 定位 Python 解释器（含前置参数，例如 `py -3.12`）
#[derive(Clone, Debug, PartialEq, Eq)]
struct PythonCmd {
    program: String,
    prefix_args: Vec<String>,
    version: String,
}

/// 解析版本文本中的 `major.minor`
fn parse_major_minor(text: &str) -> Option<(u32, u32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphabetic()) {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let major: Option<u32> = chars[start..i].iter().collect::<String>().parse().ok();
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                let minor_start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let minor: Option<u32> = chars[minor_start..i].iter().collect::<String>().parse().ok();
                if let (Some(major), Some(minor)) = (major, minor) {
                    return Some((major, minor));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn python_version_ok(text: &str) -> bool {
    parse_major_minor(text).is_some_and(|v| v >= (3, 12))
}

fn capture_command(cmd: &mut Command) -> Option<(bool, String)> {
    crate::caldera::runtime::configure_command(cmd);
    cmd.stdin(Stdio::null());
    let out = cmd.output().ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if text.trim().is_empty() {
        text = err.into_owned();
    } else if !err.trim().is_empty() {
        text.push('\n');
        text.push_str(&err);
    }
    Some((out.status.success(), text))
}

fn probe_python_version(program: &str, prefix_args: &[String]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(prefix_args);
    cmd.arg("--version");
    let (ok, text) = capture_command(&mut cmd)?;
    if !ok && text.trim().is_empty() {
        return None;
    }
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

fn python_has_pip(cmd: &PythonCmd) -> bool {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.prefix_args);
    c.args(["-m", "pip", "--version"]);
    capture_command(&mut c).is_some_and(|(ok, _)| ok)
}

/// 查找可用于 `pip download` 的 Python 3.12+（要求 pip 可用）。
/// 优先：设置中的 Caldera Python → 源码树 `.venv` → `py -3.12` → `python3` → `python`。
fn find_python(settings: &AppSettings, root: &Path) -> Result<PythonCmd, String> {
    let mut candidates: Vec<(String, Vec<String>)> = Vec::new();
    let configured = settings.caldera_python.trim();
    if !configured.is_empty() {
        candidates.push((configured.to_string(), Vec::new()));
    }
    #[cfg(target_os = "windows")]
    let venv = root.join(".venv").join("Scripts").join("python.exe");
    #[cfg(not(target_os = "windows"))]
    let venv = root.join(".venv").join("bin").join("python");
    if venv.is_file() {
        candidates.push((venv.display().to_string(), Vec::new()));
    }
    #[cfg(target_os = "windows")]
    {
        candidates.push(("py".to_string(), vec!["-3.12".to_string()]));
        candidates.push(("py".to_string(), vec!["-3".to_string()]));
    }
    candidates.push(("python3".to_string(), Vec::new()));
    candidates.push(("python".to_string(), Vec::new()));

    let mut no_pip: Option<PythonCmd> = None;
    for (program, prefix_args) in candidates {
        let Some(version) = probe_python_version(&program, &prefix_args) else {
            continue;
        };
        if !python_version_ok(&version) {
            continue;
        }
        let cmd = PythonCmd {
            program,
            prefix_args,
            version,
        };
        if python_has_pip(&cmd) {
            return Ok(cmd);
        }
        if no_pip.is_none() {
            no_pip = Some(cmd);
        }
    }
    if no_pip.is_some() {
        Err("Python 3.12+ found but pip is unavailable; install pip or set Caldera Python to an interpreter with pip"
            .to_string())
    } else {
        Err("Python 3.12+ not found; install Python 3.12+ or set Caldera Python".to_string())
    }
}

/// 后台打包控制句柄（Handle 模式，对齐 [`crate::build::BuildHandle`]）
pub struct PackageHandle {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<PackageStatus>>,
    child: Arc<Mutex<Option<Child>>>,
    worker: Arc<Mutex<Option<JoinHandle<()>>>>,
    log: BuildLog,
}

impl Default for PackageHandle {
    fn default() -> Self {
        Self::new(BuildLog::default())
    }
}

impl PackageHandle {
    pub fn new(log: BuildLog) -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(PackageStatus::default())),
            child: Arc::new(Mutex::new(None)),
            worker: Arc::new(Mutex::new(None)),
            log,
        }
    }

    /// 启动后台「内嵌 Python 打包」；进行中时忽略（防重复点击）。
    pub fn start(&self, settings: &AppSettings) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        let out_dir = dist_dir(settings);
        {
            let mut st = self.status.lock().unwrap();
            st.state = PackageState::Running;
            st.out_dir = out_dir;
        }

        let cancel = Arc::clone(&self.cancel);
        let status = Arc::clone(&self.status);
        let child = Arc::clone(&self.child);
        let log = self.log.clone();
        let settings = settings.clone();
        let handle = thread::spawn(move || {
            let result = run_package(&cancel, &child, &log, &settings);
            let mut st = status.lock().unwrap();
            st.state = if cancel.load(Ordering::SeqCst) {
                PackageState::Idle
            } else {
                match result {
                    Ok(path) => PackageState::Done(path),
                    Err(msg) => PackageState::Failed(msg),
                }
            };
        });
        *self.worker.lock().unwrap() = Some(handle);
    }

    /// 返回当前状态快照
    pub fn snapshot(&self) -> PackageStatus {
        self.status.lock().unwrap().clone()
    }

    /// 是否正在打包（UI 禁用按钮用）
    pub fn is_busy(&self) -> bool {
        matches!(self.snapshot().state, PackageState::Running)
    }

    /// Drop / 关窗调用：置取消标志并结束 pip 进程树
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.child.lock() {
            if let Some(child) = slot.as_mut() {
                kill_tree(child);
            }
        }
    }
}

impl Drop for PackageHandle {
    fn drop(&mut self) {
        self.request_cancel();
    }
}

/// 递归收集目录下所有普通文件（不跳过任何子目录，用于 ROCm kernel-library 数据）
fn walk_all_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("cannot read {}: {}", dir.display(), e))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("cannot read {}: {}", dir.display(), e))?;
        let path = entry.path();
        if path.is_dir() {
            walk_all_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// 递归收集发布树文件（跳过 [`SKIP_DIRS`] 目录）
fn walk_tree_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("cannot read {}: {}", dir.display(), e))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("cannot read {}: {}", dir.display(), e))?;
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk_tree_files(&path, out)?;
            }
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn join_rel_parts(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// `package_release.py::members(root, windows=True)` 的 Rust 实现：可执行文件、必需文件、
/// tools、发布树（跳过 `__pycache__` / `tests` / `img` / `community` / `assets` 与 `.pyc`）
fn package_members(root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    for name in EXECUTABLES {
        let rel = format!("bin/{name}.exe");
        let path = root.join(&rel);
        if !path.is_file() {
            return Err(format!("{} is missing; build first", path.display()));
        }
        out.push((path, rel));
    }
    for rel in FILES.iter().chain(TOOLS.iter()) {
        let path = root.join(rel);
        if !path.is_file() {
            return Err(format!("{} is missing", path.display()));
        }
        out.push((path, rel.to_string()));
    }
    for tree in TREES {
        let base = root.join(tree);
        if !base.is_dir() {
            return Err(format!("{} is missing", base.display()));
        }
        let mut files = Vec::new();
        walk_tree_files(&base, &mut files)?;
        files.sort();
        for path in files {
            let suffix = path
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            if SKIP_SUFFIXES.contains(&suffix.as_str()) {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("cannot relativize {}: {}", path.display(), e))?;
            out.push((path.clone(), join_rel_parts(rel)));
        }
    }
    Ok(out)
}

fn has_amdhip_dll(root: &Path) -> bool {
    fs::read_dir(root.join("bin"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.starts_with("amdhip64_") && name.ends_with(".dll") && entry.path().is_file()
        })
}

/// HIP SDK 根目录探测：`HIP_PATH` / `ROCM_PATH` → `C:\ROCm` → `C:\Program Files\AMD\ROCm\*`（版本倒序）
fn find_rocm_root() -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for var in ["HIP_PATH", "ROCM_PATH"] {
        if let Some(value) = std::env::var_os(var) {
            if !value.is_empty() {
                candidates.push(PathBuf::from(value));
            }
        }
    }
    candidates.push(PathBuf::from(r"C:\ROCm"));
    let amd = Path::new(r"C:\Program Files\AMD\ROCm");
    if amd.is_dir() {
        let mut dirs: Vec<PathBuf> = fs::read_dir(amd)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        candidates.extend(dirs);
    }
    for root in candidates {
        if has_amdhip_dll(&root) {
            return Ok(root);
        }
    }
    Err(
        "no HIP SDK found (looked for bin/amdhip64_*.dll in HIP_PATH, ROCM_PATH, C:\\ROCm and \
         C:\\Program Files\\AMD\\ROCm\\*); install the HIP SDK or set HIP_PATH"
            .to_string(),
    )
}

/// 收集要放进归档 `bin/` 的运行时文件：ROCm/HIP DLL、kernel-library 数据与 VC++ 运行库
fn runtime_members(rocm_root: &Path, vc_dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let rocm_bin = rocm_root.join("bin");
    let mut amdhip: Vec<PathBuf> = fs::read_dir(&rocm_bin)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            name.starts_with("amdhip64_") && name.ends_with(".dll") && path.is_file()
        })
        .collect();
    amdhip.sort();
    if amdhip.is_empty() {
        return Err(format!("no amdhip64_*.dll under {}", rocm_bin.display()));
    }
    let mut out = Vec::new();
    for src in amdhip {
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        out.push((src, format!("bin/{name}")));
    }
    for name in ROCM_RUNTIME_DLLS {
        let src = rocm_bin.join(name);
        if !src.is_file() {
            return Err(format!(
                "{} is missing; {} is not a complete HIP SDK \
                 (install the HIP Runtime, HIP Devel, rocBLAS and hipBLASLt components)",
                src.display(),
                rocm_root.display()
            ));
        }
        out.push((src, format!("bin/{name}")));
    }
    for name in ROCM_RUNTIME_DIRS {
        let base = rocm_bin.join(name);
        if !base.is_dir() {
            return Err(format!(
                "{} is missing; {} is not a complete HIP SDK \
                 (install the rocBLAS and hipBLASLt components)",
                base.display(),
                rocm_root.display()
            ));
        }
        let mut files = Vec::new();
        walk_all_files(&base, &mut files)?;
        files.sort();
        for path in files {
            let rel = path
                .strip_prefix(&rocm_bin)
                .map_err(|e| format!("cannot relativize {}: {}", path.display(), e))?;
            out.push((path.clone(), format!("bin/{}", join_rel_parts(rel))));
        }
    }
    for name in VC_RUNTIME_DLLS {
        let src = vc_dir.join(name);
        if !src.is_file() {
            return Err(format!(
                "{} is missing; install the VC++ 2015-2022 x64 Redistributable",
                src.display()
            ));
        }
        out.push((src, format!("bin/{name}")));
    }
    Ok(out)
}

fn download_to_file(
    agent: &ureq::Agent,
    url: &str,
    part: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut response = agent
        .get(url)
        .header("User-Agent", crate::net_proxy::USER_AGENT)
        .call()
        .map_err(|e| e.to_string())?;
    let file = File::create(part).map_err(|e| format!("cannot create {}: {}", part.display(), e))?;
    let mut writer = std::io::BufWriter::with_capacity(256 * 1024, file);
    let mut reader = response.body_mut().as_reader();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("packaging cancelled".to_string());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("read failed: {}", e))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("write failed: {}", e))?;
    }
    writer
        .flush()
        .map_err(|e| format!("write failed: {}", e))?;
    Ok(())
}

/// 获取（并校验 SHA-256）官方 Python 3.12 embeddable zip，缓存在 `cache_dir`
fn ensure_embed_zip(
    cache_dir: &Path,
    cancel: &AtomicBool,
    log: &BuildLog,
) -> Result<PathBuf, String> {
    let target = cache_dir.join(format!("python-{PYTHON_VERSION}-embed-amd64.zip"));
    if target.is_file() && sha256_file(&target).ok().as_deref() == Some(PYTHON_EMBED_SHA256) {
        return Ok(target);
    }
    fs::create_dir_all(cache_dir)
        .map_err(|e| format!("cannot create {}: {}", cache_dir.display(), e))?;
    let agent = crate::net_proxy::build_agent();
    let mut errors: Vec<String> = Vec::new();
    for template in PYTHON_EMBED_URLS {
        let url = template.replace("{v}", PYTHON_VERSION);
        let part = target.with_file_name(format!(
            "{}.part",
            target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ));
        log.push(LogLevel::Info, format!("package: downloading {}", url));
        let attempt = download_to_file(&agent, &url, &part, cancel).and_then(|_| {
            let got = sha256_file(&part)?;
            if got != PYTHON_EMBED_SHA256 {
                return Err(format!("sha256 mismatch: got {}", got));
            }
            fs::rename(&part, &target)
                .map_err(|e| format!("cannot move {} to {}: {}", part.display(), target.display(), e))
        });
        match attempt {
            Ok(()) => return Ok(target),
            Err(err) => {
                let _ = fs::remove_file(&part);
                if cancel.load(Ordering::SeqCst) {
                    return Err("packaging cancelled".to_string());
                }
                errors.push(format!("{}: {}", url, err));
            }
        }
    }
    Err(format!(
        "could not download the Python embeddable package:\n  {}",
        errors.join("\n  ")
    ))
}

/// 逐行读取子进程输出：追加进构建日志，并可选留存文本（pip 失败信息 / 进程输出）
fn spawn_line_reader(
    pipe: impl Read + Send + 'static,
    log: BuildLog,
    sink: Option<Arc<Mutex<Vec<String>>>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut buf: Vec<u8> = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\r', '\n'])
                        .to_string();
                    if line.is_empty() {
                        continue;
                    }
                    log.push(LogLevel::Info, line.clone());
                    if let Some(sink) = &sink {
                        if let Ok(mut lines) = sink.lock() {
                            lines.push(line);
                        }
                    }
                }
            }
        }
    })
}

/// 用 pip 为 requirements.txt 解析并下载 CPython 3.12 / win_amd64 的 wheel 到缓存目录
fn ensure_wheelhouse(
    settings: &AppSettings,
    root: &Path,
    cache_dir: &Path,
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    log: &BuildLog,
) -> Result<PathBuf, String> {
    let req = root.join("requirements.txt");
    let req_bytes = fs::read(&req).map_err(|e| format!("cannot read {}: {}", req.display(), e))?;
    let req_hash = sha256_bytes(&req_bytes);
    let key = &req_hash[..12];
    let wheelhouse = cache_dir.join(format!(
        "wheels-{PYTHON_VERSION}-cp312-win_amd64-{key}"
    ));
    let marker = wheelhouse.join(".complete");
    let has_wheel = fs::read_dir(&wheelhouse)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("whl"))
        });
    if marker.is_file() && has_wheel {
        return Ok(wheelhouse);
    }
    fs::create_dir_all(&wheelhouse)
        .map_err(|e| format!("cannot create {}: {}", wheelhouse.display(), e))?;

    let python = find_python(settings, root)?;
    log.push(
        LogLevel::Info,
        format!(
            "package: collecting server wheels with pip (cache: {})",
            wheelhouse.display()
        ),
    );
    let mut cmd = Command::new(&python.program);
    cmd.args(&python.prefix_args);
    cmd.arg("-m")
        .arg("pip")
        .arg("download")
        .arg("-r")
        .arg(&req)
        .arg("--dest")
        .arg(&wheelhouse)
        .args([
            "--only-binary=:all:",
            "--disable-pip-version-check",
            "--no-input",
        ])
        .args(WHEEL_TAGS);
    cmd.current_dir(root);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    crate::caldera::runtime::configure_command(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot run pip with {}: {}", python.program, e))?;

    let output_lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let mut readers = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        readers.push(spawn_line_reader(
            pipe,
            log.clone(),
            Some(Arc::clone(&output_lines)),
        ));
    }
    if let Some(pipe) = child.stderr.take() {
        readers.push(spawn_line_reader(
            pipe,
            log.clone(),
            Some(Arc::clone(&output_lines)),
        ));
    }
    *child_slot.lock().unwrap() = Some(child);
    let waited = wait_for_exit(cancel, child_slot);
    if let Ok(mut slot) = child_slot.lock() {
        *slot = None;
    }
    for reader in readers {
        let _ = reader.join();
    }
    if cancel.load(Ordering::SeqCst) {
        return Err("packaging cancelled".to_string());
    }
    let exit = waited?;
    if !exit.success() {
        let output = output_lines
            .lock()
            .map(|lines| lines.join("\n"))
            .unwrap_or_default();
        return Err(format!(
            "pip download failed (needs CPython 3.12 / win_amd64 wheels):\n{}",
            output
        ));
    }
    let mut wheels: Vec<String> = fs::read_dir(&wheelhouse)
        .map_err(|e| format!("cannot read {}: {}", wheelhouse.display(), e))?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("whl")) {
                Some(entry.file_name().to_string_lossy().to_string())
            } else {
                None
            }
        })
        .collect();
    wheels.sort();
    if wheels.is_empty() {
        return Err(format!(
            "pip produced no wheels in {}",
            wheelhouse.display()
        ));
    }
    let mut marker_text = wheels.join("\n");
    marker_text.push('\n');
    fs::write(&marker, marker_text).map_err(|e| format!("cannot write {}: {}", marker.display(), e))?;
    Ok(wheelhouse)
}

/// zip 内成员路径 → 解包后的相对路径（`None` 表示非运行所需，如 scripts/headers/data）
fn wheel_member(name: &str) -> Result<Option<String>, String> {
    let normalized = name.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|p| *p == "..") || parts[0].contains(':') {
        return Err(format!("unsafe wheel member path {:?}", name));
    }
    let parts = if parts.len() >= 3 && parts[0].ends_with(".data") {
        let kind = parts[1];
        if kind != "purelib" && kind != "platlib" {
            return Ok(None);
        }
        &parts[2..]
    } else {
        parts.as_slice()
    };
    if parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(parts.join("/")))
}

fn wheel_files(wheelhouse: &Path) -> Result<Vec<PathBuf>, String> {
    let mut wheels: Vec<PathBuf> = fs::read_dir(wheelhouse)
        .map_err(|e| format!("cannot read {}: {}", wheelhouse.display(), e))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("whl"))
        })
        .collect();
    wheels.sort();
    if wheels.is_empty() {
        return Err(format!("no .whl files in {}", wheelhouse.display()));
    }
    Ok(wheels)
}

/// 解包 wheel 到 `site`（仅 purelib/platlib 与根级包文件），返回归档相对路径（去重排序）
fn unpack_wheels(
    wheelhouse: &Path,
    site: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<String>, String> {
    let wheels = wheel_files(wheelhouse)?;
    let mut out: BTreeSet<String> = BTreeSet::new();
    for wheel in wheels {
        let wheel_name = wheel
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let file = File::open(&wheel)
            .map_err(|e| format!("bad wheel {}: cannot open: {}", wheel_name, e))?;
        let mut archive =
            ZipArchive::new(file).map_err(|e| format!("bad wheel {}: {}", wheel_name, e))?;
        for i in 0..archive.len() {
            if cancel.load(Ordering::SeqCst) {
                return Err("packaging cancelled".to_string());
            }
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("bad wheel {}: {}", wheel_name, e))?;
            if entry.is_dir() {
                continue;
            }
            let raw = entry
                .name()
                .map_err(|e| format!("bad wheel {}: {}", wheel_name, e))?
                .to_string();
            let rel = wheel_member(&raw).map_err(|e| format!("bad wheel {}: {}", wheel_name, e))?;
            let Some(rel) = rel else {
                continue;
            };
            let mut dst = site.to_path_buf();
            for part in rel.split('/') {
                dst.push(part);
            }
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
            }
            let mut f = File::create(&dst)
                .map_err(|e| format!("cannot create {}: {}", dst.display(), e))?;
            std::io::copy(&mut entry, &mut f)
                .map_err(|e| format!("cannot write {}: {}", dst.display(), e))?;
            out.insert(rel);
        }
    }
    Ok(out.into_iter().collect())
}

/// 解出 Python embeddable 到 `<stage>/.venv/Scripts`，写入 `python312._pth` 并安装 wheels；
/// 返回 `(stage 内文件, 归档路径)` 列表（含生成的 pth）
fn stage_python(
    embed_zip: &Path,
    wheelhouse: &Path,
    stage: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<(PathBuf, String)>, String> {
    let scripts = stage.join(".venv").join("Scripts");
    fs::create_dir_all(&scripts)
        .map_err(|e| format!("cannot create {}: {}", scripts.display(), e))?;
    let mut out: Vec<(PathBuf, String)> = Vec::new();

    let file = File::open(embed_zip)
        .map_err(|e| format!("cannot read {}: {}", embed_zip.display(), e))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("cannot read {}: {}", embed_zip.display(), e))?;
    let names: HashSet<String> = archive
        .file_names()
        .filter_map(|name| name.ok())
        .map(|name| name.into_owned())
        .collect();
    for required in ["python.exe", "python312.zip", "python312.dll"] {
        if !names.contains(required) {
            return Err(format!(
                "{} is not the Python {} embeddable package ({} is missing)",
                embed_zip.display(),
                PYTHON_VERSION,
                required
            ));
        }
    }
    for i in 0..archive.len() {
        if cancel.load(Ordering::SeqCst) {
            return Err("packaging cancelled".to_string());
        }
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("cannot read {}: {}", embed_zip.display(), e))?;
        if entry.is_dir() {
            continue;
        }
        let raw = entry
            .name()
            .map_err(|e| format!("cannot read {}: {}", embed_zip.display(), e))?
            .to_string();
        let rel = raw.replace('\\', "/");
        if rel.contains('/') || rel == "python312._pth" || rel.contains("..") {
            continue;
        }
        let dst = scripts.join(&rel);
        let mut f =
            File::create(&dst).map_err(|e| format!("cannot create {}: {}", dst.display(), e))?;
        std::io::copy(&mut entry, &mut f)
            .map_err(|e| format!("cannot write {}: {}", dst.display(), e))?;
        out.push((dst, format!(".venv/Scripts/{rel}")));
    }

    let pth = scripts.join("python312._pth");
    fs::write(&pth, PYTHON_PTH)
        .map_err(|e| format!("cannot write {}: {}", pth.display(), e))?;
    out.push((pth, ".venv/Scripts/python312._pth".to_string()));

    let site = scripts.join("Lib").join("site-packages");
    fs::create_dir_all(&site).map_err(|e| format!("cannot create {}: {}", site.display(), e))?;
    for rel in unpack_wheels(wheelhouse, &site, cancel)? {
        let mut dst = site.clone();
        for part in rel.split('/') {
            dst.push(part);
        }
        out.push((
            dst,
            format!(".venv/Scripts/Lib/site-packages/{}", rel),
        ));
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(out)
}

/// 临时暂存目录（Drop 时清理）
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_stage_dir() -> Result<(TempDirGuard, PathBuf), String> {
    let dir = std::env::temp_dir().join(format!(
        "caldera-package-stage-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot create {}: {}", dir.display(), e))?;
    Ok((TempDirGuard(dir.clone()), dir))
}

/// 写最终 zip（DEFLATE；每读完一块检查取消）
fn write_archive(
    archive_path: &Path,
    top: &str,
    entries: &[(PathBuf, String)],
    cancel: &AtomicBool,
) -> Result<(), String> {
    let file = File::create(archive_path)
        .map_err(|e| format!("cannot create {}: {}", archive_path.display(), e))?;
    let mut writer = ZipWriter::new(std::io::BufWriter::with_capacity(256 * 1024, file));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(false);
    let mut buf = vec![0u8; 256 * 1024];
    for (src, rel) in entries {
        if cancel.load(Ordering::SeqCst) {
            return Err("packaging cancelled".to_string());
        }
        writer
            .start_file(format!("{}/{}", top, rel), options)
            .map_err(|e| format!("cannot write {}: {}", archive_path.display(), e))?;
        let mut input = BufReader::with_capacity(
            256 * 1024,
            File::open(src).map_err(|e| format!("cannot open {}: {}", src.display(), e))?,
        );
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("packaging cancelled".to_string());
            }
            let n = input
                .read(&mut buf)
                .map_err(|e| format!("cannot read {}: {}", src.display(), e))?;
            if n == 0 {
                break;
            }
            writer
                .write_all(&buf[..n])
                .map_err(|e| format!("cannot write {}: {}", archive_path.display(), e))?;
        }
    }
    let mut inner = writer
        .finish()
        .map_err(|e| format!("cannot finish {}: {}", archive_path.display(), e))?;
    inner
        .flush()
        .map_err(|e| format!("cannot flush {}: {}", archive_path.display(), e))?;
    Ok(())
}

/// 后台打包流程：bin 校验 → 解析 tag → 收集源码树/运行时 → 获取 Python/wheels → 解包暂存 → 写 zip
fn run_package(
    cancel: &AtomicBool,
    child_slot: &Mutex<Option<Child>>,
    log: &BuildLog,
    settings: &AppSettings,
) -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err("embedded Python packaging is only supported on Windows".to_string());
    }
    log.push(
        LogLevel::Info,
        format!(
            "===== embedded Python packaging started {} =====",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        ),
    );

    let root = std::path::absolute(build_root(settings)).unwrap_or_else(|_| build_root(settings));
    if !bin_complete_in(&root) {
        return Err(format!(
            "bin/ is incomplete under {}; build first",
            root.join("bin").display()
        ));
    }
    let tag = resolve_tag(&root, settings)?;
    let files = package_members(&root)?;
    let rocm_root = find_rocm_root()?;
    let runtime = runtime_members(&rocm_root, &default_vc_dir())?;
    let out_dir = root.join(DIST_DIR_NAME);
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("cannot create {}: {}", out_dir.display(), e))?;
    log.push(
        LogLevel::Info,
        format!(
            "package: HIP SDK {}, tag {}, root {}, out {}",
            rocm_root.display(),
            tag,
            root.display(),
            out_dir.display()
        ),
    );

    let cache_dir = default_cache_dir();
    let embed_zip = ensure_embed_zip(&cache_dir, cancel, log)?;
    let wheelhouse = ensure_wheelhouse(settings, &root, &cache_dir, cancel, child_slot, log)?;
    let (_stage, stage_dir) = make_stage_dir()?;
    let python_files = stage_python(&embed_zip, &wheelhouse, &stage_dir, cancel)?;

    let mut all: Vec<(PathBuf, String)> = Vec::with_capacity(files.len() + runtime.len() + python_files.len());
    all.extend(files.iter().cloned());
    all.extend(runtime.iter().cloned());
    all.extend(python_files.iter().cloned());
    let mut seen: HashSet<&str> = HashSet::new();
    for (_, rel) in &all {
        if !seen.insert(rel.as_str()) {
            return Err(format!("duplicate archive member {}", rel));
        }
    }

    let top = format!("{ARCHIVE_PREFIX}-{tag}-windows-x64-hip");
    let archive_path = out_dir.join(format!("{top}.zip"));
    let write_result = write_archive(&archive_path, &top, &all, cancel);
    if let Err(err) = write_result {
        let _ = fs::remove_file(&archive_path);
        return Err(err);
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&archive_path);
        return Err("packaging cancelled".to_string());
    }
    let size_mb = fs::metadata(&archive_path)
        .map(|m| m.len() as f64 / 1024.0 / 1024.0)
        .unwrap_or(0.0);
    let summary = format!(
        "package: HIP SDK {}; bundled {} runtime files, {} tree files, {} Python files; {:.1} MiB",
        rocm_root.display(),
        runtime.len(),
        files.len(),
        python_files.len(),
        size_mb
    );
    log.push(LogLevel::Info, summary);
    log.push(
        LogLevel::Info,
        format!("package archive: {}", archive_path.display()),
    );
    Ok(archive_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "caldera_package_test_{}_{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_cmake_version_reads_project_line() {
        let text = "cmake_minimum_required(VERSION 3.24)\n  project(basalt VERSION 0.7.3 LANGUAGES C CXX HIP)\n";
        assert_eq!(parse_cmake_version(text).as_deref(), Some("0.7.3"));
        assert_eq!(parse_cmake_version("project(basalt VERSION 1.2 LANGUAGES C)"), None);
        assert_eq!(parse_cmake_version("no project line"), None);
    }

    #[test]
    fn resolve_tag_prefers_matching_tag_and_else_derives_from_cmake() {
        let root = temp_root("tag");
        fs::write(
            root.join("CMakeLists.txt"),
            "project(basalt VERSION 0.7.3 LANGUAGES C CXX HIP)\n",
        )
        .unwrap();

        let mut settings = AppSettings::default();
        settings.build_tag = String::new();
        assert_eq!(resolve_tag(&root, &settings).unwrap(), "v0.7.3");

        settings.build_tag = "v0.7.3".to_string();
        assert_eq!(resolve_tag(&root, &settings).unwrap(), "v0.7.3");

        settings.build_tag = "v0.7.3-rc1".to_string();
        assert_eq!(resolve_tag(&root, &settings).unwrap(), "v0.7.3-rc1");

        // 与 CMake 版本不匹配或非 v 前缀的 Tag 回退到 CMake 版本
        settings.build_tag = "v0.6.0".to_string();
        assert_eq!(resolve_tag(&root, &settings).unwrap(), "v0.7.3");
        settings.build_tag = "0.7.3".to_string();
        assert_eq!(resolve_tag(&root, &settings).unwrap(), "v0.7.3");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bin_complete_requires_all_three_executables() {
        let root = temp_root("bin");
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        assert!(!bin_complete_in(&root));

        fs::write(bin.join(REQUIRED_BINARIES[0]), b"").unwrap();
        fs::write(bin.join(REQUIRED_BINARIES[1]), b"").unwrap();
        assert!(!bin_complete_in(&root));

        fs::write(bin.join(REQUIRED_BINARIES[2]), b"").unwrap();
        assert!(bin_complete_in(&root));

        let mut settings = AppSettings::default();
        settings.build_work_dir = root.display().to_string();
        assert!(bin_complete(&settings));
        assert_eq!(dist_dir(&settings), root.join(DIST_DIR_NAME));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn python_version_parser_accepts_3_12_and_newer() {
        assert_eq!(parse_major_minor("Python 3.13.14"), Some((3, 13)));
        assert_eq!(parse_major_minor("Python 3.12.10"), Some((3, 12)));
        assert_eq!(parse_major_minor("Python 3.11.9"), Some((3, 11)));
        assert!(python_version_ok("Python 3.13.14"));
        assert!(python_version_ok("Python 3.12.0"));
        assert!(!python_version_ok("Python 3.11.9"));
        assert!(!python_version_ok("Python 3.9.13"));
        assert_eq!(parse_major_minor("no version"), None);
    }

    #[test]
    fn sha256_matches_known_vector() {
        let bytes = b"abc";
        assert_eq!(
            sha256_bytes(bytes),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let root = temp_root("sha");
        let path = root.join("abc.bin");
        fs::write(&path, bytes).unwrap();
        assert_eq!(sha256_file(&path).unwrap(), sha256_bytes(bytes));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn wheel_member_filters_scripts_and_rejects_unsafe_paths() {
        assert_eq!(
            wheel_member("numpy/core/multiarray.pyd").unwrap().as_deref(),
            Some("numpy/core/multiarray.pyd")
        );
        assert_eq!(
            wheel_member("pkg-1.0.data/purelib/pkg/mod.py").unwrap().as_deref(),
            Some("pkg/mod.py")
        );
        assert_eq!(
            wheel_member("pkg-1.0.data/scripts/tool.exe").unwrap(),
            None
        );
        assert!(wheel_member("../evil.py").is_err());
        assert!(wheel_member("C:/evil.py").is_err());
        assert!(wheel_member("").is_err());
    }

    #[test]
    fn package_members_applies_release_layout_rules() {
        let root = temp_root("members");
        fs::create_dir_all(root.join("bin")).unwrap();
        for exe in ["basalt.exe", "basalt-bench.exe", "basalt-vision.exe"] {
            fs::write(root.join("bin").join(exe), b"").unwrap();
        }
        for rel in FILES.iter().chain(TOOLS.iter()) {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        for tree in TREES {
            fs::create_dir_all(root.join(tree)).unwrap();
        }
        for rel in [
            "serve/server.py",
            "serve/__pycache__/x.pyc",
            "docs/readme.md",
            "docs/assets/logo.png",
            "docs/img/pic.png",
            "serve/tests/test_x.py",
        ] {
            let path = root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }

        let members = package_members(&root).unwrap();
        let names: Vec<&str> = members.iter().map(|(_, rel)| rel.as_str()).collect();
        assert!(names.contains(&"bin/basalt.exe"));
        assert!(names.contains(&"requirements.txt"));
        assert!(names.contains(&"tools/tokenizer.py"));
        assert!(names.contains(&"serve/server.py"));
        assert!(names.contains(&"docs/readme.md"));
        assert!(!names.iter().any(|n| n.contains("__pycache__")));
        assert!(!names.iter().any(|n| n.contains("docs/assets/")));
        assert!(!names.iter().any(|n| n.contains("docs/img/")));
        assert!(!names.iter().any(|n| n.contains("tests/")));
        assert!(!names.iter().any(|n| n.ends_with(".pyc")));
        let _ = fs::remove_dir_all(&root);
    }

    /// 手动端到端冒烟测试：`CALDERA_PACKAGE_SMOKE_ROOT=<源码树> cargo test --offline manual_smoke_packaging -- --ignored --nocapture`
    #[test]
    #[ignore = "manual smoke test: set CALDERA_PACKAGE_SMOKE_ROOT to a built Caldera tree"]
    fn manual_smoke_packaging() {
        let Ok(root) = std::env::var("CALDERA_PACKAGE_SMOKE_ROOT") else {
            return;
        };
        let mut settings = AppSettings::default();
        settings.build_work_dir = root;
        let log = BuildLog::default();
        let handle = PackageHandle::new(log);
        handle.start(&settings);
        loop {
            match handle.snapshot().state {
                PackageState::Running => thread::sleep(std::time::Duration::from_millis(100)),
                PackageState::Done(path) => {
                    assert!(path.is_file(), "archive missing: {}", path.display());
                    eprintln!("archive: {}", path.display());
                    break;
                }
                PackageState::Failed(err) => panic!("packaging failed: {}", err),
                PackageState::Idle => panic!("packaging cancelled"),
            }
        }
    }
}
