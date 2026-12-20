//! Caldera 运行时定位与体检：根目录 / bin/basalt / serve/ / Python / 版本 / 支持的
//! 引擎 flag / GPU 设备列表。

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::caldera::command::exe_name;

#[derive(Debug, Clone, Default)]
pub struct RuntimeInfo {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub bin_ok: bool,
    pub serve_ok: bool,
    pub models_dir_ok: bool,
    pub python: Option<PathBuf>,
    pub version: String,
    pub flags: Vec<String>,
    pub devices: String,
    pub probed: bool,
}

impl RuntimeInfo {
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }
}

/// 隐藏子进程控制台窗口。
pub fn configure_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
}

fn bin_in_root(root: &Path) -> PathBuf {
    root.join("bin").join(exe_name())
}

fn root_from_candidate(candidate: &Path) -> Option<PathBuf> {
    let path = candidate.to_path_buf();
    if path.is_file() {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        if name == exe_name().to_lowercase() || name == "basalt.exe" || name == "basalt" {
            // `<root>/bin/basalt(.exe)` 或 `<root>/basalt(.exe)`
            let parent = path.parent()?;
            if parent
                .file_name()
                .map(|n| n.eq_ignore_ascii_case("bin"))
                .unwrap_or(false)
            {
                return parent.parent().map(|p| p.to_path_buf());
            }
            return Some(parent.to_path_buf());
        }
        return None;
    }
    if path.is_dir() {
        if bin_in_root(&path).is_file() {
            return Some(path);
        }
        if path
            .file_name()
            .map(|n| n.eq_ignore_ascii_case("bin"))
            .unwrap_or(false)
            && (path.join(exe_name()).is_file() || path.join("basalt.exe").is_file())
        {
            return path.parent().map(|p| p.to_path_buf());
        }
        // 用户选了 Caldera 包内其它子目录：尝试其父目录
        if let Some(parent) = path.parent() {
            if bin_in_root(parent).is_file() {
                return Some(parent.to_path_buf());
            }
        }
    }
    None
}

/// 根据用户输入的路径（根目录、bin 目录或 basalt 可执行文件）解析 Caldera 根目录。
pub fn locate_root(input: &str) -> Option<PathBuf> {
    let trimmed = input.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let p = PathBuf::from(trimmed);
    if let Some(root) = root_from_candidate(&p) {
        return Some(root);
    }
    // 输入可能是相对路径
    if let Ok(abs) = std::path::absolute(&p) {
        if let Some(root) = root_from_candidate(&abs) {
            return Some(root);
        }
    }
    None
}

/// 自动探测根目录：环境变量、可执行文件/当前目录的祖先目录、常见默认位置。
pub fn auto_detect() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("CALDERA_ROOT") {
        cands.push(PathBuf::from(v));
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut cur = cwd.as_path();
        for _ in 0..4 {
            cands.push(cur.to_path_buf());
            match cur.parent() {
                Some(p) => cur = p,
                None => break,
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.as_path();
        for _ in 0..4 {
            if let Some(p) = cur.parent() {
                cands.push(p.to_path_buf());
                cur = p;
            } else {
                break;
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for p in ["J:\\caldera", "C:\\caldera", "D:\\caldera"] {
            cands.push(PathBuf::from(p));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = dirs::home_dir() {
            cands.push(home.join("caldera"));
        }
        cands.push(PathBuf::from("/opt/caldera"));
    }
    for c in cands {
        if let Some(root) = root_from_candidate(&c) {
            return Some(root);
        }
    }
    None
}

fn run_capture(exe: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    configure_command(&mut cmd);
    let out = cmd.output().ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    if text.trim().is_empty() {
        text = err;
    } else if !err.trim().is_empty() {
        text.push('\n');
        text.push_str(&err);
    }
    Some(text)
}

fn detect_python(root: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let venv = root.join(".venv").join("Scripts").join("python.exe");
    #[cfg(not(target_os = "windows"))]
    let venv = root.join(".venv").join("bin").join("python");
    if venv.is_file() {
        return Some(venv);
    }
    // 系统 python（仅确认存在命令；不阻塞太久）
    for name in ["python", "python3"] {
        let mut cmd = Command::new(name);
        cmd.arg("--version");
        configure_command(&mut cmd);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                return Some(PathBuf::from(name));
            }
        }
    }
    None
}

/// 体检指定根目录（`root_input` 为空时尝试自动探测）。
pub fn probe(root_input: &Path) -> RuntimeInfo {
    let root = if root_input.as_os_str().is_empty() {
        auto_detect().unwrap_or_default()
    } else {
        locate_root(&root_input.to_string_lossy()).unwrap_or_else(|| root_input.to_path_buf())
    };
    let mut info = RuntimeInfo {
        root: root.clone(),
        bin: if root.as_os_str().is_empty() {
            PathBuf::new()
        } else {
            bin_in_root(&root)
        },
        ..Default::default()
    };
    info.bin_ok = info.bin.is_file();
    info.serve_ok = root.join("serve").join("server.py").is_file();
    info.models_dir_ok = root.join("models").is_dir();
    info.python = if root.as_os_str().is_empty() {
        None
    } else {
        detect_python(&root)
    };
    if info.bin_ok {
        if let Some(v) = run_capture(&info.bin, &["--version"]) {
            info.version = v.trim().lines().next().unwrap_or("").to_string();
        }
        if let Some(list) = run_capture(&info.bin, &["--list-flags"]) {
            info.flags = list
                .split_whitespace()
                .filter(|w| w.starts_with("--"))
                .map(|w| w.to_string())
                .collect();
        }
        let device_exe = root.join("bin").join(if cfg!(windows) {
            "basalt-device.exe"
        } else {
            "basalt-device"
        });
        if device_exe.is_file() {
            if let Some(d) = run_capture(&device_exe, &["--list-devices"]) {
                info.devices = d.trim().to_string();
            }
        }
    }
    info.probed = true;
    info
}

/// 运行时体检摘要（供设置页展示）。
pub fn summary_lines(info: &RuntimeInfo, zh: bool) -> Vec<String> {
    let mut out = Vec::new();
    let root = if info.root.as_os_str().is_empty() {
        if zh { "（未定位）" } else { "(not located)" }.to_string()
    } else {
        info.root.display().to_string()
    };
    out.push(format!("{}: {}", if zh { "根目录" } else { "Root" }, root));
    out.push(format!(
        "basalt: {}",
        if info.bin_ok {
            if info.version.is_empty() {
                "OK".to_string()
            } else {
                info.version.clone()
            }
        } else if zh {
            "缺失".to_string()
        } else {
            "missing".to_string()
        }
    ));
    out.push(format!(
        "serve/: {}",
        match (info.serve_ok, zh) {
            (true, true) => "完整",
            (true, false) => "ok",
            (false, true) => "缺失",
            (false, false) => "missing",
        }
    ));
    out.push(format!(
        "Python: {}",
        match (&info.python, zh) {
            (Some(p), _) => p.display().to_string(),
            (None, true) => "未找到（basalt serve 将回退 python）".to_string(),
            (None, false) => "not found (basalt serve falls back to python)".to_string(),
        }
    ));
    out.push(format!(
        "{}: {}",
        if zh { "引擎 flag 数" } else { "Engine flags" },
        info.flags.len()
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_root_from_paths() {
        let tmp = std::env::temp_dir().join(format!("caldera_rt_test_{}", std::process::id()));
        let bin = tmp.join("bin");
        let _ = std::fs::create_dir_all(&bin);
        let exe = bin.join(exe_name());
        let _ = std::fs::write(&exe, b"");
        let _ = std::fs::create_dir_all(tmp.join("serve"));
        let _ = std::fs::write(tmp.join("serve").join("server.py"), b"");

        assert_eq!(locate_root(&tmp.to_string_lossy()), Some(tmp.clone()));
        assert_eq!(locate_root(&bin.to_string_lossy()), Some(tmp.clone()));
        assert_eq!(locate_root(&exe.to_string_lossy()), Some(tmp.clone()));
        assert_eq!(locate_root(""), None);

        let info = probe(&tmp);
        assert!(info.bin_ok);
        assert!(info.serve_ok);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
