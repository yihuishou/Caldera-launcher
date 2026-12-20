//! 地理位置/区域检测：决定镜像源优先级（原 llama.cpp 启动器地理检测的精简版）。
//! 仅被 updater 与构建流程用于「中国大陆网络优先走 gh-proxy 镜像」。

/// 是否优先使用镜像源：系统区域为中文（zh*）时返回 true，否则 false。
pub fn should_use_mirror_first() -> bool {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(key) {
            if !v.trim().is_empty() {
                let low = v.to_lowercase();
                return low.contains("zh") || low.contains("cn");
            }
        }
    }
    sys_locale::get_locale()
        .map(|l| l.to_lowercase().starts_with("zh"))
        .unwrap_or(false)
}
