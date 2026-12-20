//! 服务端参数/引擎 flag 的命令行组装（预览与启动唯一真源）。

use crate::caldera::params::build_param_args;
use crate::config::settings::AppSettings;
use std::path::PathBuf;

pub fn exe_name() -> &'static str {
    if cfg!(windows) {
        "basalt.exe"
    } else {
        "basalt"
    }
}

/// Caldera 根目录下的 bin/basalt(.exe)。
pub fn binary_path(settings: &AppSettings) -> PathBuf {
    settings.caldera_root.join("bin").join(exe_name())
}

/// 探活地址：绑定 0.0.0.0 / :: 时探测回环。
pub fn probe_host(host: &str) -> &str {
    match host.trim() {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        h => h,
    }
}

/// 生成 `serve` 之后的全部参数（模型、基础服务项、注册表参数、高级自由参数）。
pub fn build_serve_args(settings: &AppSettings) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let model = settings.model_path.to_string_lossy().to_string();
    if !model.trim().is_empty() {
        args.push(model);
    }
    let py = settings.caldera_python.trim();
    if !py.is_empty() {
        args.push("--python".to_string());
        args.push(py.to_string());
    }
    args.push("--host".to_string());
    args.push(settings.host.trim().to_string());
    args.push("--port".to_string());
    args.push(settings.port.to_string());
    if !settings.alias.trim().is_empty() {
        args.push("--alias".to_string());
        args.push(settings.alias.trim().to_string());
    }
    if !settings.api_key.trim().is_empty() {
        args.push("--api-key".to_string());
        args.push(settings.api_key.trim().to_string());
    }
    if !settings.api_key_file.trim().is_empty() {
        args.push("--api-key-file".to_string());
        args.push(settings.api_key_file.trim().to_string());
    }
    args.extend(build_param_args(&settings.caldera_params));
    args.extend(parse_extra_tokens(&settings.caldera_extra_args));
    args
}

/// 完整 argv：`<root>/bin/basalt(.exe) serve <args...>`。
pub fn build_full_argv(settings: &AppSettings) -> Vec<String> {
    let mut argv = vec![
        binary_path(settings).to_string_lossy().to_string(),
        "serve".to_string(),
    ];
    argv.extend(build_serve_args(settings));
    argv
}

/// 高级自由参数：每行一条（空白分词，不解析引号）。
pub fn parse_extra_tokens(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        for tok in line.split_whitespace() {
            out.push(tok.to_string());
        }
    }
    out
}

/// 供界面展示的完整命令字符串（api-key 脱敏）。
pub fn display_command(settings: &AppSettings) -> String {
    let argv = build_full_argv(settings);
    let mut masked = Vec::with_capacity(argv.len());
    let mut hide_next = false;
    for a in argv {
        if hide_next {
            masked.push("****".to_string());
            hide_next = false;
            continue;
        }
        if a == "--api-key" {
            hide_next = true;
        }
        masked.push(a);
    }
    masked
        .iter()
        .map(|a| {
            if a.is_empty() || a.contains(' ') || a.contains('\t') || a.contains('"') {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> AppSettings {
        let mut s = AppSettings::default();
        s.caldera_root = PathBuf::from("C:/caldera");
        s.model_path = PathBuf::from("C:/caldera/models/demo test.basalt");
        s.host = "127.0.0.1".into();
        s.port = 8080;
        s.api_key = "secret".into();
        s
    }

    #[test]
    fn argv_has_base_and_model_absolute() {
        let mut s = base();
        s.caldera_params.insert("kv".into(), crate::caldera::params::ParamValue::Str("int8".into()));
        let argv = build_full_argv(&s);
        assert!(argv[0].ends_with("basalt.exe") || argv[0].ends_with("basalt"));
        assert_eq!(argv[1], "serve");
        assert_eq!(argv[2], "C:/caldera/models/demo test.basalt");
        let joined = argv.join(" ");
        assert!(joined.contains("--host 127.0.0.1 --port 8080"));
        assert!(joined.contains("--kv int8"));
        assert!(joined.contains("--api-key secret"));
    }

    #[test]
    fn display_masks_api_key_and_quotes_spaces() {
        let shown = display_command(&base());
        assert!(!shown.contains("secret"));
        assert!(shown.contains("--api-key ****"));
        assert!(shown.contains("\"C:/caldera/models/demo test.basalt\""));
    }

    #[test]
    fn probe_host_maps_wildcards() {
        assert_eq!(probe_host("0.0.0.0"), "127.0.0.1");
        assert_eq!(probe_host("::"), "127.0.0.1");
        assert_eq!(probe_host("192.168.1.5"), "192.168.1.5");
    }
}
