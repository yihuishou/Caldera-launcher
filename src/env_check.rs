//! 编译环境检测模块（Caldera / Basalt 源码编译前置条件，依据仓库根目录
//! `build-environment.md`）。
//!
//! 目标：在「编译」页开始编译前，核对 Caldera（basalt）源码构建所需的工具链与
//! 系统环境：
//! - 通用必需：CPU x86-64 / AVX2、CMake（≥ 3.24）、Ninja、Clang / Clang++；
//! - Windows 必需：Visual Studio MSVC C++ 工具链、Windows SDK（`rc.exe`）、
//!   VS 开发者环境（`vcvars64.bat` 可自动加载，或当前进程已有 `INCLUDE` / `LIB`）；
//! - Linux 必需：GCC / G++（≥ 13）；
//! - 必需：ROCm / HIP SDK（`hipcc`）、Git、Python（≥ 3.12）。
//!
//! 探测统一以「版本命令」判定可用性：直接调用工具读取输出；版本低于文档下限时
//! 返回 [`Probe::Outdated`]（UI 标记「版本过低」且视为必需项未满足）。
//! 全部探测走后台线程（Handle 模式，对齐 `build::CloneHandle` / `build::BuildHandle`）：
//! `Arc<AtomicBool>` 取消标志 + `Arc<Mutex<Status>>` 共享状态 + worker 线程；
//! UI 每帧 `snapshot()` 轮询，关闭时 `request_cancel()`。组件名一律存 [`i18n::Key`]，
//! 渲染时再 `i18n::t()` 解析（语言切换实时生效）。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};

use crate::i18n::Key;

/// 单个组件的探测结果
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    /// 已找到且满足最低版本要求：`version` 为版本描述（可能为空），`path` 为可执行文件或安装根路径
    Found { version: String, path: PathBuf },
    /// 已找到但版本低于文档要求（如 CMake < 3.24、Python < 3.12）：视为必需项未满足
    Outdated {
        version: String,
        path: PathBuf,
        /// 最低版本要求（如 `3.24`）
        min: String,
    },
    /// 未找到
    Missing,
}

impl Probe {
    /// 是否可用（找到且版本达标）
    pub fn is_found(&self) -> bool {
        matches!(self, Probe::Found { .. })
    }

    /// 是否找到但版本过低
    pub fn is_outdated(&self) -> bool {
        matches!(self, Probe::Outdated { .. })
    }
}

/// 本机最新的 Visual Studio 安装信息（要求 MSVC x64 工具链组件）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VsInstall {
    /// 安装根目录（vswhere `installationPath`）
    pub install_path: PathBuf,
    /// 展示用版本串（`displayName (installationVersion)`）
    pub version: String,
    /// `VC\Auxiliary\Build\vcvars64.bat`，编译前用它加载 INCLUDE/LIB/PATH
    pub vcvars64: PathBuf,
}

/// 单个检测项结果（供 UI 逐行渲染）
#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    /// 组件名（i18n 键，渲染时 `t()`）
    pub key: Key,
    /// 是否必需：必需项缺失 → 整体不可编译；可选项缺失仅提示
    pub required: bool,
    /// 探测结果
    pub probe: Probe,
}

impl CheckResult {
    /// 该项是否可用（版本达标）
    pub fn is_found(&self) -> bool {
        self.probe.is_found()
    }
}

/// CPU（x86-64 / AVX2）检测项的稳定 id
pub const ID_CPU: &str = "cpu";

/// git 检测项的稳定 id（供 UI 判定依赖 git 的功能是否可用）
pub const ID_GIT: &str = "git";

/// Clang / Clang++ 检测项的稳定 id
pub const ID_CLANG: &str = "clang";

/// Windows MSVC 工具链检测项的稳定 id
pub const ID_MSVC: &str = "msvc";

/// Windows SDK（rc.exe）检测项的稳定 id
pub const ID_WINDOWS_SDK: &str = "winsdk";

/// Windows VS 开发者环境（vcvars64 / INCLUDE+LIB）检测项的稳定 id
pub const ID_VS_ENV: &str = "vs-env";

/// Linux GCC / G++ 检测项的稳定 id
pub const ID_GCC: &str = "gcc";

/// ROCm 工具包检测项的稳定 id（供 UI 判定 ROCm / HIP SDK 相关能力是否可用）
pub const ID_ROCM: &str = "rocm";

/// Ninja 检测项的稳定 id
pub const ID_NINJA: &str = "ninja";

/// RCCL 检测项的稳定 id（旧版 llama.cpp 编译开关兼容保留；当前环境检测不再探测）
pub const ID_RCCL: &str = "rccl";

/// NCCL 检测项的稳定 id（旧版 llama.cpp 编译开关兼容保留；当前环境检测不再探测）
pub const ID_NCCL: &str = "nccl";

/// 组件稳定 id（配置序列化用，勿轻易改动）
fn key_id(key: Key) -> Option<&'static str> {
    match key {
        Key::EnvCheckCpu => Some(ID_CPU),
        Key::EnvCheckGit => Some(ID_GIT),
        Key::EnvCheckClang => Some(ID_CLANG),
        Key::EnvCheckMsvc => Some(ID_MSVC),
        Key::EnvCheckWindowsSdk => Some(ID_WINDOWS_SDK),
        Key::EnvCheckVsEnv => Some(ID_VS_ENV),
        Key::EnvCheckGcc => Some(ID_GCC),
        Key::EnvCheckCmake => Some("cmake"),
        Key::EnvCheckCompiler => Some("compiler"),
        Key::EnvCheckNinja => Some(ID_NINJA),
        Key::EnvCheckPython => Some("python"),
        Key::EnvCheckRocm => Some(ID_ROCM),
        Key::EnvCheckRccl => Some(ID_RCCL),
        Key::EnvCheckNccl => Some(ID_NCCL),
        _ => None,
    }
}

/// 稳定 id → 组件名 i18n 键（展示用）。保留旧版 id（`compiler` / `rccl` / `nccl`）
/// 以便读取旧配置中落盘的检测条目。
pub fn id_to_key(id: &str) -> Option<Key> {
    match id {
        ID_CPU => Some(Key::EnvCheckCpu),
        "git" => Some(Key::EnvCheckGit),
        ID_CLANG => Some(Key::EnvCheckClang),
        ID_MSVC => Some(Key::EnvCheckMsvc),
        ID_WINDOWS_SDK => Some(Key::EnvCheckWindowsSdk),
        ID_VS_ENV => Some(Key::EnvCheckVsEnv),
        ID_GCC => Some(Key::EnvCheckGcc),
        "cmake" => Some(Key::EnvCheckCmake),
        "compiler" => Some(Key::EnvCheckCompiler),
        ID_NINJA => Some(Key::EnvCheckNinja),
        "python" => Some(Key::EnvCheckPython),
        ID_ROCM => Some(Key::EnvCheckRocm),
        ID_RCCL => Some(Key::EnvCheckRccl),
        ID_NCCL => Some(Key::EnvCheckNccl),
        _ => None,
    }
}

/// 可序列化的检测结果条目（落盘存配置，供下次启动展示）。
///
/// 存稳定 `id` 而非 [`i18n::Key`]：Key 是编译期枚举、不可序列化且可能变动。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnvCheckEntry {
    pub id: String,
    pub required: bool,
    pub found: bool,
    pub version: String,
    pub path: String,
    /// 已安装但版本低于要求（`found` 为 false）
    pub outdated: bool,
    /// 最低版本要求（仅 `outdated` 时有值）
    pub min: String,
}

/// 把一次检测结果转为可落盘的条目列表
pub fn to_entries(results: &[CheckResult]) -> Vec<EnvCheckEntry> {
    results
        .iter()
        .filter_map(|r| {
            key_id(r.key).map(|id| {
                let (version, path, outdated, min) = match &r.probe {
                    Probe::Found { version, path } => {
                        (version.clone(), path.to_string_lossy().into_owned(), false, String::new())
                    }
                    Probe::Outdated { version, path, min } => (
                        version.clone(),
                        path.to_string_lossy().into_owned(),
                        true,
                        min.clone(),
                    ),
                    Probe::Missing => (String::new(), String::new(), false, String::new()),
                };
                EnvCheckEntry {
                    id: id.to_string(),
                    required: r.required,
                    found: r.is_found(),
                    version,
                    path,
                    outdated,
                    min,
                }
            })
        })
        .collect()
}

/// 检测整体状态
#[derive(Clone, Debug, PartialEq, Default)]
pub enum EnvCheckState {
    /// 空闲（初始 / 已取消）
    #[default]
    Idle,
    /// 进行中
    Running,
    /// 完成，携带全部检测项结果
    Done(Vec<CheckResult>),
}

/// 检测状态快照（UI 每帧轮询）
#[derive(Clone, Debug, Default)]
pub struct EnvCheckStatus {
    pub state: EnvCheckState,
}

/// 后台检测控制句柄（模式对齐 build::CloneHandle）
pub struct EnvCheckHandle {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<EnvCheckStatus>>,
    worker: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl Default for EnvCheckHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl EnvCheckHandle {
    pub fn new() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new(EnvCheckStatus::default())),
            worker: Arc::new(Mutex::new(None)),
        }
    }

    /// 启动后台检测；进行中时忽略（防重复点击）
    pub fn run(&self) {
        if self.is_busy() {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        self.status.lock().unwrap().state = EnvCheckState::Running;

        let cancel = Arc::clone(&self.cancel);
        let status = Arc::clone(&self.status);
        let handle = thread::spawn(move || {
            let results = run_checks(|| cancel.load(Ordering::SeqCst));
            let mut st = status.lock().unwrap();
            // 被取消则回到 Idle，而非展示半份结果
            st.state = if cancel.load(Ordering::SeqCst) {
                EnvCheckState::Idle
            } else {
                EnvCheckState::Done(results)
            };
        });
        *self.worker.lock().unwrap() = Some(handle);
    }

    /// 返回当前状态快照
    pub fn snapshot(&self) -> EnvCheckStatus {
        self.status.lock().unwrap().clone()
    }

    /// 是否正在检测（UI 禁用按钮用）
    pub fn is_busy(&self) -> bool {
        matches!(self.snapshot().state, EnvCheckState::Running)
    }

    /// Drop / 关窗调用，协作取消
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
}

/// 同步执行一次完整检测（不经过后台线程；供测试/命令行场景）
pub fn check_now() -> Vec<CheckResult> {
    run_checks(|| false)
}

/// 依次执行全部探测；`is_cancelled` 为真则提前中止。
fn run_checks(is_cancelled: impl Fn() -> bool) -> Vec<CheckResult> {
    let mut results = Vec::new();
    for req in requirements() {
        if is_cancelled() {
            return results;
        }
        results.push(CheckResult {
            key: req.key,
            required: req.required,
            probe: (req.probe)(),
        });
    }
    results
}

/// 所有必需项是否都已找到
pub fn all_required_found(results: &[CheckResult]) -> bool {
    results
        .iter()
        .filter(|r| r.required)
        .all(CheckResult::is_found)
}

/// 当前平台检测清单的 `(稳定 id, 是否必需)`（UI 测试与结果核对用）
pub fn requirement_ids() -> Vec<(&'static str, bool)> {
    requirements()
        .into_iter()
        .filter_map(|r| key_id(r.key).map(|id| (id, r.required)))
        .collect()
}

/// 按当前平台检测清单校正已落盘条目的 `required` 标记。
///
/// 清单变更（如 Git / ROCm / Python 改为必需）后，旧配置里保存的条目在下次检测前
/// 也能按最新清单展示必需/可选标签。
pub fn normalize_required_entries(entries: &mut [EnvCheckEntry]) {
    let current = requirement_ids();
    for entry in entries {
        if let Some((_, required)) = current.iter().find(|(id, _)| *id == entry.id) {
            entry.required = *required;
        }
    }
}

/// 所有必需项是否都已找到（按已落盘的检测条目判定）。
///
/// 逐个核对「当前平台清单」中的全部必需项 id：旧版本保存的结果缺少新检测项时
/// 一律视为未就绪（避免沿用旧清单误判为齐全）；空条目同样视为未就绪。
pub fn all_required_found_entries(entries: &[EnvCheckEntry]) -> bool {
    let expected: Vec<&str> = requirements()
        .iter()
        .filter(|r| r.required)
        .filter_map(|r| key_id(r.key))
        .collect();
    !expected.is_empty()
        && expected
            .iter()
            .all(|id| entries.iter().any(|e| e.id == *id && e.found))
}

/// 检测项定义：组件名 + 是否必需 + 探测函数
struct Requirement {
    key: Key,
    required: bool,
    probe: fn() -> Probe,
}

/// 平台检测清单（依据 build-environment.md）：
/// - 必需：CPU x86-64 / AVX2、CMake（≥ 3.24）、Ninja、Clang / Clang++；
///   Windows 另需 VS 2022 MSVC 工具链、Windows SDK（rc.exe）、VS 开发者环境
///   （INCLUDE / LIB）；Linux 另需 GCC / G++（≥ 13）；
///   另需 ROCm / HIP SDK（`hipcc`）、Git、Python（≥ 3.12）。
fn requirements() -> Vec<Requirement> {
    let mut reqs = vec![
        Requirement {
            key: Key::EnvCheckCpu,
            required: true,
            probe: probe_cpu_avx2,
        },
        Requirement {
            key: Key::EnvCheckCmake,
            required: true,
            probe: probe_cmake,
        },
        Requirement {
            key: Key::EnvCheckNinja,
            required: true,
            probe: probe_ninja,
        },
        Requirement {
            key: Key::EnvCheckClang,
            required: true,
            probe: probe_clang,
        },
    ];

    #[cfg(windows)]
    {
        reqs.push(Requirement {
            key: Key::EnvCheckMsvc,
            required: true,
            probe: probe_msvc,
        });
        reqs.push(Requirement {
            key: Key::EnvCheckWindowsSdk,
            required: true,
            probe: probe_windows_sdk,
        });
        reqs.push(Requirement {
            key: Key::EnvCheckVsEnv,
            required: true,
            probe: probe_vs_env,
        });
    }

    #[cfg(target_os = "linux")]
    {
        reqs.push(Requirement {
            key: Key::EnvCheckGcc,
            required: true,
            probe: probe_gcc,
        });
    }

    reqs.push(Requirement {
        key: Key::EnvCheckRocm,
        required: true,
        probe: probe_rocm,
    });
    reqs.push(Requirement {
        key: Key::EnvCheckGit,
        required: true,
        probe: probe_git,
    });
    reqs.push(Requirement {
        key: Key::EnvCheckPython,
        required: true,
        probe: probe_python,
    });
    reqs
}

/// CPU：x86-64 且支持 AVX2（有 AVX-512 时自动使用）
fn probe_cpu_avx2() -> Probe {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx2") {
            let version = if std::arch::is_x86_feature_detected!("avx512f") {
                "x86-64 (AVX2 + AVX-512)".to_string()
            } else {
                "x86-64 (AVX2)".to_string()
            };
            return Probe::Found {
                version,
                path: PathBuf::new(),
            };
        }
    }
    Probe::Missing
}

/// CMake：要求 ≥ 3.24
fn probe_cmake() -> Probe {
    probe_tool_min("cmake", &["--version"], (3, 24), "3.24")
}

/// Ninja：预设默认生成器，必需
fn probe_ninja() -> Probe {
    probe_tool("ninja", &["--version"])
}

/// Clang / Clang++：C、C++、HIP 必须统一使用 Clang，两者需同时可用
fn probe_clang() -> Probe {
    let clang = resolve_tool_path("clang");
    let clangxx = resolve_tool_path("clang++");
    let Some(clang_version) = probe_version(&clang, &["--version"]) else {
        return Probe::Missing;
    };
    let Some(cxx_version) = probe_version(&clangxx, &["--version"]) else {
        return Probe::Missing;
    };
    let version = if cxx_version.is_empty() {
        clang_version
    } else {
        cxx_version
    };
    Probe::Found {
        version,
        path: clangxx,
    }
}

/// Windows：定位本机最新的 Visual Studio 安装（MSVC x64 工具链，官方 vswhere.exe）
#[cfg(windows)]
pub fn locate_vs_install() -> Option<VsInstall> {
    let vswhere = vswhere_path()?;

    let json = command_output_text(
        &vswhere,
        &[
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-format",
            "json",
        ],
    )
    .unwrap_or_default();
    if let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&json)
    {
        if let Some(obj) = items.first() {
            let install = json_str(obj, "installationPath");
            if !install.is_empty() {
                let version = json_str(obj, "installationVersion");
                let display = json_str(obj, "displayName");
                let version = match (display.is_empty(), version.is_empty()) {
                    (false, false) => format!("{} ({})", display, version),
                    (false, true) => display,
                    (true, false) => version,
                    (true, true) => String::new(),
                };
                let install_path = PathBuf::from(install);
                let vcvars64 = install_path
                    .join("VC")
                    .join("Auxiliary")
                    .join("Build")
                    .join("vcvars64.bat");
                return Some(VsInstall {
                    install_path,
                    version,
                    vcvars64,
                });
            }
        }
    }

    // 兼容不支持 -format json 的旧版 vswhere：退回纯路径查询
    let install = command_output_text(
        &vswhere,
        &[
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ],
    )
    .and_then(|text| first_nonempty_line(&text))
    .unwrap_or_default();
    if install.is_empty() {
        None
    } else {
        let install_path = PathBuf::from(install);
        let vcvars64 = install_path
            .join("VC")
            .join("Auxiliary")
            .join("Build")
            .join("vcvars64.bat");
        Some(VsInstall {
            install_path,
            version: String::new(),
            vcvars64,
        })
    }
}

/// Windows：MSVC C++ 工具链（用官方 vswhere.exe 定位，取最新安装的 VS）
#[cfg(windows)]
fn probe_msvc() -> Probe {
    match locate_vs_install() {
        Some(vs) => Probe::Found {
            version: vs.version,
            path: vs.install_path,
        },
        None => Probe::Missing,
    }
}

/// Windows：`vswhere.exe` 位置（VS Installer 自带，位于 `Program Files (x86)` 等目录）
#[cfg(windows)]
fn vswhere_path() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .map(|base| {
            base.join("Microsoft Visual Studio")
                .join("Installer")
                .join("vswhere.exe")
        })
        .find(|p| p.is_file())
}

#[cfg(windows)]
fn json_str(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Windows：Windows SDK（定位 `rc.exe`，避免 `No CMAKE_RC_COMPILER could be found`）
#[cfg(windows)]
fn probe_windows_sdk() -> Probe {
    match find_rc_exe() {
        Some((version, path)) => Probe::Found { version, path },
        None => Probe::Missing,
    }
}

#[cfg(windows)]
fn find_rc_exe() -> Option<(String, PathBuf)> {
    let from_path = which_on_path("rc.exe").or_else(|| which_on_path("rc"));
    if let Some(path) = from_path {
        return Some((sdk_version_for(&path), path));
    }
    if let Some(ver_bin) = std::env::var_os("WindowsSdkVerBinPath").map(PathBuf::from) {
        for cand in [ver_bin.join("x64").join("rc.exe"), ver_bin.join("rc.exe")] {
            if cand.is_file() {
                return Some((sdk_version_for(&cand), cand));
            }
        }
    }
    if let Some(sdk_dir) = std::env::var_os("WindowsSdkDir").map(PathBuf::from) {
        if let Some(found) = best_sdk_rc(&sdk_dir.join("bin")) {
            return Some(found);
        }
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(var).map(PathBuf::from) {
            if let Some(found) = best_sdk_rc(&base.join("Windows Kits").join("10").join("bin")) {
                return Some(found);
            }
        }
    }
    None
}

/// 在 `Windows Kits\10\bin` 下挑最高版本的 `x64\rc.exe`
#[cfg(windows)]
fn best_sdk_rc(bin_root: &Path) -> Option<(String, PathBuf)> {
    let mut dirs: Vec<(String, (u32, u32, u32))> = std::fs::read_dir(bin_root)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            parse_version(&name).map(|v| (name, v))
        })
        .collect();
    dirs.sort_by(|a, b| b.1.cmp(&a.1));
    for (ver, _) in dirs {
        let rc = bin_root.join(&ver).join("x64").join("rc.exe");
        if rc.is_file() {
            return Some((ver, rc));
        }
    }
    None
}

/// 从 `rc.exe` 路径或 `WindowsSDKVersion` 推断 SDK 版本号
#[cfg(windows)]
fn sdk_version_for(rc_path: &Path) -> String {
    if let Ok(v) = std::env::var("WindowsSDKVersion") {
        let trimmed = v.trim_end_matches(['\\', '/']).to_string();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }
    let comps: Vec<String> = rc_path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    comps
        .iter()
        .position(|c| c.eq_ignore_ascii_case("bin"))
        .and_then(|i| comps.get(i + 1))
        .cloned()
        .unwrap_or_default()
}

/// Windows：VS 开发者环境
///
/// 二选一即可：
/// 1. 当前进程已带 `INCLUDE` / `LIB`（启动器从 VS 开发者命令行启动）；
/// 2. 本机已安装 VS 且存在 `VC\Auxiliary\Build\vcvars64.bat`（编译前启动器会自动加载）。
#[cfg(windows)]
fn probe_vs_env() -> Probe {
    let non_empty = |name: &str| {
        std::env::var(name)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    };
    if non_empty("INCLUDE") && non_empty("LIB") {
        return Probe::Found {
            version: std::env::var("VCToolsVersion").unwrap_or_default(),
            path: PathBuf::new(),
        };
    }
    if let Some(vs) = locate_vs_install() {
        if vs.vcvars64.is_file() {
            return Probe::Found {
                version: vs.version,
                path: vs.vcvars64,
            };
        }
    }
    Probe::Missing
}

/// Linux：GCC / G++（≥ 13）
#[cfg(target_os = "linux")]
fn probe_gcc() -> Probe {
    probe_tool_min("g++", &["--version"], (13, 0), "13")
}

fn probe_git() -> Probe {
    probe_tool("git", &["--version"])
}

/// ROCm / HIP SDK：`hipcc --version`（PATH 未命中时回退 `%HIP_PATH%/bin/hipcc`）
fn probe_rocm() -> Probe {
    let probe = probe_tool("hipcc", &["--version"]);
    if probe.is_found() {
        return probe;
    }
    if let Some(root) = std::env::var_os("HIP_PATH").map(PathBuf::from) {
        let candidates = if cfg!(windows) {
            vec![root.join("bin").join("hipcc.exe"), root.join("bin").join("hipcc.bat")]
        } else {
            vec![root.join("bin").join("hipcc")]
        };
        for exe in candidates {
            if exe.is_file() {
                if let Some(version) = probe_version(&exe, &["--version"]) {
                    return Probe::Found { version, path: exe };
                }
            }
        }
    }
    Probe::Missing
}

/// Python：要求 ≥ 3.12；打包（pip 收集 wheels）与 `basalt serve` 运行需要，按必需项检测。
fn probe_python() -> Probe {
    for name in ["python3", "python"] {
        let exe = resolve_tool_path(name);
        if let Some((true, raw)) = probe_checked(&exe, &["--version"]) {
            let version = if raw.is_empty() {
                "Python".to_string()
            } else {
                raw
            };
            if is_older_than(&version, (3, 12)) {
                return Probe::Outdated {
                    version,
                    path: exe,
                    min: "3.12".to_string(),
                };
            }
            return Probe::Found {
                version,
                path: exe,
            };
        }
    }
    Probe::Missing
}

/// 直接用 `name args`：能调起来即 Found（版本为首个非空输出行，可能为空），
/// 调不起来即 Missing。
fn probe_tool(name: &str, version_args: &[&str]) -> Probe {
    let exe = resolve_tool_path(name);
    match probe_version(&exe, version_args) {
        Some(version) => Probe::Found { version, path: exe },
        None => Probe::Missing,
    }
}

/// 同 [`probe_tool`]，但版本解析低于 `min` 时返回 [`Probe::Outdated`]
fn probe_tool_min(
    name: &str,
    version_args: &[&str],
    min: (u32, u32),
    min_label: &str,
) -> Probe {
    let exe = resolve_tool_path(name);
    let Some(version) = probe_version(&exe, version_args) else {
        return Probe::Missing;
    };
    if is_older_than(&version, min) {
        Probe::Outdated {
            version,
            path: exe,
            min: min_label.to_string(),
        }
    } else {
        Probe::Found {
            version,
            path: exe,
        }
    }
}

/// 运行 `exe args` 成功调起：返回首个非空输出行（stdout 优先，回退 stderr）
fn probe_version(exe: &Path, args: &[&str]) -> Option<String> {
    let text = command_output_text(exe, args)?;
    Some(first_nonempty_line(&text).unwrap_or_default())
}

/// 运行 `exe args` 并返回 `(exit success, 首个非空输出行)`；用于需要真正成功退出
/// 才算可用的探测（如 Python `--version`）。
fn probe_checked(exe: &Path, args: &[&str]) -> Option<(bool, String)> {
    let output = build_command(exe, args).output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = first_nonempty_line(&stdout)
        .or_else(|| first_nonempty_line(&stderr))
        .unwrap_or_default();
    Some((output.status.success(), line))
}

/// 运行 `exe args`，返回完整输出文本（stdout 为空时回退 stderr）
fn command_output_text(exe: &Path, args: &[&str]) -> Option<String> {
    let output = build_command(exe, args).output().ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if stdout.trim().is_empty() {
        Some(String::from_utf8_lossy(&output.stderr).into_owned())
    } else {
        Some(stdout)
    }
}

/// 在 PATH 中定位可执行文件（Windows 自动补齐 `.exe` / `.bat` / `.cmd`）
fn which_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let mut candidates = vec![name.to_string()];
    #[cfg(windows)]
    if Path::new(name).extension().is_none() {
        candidates.push(format!("{name}.exe"));
        candidates.push(format!("{name}.bat"));
        candidates.push(format!("{name}.cmd"));
    }
    for dir in std::env::split_paths(&path) {
        for cand in &candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn resolve_tool_path(name: &str) -> PathBuf {
    which_on_path(name).unwrap_or_else(|| PathBuf::from(name))
}

/// 从版本输出里提取首个 `major.minor[.patch]` 数字版本号
fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphabetic()) {
            let major_start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                let major: u32 = chars[major_start..i]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .ok()?;
                i += 1;
                let minor_start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if i == minor_start {
                    continue;
                }
                let minor: u32 = chars[minor_start..i]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .ok()?;
                let mut patch = 0;
                if i < chars.len() && chars[i] == '.' {
                    let patch_start = i + 1;
                    let mut j = patch_start;
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        j += 1;
                    }
                    if j > patch_start {
                        patch = chars[patch_start..j]
                            .iter()
                            .collect::<String>()
                            .parse()
                            .unwrap_or(0);
                    }
                }
                return Some((major, minor, patch));
            }
        } else {
            i += 1;
        }
    }
    None
}

/// 版本输出是否低于 `min`（无法解析版本号时按不低处理，避免误报）
fn is_older_than(version_text: &str, min: (u32, u32)) -> bool {
    parse_version(version_text).is_some_and(|v| (v.0, v.1) < min)
}

/// 构造命令并抑制 Windows 控制台黑框；Windows 下 `.bat` / `.cmd` 经 `cmd /C` 执行
fn build_command(exe: &Path, args: &[&str]) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let is_batch = exe
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"));
        if is_batch {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C")
                .arg(exe)
                .args(args)
                .creation_flags(CREATE_NO_WINDOW);
            return cmd;
        }
        let mut cmd = Command::new(exe);
        cmd.args(args).creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(exe);
        cmd.args(args);
        cmd
    }
}

fn first_nonempty_line(s: &str) -> Option<String> {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requirements_follow_build_environment_doc() {
        let reqs = requirements();
        let required_key = |key: Key| {
            reqs.iter()
                .find(|r| r.key == key)
                .map(|r| r.required)
        };
        let has_key = |key: Key| reqs.iter().any(|r| r.key == key);

        // 通用必需：CPU/CMake/Ninja/Clang
        assert_eq!(required_key(Key::EnvCheckCpu), Some(true));
        assert_eq!(required_key(Key::EnvCheckCmake), Some(true));
        assert_eq!(required_key(Key::EnvCheckNinja), Some(true));
        assert_eq!(required_key(Key::EnvCheckClang), Some(true));

        // Windows 专有必需项
        #[cfg(windows)]
        {
            assert_eq!(required_key(Key::EnvCheckMsvc), Some(true));
            assert_eq!(required_key(Key::EnvCheckWindowsSdk), Some(true));
            assert_eq!(required_key(Key::EnvCheckVsEnv), Some(true));
        }

        // Linux：GCC 13+
        #[cfg(target_os = "linux")]
        {
            assert_eq!(required_key(Key::EnvCheckGcc), Some(true));
        }

        // 必需：GPU 工具包 / Git / Python
        for key in [Key::EnvCheckRocm, Key::EnvCheckGit, Key::EnvCheckPython] {
            assert_eq!(required_key(key), Some(true), "{key:?} 应为必需");
        }

        // 不再探测 CUDA 工具包与旧版 llama.cpp 的 RCCL / NCCL
        assert!(!has_key(Key::EnvCheckRccl));
        assert!(!has_key(Key::EnvCheckNccl));
        assert_eq!(id_to_key("cuda"), None);
    }

    #[test]
    fn normalize_required_entries_updates_legacy_optional_flags() {
        let mut entries = vec![
            EnvCheckEntry {
                id: ID_GIT.to_string(),
                required: false,
                found: true,
                ..Default::default()
            },
            EnvCheckEntry {
                id: ID_ROCM.to_string(),
                required: false,
                found: true,
                ..Default::default()
            },
            EnvCheckEntry {
                id: "python".to_string(),
                required: false,
                found: true,
                ..Default::default()
            },
            EnvCheckEntry {
                id: "compiler".to_string(),
                required: true,
                found: true,
                ..Default::default()
            },
        ];
        normalize_required_entries(&mut entries);
        assert!(entries[0].required);
        assert!(entries[1].required);
        assert!(entries[2].required);
        // 旧版未知条目保持原标记
        assert!(entries[3].required);
    }

    #[test]
    fn requirement_ids_are_stable_and_unique() {
        let ids = requirement_ids();
        assert!(!ids.is_empty());
        let mut names: Vec<&str> = ids.iter().map(|(id, _)| *id).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "检测项 id 不应重复");
        assert_eq!(id_to_key(ID_CPU), Some(Key::EnvCheckCpu));
        assert_eq!(id_to_key(ID_CLANG), Some(Key::EnvCheckClang));
        assert_eq!(id_to_key(ID_MSVC), Some(Key::EnvCheckMsvc));
        assert_eq!(id_to_key(ID_WINDOWS_SDK), Some(Key::EnvCheckWindowsSdk));
        assert_eq!(id_to_key(ID_VS_ENV), Some(Key::EnvCheckVsEnv));
        assert_eq!(id_to_key(ID_GCC), Some(Key::EnvCheckGcc));
        // 旧版保存的条目仍可显示
        assert_eq!(id_to_key("compiler"), Some(Key::EnvCheckCompiler));
        assert_eq!(id_to_key(ID_RCCL), Some(Key::EnvCheckRccl));
        assert_eq!(id_to_key(ID_NCCL), Some(Key::EnvCheckNccl));
    }

    #[test]
    fn all_required_found_respects_required_flag() {
        let found = Probe::Found {
            version: "1.0".to_string(),
            path: PathBuf::from("x"),
        };
        let ok = vec![
            CheckResult {
                key: Key::EnvCheckCmake,
                required: true,
                probe: found.clone(),
            },
            CheckResult {
                key: Key::EnvCheckRocm,
                required: false,
                probe: Probe::Missing,
            },
        ];
        assert!(all_required_found(&ok));

        let bad = vec![CheckResult {
            key: Key::EnvCheckCmake,
            required: true,
            probe: Probe::Missing,
        }];
        assert!(!all_required_found(&bad));
    }

    #[test]
    fn all_required_found_entries_needs_every_current_required_id() {
        assert!(!all_required_found_entries(&[]));

        let mut entries: Vec<EnvCheckEntry> = requirement_ids()
            .into_iter()
            .filter(|(_, required)| *required)
            .map(|(id, required)| EnvCheckEntry {
                id: id.to_string(),
                required,
                found: true,
                ..Default::default()
            })
            .collect();
        assert!(!entries.is_empty());
        assert!(all_required_found_entries(&entries));

        // 缺任一项即未就绪
        entries.pop();
        assert!(!all_required_found_entries(&entries));

        // 旧版结果（仅有 old required 项目）不应误判为齐全
        let legacy = vec![EnvCheckEntry {
            id: ID_GIT.to_string(),
            required: true,
            found: true,
            ..Default::default()
        }];
        assert!(!all_required_found_entries(&legacy));
    }

    #[test]
    fn to_entries_marks_found_outdated_and_missing() {
        let results = vec![
            CheckResult {
                key: Key::EnvCheckCmake,
                required: true,
                probe: Probe::Found {
                    version: "cmake version 4.3.0-rc2".to_string(),
                    path: PathBuf::from("C:/cmake/bin/cmake.exe"),
                },
            },
            CheckResult {
                key: Key::EnvCheckPython,
                required: false,
                probe: Probe::Outdated {
                    version: "Python 3.9.13".to_string(),
                    path: PathBuf::from("python3"),
                    min: "3.12".to_string(),
                },
            },
            CheckResult {
                key: Key::EnvCheckNinja,
                required: true,
                probe: Probe::Missing,
            },
        ];
        let entries = to_entries(&results);
        assert_eq!(entries.len(), 3);

        assert_eq!(entries[0].id, "cmake");
        assert!(entries[0].found);
        assert!(!entries[0].outdated);
        assert_eq!(entries[0].version, "cmake version 4.3.0-rc2");

        assert_eq!(entries[1].id, "python");
        assert!(!entries[1].found, "版本过低不算可用");
        assert!(entries[1].outdated);
        assert_eq!(entries[1].min, "3.12");
        assert_eq!(entries[1].version, "Python 3.9.13");

        assert_eq!(entries[2].id, "ninja");
        assert!(!entries[2].found);
        assert!(!entries[2].outdated);
        assert!(entries[2].version.is_empty());
    }

    #[test]
    fn parse_version_extracts_major_minor_patch() {
        assert_eq!(parse_version("cmake version 4.3.0-rc2"), Some((4, 3, 0)));
        assert_eq!(parse_version("cmake version 3.24.2"), Some((3, 24, 2)));
        assert_eq!(parse_version("AMD clang version 24.0.0git"), Some((24, 0, 0)));
        assert_eq!(parse_version("Python 3.13.5"), Some((3, 13, 5)));
        assert_eq!(parse_version("git version 2.55.0.windows.1"), Some((2, 55, 0)));
        assert_eq!(parse_version("1.13.2"), Some((1, 13, 2)));
        assert_eq!(parse_version("Target: x86_64-pc-windows-msvc"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn is_older_than_compares_major_and_minor() {
        assert!(is_older_than("cmake version 3.23.9", (3, 24)));
        assert!(!is_older_than("cmake version 3.24.0", (3, 24)));
        assert!(!is_older_than("cmake version 4.3.0-rc2", (3, 24)));
        assert!(is_older_than("Python 3.11.9", (3, 12)));
        assert!(!is_older_than("Python 3.12.0", (3, 12)));
        assert!(!is_older_than("unknown version output", (3, 24)));
    }

    #[test]
    fn unregistered_binary_is_missing() {
        assert_eq!(
            probe_tool("__env_check_no_such_binary_zzz__", &["--version"]),
            Probe::Missing
        );
        assert!(!Probe::Missing.is_found());
        assert!(!Probe::Missing.is_outdated());
    }

    #[test]
    fn first_nonempty_line_skips_blank() {
        assert_eq!(
            first_nonempty_line("\n\n  hello  \nworld\n"),
            Some("hello".to_string())
        );
        assert_eq!(first_nonempty_line("   \n\t\n"), None);
    }
}
