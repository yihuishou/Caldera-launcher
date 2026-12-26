# Caldera 编译环境要求与实机验证总结

> 验证日期：2026-12-20
> 验证结论：在本机（Windows 10 x64 + AMD Radeon RX 7900 XTX / gfx1100 + ROCm 7.17）使用 Ninja 生成器、HIP 后端成功完成 CMake 配置，并构建出 `bin/basalt.exe`、`bin/basalt-bench.exe`、`bin/basalt-device.exe`，服务实际启动并完成推理。
> 参考依据：仓库根目录 `README.md`、`CMakeLists.txt`、`CMakePresets.json`、`docs/building.md`、`docs/running.md`。
> 注意：`docs/platforms.md` 仍保留上游 Basalt 的 NVIDIA/CUDA 描述，与 Caldera 的 AMD HIP 支持不一致，**以 README 与 CMakeLists 为准**。

---

## 1. 目标平台与硬件

| 项目 | 要求 | 说明 |
| --- | --- | --- |
| 操作系统 | Windows 10 1903+ x64 或 Linux x64 | 本项目支持 Linux 与 Windows |
| CPU | x86-64，支持 AVX2（有 AVX-512 时自动使用） | 示例：AMD Ryzen 9 7900X |
| 内存 | 建议 32 GB 以上 | 单次编译约占用 1 GB 内存；实际推理另有大内存需求 |
| GPU | AMD RDNA 2 / RDNA 3 / RDNA 3.5 / RDNA 4 | 本机 RX 7900 XTX 属于 RDNA 3（`gfx1100`） |
| 显卡驱动 | 支持 ROCm/HIP 的 AMD 驱动 | 本机驱动版本 `32.0.32029.2010` |

> Caldera 的 AMD 构建固定使用 HIP 后端（`-DBASALT_BACKEND=HIP`，启动器固定传入）；上游残留的 CUDA 后端分支不适用于 AMD 显卡，也不在验证范围。

---

## 2. 必要工具链

| 组件 | 最低要求 | 本机实测版本 | 作用 |
| --- | --- | --- | --- |
| CMake | ≥ 3.24 | 4.3.0-rc2 | 配置与构建 |
| Ninja | 必需（预设默认生成器） | 1.13.2 | 构建执行 |
| Visual Studio 2022 | MSVC 19.44 左右，含 C++ 工具链与 Windows SDK | VS 2022 Professional 17.12 / MSVC 14.42.34433 / Windows SDK 10.0.26100.0 | 提供 MSVC 头文件、库、`rc.exe`、`link.exe` 等 Windows 构建依赖 |
| ROCm / HIP SDK | 必需，ROCm 6.3+ / 7.x，含 `hipcc`、clang、`hip` / `hipblas` / `hipblaslt` 的 CMake 包 | ROCm 7.17.26434（HIP 7.17.26434），安装于 `C:\ROCm`，AMD clang 24.0.0git | HIP 编译器、运行时与库 |
| Git | 必需（克隆 / 更新源码） | 2.55.0 | 版本管理 |
| Python | 必需，3.12+ | 3.12 / 3.13 | 内嵌 Python 打包（pip 收集 wheels）与 `basalt serve` 服务端、部分测试 |

> 启动器「环境检测」将 CMake、Ninja、Clang、Visual Studio / Windows SDK、ROCm / HIP SDK、Git、Python（≥ 3.12）全部按必需项校验；任一项缺失或版本过低都会禁用「开始编译」。

### 关键要求

1. **CMake、Ninja、ROCm 的 `clang` / `clang++` 必须同时可用。**
2. **Windows 上必须处于 Visual Studio 开发者环境**（Developer Command Prompt / `vcvars64.bat`）或在等效环境中补齐 MSVC + Windows SDK 的 `PATH`、`INCLUDE`、`LIB`，否则会找不到 `rc.exe`、`crtdbg.h`、`kernel32.lib`。
3. **HIP 后端下 C、C++、HIP 必须统一使用 Clang 编译器**：CMake 4.3 明确拒绝 Clang（HIP）与 MSVC（C/C++）混用，因此配置时要显式传 `-DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++`。
4. **`BASALT_MODELS` 为必填项**，不传或传了未知 id 时 CMake 配置直接报错退出；只验证最小构建可填 `qwen4exp`，全量填 `all`。
5. **HIP 架构必须与目标显卡匹配**，例如 RX 7900 XTX 用 `gfx1100`；多架构可写分号分隔列表（如 `gfx1100;gfx1101;gfx1102;gfx1103`）。

---

## 3. 本机实测通过的环境

| 项目 | 值 |
| --- | --- |
| 操作系统 | Windows 10 专业版 22H2（Build 19045）x64 |
| CPU / 内存 | AMD Ryzen 9 7900X（12 核 24 线程）/ 63.4 GB |
| GPU | AMD Radeon RX 7900 XTX 24 GB（`gfx1100`，compute capability 11.0） |
| GPU 驱动 | 32.0.32029.2010 |
| ROCm | `C:\ROCm`，HIP 7.17.26434，AMD clang 24.0.0git，`hipblas` / `hipblaslt` CMake 包齐全 |
| CMake / Ninja | 4.3.0-rc2 / 1.13.2 |
| MSVC / SDK | VS 2022 Professional 17.12，MSVC 14.42.34433，Windows SDK 10.0.26100.0 |
| PATH 关键项 | `C:\ROCm\bin`、`C:\ROCm\lib\llvm\bin`、Ninja 所在目录、CMake 所在目录 |
| 环境变量 | `HIP_PATH=C:\ROCm`、`HIP_PLATFORM=amd`、`HIP_DEVICE_LIB_PATH=C:\ROCm\lib\llvm\amdgcn\bitcode` |

实测通过的配置命令：

```powershell
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=qwen4exp -DBASALT_HIP_ARCHES=gfx1100
```

配置输出关键行：

```
-- The HIP compiler identification is Clang 24.0.0 with GNU-like command-line
-- basalt: x86-64, AVX2 / AVX-512 CPU kernels; HIP arch gfx1100 (ROCm root: C:/ROCm)
-- Configuring done
-- Generating done
```

---

## 4. Windows 构建步骤（已验证）

在 **“x64 Native Tools Command Prompt for VS 2022”**（或等效 x64 开发者环境）中执行：

```powershell
# 1) 清理旧构建目录（如之前配置失败过）
Remove-Item -Recurse -Force build

# 2) 配置（只编 Qwen4 系列架构可改为 -DBASALT_MODELS=qwen4exp）
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release `
  -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ `
  -DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100

# 3) 编译
cmake --build build --target basalt basalt-bench basalt-device
```

说明：

- 实测产出位置是**仓库根目录的 `bin/`**（`basalt_ship_to_bin` 规则；`docs/platforms.md` 也说明 “The executables land in `bin/` whatever the generator is”）。README 中写的 `build\bin\...` 是旧结构，请以根目录 `bin\` 为准。
- 可选目标：
  - `basalt-vision`：图像编码侧车（`--vision cpu` 或 `--vision <GPU 编号>` 模式需要；`--vision dynamic` 在引擎内完成，不需要它）。
  - `BUILD_TESTING=ON` 时才会生成测试目标。
- 可选测试：配置时加 `-DBUILD_TESTING=ON`，再执行 `ctest --test-dir build`。

### 只编译部分模型（`-DBASALT_MODELS`）

| 模型 | id |
| --- | --- |
| Qwen3.8-Flash-Next、Qwen4-35B-A3B | `qwen4exp` |
| DeepSeek-V4.1-Flash | `deepseek41` |
| Qwen3.8-27B | `qwen35` |
| Qwen3.6-35B-A3B | `qwen35moe` |
| Hy4-flash | `hy4flash` |
| Inkling 2 Mini | `inkling2` |
| ERNIE-5.5-Flash | `ernie55` |
| Gemma 4 | `gemma4` |
| GLM-5.3-Flash | `glm5next` |
| 全部 | `all` |

> 多个 id 用双引号加英文分号，如 `-DBASALT_MODELS="qwen4exp;deepseek41"`。只编 `Qwen4-35B` 只需 `qwen4exp`；注意它与 `Qwen3.8-Flash-Next` 共用同一架构 id，无法在编译期只选其中一个。

---

## 5. Linux 构建（简要）

仓库 README 给出的方式（ROCm 6.3+ / 7.x，GCC 13+，CMake 3.24+，Ninja）：

```sh
cmake --workflow --preset hip-rdna3     # RDNA 3：gfx1100;gfx1101;gfx1102;gfx1103
# 或指定本地 GPU 的 gfx 目标，例如 gfx1100
cmake -S . -B build -G Ninja -DBASALT_BACKEND=HIP -DBASALT_MODELS=all -DBASALT_HIP_ARCHES=gfx1100
cmake --build build --target basalt basalt-bench basalt-device
```

Linux 下一般无需额外指定 `CMAKE_C_COMPILER` / `CMAKE_CXX_COMPILER`（预设直接生效）；`-DBASALT_MODELS` 同样必填。

---

## 6. CMake 预设说明

`hip-rdna3` 预设（`CMakePresets.json`，继承隐藏预设 `hip-base`）：

| 项 | 值 |
| --- | --- |
| 生成器 | `Ninja` |
| 构建目录 | `build-hip-rdna3` |
| 构建类型 | `Release` |
| 后端 | `BASALT_BACKEND=HIP` |
| 模型 | `BASALT_MODELS=all` |
| 架构 | `BASALT_HIP_ARCHES=gfx1100;gfx1101;gfx1102;gfx1103`（同时设置 `CMAKE_HIP_ARCHITECTURES`） |

其它预设：`hip-rdna4`、`hip-rdna35`、`hip-rdna2`、`hip-all-rdna`、`hip-release`；Windows 专用：`hip-windows-vs2022`（VS 生成器，`gfx1201;gfx1100;gfx1101`）。

> 注意：预设在 Windows 上同样**没有**指定 C/C++ 编译器，需要额外加
> `-DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++`，否则可能与 MSVC 冲突。

---

## 7. 常见构建错误与处理

| 错误 | 原因 | 处理 |
| --- | --- | --- |
| `No CMAKE_RC_COMPILER could be found` | 未在 VS 开发者环境中运行，找不到 Windows 资源编译器 `rc.exe` | 在 “x64 Native Tools Command Prompt for VS 2022” 中运行；或把 `C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe` 加入 PATH，或传 `-DCMAKE_RC_COMPILER=.../rc.exe`（仍需补齐 INCLUDE/LIB） |
| `mixes Clang and MSVC or some other CL compatible compiler ... not supported` | C/C++ 用 MSVC，而 HIP 用 Clang | 配置时显式指定 `-DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++` |
| `'crtdbg.h' file not found` / `LNK1104: 无法打开文件 kernel32.lib` | 未加载 MSVC/Windows SDK 的 `INCLUDE`、`LIB` 环境 | 从 VS 开发者命令行运行；或确认 Windows SDK 正确安装并设置 `WindowsSdkDir`、`INCLUDE`、`LIB` |
| `BASALT_MODELS is required` / unknown model id | 未传 `-DBASALT_MODELS` 或 id 拼错 | 传入上表 id 或 `all` |
| 配置能过但 `basalt-device`/服务报 `cudaGetDeviceCount: no ROCm-capable device is detected` | `bin\` 中由构建拷贝的 `amdhip64_7.dll` 会按其所在目录查找 `amd_comgr.dll`，但 `bin\` 里缺少它 | 把 `C:\ROCm\bin\amd_comgr.dll` 复制到 `bin\`；或删除 `bin\amdhip64_7.dll` 让程序使用 PATH 中 `C:\ROCm\bin` 的完整套件（但重新构建后可能再次拷贝，推荐前者） |
| 启动报找不到 `libhipblaslt.dll` 等 | PATH 中没有 `C:\ROCm\bin` | 确保 `C:\ROCm\bin` 在系统 PATH 中 |

构建后可执行以下自检：

```powershell
$env:Path = "C:\ROCm\bin;C:\ROCm\lib\llvm\bin;$env:Path"
.\bin\basalt.exe --version
.\bin\basalt-device.exe --list-devices
.\bin\basalt-device.exe --selftest
```

正常时应输出 `vv0.7.3`（以实际版本为准）、`device 0: AMD Radeon RX 7900 XTX ...` 以及 `basalt-device selftest OK`。

---

## 8. 构建产物与运行前置（补充）

- 编译产物：`bin\basalt.exe`、`bin\basalt-bench.exe`、`bin\basalt-device.exe`（可选 `bin\basalt-vision.exe`），以及同目录的 `amdhip64_7.dll`。
- 运行时还需要：
  - `C:\ROCm\bin` 在 PATH（提供 `libhipblaslt.dll` 等；或按第 7 节把所需 DLL 与 `amd_comgr.dll` 放到 `bin\`）；
  - `data\profiles\*.prof` 必须位于 `bin\` 的上一级目录（安装根目录）；
  - `.basalt` 模型包（仓库不包含，需要从 Hugging Face 下载放入 `models\`）；
  - 使用 `basalt serve` 时还需 Python 3.12+、`serve\` 目录及 `requirements.txt` 依赖（可放在 `.venv` 中）；
  - 视频功能需 FFmpeg 运行时 DLL；GPU/CPU 侧车视觉模式需 `bin\basalt-vision.exe`。
- `basalt serve` 会以 `basalt.exe` 所在目录的上一级为工作目录（`install_root`），因此请保持 `bin\` 在安装根目录内，不要把 `bin\` 单独移走。
