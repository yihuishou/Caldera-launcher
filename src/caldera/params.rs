//! Caldera 参数注册表：静态元数据 + 取值模型 + 校验 + argv 生成。
//!
//! 设计要点（见 doc/caldera-migration-plan.md §4）：
//! - 未出现在 map 中的参数一律不下发，交由引擎/服务端默认值决定；
//! - Server（Python 服务选项）、Engine（转交引擎的 flag）与 ServeFronted（与 Server 同名、
//!   必须按 serve 形式传入）显式区分；
//! - 同名冲突项（grammar / kv-pool）使用 `--no-<id>` 否定形式。

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub type ParamMap = BTreeMap<String, ParamValue>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<String>),
}

impl ParamValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            ParamValue::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn display(&self) -> String {
        match self {
            ParamValue::Bool(b) => b.to_string(),
            ParamValue::Int(i) => i.to_string(),
            ParamValue::Float(f) => format_float(*f),
            ParamValue::Str(s) => s.clone(),
            ParamValue::List(items) => items.join(", "),
        }
    }
}

pub fn format_float(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{}", f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamScope {
    /// Python 服务（serve/）自身选项。
    Server,
    /// 转交给 basalt 引擎的 flag。
    Engine,
    /// 与 Server 选项同名、须以 serve 形式传入的引擎相关选项
    /// （gpu / gpu-mode / gpu-share / max-running / vision / grammar / kv-pool / more-samplers / 采样默认值）。
    ServeFronted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    ContextKv,
    Gpu,
    ExpertMem,
    Prefill,
    Speculative,
    Session,
    Ple,
    Sampling,
    Reasoning,
    Grammar,
    ControlVector,
    Vision,
    Diagnostics,
    Service,
}

pub const GROUPS: &[Group] = &[
    Group::ContextKv,
    Group::Gpu,
    Group::ExpertMem,
    Group::Prefill,
    Group::Speculative,
    Group::Session,
    Group::Ple,
    Group::Sampling,
    Group::Reasoning,
    Group::Grammar,
    Group::ControlVector,
    Group::Vision,
    Group::Diagnostics,
    Group::Service,
];

impl Group {
    pub fn title(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Group::ContextKv, true) => "上下文与 KV",
            (Group::ContextKv, false) => "Context & KV",
            (Group::Gpu, true) => "GPU 与多卡",
            (Group::Gpu, false) => "GPU & Multi-card",
            (Group::ExpertMem, true) => "专家缓存与内存调度",
            (Group::ExpertMem, false) => "Expert Cache & Memory",
            (Group::Prefill, true) => "预填充与并发",
            (Group::Prefill, false) => "Prefill & Concurrency",
            (Group::Speculative, true) => "投机解码",
            (Group::Speculative, false) => "Speculative Decoding",
            (Group::Session, true) => "会话缓存",
            (Group::Session, false) => "Session Cache",
            (Group::Ple, true) => "PLE 与 n-gram 表",
            (Group::Ple, false) => "PLE / n-gram Table",
            (Group::Sampling, true) => "采样与推理默认值",
            (Group::Sampling, false) => "Sampling Defaults",
            (Group::Reasoning, true) => "思考与回答控制",
            (Group::Reasoning, false) => "Reasoning & Answer",
            (Group::Grammar, true) => "语法与过滤",
            (Group::Grammar, false) => "Grammar & Filtering",
            (Group::ControlVector, true) => "控制向量",
            (Group::ControlVector, false) => "Control Vector",
            (Group::Vision, true) => "多模态（Vision）",
            (Group::Vision, false) => "Vision",
            (Group::Diagnostics, true) => "诊断、性能与调试",
            (Group::Diagnostics, false) => "Diagnostics & Tuning",
            (Group::Service, true) => "服务与安全",
            (Group::Service, false) => "Service & Security",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ParamKind {
    Bool,
    Int,
    Float,
    Str,
    Enum(&'static [&'static str]),
    /// 值可省略的 flag：留空 => 仅输出 `--flag`。
    Optional,
    /// 可重复 flag：每个列表项输出一次 `--flag item`。
    Repeat,
    /// 接收固定两个值的 flag（如 `--control-vector-layer-range A B`）。
    Pair,
}

pub struct ParamSpec {
    pub id: &'static str,
    pub group: Group,
    pub scope: ParamScope,
    pub kind: ParamKind,
    pub default: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
    pub desc_zh: &'static str,
    pub desc_en: &'static str,
}

impl ParamSpec {
    pub fn flag(&self) -> String {
        format!("--{}", self.id)
    }
    /// 仅 grammar / kv-pool 有 serve 形式的否定 flag。
    pub fn neg_flag(&self) -> Option<String> {
        match self.id {
            "grammar" => Some("--no-grammar".to_string()),
            "kv-pool" => Some("--no-kv-pool".to_string()),
            _ => None,
        }
    }
    pub fn label(&self, zh: bool) -> &'static str {
        if zh {
            self.zh
        } else {
            self.en
        }
    }
    pub fn desc(&self, zh: bool) -> &'static str {
        if zh {
            self.desc_zh
        } else {
            self.desc_en
        }
    }
}

macro_rules! spec {
    ($id:literal, $group:ident, $scope:ident, $kind:expr, $default:literal, $zh:literal, $en:literal, $dzh:literal, $den:literal $(,)?) => {
        ParamSpec {
            id: $id,
            group: Group::$group,
            scope: ParamScope::$scope,
            kind: $kind,
            default: $default,
            zh: $zh,
            en: $en,
            desc_zh: $dzh,
            desc_en: $den,
        }
    };
}

const B: ParamKind = ParamKind::Bool;
const I: ParamKind = ParamKind::Int;
const F: ParamKind = ParamKind::Float;
const S: ParamKind = ParamKind::Str;
const O: ParamKind = ParamKind::Optional;
const R: ParamKind = ParamKind::Repeat;
const P: ParamKind = ParamKind::Pair;

macro_rules! en {
    ($($v:literal),+ $(,)?) => { ParamKind::Enum(&[$($v),+]) };
}

/// 全部参数（顺序即界面与 argv 顺序）。
pub static SPECS: &[ParamSpec] = &[
    // ── 上下文与 KV ──
    spec!("max-context", ContextKv, Engine, I, "8192", "最大上下文", "Max context", "KV / 状态容量（token）", "KV / state capacity in tokens"),
    spec!("kv", ContextKv, Engine, en!["fp16","int8","nvfp4","q4_0","k8v4","k8v5","fp8"], "fp16", "KV 存储格式", "KV storage format", "压缩注意力模型默认 fp8；int8 约半显存", "Compressed-attention models default fp8; int8 halves VRAM"),
    spec!("kv-resident", ContextKv, Engine, I, "0", "KV 驻留 cell 数", "KV resident cells", "每层在显存保留 N 个 cell，其余放锁页 RAM；0=关闭；启用最小 20480", "Cells kept per layer in VRAM, rest in pinned RAM; 0=off; min 20480"),
    spec!("kv-pool", ContextKv, ServeFronted, en!["on","off"], "on", "KV 池（多 slot）", "KV pool", "多 slot 共享 KV 池；关闭改用 --no-kv-pool，需 max-running≥2", "Shared KV pool across slots; off uses --no-kv-pool"),
    spec!("rope-scaling", ContextKv, Engine, en!["none","linear","yarn"], "none", "上下文扩展", "RoPE scaling", "none / linear（位置插值）/ yarn", "none / linear / yarn"),
    spec!("rope-scale", ContextKv, Engine, F, "1", "扩展系数", "RoPE scale", "linear/yarn 的扩展系数；1=关", "Extension factor for linear/yarn; 1=off"),
    spec!("rope-freq-base", ContextKv, Engine, I, "0", "频率基数", "RoPE freq base", "0 = 用模型自带", "0 = model's own"),
    spec!("rope-freq-scale", ContextKv, Engine, F, "0", "角度收缩", "RoPE freq scale", "0 = 1/--rope-scale", "0 = 1/--rope-scale"),
    spec!("yarn-orig-ctx", ContextKv, Engine, I, "0", "YaRN 原上下文", "YaRN orig ctx", "校正针对的训练上下文；0 = 模型自带", "Trained context target; 0 = model's own"),
    spec!("yarn-ext-factor", ContextKv, Engine, F, "-1", "YaRN ext factor", "YaRN ext factor", "-1 = auto（yarn 时取 1）", "-1 = auto (1 for yarn)"),
    spec!("yarn-attn-factor", ContextKv, Engine, F, "1", "YaRN attn factor", "YaRN attn factor", "YaRN 注意力系数", "YaRN attention factor"),
    spec!("yarn-beta-fast", ContextKv, Engine, F, "32", "YaRN beta-fast", "YaRN beta-fast", "", ""),
    spec!("yarn-beta-slow", ContextKv, Engine, F, "1", "YaRN beta-slow", "YaRN beta-slow", "", ""),

    // ── GPU 与多卡 ──
    spec!("gpu", Gpu, ServeFronted, S, "仅 GPU 0", "GPU 列表", "GPUs", "如 0、0,1 或 all（按 nvidia-smi 编号）", "e.g. 0, 0,1 or all (nvidia-smi numbering)"),
    spec!("gpu-mode", Gpu, ServeFronted, en!["peer","split","tensor","pool"], "多卡必填", "多卡模式", "GPU mode", "peer / split / tensor / pool", "peer / split / tensor / pool"),
    spec!("gpu-share", Gpu, ServeFronted, S, "按模式默认", "显存份额", "GPU share", "各卡相对份额，如 3,1；单卡不可用", "Relative shares per card, e.g. 3,1"),
    spec!("gpu-plan", Gpu, Engine, B, "关", "打印 GPU 方案", "GPU plan", "打印 GPU 选择 JSON 后退出", "Print GPU plan JSON and exit"),
    spec!("no-pool", Gpu, Engine, B, "关", "禁用 CPU 专家池", "Disable CPU pool", "只保留 GPU 路径", "GPU-only floor"),

    // ── 专家缓存与内存调度 ──
    spec!("expert-cache", ExpertMem, Engine, S, "有 profile 时 auto", "专家缓存数", "Expert cache", "常驻显存专家数或 auto", "Resident expert blobs or auto"),
    spec!("vram-reserve-mib", ExpertMem, Engine, I, "各模型自留余量", "显存预留 MiB", "VRAM reserve MiB", "主卡为空闲图/scratch/head 预留的显存", "VRAM kept free for graphs/scratch/head"),
    spec!("vram-elastic", ExpertMem, Engine, B, "关", "弹性显存分段", "Elastic VRAM", "专家缓存分段，配合 POST /v1/vram 缩放（Flash-Next）", "Segmented expert cache for POST /v1/vram (Flash-Next)"),
    spec!("vram-segment-mib", ExpertMem, Engine, I, "512", "分段大小 MiB", "VRAM segment MiB", "vram-elastic 的段大小（≥64）", "Segment size for vram-elastic (>=64)"),
    spec!("adapt-every", ExpertMem, Engine, I, "1", "自适应周期", "Adapt every", "每 N 个解码窗口做一轮；0=冻结", "Round every N decode windows; 0=off"),
    spec!("adapt-decay", ExpertMem, Engine, F, "0.85", "路由计数衰减", "Adapt decay", "每轮后路由计数乘以的系数", "Decay applied to routing counts"),
    spec!("adapt-swaps", ExpertMem, Engine, I, "96", "每轮换入上限", "Adapt swaps", "每轮最多换入的专家数；0=关", "Max experts swapped per round; 0=off"),
    spec!("peer-exclusive", ExpertMem, Engine, B, "auto", "peer 独占", "Peer exclusive", "peer 专家只存 peer 卡不再复制 RAM", "Peer experts held on peer card only"),
    spec!("peer-reserve-mib", ExpertMem, Engine, I, "600", "peer 预留 MiB", "Peer reserve MiB", "peer 卡空闲显存预留", "VRAM left free on peer card"),
    spec!("peer-adapt-swaps", ExpertMem, Engine, I, "= adapt-swaps", "peer 换入上限", "Peer adapt swaps", "peer 缓存每步交换数", "Peer swaps per adaptation step"),
    spec!("prefill-cpu-share", ExpertMem, Engine, F, "0.6", "预填充 CPU 份额", "Prefill CPU share", "流式提示专家由 CPU 计算的比例 0..1", "Share of streamed prompt experts computed on CPU"),
    spec!("pool-workers", ExpertMem, Engine, I, "auto", "CPU 池线程数", "Pool workers", "CPU 专家池工作线程数；缺省自动", "CPU expert pool worker count; auto"),
    spec!("pool-affinity", ExpertMem, Engine, en!["all","auto","p-cores"], "auto", "CPU 池核心策略", "Pool affinity", "all / auto / p-cores", "all / auto / p-cores"),
    spec!("mmap-experts", ExpertMem, Engine, B, "关", "回退文件映射", "mmap experts", "退出默认常驻 RAM 副本，退回 mmap", "Opt out of resident RAM copy"),
    spec!("shared-expert-arena", ExpertMem, Engine, S, "无", "共享专家 arena 文件", "Shared arena", "MAP_SHARED 文件，建议 /dev/shm", "MAP_SHARED file, use /dev/shm"),
    spec!("resident-cpu-experts", ExpertMem, Engine, B, "关", "RAM 常驻专家", "Resident CPU experts", "配合 mmap 将专家常驻普通 RAM", "Keep experts resident in ordinary RAM"),
    spec!("resident-experts", ExpertMem, Engine, B, "有 profile 时开", "低内存常驻模式", "Resident experts", "mmap + resident-cpu-experts，副本尽量锁页", "Low-RAM resident mode"),
    spec!("resident-budget-gib", ExpertMem, Engine, S, "auto", "常驻 RAM 预算 GiB", "Resident budget GiB", "最多 N GiB 专家放 RAM；auto=能放多少放多少", "Max GiB of experts in RAM; auto"),
    spec!("expert-profile", ExpertMem, Engine, S, "引擎自带", "专家 profile", "Expert profile", "启动时摆放的 profile 文件", "Profile file placed at start"),
    spec!("expert-profile-save", ExpertMem, Engine, S, "关", "保存 profile 路径", "Expert profile save", "退出及周期保存学到的专家摆放", "Save learned profile on QUIT and periodically"),
    spec!("expert-profile-save-every", ExpertMem, Engine, I, "10", "profile 保存间隔（分钟）", "Profile save every (min)", "0 = 仅退出时保存", "0 = on QUIT only"),
    spec!("ram-reserve-mib", ExpertMem, Engine, I, "2048", "系统 RAM 预留 MiB", "RAM reserve MiB", "留给系统其余部分；0=关闭守护", "RAM left for the rest of the system; 0=off"),

    // ── 预填充与并发 ──
    spec!("prefill", Prefill, Engine, S, "auto", "预填充分块", "Prefill chunk", "auto 或分块 token 数（如 8192）", "auto or chunk token count"),
    spec!("max-running", Prefill, ServeFronted, I, "1", "并发请求数", "Max running", "1..64，同时运行的请求数", "1..64 concurrent requests"),
    spec!("short-read", Prefill, Engine, I, "64", "短读阈值", "Short read", "最多 N 个新 token 走解码窗口；0=关", "Fresh text tokens via decode windows; 0=off"),
    spec!("no-prompt-skip", Prefill, Engine, B, "关", "禁用 prompt skip", "No prompt skip", "所有提示行逐层跑完（DeepSeek）", "Run every prompt row through every layer"),
    spec!("prompt-cache-root", Prefill, Engine, I, "2048", "首轮检查点阈值", "Prompt cache root", "首轮边界 ≥N token 才存检查点；0=从不", "Checkpoint first turn boundary when >=N tokens"),

    // ── 投机解码 ──
    spec!("spec", Speculative, Engine, I, "按 drafter（8/6/0）", "投机窗口大小", "Spec window", "验证窗口最大 token 数；0/1=关闭", "Max verify window tokens; 0/1=off"),
    spec!("drafter", Speculative, Engine, en!["dmtp","dflash2","mtp"], "自动", "草稿器", "Drafter", "dmtp / dflash2 / mtp", "dmtp / dflash2 / mtp"),
    spec!("draft-experts", Speculative, Engine, I, "32", "草稿专家数", "Draft experts", "DSpark 草稿器每阶段保留专家数（32/64/96/128/0）", "DSpark experts kept per stage"),
    spec!("suffix-draft", Speculative, Engine, I, "3", "suffix 草稿长度", "Suffix draft", "prompt lookup 草稿长度；0=仅 MTP", "Suffix draft length; 0=MTP only"),
    spec!("mtp-window", Speculative, Engine, I, "32768", "MTP 窗口", "MTP window", "草稿器关注最近 N 个 cell；0=全部", "Drafter attends to last N cells; 0=all"),
    spec!("mtp-max-t", Speculative, Engine, I, "0", "MTP 窗口上限", "MTP max tokens", "0 = --spec", "0 = --spec"),
    spec!("relaxed-drafting", Speculative, Engine, O, "关（单独=0.5）", "放宽草稿验收", "Relaxed drafting", "更快但非精确采样分布；可带 P∈(0,1]", "Faster but not exact sampling; optional P"),

    // ── 会话缓存 ──
    spec!("prompt-cache", Session, Engine, I, "6", "会话检查点数", "Prompt checkpoints", "请求间保留的检查点数量；0=每次重读", "Checkpoints kept between requests; 0=off"),
    spec!("prompt-cache-every", Session, Engine, I, "16384", "每 N token 检查点", "Checkpoint every N", "每 N 个新提示 token 存一次；0=关", "Checkpoint every N fresh tokens; 0=off"),
    spec!("checkpoint-pool-mib", Session, Engine, I, "4096", "检查点池 MiB", "Checkpoint pool MiB", "各 slot 检查点共享的锁页 RAM", "Pinned RAM shared by slot checkpoints"),
    spec!("conversation-cache-mib", Session, Engine, I, "0", "会话缓存 RAM MiB", "Conversation cache MiB", "停放会话的 RAM 预算；0=关", "RAM budget for parked conversations; 0=off"),
    spec!("conversation-cache-prefault-mib", Session, Engine, I, "0", "预取缓冲 MiB", "Prefault buffer MiB", "后台预取缓冲预算", "Background parking buffer budget"),
    spec!("conversation-cache-slots", Session, Engine, I, "4", "停放会话上限", "Parked conversations", "最多停放会话数", "Max parked conversations"),
    spec!("conversation-cache-min-free-mib", Session, Engine, I, "2560", "停放 RAM 下限 MiB", "Parking RAM floor MiB", "停放时的物理 RAM 下限", "Physical RAM floor when parking"),
    spec!("conversation-cache-min-tokens", Session, Engine, I, "0", "停放最小 token", "Park min tokens", "仅停放 ≥N token 的会话；0=全部", "Park conversations >=N tokens"),
    spec!("conversation-cache-eviction", Session, Engine, en!["lru","value"], "lru", "淘汰策略", "Eviction", "lru=最旧优先；value=每 MiB 价值最低优先", "lru or value"),
    spec!("conversation-cache-disk-mib", Session, Engine, I, "0", "磁盘会话缓存 MiB", "Disk conversation cache MiB", "停放到磁盘的容量上限；0=关", "Parked conversations on disk; 0=off"),
    spec!("conversation-cache-disk-min-tokens", Session, Engine, I, "模型底线（多为 8192）", "磁盘最小 token", "Disk min tokens", "磁盘层仅存 ≥N token 的会话", "Disk tier stores conversations >=N tokens"),
    spec!("conversation-cache-disk-queue-mib", Session, Engine, I, "4096", "写盘队列 RAM MiB", "Disk queue MiB", "写盘途中会话占用的 RAM 上限", "RAM held while writing to disk"),
    spec!("conversation-cache-dir", Session, Engine, S, "模型缓存目录", "磁盘缓存目录", "Disk cache dir", "磁盘层目录", "Folder for disk cache"),
    spec!("turn-token", Session, Engine, I, "模型包自带", "回合起始 token", "Turn token", "开启一轮对话的 token id", "Token that opens a chat turn"),
    spec!("tail-role-token", Session, Engine, I, "-1", "尾部角色 token", "Tail role token", "-1=关；该角色末轮不计入检查点", "Trailing role excluded from checkpoint; -1=off"),
    spec!("stall-seconds", Session, Engine, I, "60", "卡死超时秒", "Stall seconds", "心跳停止 N 秒重启引擎；0=从不", "Restart engine when heartbeat stalls N s"),

    // ── PLE 与 n-gram 表 ──
    spec!("ple-io", Ple, Engine, en!["direct","ram"], "direct", "PLE 读取方式", "PLE I/O", "direct=SSD 直读；ram=整表锁进 RAM", "direct=SSD reads; ram=locked in RAM"),
    spec!("ple-row-cache", Ple, Engine, I, "1048576", "PLE 行缓存", "PLE row cache", "缓存已取行数（每行 90B）；0=关", "Fetched row cache; 0=off"),
    spec!("ple-inflight", Ple, Engine, I, "256", "PLE 并发读", "PLE inflight", "在途 SSD 读请求数", "Outstanding SSD reads"),
    spec!("ple-delay-us", Ple, Engine, I, "0", "PLE 读取延迟注入 us", "PLE delay us", "故障注入：每次读不少于 U 微秒", "Fault injection delay per row read"),

    // ── 采样与推理默认值（Server）──
    spec!("temperature", Sampling, ServeFronted, F, "模型文件", "温度", "Temperature", "0 = greedy", "0 = greedy"),
    spec!("top-p", Sampling, ServeFronted, F, "模型文件", "top-p", "top-p", "核采样阈值 0<x≤1", "Nucleus cutoff"),
    spec!("top-k", Sampling, ServeFronted, I, "模型文件", "top-k", "top-k", "保留最可能的 K 个 token；0=关", "Keep K likeliest tokens; 0=off"),
    spec!("min-p", Sampling, Server, F, "模型文件", "min-p", "min-p", "相对最大概率的截断 0..1", "Relative probability cutoff"),
    spec!("presence-penalty", Sampling, Server, F, "模型文件", "presence-penalty", "presence-penalty", "已出现 token 固定惩罚", "Flat penalty on seen tokens"),
    spec!("frequency-penalty", Sampling, Server, F, "模型文件", "frequency-penalty", "frequency-penalty", "按出现次数累加惩罚", "Penalty growing with count"),
    spec!("repetition-penalty", Sampling, Server, F, "模型文件", "repetition-penalty", "repetition-penalty", "重复惩罚倍数 >0（1=关）", "Multiplicative repetition penalty"),
    spec!("penalty-last-n", Sampling, Server, I, "模型文件", "penalty-last-n", "penalty-last-n", "惩罚回看窗口（≤4096）", "Penalty window in tokens"),
    spec!("seed", Sampling, ServeFronted, I, "模型文件", "随机种子", "Seed", "固定随机采样种子", "Fix sampling seed"),
    spec!("tfs", Sampling, Server, F, "模型文件", "tfs", "tfs", "tail-free cutoff 0..1（0/1=关）", "Tail-free cutoff"),
    spec!("typical", Sampling, Server, F, "模型文件", "typical", "typical", "locally typical 0..1（0/1=关）", "Locally typical cutoff"),
    spec!("top-a", Sampling, Server, F, "模型文件", "top-a", "top-a", "保留 p ≥ top_a·p_max²", "top-a cutoff"),
    spec!("xtc-threshold", Sampling, Server, F, "模型文件", "xtc-threshold", "xtc-threshold", "XTC 丢弃阈值 0..0.5", "XTC drop threshold"),
    spec!("xtc-probability", Sampling, Server, F, "模型文件", "xtc-probability", "xtc-probability", "XTC 丢弃概率 0..1（0=关）", "XTC drop chance"),
    spec!("dynatemp-min", Sampling, Server, F, "模型文件", "dynatemp-min", "dynatemp-min", "动态温度下限", "Dynamic temperature floor"),
    spec!("dynatemp-max", Sampling, Server, F, "模型文件", "dynatemp-max", "dynatemp-max", "动态温度上限", "Dynamic temperature ceiling"),
    spec!("dynatemp-exponent", Sampling, Server, F, "模型文件", "dynatemp-exponent", "dynatemp-exponent", "动态温度熵指数", "Entropy exponent"),
    spec!("smoothing-factor", Sampling, Server, F, "模型文件", "smoothing-factor", "smoothing-factor", "koboldcpp 平滑强度（0=关）", "Smoothing strength"),
    spec!("smoothing-curve", Sampling, Server, F, "模型文件", "smoothing-curve", "smoothing-curve", "koboldcpp 平滑曲线", "Smoothing curve"),
    spec!("thinking-temperature", Sampling, Server, F, "模型文件", "thinking-temperature", "thinking-temperature", "思考块内温度；回答阶段恢复 temperature", "Temperature inside thinking blocks"),

    // ── 思考与回答控制（Server）──
    spec!("reasoning-effort", Reasoning, Server, en!["none","low","medium","high","xhigh","max"], "模型模板决定", "推理力度默认值", "Reasoning effort", "none/low/medium/high/xhigh/max", "Default reasoning effort"),
    spec!("reasoning-budget-tokens", Reasoning, Server, I, "未设置", "思考预算 token", "Reasoning budget", "默认思考预算；0=无", "Default thinking budget tokens"),
    spec!("thinking-loop-tokens", Reasoning, Server, I, "256", "思考循环阈值", "Thinking loop tokens", "同一 token 连续重复 N 次结束思考；0=从不", "End thinking after N repeated tokens"),
    spec!("thinking-max-codeblocks", Reasoning, Server, I, "0", "思考代码块上限", "Thinking max codeblocks", "完成 N 个代码块后结束思考；0=关", "End thinking after N code blocks"),
    spec!("force-call-on-reopen", Reasoning, Server, B, "关", "重开思考强制调用", "Force call on reopen", "第二次思考块前强制工具调用", "Force a call when thinking reopens"),
    spec!("answer-room", Reasoning, Server, S, "auto", "回答预留空间", "Answer room", "auto 或整数 token（0=无）", "auto or integer tokens"),

    // ── 语法与过滤 ──
    spec!("grammar", Grammar, ServeFronted, en!["on","off"], "on", "语法约束", "Grammar", "工具调用/JSON 语法约束；关闭输出 --no-grammar", "Grammar enforcement; off = --no-grammar"),
    spec!("gbnf-grammar", Grammar, Server, en!["on","off"], "off", "GBNF 语法", "GBNF grammar", "允许请求自带 GBNF/grammar_schema", "Allow request GBNF / grammar_schema"),
    spec!("more-samplers", Grammar, ServeFronted, en!["on","off"], "off", "扩展采样器", "More samplers", "允许 tfs/typical/top-a/xtc/dynatemp/smoothing", "Allow kobold-style samplers"),
    spec!("script-filter", Grammar, Engine, en!["off","auto","ban-cjk"], "off", "跨语言脚本过滤", "Script filter", "off / auto / ban-cjk", "off / auto / ban-cjk"),
    spec!("route-tail-skip", Grammar, Engine, O, "关（单独=k-1）", "MoE 尾部跳过（有损）", "Route tail skip (lossy)", "丢弃排名靠后的未驻留专家；更快但精度降低", "Drop low-ranked non-resident experts; lossy"),
    spec!("route-prior", Grammar, Engine, O, "关（单独=0.5）", "MoE 路由偏置（有损）", "Route prior (lossy)", "给已驻留专家 router logit 加偏置；更快但精度降低", "Bias router toward held experts; lossy"),

    // ── 控制向量 ──
    spec!("control-vector-scaled", ControlVector, Engine, S, "无", "控制向量", "Control vector", "FILE:SCALE[,...]（llama.cpp GGUF 控制向量）", "FILE:SCALE[,...]"),
    spec!("control-vector-layer-range", ControlVector, Engine, P, "1..最后一层", "层范围", "Layer range", "起始层 结束层（含端点）", "First and last layer (inclusive)"),
    spec!("cvec-mode", ControlVector, Engine, en!["add","project"], "add", "控制向量模式", "CVec mode", "add / project", "add / project"),
    spec!("cvec-dir", ControlVector, Engine, S, "per-layer", "方向策略", "CVec direction", "per-layer 或 single:L", "per-layer or single:L"),

    // ── Vision ──
    spec!("vision", Vision, ServeFronted, O, "off", "视觉模式", "Vision", "可留空=默认；off/dynamic/cpu/GPU 编号", "Optional value: off/dynamic/cpu/GPU index"),
    spec!("vision-exe", Vision, Server, S, "内置 basalt-vision", "vision 可执行文件", "Vision exe", "自定义视觉侧车路径", "Custom sidecar path"),
    spec!("vision-external", Vision, Engine, B, "关", "外部 vision 嵌入", "Vision external", "图像 embedding 由 basalt-vision 提供", "Embeddings from basalt-vision"),
    spec!("media-cache", Vision, Server, B, "关", "媒体缓存", "Media cache", "复用内存中的图像 embedding（dynamic）", "Reuse in-memory image embeddings"),
    spec!("image-url-host", Vision, Server, R, "无", "允许的图片 URL 主机", "Image URL hosts", "可重复，其他机器的 URL 来源", "Repeatable allowed image URL hosts"),
    spec!("image-dir", Vision, Server, R, "无", "允许的图片目录", "Image dirs", "可重复，其他机器的图片文件目录", "Repeatable allowed image dirs"),
    spec!("image-remote-only", Vision, Server, B, "关", "把本机请求也当远端", "Image remote only", "本机只允许 data URL 与白名单", "Treat local requests as remote"),
    spec!("video-max-tokens", Vision, Server, I, "模型预算", "视频最大 token", "Video max tokens", "64..262144", "64..262144"),
    spec!("fit-max-tokens", Vision, Server, B, "关", "截断 max_tokens", "Fit max tokens", "把 max_tokens 钳制到剩余上下文", "Clamp max_tokens to remaining context"),

    // ── 诊断、性能与调试 ──
    spec!("debug", Diagnostics, Server, B, "关", "调试日志", "Debug", "每请求一行 + 原始模型输出", "Per-request line and raw model text"),
    spec!("request-lines", Diagnostics, Server, B, "关", "逐请求摘要", "Request lines", "回显引擎每请求摘要到 stdout", "Echo per-request summaries"),
    spec!("health-loading", Diagnostics, Server, en!["200","503"], "200", "加载中 /health 状态码", "Health loading status", "200（loaded:false）或 503（带 Retry-After）", "200 or 503 while loading"),
    spec!("totals-file", Diagnostics, Server, S, "<config>.totals.json", "统计文件", "Totals file", "持久化 token 计数；none 禁用", "Persistent token counters; none=off"),
    spec!("totals-reset", Diagnostics, Server, B, "关", "重置统计", "Totals reset", "重置持久化计数", "Reset persistent counters"),
    spec!("cost-in", Diagnostics, Server, F, "0", "输入价格 USD/M", "Cost in USD/M", "每百万输入 token 美元", "Price per M input tokens"),
    spec!("cost-out", Diagnostics, Server, F, "0", "输出价格 USD/M", "Cost out USD/M", "每百万输出 token 美元", "Price per M output tokens"),
    spec!("cost-cache-write", Diagnostics, Server, F, "= cost-in", "缓存写价格", "Cache write cost", "每百万新输入 token 美元", "Price per M cache-write tokens"),
    spec!("cost-cache-hit", Diagnostics, Server, F, "= cost-in", "缓存命中价格", "Cache hit cost", "每百万复用 token 美元", "Price per M cache-hit tokens"),
    spec!("decode-timing", Diagnostics, Engine, B, "关", "解码计时", "Decode timing", "解码窗口/host 阶段/自适应交换", "Decode windows, host phases, swap bytes"),
    spec!("wait-stats", Diagnostics, Engine, B, "关", "等待统计", "Wait stats", "host 侧等待时间", "Host wait times in decode loop"),
    spec!("profile", Diagnostics, Engine, B, "关", "阶段 profile", "Profile", "GPU 阶段耗时", "GPU stage times"),
    spec!("stats", Diagnostics, Engine, B, "关", "阶段明细", "Stats", "打印逐阶段明细", "Print per-stage breakdown"),
    spec!("stage-timing", Diagnostics, Engine, B, "关", "阶段 kernel 占比", "Stage timing", "按 kernel 数的占比（不是时间）", "Kernel-count shares per stage"),
    spec!("gpu-only-full", Diagnostics, Engine, B, "关", "GPU 真正下限测量", "GPU-only full", "pre+post+LM head，无 CPU 池", "True per-token GPU floor"),
    spec!("graph-only", Diagnostics, Engine, B, "关", "仅 pre 图测量", "Graph only", "仅重放 48 个 pre 图", "Replay pre graphs only"),
    spec!("gpu-stages", Diagnostics, Engine, B, "关", "GPU 三图测量", "GPU stages", "三张图（mixer/ffn+router/post）外部计时", "Three-graph external timing"),
    spec!("gap-warnings", Diagnostics, Engine, O, "50（毫秒）", "解码间隙告警", "Gap warnings", "可留空或填毫秒阈值 / all", "Optional ms threshold or all"),
    spec!("trace-ring", Diagnostics, Engine, I, "关（最大 60）", "黑匣子秒数", "Trace ring seconds", "保留最近 N 秒 trace 事件", "Seconds of trace events kept"),
    spec!("trace-dir", Diagnostics, Engine, S, "basalt-traces", "trace 输出目录", "Trace dir", "", ""),
    spec!("trace-gap-ms", Diagnostics, Engine, I, "关", "间隙转储阈值 ms", "Trace gap ms", "解码间隙 ≥N ms 时导出", "Dump flight recorder on gap >=N ms"),
    spec!("draft-log", Diagnostics, Engine, S, "无", "草稿日志", "Draft log", "每个解码窗口一行", "One line per decode window"),
    spec!("reproducible", Diagnostics, Engine, B, "关", "可复现模式", "Reproducible", "使用固定代价而非实测时间", "Use fixed costs instead of measured"),
    spec!("force-zero-doorbell", Diagnostics, Engine, B, "关（TEST）", "zero-doorbell 测试图", "Force zero-doorbell", "TEST：输出会错误", "TEST: output is wrong"),
    spec!("ppl-base", Diagnostics, Engine, S, "无", "ppl KL 基线", "PPL base", "llama.cpp KL 散度基线文件", "KL baseline file"),
    spec!("ppl-out", Diagnostics, Engine, S, "无", "ppl 输出文件", "PPL out", "逐行结果输出位置", "Per-row output file"),
    spec!("dump-residual", Diagnostics, Engine, S, "无", "转储残差 R", "Dump residual", "最终残差 f32 输出路径", "Dump final residual"),
    spec!("dump-routing", Diagnostics, Engine, S, "无", "转储路由", "Dump routing", "每层每位置专家 ID 与权重", "Dump routed experts"),
    spec!("dump-mixed", Diagnostics, Engine, S, "无", "转储注意力后残差", "Dump mixed", "post-attention 残差输出路径", "Dump post-attention residual"),
    spec!("no-capture", Diagnostics, Engine, B, "关", "禁用图重放", "No capture", "逐层直接执行", "Run layers directly"),
    spec!("exp", Diagnostics, Engine, R, "无", "实验开关", "Experiment", "可重复；NAME=VALUE", "Repeatable NAME=VALUE"),

    // ── 服务与安全（Server）──
    spec!("allowed-host", Service, Server, R, "无", "允许的 Host", "Allowed hosts", "可重复；\"*\" 关闭校验", "Repeatable Host names"),
    spec!("cors-origin", Service, Server, R, "无", "允许的跨域 Origin", "CORS origins", "可重复", "Repeatable CORS origins"),
    spec!("session-headers", Service, Server, S, "无", "会话 ID 头", "Session headers", "逗号分隔，优先于内建顺序", "Comma-separated header names"),
    spec!("max-payload-mib", Service, Server, I, "256", "最大请求体 MiB", "Max payload MiB", "超过返回 413", "Largest request body; 413 above"),
    spec!("lazy", Service, Server, B, "关", "惰性加载", "Lazy start", "启动时不加载，首个请求再加载", "Start unloaded; load on first request"),
    spec!("idle-unload", Service, Server, F, "关", "空闲卸载秒", "Idle unload", "空闲 N 秒后卸载模型", "Unload after N s idle"),
    spec!("idle-sleep", Service, Server, F, "关", "空闲休眠秒", "Idle sleep", "空闲 N 秒后释放显存（Linux）", "Sleep after N s idle (Linux)"),
    spec!("model-cache-mib", Service, Server, I, "0", "模型停放 RAM MiB", "Model cache MiB", "停放切换走的模型（多模型，Linux）", "Park swapped-out models in RAM"),
    spec!("min-free-vram-mib", Service, Server, I, "关", "加载前最小空闲显存", "Min free VRAM MiB", "显存不足则 503", "Load only when this much VRAM is free"),
];

pub fn spec_by_id(id: &str) -> Option<&'static ParamSpec> {
    SPECS.iter().find(|s| s.id == id)
}

/// 生成参数 argv（不含 --host/--port/--model 等基础项）。
pub fn build_param_args(values: &ParamMap) -> Vec<String> {
    let mut args = Vec::new();
    for spec in SPECS {
        let Some(v) = values.get(spec.id) else { continue };
        emit_spec(spec, v, &mut args);
    }
    args
}

fn emit_spec(spec: &ParamSpec, v: &ParamValue, args: &mut Vec<String>) {
    let flag = spec.flag();
    match spec.kind {
        ParamKind::Bool => {
            if matches!(v, ParamValue::Bool(true)) {
                args.push(flag);
            }
        }
        ParamKind::Int => {
            if let ParamValue::Int(n) = v {
                args.push(flag);
                args.push(n.to_string());
            }
        }
        ParamKind::Float => match v {
            ParamValue::Float(f) => {
                args.push(flag);
                args.push(format_float(*f));
            }
            ParamValue::Int(n) => {
                args.push(flag);
                args.push(n.to_string());
            }
            _ => {}
        },
        ParamKind::Str => {
            if let ParamValue::Str(s) = v {
                if !s.trim().is_empty() {
                    args.push(flag);
                    args.push(s.trim().to_string());
                }
            }
        }
        ParamKind::Enum(_) => {
            if let ParamValue::Str(s) = v {
                let s = s.trim();
                if s.is_empty() {
                    return;
                }
                if spec.id == "grammar" || spec.id == "kv-pool" {
                    if s == "off" {
                        if let Some(neg) = spec.neg_flag() {
                            args.push(neg);
                        }
                    } else {
                        args.push(flag);
                    }
                } else {
                    args.push(flag);
                    args.push(s.to_string());
                }
            }
        }
        ParamKind::Optional => {
            if let ParamValue::Str(s) = v {
                let s = s.trim();
                args.push(flag);
                if !s.is_empty() {
                    args.push(s.to_string());
                }
            }
        }
        ParamKind::Repeat => {
            if let ParamValue::List(items) = v {
                for item in items {
                    let item = item.trim();
                    if !item.is_empty() {
                        args.push(flag.clone());
                        args.push(item.to_string());
                    }
                }
            } else if let ParamValue::Str(s) = v {
                for item in s.split('\n') {
                    let item = item.trim();
                    if !item.is_empty() {
                        args.push(flag.clone());
                        args.push(item.to_string());
                    }
                }
            }
        }
        ParamKind::Pair => {
            if let ParamValue::List(items) = v {
                if items.len() == 2 {
                    args.push(flag);
                    args.push(items[0].trim().to_string());
                    args.push(items[1].trim().to_string());
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warn,
}

#[derive(Debug, Clone)]
pub struct Issue {
    pub severity: Severity,
    pub zh: String,
    pub en: String,
}

impl Issue {
    fn err(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            zh: zh.into(),
            en: en.into(),
        }
    }
    fn warn(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warn,
            zh: zh.into(),
            en: en.into(),
        }
    }
    pub fn text(&self, zh: bool) -> &str {
        if zh {
            &self.zh
        } else {
            &self.en
        }
    }
}

fn int_arg(values: &ParamMap, id: &str) -> Option<i64> {
    match values.get(id) {
        Some(ParamValue::Int(n)) => Some(*n),
        _ => None,
    }
}

fn str_arg<'a>(values: &'a ParamMap, id: &str) -> Option<&'a str> {
    values.get(id).and_then(|v| v.as_str())
}

/// 校验参数取值、互斥/依赖关系与高级自由参数。
pub fn validate(values: &ParamMap, extra_args: &[String], known_flags: &HashSet<String>) -> Vec<Issue> {
    let mut issues = Vec::new();
    for spec in SPECS {
        let Some(v) = values.get(spec.id) else { continue };
        match spec.kind {
            ParamKind::Int => {
                if !matches!(v, ParamValue::Int(_)) {
                    issues.push(Issue::err(
                        format!("{} 需要整数", spec.id),
                        format!("{} expects an integer", spec.id),
                    ));
                }
            }
            ParamKind::Float => {
                if !matches!(v, ParamValue::Float(_) | ParamValue::Int(_)) {
                    issues.push(Issue::err(
                        format!("{} 需要数字", spec.id),
                        format!("{} expects a number", spec.id),
                    ));
                }
            }
            ParamKind::Enum(allowed) => {
                if let Some(s) = v.as_str() {
                    if !allowed.contains(&s) {
                        issues.push(Issue::err(
                            format!("{} 取值 {s} 不在允许范围 {:?}", spec.id, allowed),
                            format!("{} value {s} not in {:?}", spec.id, allowed),
                        ));
                    }
                }
            }
            ParamKind::Pair => {
                if let ParamValue::List(items) = v {
                    if items.len() != 2 {
                        issues.push(Issue::err(
                            format!("{} 需要恰好两个值", spec.id),
                            format!("{} expects exactly two values", spec.id),
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    // 同名冲突 / 依赖
    let kv = str_arg(values, "kv");
    if values.contains_key("kv-resident") && matches!(kv, Some("k8v4" | "k8v5")) {
        issues.push(Issue::err(
            "kv-resident 不能与 --kv k8v4 / k8v5 同时使用",
            "kv-resident cannot be combined with --kv k8v4 / k8v5",
        ));
    }
    if str_arg(values, "kv-pool") == Some("off") {
        let mr = int_arg(values, "max-running").unwrap_or(1);
        if mr < 2 {
            issues.push(Issue::err(
                "--no-kv-pool 需要 --max-running ≥ 2",
                "--no-kv-pool requires --max-running >= 2",
            ));
        }
    }
    if let Some(mr) = int_arg(values, "max-running") {
        if !(1..=64).contains(&mr) {
            issues.push(Issue::err(
                "--max-running 必须在 1..64",
                "--max-running must be within 1..64",
            ));
        }
    }
    if let Some(mode) = str_arg(values, "gpu-mode") {
        let gpu = str_arg(values, "gpu").unwrap_or("");
        let multi = gpu == "all" || gpu.contains(',');
        if !multi {
            issues.push(Issue::err(
                format!("--gpu-mode {mode} 需要 2 张及以上显卡（--gpu 0,1 或 all）"),
                format!("--gpu-mode {mode} needs two or more GPUs (--gpu 0,1 or all)"),
            ));
        }
    }
    if values.contains_key("gpu-share") {
        let gpu = str_arg(values, "gpu").unwrap_or("");
        if gpu != "all" && !gpu.contains(',') {
            issues.push(Issue::err(
                "--gpu-share 仅适用于多卡",
                "--gpu-share applies to multiple GPUs only",
            ));
        }
    }
    if values.contains_key("control-vector-layer-range") && !values.contains_key("control-vector-scaled")
    {
        issues.push(Issue::warn(
            "设置了 control-vector-layer-range 但没有控制向量",
            "control-vector-layer-range set without control-vector",
        ));
    }

    // 高级自由参数
    for raw in extra_args {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let first = line.split_whitespace().next().unwrap_or("");
        if !first.starts_with("--") || first.len() <= 2 {
            issues.push(Issue::err(
                format!("高级参数必须以 -- 开头：{line}"),
                format!("Extra argument must start with --: {line}"),
            ));
            continue;
        }
        let id = first.trim_start_matches("--").split('=').next().unwrap_or("");
        let in_registry = SPECS.iter().any(|s| s.id == id || s.neg_flag().is_some_and(|n| n == first));
        if !in_registry && !known_flags.contains(first) {
            issues.push(Issue::warn(
                format!("{first} 不在 --list-flags 或注册表中，可能不被当前引擎支持"),
                format!("{first} is not in --list-flags or the registry; the engine may reject it"),
            ));
        }
    }
    issues
}

/// 解析高级自由参数文本：每行一个参数。
pub fn parse_extra_args(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// 把 UI 文本转成对应类型的 ParamValue。
pub fn value_from_text(kind: ParamKind, text: &str) -> Result<ParamValue, String> {
    let t = text.trim();
    match kind {
        ParamKind::Bool => Ok(ParamValue::Bool(t == "true" || t == "1" || t == "on")),
        ParamKind::Int => t
            .parse::<i64>()
            .map(ParamValue::Int)
            .map_err(|_| format!("不是整数：{t}")),
        ParamKind::Float => t
            .parse::<f64>()
            .map(ParamValue::Float)
            .map_err(|_| format!("不是数字：{t}")),
        ParamKind::Str | ParamKind::Optional => Ok(ParamValue::Str(t.to_string())),
        ParamKind::Enum(allowed) => {
            if t.is_empty() || allowed.contains(&t) {
                Ok(ParamValue::Str(t.to_string()))
            } else {
                Err(format!("取值必须是 {:?}", allowed))
            }
        }
        ParamKind::Repeat => Ok(ParamValue::List(
            t.split('\n')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        )),
        ParamKind::Pair => {
            let parts: Vec<String> = t.split_whitespace().map(|s| s.to_string()).collect();
            if parts.len() == 2 {
                Ok(ParamValue::List(parts))
            } else {
                Err("需要两个值，空格分隔".to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn map(pairs: &[(&str, ParamValue)]) -> ParamMap {
        pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    }

    #[test]
    fn emits_defaults_nothing() {
        assert!(build_param_args(&ParamMap::new()).is_empty());
    }

    #[test]
    fn emits_bool_int_enum_optional_repeat_pair() {
        let m = map(&[
            ("lazy", ParamValue::Bool(true)),
            ("max-context", ParamValue::Int(32768)),
            ("kv", ParamValue::Str("int8".into())),
            ("vision", ParamValue::Str("dynamic".into())),
            ("allowed-host", ParamValue::List(vec!["a.example".into(), "b.example".into()])),
            ("control-vector-layer-range", ParamValue::List(vec!["1".into(), "999".into()])),
            ("relaxed-drafting", ParamValue::Str(String::new())),
        ]);
        let a = build_param_args(&m);
        let s = a.join(" ");
        assert!(s.contains("--lazy"));
        assert!(s.contains("--max-context 32768"));
        assert!(s.contains("--kv int8"));
        assert!(s.contains("--vision dynamic"));
        assert!(s.contains("--allowed-host a.example --allowed-host b.example"));
        assert!(s.contains("--control-vector-layer-range 1 999"));
        // 可选值参数未填值时只输出裸 flag，其后不得跟空参数
        assert!(a.iter().any(|x| x == "--relaxed-drafting"));
        let idx = a.iter().position(|x| x == "--relaxed-drafting").unwrap();
        assert!(a.get(idx + 1).map(|n| !n.is_empty()).unwrap_or(true));
    }

    #[test]
    fn grammar_and_kv_pool_use_negative_form() {
        let m = map(&[
            ("grammar", ParamValue::Str("off".into())),
            ("kv-pool", ParamValue::Str("off".into())),
            ("max-running", ParamValue::Int(4)),
        ]);
        let a = build_param_args(&m).join(" ");
        assert!(a.contains("--no-grammar"));
        assert!(a.contains("--no-kv-pool"));
        assert!(!a.contains("--grammar "));
        assert!(!a.contains("--kv-pool"));
        let issues = validate(&m, &[], &HashSet::new());
        assert!(issues.iter().all(|i| i.severity != Severity::Error));
    }

    #[test]
    fn validation_detects_conflicts() {
        let m = map(&[
            ("kv", ParamValue::Str("k8v4".into())),
            ("kv-resident", ParamValue::Int(20480)),
            ("kv-pool", ParamValue::Str("off".into())),
        ]);
        let issues = validate(&m, &["--bogus-flag".into()], &HashSet::new());
        assert_eq!(issues.iter().filter(|i| i.severity == Severity::Error).count(), 2);
        assert!(issues.iter().any(|i| i.severity == Severity::Warn && i.zh.contains("bogus")));
    }

    #[test]
    fn validation_accepts_flags_outside_listflags_but_in_registry() {
        // v0.7.3 --list-flags 缺失 --draft-experts / --no-prompt-skip，注册表存在时应放行
        let m = map(&[
            ("draft-experts", ParamValue::Int(64)),
            ("no-prompt-skip", ParamValue::Bool(true)),
        ]);
        let known: HashSet<String> = ["--kv".to_string()].into_iter().collect();
        let issues = validate(&m, &[], &known);
        assert!(issues.is_empty(), "{:?}", issues);
    }

    #[test]
    fn text_roundtrip() {
        assert_eq!(value_from_text(ParamKind::Int, "42").unwrap(), ParamValue::Int(42));
        assert_eq!(value_from_text(ParamKind::Float, "0.85").unwrap(), ParamValue::Float(0.85));
        assert!(value_from_text(ParamKind::Int, "x").is_err());
        assert!(value_from_text(ParamKind::Enum(&["a", "b"]), "c").is_err());
    }
}
