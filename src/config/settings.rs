use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::caldera::params::ParamMap;
use crate::env_check::EnvCheckEntry;

const CONFIG_FILE: &str = "caldera_launcher_settings.json";

// ======================= 默认值函数 =======================

fn default_api_key() -> String {
    String::new() // --api-key（空 = 不拼接）
}

fn default_api_key_file() -> String {
    String::new() // --api-key-file（空 = 不拼接）
}

fn default_auto_scroll_logs() -> bool {
    true
}

fn default_max_log_lines() -> i32 {
    100
}

fn default_log_to_file() -> bool {
    false
}

fn default_dark_mode() -> bool {
    true
}

fn default_theme_mode() -> String {
    "auto".to_string()
}

fn default_accent_color() -> String {
    "#FF2D55".to_string()
}

/// Caldera 源码仓库默认地址
pub(crate) const DEFAULT_BUILD_GIT_REPO: &str = "https://github.com/yassinsolim/caldera";

fn default_build_git_repo() -> String {
    DEFAULT_BUILD_GIT_REPO.to_string()
}

fn default_build_branch() -> String {
    "main".to_string()
}

/// 默认勾选的 CMake 构建开关（依据 cmake-options.md §1.3，Caldera / basalt 0.7.3）。
/// 上游默认 OFF 的开关只在勾选时拼入 `-D<NAME>=ON`，故默认不勾选任何项；
/// 旧 llama.cpp 配置中的 `GGML_*` / `LLAMA_*` 值会被 `build::selected_cmake_args` 按新清单过滤掉。
fn default_build_cmake_options() -> Vec<String> {
    Vec::new()
}

/// 默认编译模型架构：`BASALT_MODELS` 为必填项，`all` 表示全部 11 个内置架构
fn default_build_basalt_models() -> String {
    "all".to_string()
}

/// 默认 HIP 目标架构：cmake-options.md / build-environment.md 的实测环境为 RX 7900 XTX（gfx1100）
fn default_build_basalt_hip_arches() -> String {
    "gfx1100".to_string()
}

/// HIP 构建下默认使用 clang / clang++，避免与 HIP 的 Clang 混编导致 CMake 4.3 配置失败
fn default_build_use_clang() -> bool {
    true
}

/// 默认 CMake 生成器。固定 Ninja：上游的 HIP 手动构建配方即 `-G Ninja`，且单配置生成器下
/// `CMAKE_BUILD_TYPE` 才真正生效（多配置生成器会忽略它，只认 `--config`）
pub(crate) fn default_build_generator() -> String {
    "Ninja".to_string()
}

fn default_build_type() -> String {
    "Release".to_string()
}

fn default_start_view() -> String {
    "server".to_string()
}

// ======================= 预设 =======================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// Caldera 参数（稀疏 map，仅保存用户显式设置项）
    #[serde(default)]
    pub caldera_params: ParamMap,
    /// Caldera 高级自由参数（每行一条）
    #[serde(default)]
    pub caldera_extra_args: Vec<String>,
    // Server 配置
    pub host: String,
    pub port: u16,
    #[serde(default = "default_api_key")]
    pub api_key: String, // --api-key (空不拼接)
    #[serde(default = "default_api_key_file")]
    pub api_key_file: String, // --api-key-file FNAME (空不拼接)
    // 模型配置
    #[serde(default)]
    pub model_path: PathBuf,
    #[serde(default)]
    pub model_dir: PathBuf,
    #[serde(default)]
    pub alias: String,
    // MCP 管理
    #[serde(default)]
    pub mcp_enabled: bool, // MCP 功能总开关
    #[serde(default)]
    pub mcp_server_states: std::collections::BTreeMap<String, bool>, // 每个 MCP server 的启用状态（按名称）
    // 预设颜色徽标（十六进制，如 #E6324B；空 = 使用默认主题色轮播）
    #[serde(default)]
    pub color: String,
    // 外部引入标记（通过分享码导入的预设 = true；用于列表显示"引入"标签
    // 与"配置"按钮；配置完成后保留标记，配置内容可随时再改。不进分享码）
    #[serde(default)]
    pub imported: bool,
    // 引入时的依赖声明 JSON（ShareDecl 序列化；感叹号阅读窗口用。不进分享码）
    #[serde(default)]
    pub imported_decl: Option<String>,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            name: String::new(),
            caldera_params: ParamMap::new(),
            caldera_extra_args: Vec::new(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            api_key: default_api_key(),
            api_key_file: default_api_key_file(),
            model_path: PathBuf::new(),
            model_dir: PathBuf::new(),
            alias: String::new(),
            mcp_enabled: false,
            mcp_server_states: std::collections::BTreeMap::new(),
            color: String::new(),
            imported: false,
            imported_decl: None,
        }
    }
}

impl Preset {
    /// 从当前 AppSettings 创建预设快照
    pub fn from_settings(settings: &AppSettings, name: String) -> Self {
        Self {
            name,
            caldera_params: settings.caldera_params.clone(),
            caldera_extra_args: settings.caldera_extra_args.clone(),
            host: settings.host.clone(),
            port: settings.port,
            api_key: settings.api_key.clone(),
            api_key_file: settings.api_key_file.clone(),
            model_path: settings.model_path.clone(),
            model_dir: settings.model_dir.clone(),
            alias: settings.alias.clone(),
            mcp_enabled: settings.mcp_enabled,
            mcp_server_states: settings.mcp_server_states.clone(),
            color: String::new(),
            imported: false, // 新保存的预设非外部引入
            imported_decl: None,
        }
    }

    /// 应用预设到当前 AppSettings
    pub fn apply_to(self, settings: &mut AppSettings) {
        settings.caldera_params = self.caldera_params;
        settings.caldera_extra_args = self.caldera_extra_args;
        settings.host = self.host;
        settings.port = self.port;
        settings.api_key = self.api_key;
        settings.api_key_file = self.api_key_file;
        settings.model_path = self.model_path;
        settings.model_dir = self.model_dir;
        settings.alias = self.alias;
        settings.mcp_enabled = self.mcp_enabled;
        settings.mcp_server_states = self.mcp_server_states;
    }
}

// ======================= 全局设置 =======================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    /// 配置 schema 版本（2 = Caldera 启动器）
    #[serde(default)]
    pub schema_version: u32,
    /// Caldera 根目录（包含 bin/basalt(.exe)、serve/、models/）
    #[serde(default)]
    pub caldera_root: PathBuf,
    /// 可选 Python 路径覆盖（透传 `--python`）
    #[serde(default)]
    pub caldera_python: String,
    /// Caldera 参数（稀疏 map，仅保存用户显式设置项；未出现=不下发）
    #[serde(default)]
    pub caldera_params: ParamMap,
    /// Caldera 高级自由参数（每行一条，如 `--foo bar`）
    #[serde(default)]
    pub caldera_extra_args: Vec<String>,

    // Server 配置
    pub host: String,
    pub port: u16,

    // 模型
    pub model_path: PathBuf,
    #[serde(default)]
    pub model_dir: PathBuf,
    /// 模型下载来源：false（默认）= https://huggingface.co；true = https://hf-mirror.com
    #[serde(default)]
    pub model_download_use_mirror: bool,
    #[serde(default)]
    pub alias: String, // --alias

    // ── API 安全 / 部署 ──
    #[serde(default = "default_api_key")]
    pub api_key: String, // --api-key (空不拼接)
    #[serde(default = "default_api_key_file")]
    pub api_key_file: String, // --api-key-file FNAME (空不拼接)

    // MCP 管理（条目解析与启用状态；尚未注入 basalt serve 启动参数）
    #[serde(default)]
    pub mcp_enabled: bool, // MCP 功能总开关
    #[serde(default)]
    pub mcp_server_states: std::collections::BTreeMap<String, bool>, // 每个 MCP server 的启用状态（按名称）
    // 用户原始 MCP 配置（Cursor-compatible mcpServers JSON 文本，仅全局设置，不进 Preset）
    #[serde(default)]
    pub mcp_config_json: String,
    // MCP 配置编辑器 UI 状态（不序列化）
    #[serde(skip, default)]
    pub mcp_editor_open: bool,
    #[serde(skip, default)]
    pub mcp_editor_text: String,
    #[serde(skip, default)]
    pub mcp_editor_error: String,

    // 预设
    #[serde(default)]
    pub presets: Vec<Preset>,
    // 自启动预设名称
    #[serde(default)]
    pub auto_start_preset_name: Option<String>,

    // 日志面板设置
    #[serde(default = "default_auto_scroll_logs")]
    pub auto_scroll_logs: bool,
    #[serde(default = "default_max_log_lines")]
    pub max_log_lines: i32,

    // 文件日志开关
    #[serde(default = "default_log_to_file")]
    pub log_to_file: bool,

    // 界面主题：深色模式（默认开启）
    #[serde(default = "default_dark_mode")]
    pub dark_mode: bool,
    // 界面主题模式："light" / "dark" / "auto"
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    // 界面主题色（十六进制，如 #005FB8），全局强调色
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    // 界面语言（"zh" / "en"），空字符串表示首次运行按系统区域检测
    #[serde(default)]
    pub language: String,

    // ── 编译配置 ──
    /// Git 仓库 URL（默认 Caldera 源码仓库）
    #[serde(default = "default_build_git_repo")]
    pub build_git_repo: String,
    /// Git 分支名（默认 main）
    #[serde(default = "default_build_branch")]
    pub build_branch: String,
    /// Git tag 或 commit hash（空字符串表示使用分支最新）
    #[serde(default)]
    pub build_tag: String,
    /// 编译产物输出目录（空字符串表示默认路径）
    #[serde(default)]
    pub build_output_dir: String,
    /// 勾选的 CMake 构建开关（依据 cmake-options.md §1.3；不含 `=` 的补 `=ON`）
    #[serde(default = "default_build_cmake_options", alias = "build_ggml_options")]
    pub build_cmake_options: Vec<String>,
    /// 编译的模型架构：`all` 或分号分隔的架构 id 列表（`-DBASALT_MODELS`，必填）
    #[serde(default = "default_build_basalt_models")]
    pub build_basalt_models: String,
    /// HIP 目标 GPU 架构列表（`-DBASALT_HIP_ARCHES`，如 `gfx1100`）
    #[serde(default = "default_build_basalt_hip_arches")]
    pub build_basalt_hip_arches: String,
    /// HIP 构建时显式指定 C/C++ 编译器为 clang / clang++
    #[serde(default = "default_build_use_clang")]
    pub build_use_clang: bool,

    // ── 编译环境检测结果（落盘，供下次启动展示）──
    /// 上次检测结果快照
    #[serde(default)]
    pub env_check_result: Vec<EnvCheckEntry>,
    /// 上次检测时间（本地时间字符串）
    #[serde(default)]
    pub env_check_checked_at: Option<String>,
    /// 上次检测必需项是否齐全（驱动「开始编译」可用性）
    #[serde(default)]
    pub env_check_all_required_ok: bool,

    // ── 手动编译输入配置 ──
    /// 源码工作目录（clone/checkout 位置；空=默认）
    #[serde(default)]
    pub build_work_dir: String,
    /// CMake 生成器（编译强制使用 Ninja：留空时回退 Ninja）
    #[serde(default = "default_build_generator")]
    pub build_generator: String,
    /// 构建类型（CMAKE_BUILD_TYPE）
    #[serde(default = "default_build_type")]
    pub build_type: String,
    /// 并行任务数（0=自动）
    #[serde(default)]
    pub build_jobs: u32,
    /// 额外 CMake 参数（原样追加）
    #[serde(default)]
    pub build_cmake_args: String,
    /// 要构建的目标（空格分隔；空=默认目标集）
    #[serde(default)]
    pub build_targets: String,
    /// 上次构建日志文件路径
    #[serde(default)]
    pub build_last_log_path: String,
    /// 3.0 默认启动主界面（"launch" | "server"）
    #[serde(default = "default_start_view")]
    pub default_start_view: String,
}

impl AppSettings {
    /// 规范化后的默认启动页面：`"launch"` 或 `"server"`（空值 / 未知值回退 `"server"`）。
    /// 设置页显示与启动初始页面都走这里，避免非法值导致界面显示与行为不一致。
    pub fn normalized_start_view(&self) -> &'static str {
        if self.default_start_view.trim().eq_ignore_ascii_case("launch") {
            "launch"
        } else {
            "server"
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 2,
            caldera_root: PathBuf::new(),
            caldera_python: String::new(),
            caldera_params: ParamMap::new(),
            caldera_extra_args: Vec::new(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            model_path: PathBuf::new(),
            model_dir: PathBuf::new(),
            model_download_use_mirror: false,
            alias: String::new(),
            api_key: default_api_key(),
            api_key_file: default_api_key_file(),
            mcp_enabled: false,
            mcp_server_states: std::collections::BTreeMap::new(),
            mcp_config_json: String::new(),
            mcp_editor_open: false,
            mcp_editor_text: String::new(),
            mcp_editor_error: String::new(),
            presets: Vec::new(),
            auto_start_preset_name: None,
            auto_scroll_logs: default_auto_scroll_logs(),
            max_log_lines: default_max_log_lines(),
            log_to_file: default_log_to_file(),
            dark_mode: default_dark_mode(),
            theme_mode: default_theme_mode(),
            accent_color: default_accent_color(),
            language: String::new(),
            build_git_repo: default_build_git_repo(),
            build_branch: default_build_branch(),
            build_tag: String::new(),
            build_output_dir: String::new(),
            build_cmake_options: default_build_cmake_options(),
            build_basalt_models: default_build_basalt_models(),
            build_basalt_hip_arches: default_build_basalt_hip_arches(),
            build_use_clang: default_build_use_clang(),
            env_check_result: Vec::new(),
            env_check_checked_at: None,
            env_check_all_required_ok: false,
            build_work_dir: String::new(),
            build_generator: default_build_generator(),
            build_type: default_build_type(),
            build_jobs: 0,
            build_cmake_args: String::new(),
            build_targets: String::new(),
            build_last_log_path: String::new(),
            default_start_view: default_start_view(),
        }
    }
}

// ======================= MCP 配置解析（UI 展示用） =======================

/// MCP server 概要（供 UI 列表展示，由 parse_mcp_servers 解析）
#[derive(Debug, Clone)]
pub struct McpServerSummary {
    pub name: String,
    /// stdio 启动命令；为空表示该条目无法启动
    pub command: String,
    pub args: Vec<String>,
    pub timeout_ms: i64,
    /// 条目本身是否为合法 JSON object
    pub is_object: bool,
}

/// 解析用户提供的 Cursor-compatible mcpServers JSON，返回 server 概要列表（保持 JSON 顺序）。
///
/// 错误情况（返回 Err 描述）：
/// - JSON 非法
/// - 顶层不是 object
/// - 缺少 `mcpServers` 或其不是 object
pub fn parse_mcp_servers(json_text: &str) -> Result<Vec<McpServerSummary>, String> {
    let root: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("JSON: {}", e))?;
    let root_obj = root
        .as_object()
        .ok_or_else(|| "top-level must be an object".to_string())?;
    let servers = root_obj
        .get("mcpServers")
        .ok_or_else(|| "missing \"mcpServers\"".to_string())?;
    let servers = servers
        .as_object()
        .ok_or_else(|| "\"mcpServers\" must be an object".to_string())?;

    let mut result = Vec::new();
    for (name, cfg) in servers {
        let is_object = cfg.is_object();
        let command = cfg
            .get("command")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        let args = cfg
            .get("args")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let timeout_ms = cfg
            .get("timeout_ms")
            .and_then(|t| t.as_i64())
            .unwrap_or(30000);
        result.push(McpServerSummary {
            name: name.clone(),
            command,
            args,
            timeout_ms,
            is_object,
        });
    }
    Ok(result)
}

// ======================= 配置读写 =======================

pub struct SettingsManager {
    config_dir: PathBuf,
}

impl Default for SettingsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsManager {
    pub fn new() -> Self {
        let config_dir = std::env::current_exe()
            .map(|p| p.parent().unwrap_or(Path::new("")).to_path_buf())
            .unwrap_or_else(|_| PathBuf::from("."));

        Self { config_dir }
    }

    /// 返回配置目录路径
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn load(&self) -> Result<AppSettings, String> {
        let path = self.config_dir.join(CONFIG_FILE);
        if !path.exists() {
            return Ok(AppSettings::default());
        }
        let content = fs::read_to_string(&path).map_err(|e| format!("读取配置失败: {}", e))?;
        let settings: AppSettings =
            serde_json::from_str(&content).map_err(|e| format!("解析配置失败: {}", e))?;
        Ok(settings)
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), String> {
        let path = self.config_dir.join(CONFIG_FILE);
        let content =
            serde_json::to_string_pretty(settings).map_err(|e| format!("序列化配置失败: {}", e))?;
        fs::write(&path, content).map_err(|e| format!("写入配置失败: {}", e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ──── MCP 解析 ────

    const MCP_TEST_JSON: &str = r#"{
        "mcpServers": {
            "comfyui": {
                "command": "python",
                "args": ["C://AI//MCP//ComfyUI//server.py"]
            },
            "filesystem": {
                "command": "npx",
                "args": ["-y", "@example/filesystem-mcp"],
                "timeout_ms": 60000
            },
            "remote-only": {
                "url": "https://example.com/mcp"
            }
        }
    }"#;

    /// 正常解析：提取全部 server 名称与关键字段，无 command 条目标记
    #[test]
    fn mcp_parse_ok() {
        let servers = parse_mcp_servers(MCP_TEST_JSON).expect("合法配置应解析成功");
        assert_eq!(servers.len(), 3);
        assert_eq!(servers[0].name, "comfyui");
        assert_eq!(servers[0].command, "python");
        assert_eq!(servers[0].args, vec!["C://AI//MCP//ComfyUI//server.py"]);
        assert_eq!(servers[1].timeout_ms, 60000);
        assert!(
            servers[2].command.is_empty(),
            "无 command 条目应为空 command"
        );
    }

    /// 错误场景：非法 JSON / 顶层非对象 / 缺 mcpServers / mcpServers 非 object
    #[test]
    fn mcp_parse_errors() {
        assert!(parse_mcp_servers("{ not json").is_err());
        assert!(parse_mcp_servers("[1,2]").is_err());
        assert!(parse_mcp_servers(r#"{"foo":{}}"#).is_err());
        assert!(parse_mcp_servers(r#"{"mcpServers":[1]}"#).is_err());
        // 空 mcpServers 合法（返回空列表）
        assert!(parse_mcp_servers(r#"{"mcpServers":{}}"#)
            .expect("空对象应成功")
            .is_empty());
    }

    /// 默认勾选的开关名必须都在 build.rs 的清单内（防止清单改名后默认值变成无效项）
    #[test]
    fn build_cmake_options_defaults_are_all_in_catalog() {
        let catalog: Vec<&str> = crate::build::CMAKE_OPTIONS
            .iter()
            .map(|(spec, _)| *spec)
            .collect();

        assert!(!catalog.is_empty());
        for option in default_build_cmake_options() {
            assert!(
                catalog.contains(&option.as_str()),
                "默认开关 {option} 不在编译开关清单中"
            );
        }
    }

    /// 默认值与旧配置兼容：缺少新字段的 JSON 反序列化后取 cmake-options.md 的默认值
    #[test]
    fn build_cmake_options_defaults_applied() {
        let mut value = serde_json::to_value(AppSettings::default()).expect("默认配置应可序列化");
        {
            let obj = value.as_object_mut().expect("配置应序列化为对象");
            for key in [
                "build_cmake_options",
                "build_basalt_models",
                "build_basalt_hip_arches",
                "build_use_clang",
            ] {
                obj.remove(key);
            }
        }

        let parsed: AppSettings = serde_json::from_value(value).expect("旧配置应可反序列化");
        let defaults = AppSettings::default();
        assert_eq!(parsed.build_cmake_options, defaults.build_cmake_options);
        assert_eq!(parsed.build_basalt_models, "all");
        assert_eq!(parsed.build_basalt_hip_arches, "gfx1100");
        assert!(parsed.build_use_clang);
    }

    #[test]
    fn normalized_start_view_falls_back_to_server() {
        let mut s = AppSettings::default();
        assert_eq!(s.normalized_start_view(), "server");
        s.default_start_view = " Launch ".into();
        assert_eq!(s.normalized_start_view(), "launch");
        s.default_start_view = "unknown".into();
        assert_eq!(s.normalized_start_view(), "server");
        s.default_start_view = String::new();
        assert_eq!(s.normalized_start_view(), "server");
    }

    #[test]
    fn build_repo_defaults_to_caldera() {
        let defaults = AppSettings::default();
        assert_eq!(defaults.build_git_repo, "https://github.com/yassinsolim/caldera");
        assert_eq!(defaults.build_branch, "main");
    }

    #[test]
    fn model_download_source_defaults_to_official_and_roundtrips() {
        let defaults = AppSettings::default();
        assert!(!defaults.model_download_use_mirror);

        let mut value = serde_json::to_value(&defaults).expect("默认配置应可序列化");
        value
            .as_object_mut()
            .expect("配置应序列化为对象")
            .remove("model_download_use_mirror");
        let legacy: AppSettings =
            serde_json::from_value(value).expect("缺少字段的旧配置应可反序列化");
        assert!(!legacy.model_download_use_mirror);

        let mirror = AppSettings {
            model_download_use_mirror: true,
            ..Default::default()
        };
        let round: AppSettings =
            serde_json::from_value(serde_json::to_value(&mirror).unwrap()).unwrap();
        assert!(round.model_download_use_mirror);
    }

    /// 旧版配置中残留的 llama.cpp 字段应被忽略，不影响新字段解析
    #[test]
    fn legacy_config_unknown_fields_are_ignored() {
        let json = r#"{
            "server_path": "",
            "host": "127.0.0.1",
            "port": 9931,
            "parallel_slots": 1,
            "model_path": "models/demo.basalt",
            "temperature": 0.8,
            "top_k": 40,
            "llama_branch": "main",
            "gpu_layers_mode": "cpu",
            "download_variant": "cpu"
        }"#;
        let s: AppSettings = serde_json::from_str(json).expect("旧配置应可反序列化");
        assert_eq!(s.host, "127.0.0.1");
        assert_eq!(s.port, 9931);
        assert_eq!(s.build_basalt_models, "all");
        assert_eq!(s.build_git_repo, DEFAULT_BUILD_GIT_REPO);
    }

    /// 预设序列化/反序列化往返保留存活字段；旧版预设中的废弃字段被忽略
    #[test]
    fn preset_roundtrip_and_legacy_fields_ignored() {
        let mut settings = AppSettings::default();
        settings.host = "0.0.0.0".into();
        settings.port = 9000;
        settings.model_path = PathBuf::from("models/demo.basalt");
        settings
            .caldera_params
            .insert("kv".into(), crate::caldera::params::ParamValue::Str("int8".into()));
        let p = Preset::from_settings(&settings, "demo".into());
        let json = serde_json::to_string(&p).expect("预设应可序列化");
        let back: Preset = serde_json::from_str(&json).expect("预设应可反序列化");
        assert_eq!(back.name, "demo");
        assert_eq!(back.host, "0.0.0.0");
        assert_eq!(back.port, 9000);
        assert_eq!(back.model_path, PathBuf::from("models/demo.basalt"));
        assert_eq!(back.caldera_params, settings.caldera_params);

        let legacy = r#"{"name":"old","host":"127.0.0.1","port":8081,"temperature":0.8,"top_k":40,"mmproj_path":""}"#;
        let old: Preset = serde_json::from_str(legacy).expect("旧预设应可反序列化");
        assert_eq!(old.port, 8081);
        assert!(old.api_key.is_empty());
        let mut s2 = AppSettings::default();
        old.apply_to(&mut s2);
        assert_eq!(s2.host, "127.0.0.1");
        assert_eq!(s2.port, 8081);
    }
}
