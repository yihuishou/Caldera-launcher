# Caldera CMake 构建参数说明（选项、默认值与含义）

> 适用版本：本仓库 `project(basalt VERSION 0.7.3)`（`CMakeLists.txt` 根目录）
> 依据：`CMakeLists.txt`、`cmake/*.cmake`、`cmake/presets/*.json`、`CMakePresets.json`、`docs/building.md`、`docs/platforms.md`
> 相关文档：`docs/build-environment.md`（编译环境要求与实测）
> 验证环境：Windows 10 x64 + RX 7900 XTX（`gfx1100`）+ ROCm 7.17 + CMake 4.3 / Ninja / VS 2022 开发者环境
> 范围：本文只记录 AMD Radeon 实际使用的 **HIP 后端**构建选项。Caldera 上游 `CMakeLists.txt` 仍保留 CUDA 后端分支，但 AMD 显卡不适用，启动器只提供 HIP 选项（详见 §1.3 末尾说明）。

---

## 0. 先拆解这条命令

```powershell
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100
```

| 参数 | 本命令取值 | 项目默认值 | 性质 | 含义 |
| --- | --- | --- | --- | --- |
| `-S .` | 当前目录 | — | CMake 通用 | 源码目录（Source） |
| `-B build` | `build` | — | CMake 通用 | 构建目录（二进制目录、缓存 `CMakeCache.txt` 所在处） |
| `-G Ninja` | `Ninja` | CMake 平台默认 | CMake 通用 | 生成器；单配置生成器，项目预设与文档均推荐 Ninja |
| `CMAKE_BUILD_TYPE` | `Release` | `Release`（单配置生成器且未设置时自动填） | 标准变量 | 构建类型：`Release` / `Debug` / `RelWithDebInfo` / `MinSizeRel` |
| `CMAKE_C_COMPILER` | `clang` | 系统默认（Windows VS 环境中为 MSVC `cl.exe`） | 标准工具链变量 | C 编译器；HIP 后端下需要与 HIP 的 Clang 保持一致 |
| `CMAKE_CXX_COMPILER` | `clang++` | 系统默认（Windows VS 环境中为 MSVC `cl.exe`） | 标准工具链变量 | C++ 编译器；同上，CMake 4.3 拒绝 C/C++ 用 MSVC 而 HIP 用 Clang |
| `BASALT_BACKEND` | `HIP` | `CUDA`（上游默认） | 项目缓存变量 | GPU 后端，取值 `HIP`（AMD 显卡必须显式指定；启动器固定传 `HIP`） |
| `BASALT_MODELS` | `all` | **空（必填，不传即报错退出）** | 项目缓存变量 | 编译哪些模型架构：`all` 或分号分隔的架构 id 列表 |
| `BASALT_HIP_ARCHES` | `gfx1100` | `gfx1201;gfx1101`（或继承 `CMAKE_HIP_ARCHITECTURES` / `AMDGPU_TARGETS` / `GPU_TARGETS`） | 项目缓存变量 | HIP 后端的目标 AMD 架构列表，需匹配本机显卡（RX 7900 XTX = `gfx1100`） |

本机实测中这些值写入 `build/CMakeCache.txt` 后大致为：

```
BASALT_BACKEND:STRING=HIP
BASALT_HIP_ARCHES:STRING=gfx1100
BASALT_MODELS:STRING=qwen4exp
CMAKE_BUILD_TYPE:STRING=Release
CMAKE_C_COMPILER:STRING=.../clang.exe
CMAKE_CXX_COMPILER:STRING=.../clang++.exe
CMAKE_HIP_COMPILER:FILEPATH=.../clang++.exe
CMAKE_HIP_ARCHITECTURES:STRING=gfx1100
CMAKE_GENERATOR:INTERNAL=Ninja
BUILD_TESTING:BOOL=OFF
WERROR:BOOL=OFF
BASALT_BUILD_BENCH:BOOL=OFF
```

---

## 1. 项目自定义缓存变量（`-D<VAR>=...`）

### 1.1 后端与架构

| 变量 | 默认值 | 可选值 / 说明 |
| --- | --- | --- |
| `BASALT_BACKEND` | `CUDA`（上游默认） | 本项目只使用 `HIP`（大小写不敏感，代码内部转大写；其它值直接 `FATAL_ERROR`）。**AMD 显卡必须显式指定 `-DBASALT_BACKEND=HIP`**，启动器已固定传入。决定 `project()` 启用 `C CXX HIP`。定义位置：`CMakeLists.txt:3-8, 43-47` |
| `BASALT_HIP_ARCHES` | 见右栏 | 仅 HIP 后端有效；分号分隔的 gfx 目标列表（如 `gfx1100;gfx1101`）。**默认值的推导优先级**：<br>① 若未定义该变量：已定义的 `CMAKE_HIP_ARCHITECTURES` → ② 已定义的 `AMDGPU_TARGETS` → ③ 已定义的 `GPU_TARGETS` → ④ 兜底 `gfx1201;gfx1101`。<br>之后写入缓存（`CACHE STRING`）。若未定义 `CMAKE_HIP_ARCHITECTURES`，会用它 `FORCE` 设置 `CMAKE_HIP_ARCHITECTURES`。定义位置：`CMakeLists.txt:9-28` |
| `CMAKE_HIP_ARCHITECTURES` | 跟随 `BASALT_HIP_ARCHES` | CMake 标准变量，可单独传；若同时传且与 `BASALT_HIP_ARCHES` 不一致可能产生冲突，推荐只设 `BASALT_HIP_ARCHES`（README 的写法）。RX 7900 XTX（gfx1100）、RX 7900 GRE/XT/XTX 等同属 RDNA 3；`hipconfig --platform`/`hipInfo`/`rocminfo` 可确认本机 gfx 目标 |
| `AMDGPU_TARGETS`、`GPU_TARGETS` | 未设置 | 仅作为 `BASALT_HIP_ARCHES` 默认值的别名来源（README 也说明 `-DAMDGPU_TARGETS` 可作为别名）；显式设置 `BASALT_HIP_ARCHES` 时优先级更高 |

### 1.2 模型选择

| 变量 | 默认值 | 说明 |
| --- | --- | --- |
| `BASALT_MODELS` | 空 —— **必填**，缺失时配置直接 `FATAL_ERROR` 并列出合法值 | `all`（展开为 `BASALT_BUILTIN_MODELS` 全部架构）或分号分隔列表；重复项去重；未知 id 报错。**缓存中保存的是原始字面值**：填 `all` 缓存里就是 `all`，之后新增模型也会自动纳入；填列表则保存列表。修改已有 build 目录时重新传 `-D` 覆盖即可（`-DBASALT_MODELS=all` 恢复全量）。见 `cmake/models.cmake` |
| `BASALT_BUILTIN_MODELS` | `qwen4exp deepseek41 qwen35 qwen35moe hy4flash inkling2 ernie55 gemma4 glm5next mistral5 museglimmer`（内部固定列表，共 11 个） | 全部可用架构 id；每个 id 会生成 `BASALT_MODEL_<ARCH>` 的 ON/OFF 开关并注册到 `generated/builtin_models.inc`。**不要把 `BASALT_BUILTIN_MODELS` 当作用户参数** |

模型 id 与模型的对应关系：

| id | 模型 |
| --- | --- |
| `qwen4exp` | Qwen3.8-Flash-Next、Qwen4-35B-A3B（同一架构） |
| `deepseek41` | DeepSeek-V4.1-Flash |
| `qwen35` | Qwen3.8-27B |
| `qwen35moe` | Qwen3.6-35B-A3B |
| `hy4flash` | Hy4-flash |
| `inkling2` | Inkling 2 Mini |
| `ernie55` | ERNIE-5.5-Flash |
| `gemma4` | Gemma 4 |
| `glm5next` | GLM-5.3-Flash |
| `mistral5` | Mistral 5（`mistral5-72x512`，512 专家 MoE） |
| `museglimmer` | Muse Glimmer（稠密模型，支持多卡 split） |

> 未编译的架构：CMake 不会生成其源码/内核/注册代码，运行时加载对应 `.basalt` 包会直接报错并提示重建。

### 1.3 构建开关（`option()`）

| 选项 | 默认值 | 含义与影响 |
| --- | --- | --- |
| `BUILD_TESTING` | `OFF` | 开启后 `enable_testing()`，生成全部单元/对拍测试和部分 Python 驱动测试；会 `find_package(Python3 3.12 COMPONENTS Interpreter QUIET)`。测试按标签分为 `cpu`（无需 GPU/驱动，`ctest -L cpu`）与 `gpu`（需要显卡） |
| `BASALT_BUILD_BENCH` | `OFF` | 仅在 `BUILD_TESTING=ON` 时生效：额外构建微基准目标（如 `dense_window_bench` 等），加快日常测试之外的性能实验 |
| `WERROR` | `OFF` | 项目的编译警告视为错误（默认关闭，避免新编译器新增警告导致用户构建失败；Linux CI 使用 `-DWERROR=ON`） |

> CUDA 专属开关不适用于 HIP：上游 CMake 另有 `PEER_ADA`（为 sm_89 Ada 额外编 peer 内核）、`PEER_AMPERE`（为 sm_86/sm_80 Ampere 额外编 peer 内核）与 `BASALT_NVTX`（NVIDIA NVTX 标记），三者均只作用于 CUDA 后端（`BASALT_NVTX` 在 HIP 下被强制 `set(BASALT_NVTX OFF)`，`PEER_*` 只是给 nvcc 追加 `--generate-code`）。HIP 下不提供、也无需提供：
> - **多卡/peer 架构**：HIP 用 `BASALT_HIP_ARCHES` 一次列全目标 gfx，同一份二进制包含所有架构内核；多卡 peer 专家层是运行时能力，第二张 AMD 卡无需额外 CMake 开关。
> - **性能标记**：NVTX 是 NVIDIA 工具链的标记库；AMD 对应的是 rocTX / ROCprofiler，Caldera 当前未接入，HIP 构建中 trace 相关代码自动为空实现。
> 启动器的「编译选项」已只保留 HIP 可用的通用开关（`BUILD_TESTING` / `BASALT_BUILD_BENCH` / `WERROR`）。

### 1.4 测试相关变量（`-D` 传入，`BUILD_TESTING=ON` 时才会用到）

| 变量 | 默认值 | 作用 |
| --- | --- | --- |
| `PLE_FIXTURE_DIR` | `""`（空则不注册 `ple_parity` 测试） | 存放 `ple_in.bin` / `ple_out.bin` 的目录，设置后注册 `ple_parity --selftest --in ... --out ...`（仅 `BUILD_TESTING` 分支） |
| `BASALT_STDIN_STOP_MODEL` | 未设置（不注册） | 模型包路径；用于 `stdin_stop_test`（需要 Python3 + 真实模型） |
| `BASALT_STDIN_STOP_ARGS` | 空 | 上述测试的附加参数 |
| `BASALT_SLEEP_WAKE_MODEL` | 未设置 | 模型包路径；`sleep_wake_test` |
| `BASALT_SLEEP_WAKE_ARGS` | 空 | 如 `"--expert-cache;N;--adapt-swaps;0"`（分号分词） |
| `BASALT_GRAMMAR_MODEL` | 未设置 | 模型包路径；注册 `grammar_engine_test` / `grammar_batch_test` |
| `BASALT_GRAMMAR_ARGS` | 空 | 语法引擎测试附加参数 |
| `BASALT_GRAMMAR_BATCH_ARGS` | 空 | 批量测试的服务端参数 |
| `BASALT_BATCH_IDENTITY_MODEL` | 未设置 | 模型包路径；注册一批批处理一致性测试（`batch_spec_identity_test`、`batch_stop_test`、`reply_checkpoint_test`、`conversation_restore_test`、`split_vision_test`、`reply_seed_test`） |
| `BASALT_BATCH_IDENTITY_ARGS` | 空 | 上述测试的附加参数（可含多卡 `--gpu` / `--gpu-mode` 等） |
| `BASALT_COPY_EVICTION_MODEL` | 未设置 | 模型包路径（如 Inkling 2）；`copy_eviction_test` |
| `BASALT_COPY_EVICTION_ARGS` | 空 | 上述测试附加参数 |
| `BASALT_TOKENIZER_DIR` | 未设置 | 模型包中提取的 `tokenizer/` 目录；注册 `tokenizer_parity`（需要 Python3 + regex 包） |
| `BASALT_TOKENIZER_BIG` | 未设置（空） | 作为第三参数传给 `tokenizer_parity.py`（大语料开关） |
| `IQ_FIXTURE_PYTHON` | 自动探测 | 生成 IQ 测试夹具的 Python 解释器（需含 `numpy`）；不设时按 `Python3_EXECUTABLE` → `.venv` → 系统 python 顺序寻找 |

> 运行时（不是配置项）还有两个环境变量：`BASALT_INKLING2_PACK`、`BASALT_QWEN35_PACK`，测试程序在未传参数时读取它们（找不到模型则退出码 77 跳过）。

---

## 2. 标准 CMake 变量（项目相关的部分）

| 变量 | 默认 / 期望 | 说明 |
| --- | --- | --- |
| `CMAKE_BUILD_TYPE` | `Release`（单配置生成器下未设置时自动填）；环境变量 `CMAKE_BUILD_TYPE` 也会被读取；多配置生成器（如 VS）不设 | 控制优化/调试选项。仓库 `cmake/default_build_type.cmake` 注入到 `CMAKE_PROJECT_TOP_LEVEL_INCLUDES` |
| `CMAKE_C_COMPILER` | CMake 自动探测 | HIP + Windows 需设 `clang`（与 `CMAKE_CXX_COMPILER=clang++` 配套） |
| `CMAKE_CXX_COMPILER` | CMake 自动探测 | 同上 |
| `CMAKE_HIP_COMPILER` | CMake 按 `find_package(hip)` 自动探测（本机 `C:/ROCm/lib/llvm/bin/clang++.exe`） | 可显式指定 ROCm Clang；`CMakeLists.txt:121-136` 还会根据它的路径反推 ROCm 根目录（见下方环境变量表） |
| `CMAKE_HIP_ARCHITECTURES` | 未指定时被设为 `BASALT_HIP_ARCHES` | 见 1.1 |
| `CMAKE_CXX_STANDARD` / `CMAKE_CXX_STANDARD_REQUIRED` / `CMAKE_CXX_EXTENSIONS` | 固定 `20` / `ON` / `OFF`（项目内写死，无需/不应覆盖） | C++20 |
| `CMAKE_HIP_STANDARD` / `CMAKE_HIP_STANDARD_REQUIRED` / `CMAKE_HIP_EXTENSIONS` | 固定 `20` / `ON` / `OFF`（HIP 分支写死） | HIP C++20 |
| `CMAKE_POSITION_INDEPENDENT_CODE` | `ON`（仅未显式定义时设置；`CMakeLists.txt:61-65`） | 宿主 C++ 在非 PIE 默认发行版上会生成非 PIC 目标文件，与 ROCm 默认 PIE 的 clang++/lld HIP 链接器冲突（如 `basalt-device`、`libplatform.a`），故默认打开；可显式覆盖 |
| `CMAKE_GENERATOR` / `CMAKE_MAKE_PROGRAM` | `-G Ninja` 时由 CMake 查找 `ninja` | 建议在 PATH 中提供 Ninja（本机 1.13.2） |
| `CMAKE_INSTALL_PREFIX` / `BUILD_SHARED_LIBS` | 项目未使用 install 规则 / 固定为静态库目标 | 无需设置；产物由 CMake 的 `basalt_ship_to_bin` 规则放到源码根目录 `bin/` |
| `CMAKE_PREFIX_PATH` / `hip_DIR` / `hipblaslt_DIR` | 自动 | 若 ROCm 装在不标准路径，可用这些标准 CMake 变量帮助 `find_package(hip)` / `find_package(hipblaslt)` 定位；HIP 构建还会从 ROCm include 与 `CMAKE_PREFIX_PATH` 中查找 `hipcub` / `rocprim` 头文件并追加到 GPU 包含路径（`CMakeLists.txt:138-146`） |

HIP 构建的项目级编译选项：

- Release 配置下对 HIP 语言强制追加 `-O3` 与 `-DNDEBUG`（`$<COMPILE_LANGUAGE:HIP>` 且 `$<CONFIG:Release>`），即使工具链未提供 `CMAKE_HIP_FLAGS_RELEASE` 也保证优化级别（`CMakeLists.txt:175-178`）。
- Windows 下链接 `clang_rt.builtins-x86_64.lib` 时，除 `${_basalt_rocm_root}/lib/llvm/lib/clang/*/lib/windows/` 外，还搜索 `${_basalt_rocm_root}/lib/clang/*/lib/windows/`（适配 HIP SDK 的另一种目录布局，`CMakeLists.txt:149-151`）。

### 项目读取的环境变量（CMake 配置阶段）

| 环境变量 | 作用 |
| --- | --- |
| `ROCM_PATH` | 若指向存在的目录，优先作为 ROCm 根目录（`_basalt_rocm_root`） |
| `HIP_PATH` | 其次作为 ROCm 根目录（若指向存在的目录）；同时也是 ROCm 工具链自身使用的变量 |
| `ROCM_DEVEL` | 再次作为 ROCm 根目录（若指向存在的目录） |
| （若三者都未设置） | 由 `CMAKE_HIP_COMPILER` 所在目录推断：若其 `../include/hip/hip_runtime.h` 存在则上溯一级，否则上溯三级（本机即 `C:/ROCm`） |
| `CMAKE_BUILD_TYPE` | 未传 `-DCMAKE_BUILD_TYPE` 时的回退来源（单配置生成器） |
| `HIP_PLATFORM` / `HIP_DEVICE_LIB_PATH` | ROCm 工具链自身使用（本机 `amd`、`C:\ROCm\lib\llvm\amdgcn\bitcode`），建议在系统环境中配好 |
| `PATH` | 需要能找到 `clang`、`clang++`、Ninja、`rc.exe`、MSVC/Windows SDK 工具（在 VS 开发者环境中自动具备） |

---

## 3. 内部派生/只读变量（了解即可，不要手动传入）

- `BASALT_ARM64`：按目标平台自动 `ON/OFF`（x86-64 为 OFF，CPU 内核 AVX2/AVX-512；Arm64 为 ON，NEON）。
- `BASALT_MODEL_<ARCH>`：如 `BASALT_MODEL_QWEN4EXP`、`BASALT_MODEL_DEEPSEEK41`，由 `BASALT_MODELS` 派生。
- `BASALT_BACKEND_HIP`、`BASALT_HIP_ARCHES_STR`：编译定义，供 C++ 源码识别后端与架构。
- `BASALT_ROCM_RUNTIME_DLLS`：从 ROCm `bin/amdhip64*.dll` glob 出的 DLL 列表，用于构建后拷贝到 `bin/`。
- `BASALT_FFMPEG_HEADERS`：`find_path` 找到的 `libavformat/avformat.h`（用于可选 ABI 测试，非必需）。
- `CMAKE_PROJECT_TOP_LEVEL_INCLUDES`：项目临时追加 `cmake/default_build_type.cmake` 后恢复。
- 项目版本固定为 `0.7.3`（生成 `generated/basalt_version.h`，`basalt --version` 显示 `vv0.7.3`）。

---

## 4. CMake 预设对应的参数

`CMakePresets.json` + `cmake/presets/*.json` 提供预设（未列出的项同上）：

| 预设 | 生成器 | `BASALT_BACKEND` | `BASALT_MODELS` | `BASALT_HIP_ARCHES` / `CMAKE_HIP_ARCHITECTURES` | `CMAKE_BUILD_TYPE` |
| --- | --- | --- | --- | --- | --- |
| `hip-release` | Ninja | HIP | all | `gfx1201;gfx1100;gfx1101` | Release |
| `hip-rdna4` | Ninja | HIP | all | `gfx1200;gfx1201` | Release |
| `hip-rdna35` | Ninja | HIP | all | `gfx1150;gfx1151` | Release |
| `hip-rdna3` | Ninja | HIP | all | `gfx1100;gfx1101;gfx1102;gfx1103` | Release |
| `hip-rdna2` | Ninja | HIP | all | `gfx1030;gfx1031;gfx1032` | Release |
| `hip-all-rdna` | Ninja | HIP | all | `gfx1030;gfx1031;gfx1032;gfx1100;gfx1101;gfx1102;gfx1103;gfx1150;gfx1151;gfx1200;gfx1201` | Release |
| `hip-linux-debug`（Linux） | Ninja | HIP | all | `gfx1201;gfx1100;gfx1101` | RelWithDebInfo |
| `hip-windows-vs2022`（Windows） | Visual Studio 17 2022 | HIP | all | `gfx1201;gfx1100;gfx1101` | 多配置，`build` 阶段 `--configuration Release` |
| `hip-windows-ninja`（Windows） | Ninja | HIP | all | `gfx1201;gfx1100;gfx1101` | Release，且预设内已指定 `CMAKE_C_COMPILER=$env{HIP_PATH}/bin/clang.exe`、`CMAKE_CXX_COMPILER`/`CMAKE_HIP_COMPILER=$env{HIP_PATH}/bin/clang++.exe` 与 `CMAKE_PREFIX_PATH` |

- 除 `hip-windows-ninja` 外，其余预设**未指定** `CMAKE_C_COMPILER` / `CMAKE_CXX_COMPILER`：在 Windows 上如使用这些预设在 VS 开发者环境里配置，需额外加 `-DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++`（否则会与 MSVC 混用并报错）；想直接获得 clang + Ninja 配置可用 `cmake --preset hip-windows-ninja`（需先设好 `HIP_PATH`）。
- 使用预设时改模型：`cmake --preset hip-rdna3 -DBASALT_MODELS=qwen4exp`。
- `tools/vision` 也可独立构建（`cmake -S tools/vision -B build-vision -DCMAKE_BUILD_TYPE=Release -DBASALT_BACKEND=HIP ...`）；独立配置时仅支持 `BASALT_BACKEND`、`CMAKE_HIP_ARCHITECTURES`、`CMAKE_BUILD_TYPE`、`BUILD_TESTING`（默认 OFF）这几个选项，没有根项目的 `BASALT_MODELS` / `BASALT_HIP_ARCHES` / `BASALT_BUILD_BENCH` / `WERROR`。

---

## 5. 常见修改示例

```powershell
# 只编 Qwen4-35B-A3B（qwen4exp 同时含 Qwen3.8-Flash-Next 架构代码）
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=qwen4exp -DBASALT_HIP_ARCHES=gfx1100

# 全量模型
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100

# 多个架构（兼容 RDNA2/3/3.5/4 的发布构建；注意编译时间显著增加）
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=all `
  -DBASALT_HIP_ARCHES="gfx1100;gfx1101;gfx1102;gfx1103"

# 开启测试（配好 Python3 3.12+；测试可能还需要模型包）
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100 `
  -DBUILD_TESTING=ON
cmake --build build
ctest --test-dir build -L cpu --output-on-failure

# Debug 构建（性能/调试用途）
cmake -S . -B build-debug -G Ninja -DCMAKE_BUILD_TYPE=Debug `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=qwen4exp -DBASALT_HIP_ARCHES=gfx1100
```

---

## 6. 与你的命令相关的注意点

1. **`BASALT_BACKEND` 默认是 `CUDA`**：不写 `-DBASALT_BACKEND=HIP` 会用 CUDA 工具链并要求 NVCC，AMD 卡无法运行。
2. **`BASALT_MODELS` 必须显式给**：不传直接配置失败；`all` 会编译全部 11 个架构，耗时最长。
3. **`BASALT_HIP_ARCHES` 决定二进制里嵌入哪些 gfx 内核**：只写 `gfx1100` 时程序只适配 RDNA 3 的 gfx1100 系列；其他 AMD 显卡（gfx1101/1102 等）需要把相应目标加进列表。
4. **Windows 上两个 `CMAKE_*_COMPILER` 建议必传 `clang` / `clang++`**：CMake 4.3 会拒绝 Clang(HIP) 与 MSVC(C/C++) 混编；并确保在 VS 开发者环境里运行以获得 `rc.exe`、Windows SDK 的 `INCLUDE`/`LIB`。
5. **`BUILD_TESTING=OFF`、`WERROR=OFF`、`BASALT_BUILD_BENCH=OFF`** 是默认值，与你的命令一致，无需显式写。
6. **缓存行为**：`cmake -B build` 复用已有构建目录时，上次写入 `CMakeCache.txt` 的值会保留；要改 `BASALT_MODELS` / `BASALT_HIP_ARCHES` / `BASALT_BACKEND` 等重新运行带新 `-D` 的配置命令即可；切换生成器需删除构建目录或新建目录。
