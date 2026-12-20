# basalt 启动参数速查（含默认值）

> 来源：`doc/parameter.txt`
> 说明：「默认值」列的 **关** 表示该开关默认不启用；**—** 表示无默认值或为必需参数；「模型/包」指模型文件或模型 pack 自带的设定。

---

## 1. 启动方式

| 形式 | 默认值 / 说明 |
|---|---|
| `basalt serve --config FILE [--python PY] [server args...]` | — 运行 Python 服务（`serve/`），选项与引擎 flag 从配置文件和命令行读取；`--model`、`--config` 路径会转为绝对路径 |
| `basalt serve MODEL.basalt [--python PY] [server args...]` | — 同上，`MODEL.basalt` 即 `--model` |
| `--python PY` | 源码树 `.venv/bin/python`，否则 `python3`；Windows 为 `.venv/Scripts/python.exe`，否则 `python` |
| `basalt --version` | — 打印引擎版本后退出 |
| `basalt generate --model FILE.basalt --tokens "1,2,3" [options]` | — 直接生成模式 |

---

## 2. 模型与输入

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--model FILE` | 必填 | `.basalt` 模型文件：稠密权重、专家、源张量（embedding、PLE 表、原生投影、head）、草稿层、8-bit hyper-connection 副本 |
| `--expert-profile P` | 引擎自带的该模型 profile（或 `data/profiles`） | 启动时摆放的专家 profile（`data/profiles` 格式） |
| `--tokens LIST` | 必填（generate） | 提示词，以逗号分隔的 token ID |
| `--tokens-file PATH` | 无（与 `--tokens` 二选一） | 预分词提示词文件，以逗号或空白分隔 |
| `--max-new N` | `16` | 最大生成 token 数 |
| `--max-context N` | `8192` | KV / 状态容量 |
| `--stop-eos` | 关 | 模型输出回合结束 token 时停止 |
| `--eos-ids LIST` | 模型包（pack）自带 | 配合 `--stop-eos` 指定结束 token ID；指定后隐含启用 `--stop-eos` |
| `--mtp-window N` | `32768`（`0` = 关注所有 cell） | MTP 草稿器可关注最近 N 个 cell |

---

## 3. KV Cache 压缩与流式化

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--kv fp16` | **默认** | KV 以 fp16 存储 |
| `--kv int8` | 未启用 | int8 编码 + 每 64 个值一个 fp16 scale，显存约为 fp16 一半 |
| `--kv nvfp4` | 未启用 | 4-bit K/V：E2M1 编码 + 每 16 值一个 E4M3 scale，K 经 Hadamard 旋转；显存约为 int8 一半，单卡可用 |
| `--kv q4_0` | 未启用 | Hadamard 旋转后的 4-bit K/V，显存约为 int8 一半，精度略低 |
| `--kv k8v4` | 未启用 | 混合：INT8 K（精确注意力分数）+ 旋转 Q4_0 V，816 B/cell（int8 为 1,056）；**不可**与 `--kv-resident` 同用 |
| `--kv k8v5` | 未启用 | 混合：旋转 Q8_0 K + 旋转 Q5_1 V，为 fp16 的 45.3%；实验性、单卡；**不可**与 `--kv-resident` 同用 |
| `--kv fp8` | 压缩注意力（compressed-attention）模型的默认值 | FP8 窗口行 + FP4 压缩行 + 索引键按参考舍入；fp16 则不舍入 |
| `--kv-resident N` | `0`（全部在显存）；启用时最小 `20480` | KV 流式化：每个 QSA 层在显存保留 N 个 cell，整份 K/V 放锁页 RAM，腾出的显存给专家槽位；上下文 ≤ N 不流式。稠密模型：每层前 N 个 cell 驻显存，其余放锁页 RAM，每个 token 经总线读取（无最小值） |

---

## 4. PLE（n-gram 表）读取

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--ple-io direct\|ram` | `direct` | `direct`：4 KiB SSD 读，表不占引擎内存；`ram`：mmap 并在启动时把整表锁进 RAM |
| `--ple-row-cache N` | `1048576`（`0` = 关） | 已取行的有界缓存，每行 90 B |
| `--ple-inflight N` | `256` | 同时在途的 SSD 读请求数 |
| `--ple-delay-us U` | `0`（不注入） | 故障注入：每次行读取完成时间不早于 U 微秒 |

---

## 5. GPU 选择与多卡

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--gpu A,B,..\|all` | 仅 GPU 0 | 使用的 GPU（按 `nvidia-smi` 编号，受 `CUDA_VISIBLE_DEVICES` 约束）；列表第一张为主卡；`all` = 所有可见卡按顺序 |
| `--gpu-mode MODE` | 无默认；多卡时必填 | `peer`：主卡跑所有层，其它卡协助；`split`：层按卡切分；`tensor`：张量并行 |
| `--gpu-share A,B,..` | 无（单卡不可用） | 各卡相对份额，按 `--gpu` 顺序每卡一个正数（如 `3,1`） |
| `--gpu-plan` | 关 | 打印 GPU 选择的单行 JSON 后退出（无需模型） |

---

## 6. 上下文扩展（RoPE / YaRN）

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--rope-scaling T` | 模型文件的 rope 键，否则 `none` | 扩展上下文：`none`、`linear`（位置插值）、`yarn`；启动时固定（缓存中的 K 已是 post-RoPE，一次运行一种缩放） |
| `--rope-scale F` | 模型文件的系数，否则 `1`（关） | `linear` / `yarn` 的扩展系数 |
| `--rope-freq-base N` | `0`（用模型的） | ggml 原始旋钮：频率基数 |
| `--rope-freq-scale F` | `0`（= `1/--rope-scale`） | ggml 原始旋钮：角度收缩 |
| `--yarn-orig-ctx N` | `0`（用模型的） | YaRN 校正所针对的训练上下文长度 |
| `--yarn-ext-factor F` | `-1`（auto：yarn 时取 1） | YaRN 扩展系数 |
| `--yarn-attn-factor F` | `1` | YaRN 注意力系数 |
| `--yarn-beta-fast F` | `32` | YaRN beta-fast |
| `--yarn-beta-slow F` | `1` | YaRN beta-slow |

---

## 7. 采样

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--greedy` | **默认**（argmax） | 贪心解码 |
| `--seed S` | 关（默认 greedy） | 用该 Philox 种子启用随机采样 |
| `--top-k N` / `--top-p F` / `--temperature F` | 未指定（配合 `--seed` 使用） | 采样参数 |

---

## 8. 服务模式（`--serve`）与会话缓存

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--serve` | 关 | 常驻并从 stdin 接收请求（服务模式） |
| `--max-running N` | `1` | 同时运行的最大请求数（等价 vLLM `max_num_seqs`）；1 等同不设置。slot 来自模型 KV 池，更多并发启动时占更多内存 |
| `--kv-pool on\|off` | `on` | on：KV 池为每个 slot 按会话增长供块，每个 slot 可增长到完整 `--max-context`；off：每 slot 独占整份 `--max-context`（启动时固定，需 `--max-running 2+`） |
| `--prompt-cache N` | `6`（每份约 118 MB RAM；`0` = 每次从头发读） | 请求间保留的会话检查点数 |
| `--prompt-cache-root N` | `2048`（`0` = 从不） | 提示词首轮边界长度 ≥ N 时存检查点 |
| `--prompt-cache-every N` | `16384`（`0` = 关） | 每 N 个新提示 token 额外存一次检查点 |
| `--checkpoint-pool-mib N` | `4096` | 所有 slot 检查点共享的锁页 RAM，启动即占用；超出后按 LRU 淘汰 |
| `--ram-reserve-mib N` | `2048`（`0` = 不保留、关闭守护） | 留给系统其余部分的 RAM；专家层与 `--serve` 的 RAM 守护都遵守它 |
| `--conversation-cache-mib N` | `0`（关） | 停放会话的 RAM 预算（停放期间锁页） |
| `--conversation-cache-prefault-mib N` | `0` | 停放会话的后台 RAM 预取缓冲预算 |
| `--conversation-cache-slots N` | `4` | 最多停放的会话数 |
| `--conversation-cache-min-free-mib N` | `2560` | 停放时的物理 RAM 下限 |
| `--conversation-cache-min-tokens N` | `0`（全部停放） | 仅停放 ≥ N token 的会话 |
| `--conversation-cache-eviction NAME` | `lru` | RAM 缓存放不下时先淘汰谁：`lru`（最旧）或 `value`（每 MiB 节省的预期 prefill 最少） |
| `--conversation-cache-disk-mib N` | `0`（关） | 会话停放到磁盘，最多 N MiB，提示词匹配时读回（重启后也可用） |
| `--conversation-cache-disk-min-tokens N` | 模型的底线（多数为 `8192`） | 磁盘层仅存储 ≥ N token 的会话 |
| `--conversation-cache-disk-queue-mib N` | `4096` | 写入磁盘途中的会话同时最多占用 N MiB RAM；更大的不写 |
| `--conversation-cache-dir DIR` | 有磁盘预算时必填；若由 server 启动引擎则用模型缓存目录 | 磁盘层目录 |
| `--stall-seconds N` | `60`（`0` = 从不） | 请求心跳停止 N 秒后结束引擎并重启，避免卡死内核占住 GPU；从 SSD 读专家时单层可能更久 |
| `--vram-elastic` | 关（opt-in） | 专家缓存按段管理（`--vram-segment-mib`，默认 `512`），使 `VRAM <reserve_mib>` 命令（`POST /v1/vram`）可在请求间把显存还给其它程序并在之后收回 |
| `--short-read N` | `64`（`0` = 关） | 最多 N 个新文本 token 走解码窗口而非批量提示路径 |
| `--no-prompt-skip` | 关（默认启用 prompt skip） | 对提前结束的提示行逐层跑完：读更慢，但最后一个提示 token 起的数学一致，仅批量形状舍入不同 |
| `--turn-token ID` | 模型包（pack）自带 | 开启一轮对话的 token |
| `--tail-role-token ID` | `-1`（关） | 位于最后一轮之前、属于该角色的轮次不计入会话检查点（末尾 effort 轮） |

---

## 9. 投机解码与草稿

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--spec N` | 由模型的 drafter 决定：MTP 草稿器 `8`，DSpark/DFly2 草稿器 `6`，无草稿器 `0` | 验证窗口最多 N 个 token（已接受的最后一个 + 最多 N-1 个 MTP 草稿），按接受概率自适应调整；`0`/`1` = 关闭投机 |
| `--drafter NAME` | 单卡或 peer：`dmtp`（pack 含该 section 时）或 `dflash2`；层切分：`mtp` | `dmtp`：MTP 首 token + 其后 DFlash 2 block；`dflash2`：纯 block 草稿器（不可与层切分同用）；`mtp`：仅 MTP |
| `--draft-experts N` | `32`（可选 `32/64/96/128`；`0` = 全部） | DSpark 草稿器每阶段按随包排名保留的专家数 |
| `--relaxed-drafting [P]` | 关（精确）；单独写 = `0.5`，P ∈ (0, 1] | 采样请求保留目标模型给概率 ≥ P 的草稿：更快但**非精确采样分布**；P 越低越快越不精确；tool calls、控制 token、logit_bias 与 greedy 保持精确 |
| `--suffix-draft N` | `3`（`0` = 仅 MTP） | prompt lookup：上文最后 N+ 个 token 之前出现过重复时据此起草 |
| `--mtp-max-t M` | `0`（= `--spec`） | MTP 窗口上限 M 个 token；更长的由 suffix 提供 |

---

## 10. MoE 有损路由加速（更快但精度更低，默认关）

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--route-tail-skip [R]` | 关（精确）；单独写 = `k-1`，R ∈ 1..k-1 | 解码窗口内，若某条涉及未驻留专家的路由项排名 ≤ R（按 router 权重，0 起），则该专家既不拷贝也不计算，其余权重不变；R 越小丢得越多 |
| `--route-prior [LAMBDA]` | 关（精确）；单独写 = `0.5`，LAMBDA ∈ (0, 16] | 视作已驻留专家的 router logit 加上 LAMBDA 来选 k 个专家，权重仍用原 router；LAMBDA 越大越偏向已驻留专家 |

---

## 11. 语法 / 文本过滤 / 扩展采样器

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--grammar on\|off` | `off` | `--serve`：对采样 token 强制请求的 grammar（tool-call、JSON-schema 或 JSON-object），词表来自 pack |
| `--script-filter M` | `off`（精确） | `--serve`：抑制跨语言脚本泄漏（CJK、谚文、假名、西里尔、泰文、阿拉伯文、希伯来文、天城文）；`auto` = 对非提示脚本 −10 logit 惩罚并自适应解锁（仅命中时重抽）；`ban-cjk` = 对 CJK/谚文硬 −inf 禁止（中文/韩文提示也生效）；可按请求覆盖 |
| `--more-samplers on\|off` | `off` | `--serve`：允许请求使用 tfs、typ、top_a、xtc、dyna、sm（koboldcpp 尾部过滤与动态温度；top_k 1..64）；off 时此类请求被拒绝 |

---

## 12. 控制向量（Steering）

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--control-vector-scaled FILE:SCALE[,...]` | 无 | 作用于残差流的控制向量 GGUF（llama.cpp 格式；`--control-vector FILE` 等价 scale 1）；`--serve` 请求可用 `cvec=0\|1` 开关 |
| `--control-vector-layer-range A B` | `1 .. 最后一层`（含端点） | 控制向量作用的层范围 |
| `--cvec-mode add\|project` | `add` | `add`：h += s·v；`project`：h -= s·(h·v)v（v 为单位向量） |
| `--cvec-dir per-layer\|single:L` | `per-layer` | `per-layer`：每层用自己的方向；`single:L`：全用第 L 层的方向（project 模式） |

---

## 13. 专家缓存与内存 / 显存调度

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--prefill CHUNK` | `auto` | 提示词分批处理的块大小；auto = 在专家缓存可借额度内取最少等分块且 ≤ 16384（专家 blob > 1.5 MiB 的 pack 如 NVFP4 为 32768）；`auto:N`（8192/16384/32768）设上限 |
| `--prefill-cpu-share F` | `0.6`（`0` = 全由 GPU 流式处理） | 流式提示专家中由 CPU 计算的比例，0..1；固定值保证输出可复现 |
| `--expert-cache N\|auto` | `auto`（有专家 profile 时） | 常驻显存的专家 blob 数，其行由 GPU 计算；auto = 权重、会话与 `--vram-reserve-mib` 之后剩余的显存能放多少放多少 |
| `--vram-reserve-mib N` | 未设置：各模型保留自己的余量（含 `0` 也生效） | 主卡为图、scratch、head 预留的空闲显存；低于下限会被提升到下限（`128 MiB`；Windows 与 WSL2 为 `256`） |
| `--peer-exclusive` | `auto`（仅当能让所有专家都不落到 SSD 时开） | 配合 `--resident-experts`：peer 卡上的专家只存在那里，不再复制到 RAM（省内存）；peer 从文件填充，swap 经主机内存 |
| `--peer-reserve-mib N` | `600` | peer 层在自身卡上预留的空闲显存 |
| `--adapt-every N` | 服务端 `1`（有无 peer 层均同）；层切分且非 `--serve` 为 `4`；`0` = 显存专家保持加载时状态 | 自适应专家层每 N 个解码窗口做一轮 |
| `--adapt-decay F` | 服务端 `0.85`；层切分且非 `--serve` `0.7` | 每轮后路由计数的衰减系数，越小忘得越快 |
| `--adapt-swaps N` | `96`（`0` = 关） | 每轮最多换入主卡显存的专家数；无层切分的服务端，若上一轮错失翻倍则本轮换入 4 倍，RAM 副本保留 4N 个空位 |
| `--peer-adapt-swaps N` | = `--adapt-swaps` | peer 缓存每步自适应交换数 |
| `--pool-workers N` | `auto` | CPU 专家池工作线程数；auto = 除宿主循环占用外的全部物理核（混合 CPU 且 `--pool-affinity auto`：P 核−1 + E 核；`p-cores`：P 核−1），并按 cgroup CPU 配额下调；混合 CPU 且两个池 flag 都未设时，多数模型会用首轮解码比较该值与此值一半 E 核的配置，取快者（差距 2% 内取小者） |
| `--pool-affinity MODE` | `auto` | 决定按哪些核来定池大小（工作线程不绑核）：`all`（每物理核一个）、`auto`（混合 CPU：P 核−宿主核 + E 核）、`p-cores`（P 核−宿主核） |
| `--mmap-experts` | 关（默认使用常驻 RAM 副本） | 退出默认的常驻 RAM 副本，退回文件映射；mmap 速率依赖 OS 页缓存，冷暖运行表现不同 |
| `--shared-expert-arena FILE` | 无 | 用单个 `MAP_SHARED` 文件承载常驻 arena；应放 `/dev/shm` 而非普通 SSD；小头部将已有文件绑定到同一模型 |
| `--resident-cpu-experts` | 关 | 配合 mmap 与静态 profile：GPU 缓存放不下的专家常驻普通 RAM（提示路径的借出区尽量放 RAM）；自适应交换只在 RAM 中进行，不再回读文件 |
| `--resident-experts` | 有专家 profile 时为**默认** | 低内存常驻模式：`--mmap-experts --resident-cpu-experts`，副本尽量锁页，并保留 RAM 底线（放不下则退化为普通 mmap）；相同摆放答案与 `--mmap-experts` 相同 |
| `--resident-budget-gib N` | `auto`（能放多少放多少） | 常驻模式最多 N GiB 专家放 RAM（最热的优先）；若预算会跌破 RAM 底线则拒绝并给出最大安全值 |

---

## 14. 性能测量、调试与数据转储

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--gpu-only-full` | 关 | 测量：重放全部 48 层 pre+post 图加 LM head，不用池；**真实单 token GPU 下限**（应引用此项而非 `--graph-only`） |
| `--graph-only` | 关 | 测量：仅重放 48 个 `pre` 图；省略 48 个 `post` 图与 LM head，**不是** GPU 下限 |
| `--gpu-stages` | 关（打印后退出） | 把层捕获为三张图（mixer / ffn+router / post）并在捕获外部计时；给出 `--stage-timing` 无法给出的真实逐阶段表 |
| `--stage-timing` | 关 | 逐阶段 **KERNEL 数量** 占比；**不是**时间剖面（未捕获区间含 host 间隙），需先跑 `--gpu-only-full` |
| `--stats` | 关 | 打印逐阶段明细 |
| `--profile` | 关 | 解码窗口的 GPU 阶段耗时（serve 路径） |
| `--wait-stats` | 关 | 解码循环中 host 侧等待时间（serve 路径） |
| `--decode-timing` | 关 | 解码窗口、host 阶段与自适应交换字节数（serve 路径） |
| `--gap-warnings [N\|all]` | 未写 N 时为 `50` ms（`all` = 不限制每 slot） | 解码间隙超过 N ms 时打印一行原因；每小时最多 1000 行（serve 路径） |
| `--trace-ring SECONDS` | 关（上限 `60`） | 黑匣子：按需导出最近 SECONDS 秒的 trace 事件到文件（serve 路径） |
| `--trace-dir DIR` | `basalt-traces` | trace 导出目录（serve 路径） |
| `--trace-gap-ms MS` | 关 | 解码间隙 ≥ MS 毫秒时也导出黑匣子，每分钟最多一次（serve 路径） |
| `--draft-log FILE` | 无 | 每个解码窗口一行，用于草稿策略研究 |
| `--reproducible` | 关 | 决策使用固定代价而非实测时间，使贪心请求逐个重放时文本与专家摆放可复现（基准测试） |
| `--force-zero-doorbell` | 关（TEST） | 每个解码窗口走 zero-doorbell 图；不在显存的专家会被丢弃，**输出错误**（serve 路径） |
| `--ppl-base FILE` | 无 | 用于 `ppl=` 请求的 llama.cpp KL 散度基线（wikitext KLD 门禁） |
| `--ppl-out FILE` | 无 | `ppl=` 与 `score=` 请求的逐行结果输出位置 |
| `--exp NAME=VALUE[,...]` | 关 | 诊断开关：`concur9_logit_hash=1` 向 stderr 打印每个接受行的 logit 哈希；`beside_loan=1` 让提示读借出邻近解码 slot 的缓存（即使显存放得下） |
| `--dump-residual PATH` | 关 | 写出最终残差 R（hc × n_embd，f32）用于 head 二分排查 |
| `--dump-routing PATH` | 关 | 写出每层、每位置的路由专家 ID 与权重 |
| `--dump-mixed PATH` | 关 | 写出注意力后的残差（n_embd，f32） |
| `--no-capture` | 关 | 直接逐层执行而非重放图 |
| `--expert-profile-save P` | 关 | `--serve`：将自适应层学到的东西（留在显存的专家及启动以来的路由计数）在退出时及每 `--expert-profile-save-every` 分钟（请求之间）保存为 profile；下次以 P 启动优先摆放该 profile |
| `--expert-profile-save-every MIN` | `10`（`0` = 仅退出时保存） | profile 定期保存间隔（分钟） |

---

## 15. 多模态

| 参数 | 默认值 | 作用 |
|---|---|---|
| `--vision` | 关 | `--serve` 在本进程编码图像与视频（原地读取模型文件的 vision/mmproj）；ENC、ENCV 请求借用专家缓存槽位并在归还时重新填充 |
| `--vision-external` | 关 | `--serve` 接受由外部 `basalt-vision --model FILE` 生成 embedding 的图像（GENI 请求） |

---

## 16. 整体定位

这套参数围绕**显存受限下的 MoE 大模型推理**设计，核心矛盾是专家权重与 KV Cache 超出显存，因此提供：

- **省显存**：KV 量化（int8/nvfp4/q4_0/k8v4/k8v5/fp8）与 KV 流式化（`--kv-resident`）、专家缓存分层（VRAM → 锁页 RAM → 文件 → SSD）、多卡协作（peer/split/tensor）。
- **省内存**：`--resident-experts` 常驻模式、`--ram-reserve-mib` 底线、会话停放与磁盘层、`--mmap-experts` / `--shared-expert-arena`。
- **提速**：投机解码与草稿（`--spec`、`--drafter`、`--suffix-draft`）、`--relaxed-drafting`、MoE 有损路由（`--route-*`）、`--prefill` 分块、`--vram-elastic`。
- **正确性优先**：所有有损选项（`--relaxed-drafting`、`--route-tail-skip`、`--route-prior`、`--script-filter auto/ban-cjk`、`--force-zero-doorbell`）默认关闭以保证精确结果。
- **可观测**：`--gpu-only-full` / `--gpu-stages` / `--stage-timing` / `--stats` / `--profile` / `--decode-timing` / `--trace-*` / `--gap-warnings` / `--exp` 等。
