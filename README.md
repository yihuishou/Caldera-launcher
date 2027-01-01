<div align="center">

# Caldera Launcher

[![English](https://img.shields.io/badge/English-blue)](README.md) [![中文](https://img.shields.io/badge/中文-red)](README_ZH.md)

</div>

❓ **What is this?**

Caldera Launcher is a lightweight desktop launcher built with Rust for managing **Caldera (the Basalt inference engine, AMD Radeon / HIP backend)**: starting and stopping the `basalt serve` service, managing `.basalt` models, visually configuring engine parameters and presets, downloading models, and cloning, building and packaging Caldera from source.

The UI is custom-drawn with eframe/egui 0.38 in a Figma 3.0 workbench style (left navigation + top capsule anchors + right telemetry and start/stop rail), supporting a service lifecycle with a `/health` state machine, registry-driven parameter configuration, presets, live hardware telemetry, real-time logs, and a Chinese/English interface.

✨ **Features**

- 🎨 **Figma 3.0 style custom-drawn GUI**: workbench shell (left module navigation + preset dropdown, top fading title and capsule anchors, right telemetry and start/stop rail, custom scrollbar, toasts); dark / light / follow-system themes; 6 accent colors; spring transitions; SVG vector icons (no icon font dependency)
- 🖥️ **Pages**: Launch, Server, Models, Parameters, Presets, MCP, Server Logs, Launch Command, Build, Build Logs, Settings; configurable default start page
- 🔎 **Global fuzzy search** (`Ctrl+F`): search pages, parameter groups and CLI flags; jump to the matching card anchor and highlight the matched parameters
- 🧭 **Caldera runtime check**: auto-locate the Caldera root (`CALDERA_ROOT`, current directory and executable ancestors) or browse manually; checks `bin/basalt(.exe)`, `serve/`, `models/`, Python, engine version, flags reported by `--list-flags`, and GPU devices from `basalt-device --list-devices`; optional `--python` override
- ⚙️ **Full service lifecycle**: starts `basalt serve <model> --host --port --alias --api-key/--api-key-file [params]`; derives state from `/health` fields (`loaded` / `loading` / `percent` / `swap`): Stopped / Starting / Loading / Listening (unloaded) / Ready / Swapping / Stopping / Error, with loading progress; stop sends `POST /unload`, then SIGTERM, then reaps the process tree (Windows Job Object / Unix process group); 120-second startup timeout notice
- 🎛️ **Visual parameter configuration**: registry-driven 14 groups + overview + extra args (Context & KV, GPU & Multi-card, Expert Cache & Memory, Prefill & Concurrency, Speculative Decoding, Session Cache, PLE / n-gram Table, Sampling Defaults, Reasoning & Answer, Grammar & Filtering, Control Vector, Vision, Diagnostics & Tuning, Service & Security); only explicitly enabled parameters are appended to the command (unset = engine defaults); bool / integer / float / enum / optional / repeatable / pair controls, validated against the engine's `--list-flags`
- 📁 **Model management**: scans `.basalt` files in the model folder (custom model directory first, otherwise `<Caldera root>/models` or `models` beside the exe); create the model folder, pick files manually, view size and status
- ⬇️ **HuggingFace model downloads**: browse Basalt models by author `florian862-art` (sorted by downloads) and list `.basalt` variants in each repo; one-click switch between official `huggingface.co` and mirror `hf-mirror.com`; streaming download progress, cancel, and resume (`.part` + `Range`, appended only on HTTP 206, atomically renamed when complete)
- 💾 **Preset system**: save / apply / overwrite / delete presets, JSON import/export, color labels; sidebar preset dropdown for quick switching; auto-apply a preset on startup; presets store host/port/model/alias/API key/Caldera params and extra args
- 📊 **Real-time logs**: captures `basalt serve` stdout/stderr with level coloring, loading progress parsing, clear/copy, context-menu copy-all, edge auto-scroll while selecting, auto-scroll toggle, max line limit; optional log file `caldera_launcher_<timestamp>.log` beside the executable
- 📋 **Launch command preview**: shares the exact argument builder used for launching; read-only full command (`--api-key` masked), one-click copy, plus notes on how parameters are forwarded
- 📈 **Live hardware telemetry**: CPU / RAM / GPU / VRAM in the right rail; Windows uses Win32 APIs + `nvidia-smi` + AMD ADLX (`adlx-lite`, gracefully degraded when unavailable); Linux reads `/proc` and `/sys` and also supports `nvidia-smi`; sampling pauses when the window is minimized
- 🛠️ **Build Caldera from source**:
  - **Environment check**: required items are x86-64 AVX2 (AVX-512 used automatically), CMake ≥ 3.24, Ninja, Clang/Clang++; on Windows also VS MSVC C++ toolchain, Windows SDK (`rc.exe`) and VS developer environment; on Linux also GCC/G++ ≥ 13; plus ROCm/HIP SDK (`hipcc`), Git, and Python ≥ 3.12. Results are persisted; building is disabled until all required items pass
  - **Source fetch**: default repo `https://github.com/yassinsolim/caldera`, branch `main`, optional Tag; clone/update into `caldera-source-code/` beside the executable (or a custom source directory), with a `git --progress` bar
  - **CMake options**: fixed HIP backend (`-DBASALT_BACKEND=HIP`), Ninja, Release, `clang`/`clang++` enabled by default; click-to-multi-select 11 built-in model architectures (`BASALT_MODELS`: qwen4exp, deepseek41, qwen35, qwen35moe, hy4flash, inkling2, ernie55, gemma4, glm5next, mistral5, museglimmer, or `all`); click-to-multi-select HIP target architectures (`gfx1030`–`gfx1201`); switches `BUILD_TESTING` / `BASALT_BUILD_BENCH` / `WERROR`; custom CMake args, targets and job count; the VS developer environment (`vcvars64.bat`) is loaded automatically before building
  - **Build logs**: build and clone share a log buffer, also persisted to `<source>/build-logs/build-*.log`; jumps to Build Logs page on failure, supports copy/clear/open log file or folder, and shows the last log again on next launch
- 📦 **Embedded Python packaging (Windows)**: once `basalt.exe`, `basalt-bench.exe` and `basalt-vision.exe` exist under `bin/`, produces `dist/caldera-<tag>-windows-x64-hip.zip` containing the release tree (`serve/`, `tools/`, `data/`, `docs/`, `requirements.txt`, etc., skipping tests/assets/caches), HIP runtime DLLs (`amdhip64_*`, `rocblas`, `hipblaslt`, etc.), VC++ runtime DLLs, the official Python 3.12 embeddable (SHA-256 verified, mirror fallback), and wheels collected with `pip download` (unpacked into `site-packages`)
- 🌐 **Chinese / English UI**: auto-detects system language and switches live in Settings
- 🔐 **API security**: `--api-key` / `--api-key-file` settings and masking in command previews
- 🧩 **MCP page**: visual editing, enable/disable and validation of Cursor-compatible `mcpServers` JSON
- 🧪 **Headless self-check**: `--check` locates Caldera, probes version/flags/devices, prints the launch command and validation issue count, then exits

📸 **Screenshots**

<div align="center">

<img src="screenshot/screenshot_server_en.jpg" alt="Server page" width="900" />
<p><i>Server page: Caldera root, runtime check, and host / port / alias / API key configuration</i></p>

<img src="screenshot/screenshot_model_en.jpg" alt="Models page" width="900" />
<p><i>Models page: .basalt model scanning, HuggingFace downloads, and current model selection</i></p>

<img src="screenshot/screenshot_parm_en.jpg" alt="Parameters page" width="900" />
<p><i>Parameters page: registry-driven visual configuration across 14 groups</i></p>

<img src="screenshot/screenshot_server_log_en.jpg" alt="Server logs page" width="900" />
<p><i>Server logs page: real-time basalt serve logs and loading progress</i></p>

<img src="screenshot/screenshot_build_en.jpg" alt="Build page" width="900" />
<p><i>Build page: environment check, source fetch, and CMake build options</i></p>

</div>

🚀 **Installation**

### Download a Prebuilt Release (Recommended)

Download from [GitHub Releases](https://github.com/yihuishou/Caldera-launcher/releases):
- Windows: x64 `caldera_launcher_v<version>.exe`; ARM64 `caldera_launcher_v<version>_arm64.exe`
- Linux: x64 `caldera_launcher_v<version>_linux_x86_64.tar.gz`; ARM64 `caldera_launcher_v<version>_linux_aarch64.tar.gz` (extract and run `caldera-launcher`)

### Build from Source

```bash
# Clone the repository
git clone https://github.com/yihuishou/Caldera-launcher.git
cd Caldera-launcher

# Build release
cargo build --release

# Executable located at
# target/release/caldera_launcher.exe (Linux: target/release/caldera_launcher)
```

### Requirements

- Rust stable toolchain (edition 2021; a recent stable release is recommended)
- Windows: Visual Studio Build Tools (MSVC) or MinGW
- Linux: X11 development libraries (file dialogs use xdg-portal, no GTK required)
- Runtime graphics: a GPU driver supporting **OpenGL 2.0 or newer** is required (Windows without a vendor GPU driver only provides OpenGL 1.1 and the app cannot start)

> 💡 **Nothing happens after double-clicking / window won't open?** This app is built on eframe/egui (OpenGL rendering) and requires OpenGL 2.0+. On virtual machines, remote desktop sessions, or Windows machines without a GPU driver, install the vendor graphics driver first (or enable 3D acceleration in the VM). If installing a driver is not an option, copy `opengl32.dll` and `libgallium_wgl.dll` (x64, llvmpipe software rendering) from [mesa-dist-win](https://github.com/pal1000/mesa-dist-win) next to the executable and start it again.

⚡ **Quick Start**

1. Prepare a Caldera runtime: build from source on the Build page (after passing the environment check), or extract a Caldera release package (containing `bin/basalt.exe`, `serve/`, `models/`, etc.)
2. Launch Caldera Launcher, open the Server page, set or auto-detect the Caldera root, and make sure the runtime check shows `basalt` available
3. Open the Models page: scan the model folder (you can create the `models` folder in one click), or use Download Models with the official/mirror HuggingFace source, pick and download a `.basalt` model, then select it
4. On the Server page configure host, port, alias, API key, etc.; on the Parameters page enable and fill engine parameters as needed (disabled items are not passed and engine defaults apply)
5. Optional: save the current settings as a preset on the Presets page and set it to auto-apply on startup
6. Go back to Launch and start the server; once it is Ready, click Open Web UI
7. Use Server Logs or Launch Command for diagnostics

📖 **Documentation**

- 📚 [Caldera build environment requirements and verified setup (zh)](doc/build-environment.md)
- 📚 [Caldera CMake build options reference (zh)](doc/cmake-options.md)
- 📚 [basalt launch parameters quick reference with defaults (zh)](doc/parameter-summary.md)
- 📚 [basalt raw parameter list](doc/parameter.txt)
- 🐛 [Issue Tracker](https://github.com/yihuishou/Caldera-launcher/issues)
- 💬 [Discussions](https://github.com/yihuishou/Caldera-launcher/discussions)

🧭 **Notes & Known Limitations**

- Online self-update reads the latest release from GitHub Releases (`yihuishou/Caldera-launcher`), matches `caldera_launcher_v*.exe` (Windows x64 / `_arm64`) or `caldera_launcher_v*_linux_{x86_64,aarch64}.tar.gz` (Linux), downloads it and swaps/restarts automatically
- The MCP page currently edits and persists `mcpServers` configuration but is not yet injected into `basalt serve` arguments
- Single-model launch only (no `--config` multi-model generation)
- Model download listings are fixed to HuggingFace author `florian862-art`'s Basalt models
- Embedded Python packaging is Windows-only (the launcher's build workflow still publishes Windows x64 / ARM64 and Linux x86_64 / aarch64 prebuilt artifacts)
- Configuration is stored by default in `caldera_launcher_settings.json` beside the executable and saved on every change

🤝 **Contributing**

1. Fork the project
2. Create a feature branch (`git checkout -b feature/AmazingFeature`)
3. Commit changes (`git commit -m 'Add some AmazingFeature'`)
4. Push to the branch (`git push origin feature/AmazingFeature`)
5. Create a Pull Request

### Development Setup

```bash
# Build
cargo build

# Run tests
cargo test

# Format code
cargo fmt

# Lint code
cargo clippy
```

📄 **License**

This project is licensed under the [MIT License](LICENSE) — see the LICENSE file for details.

---

**Project Structure:**

```
src/
├── main.rs            # Entry: logger, --updater-switch, --check, --minimized, borderless transparent window, embedded icon
├── app.rs             # CalderaApp: config load, preset auto-apply, system theme following, routing, log file toggle, check/update/exit
├── theme.rs           # Figma 3.0 palettes (dark/light), 6 accent themes, font installation, gradient painting
├── motion.rs          # Animation primitives: critically damped spring, cubic bezier easing, color lerp
├── icons.rs           # SVG path parsing & rasterized icon cache (zero icon-font dependency)
├── telemetry.rs       # Background telemetry: CPU/RAM/GPU/VRAM (Win32 + nvidia-smi + ADLX / Linux /proc /sys)
├── build.rs           # Caldera source clone/update, CMake configure & build, VS dev env loading, build log persistence
├── env_check.rs       # Build environment detection (AVX2/CMake/Ninja/Clang/MSVC/SDK/VS env/GCC/ROCm/Git/Python)
├── package.rs         # Embedded Python packaging (release tree + HIP/VC runtime + Python 3.12 embeddable + wheels → zip)
├── model_download.rs  # HuggingFace model/variant queries and resumable downloads (official/mirror)
├── caldera/           # Caldera (Basalt) integration
│   ├── runtime.rs     # Root location/auto-detect and runtime probe (basalt version, serve/, Python, flags, devices)
│   ├── command.rs     # Launch argument assembly (serve command, API-key-masked preview)
│   ├── params.rs      # Parameter registry (14 groups + defaults/types/ranges/validation) and CLI argument builder
│   └── health.rs      # /health response parsing and probing (loaded/loading/percent/swap)
├── config/
│   └── settings.rs    # AppSettings, Preset, config persistence and defaults
├── engine/
│   └── server.rs      # ServerManager: basalt serve lifecycle, log capture, /health state machine, graceful stop/process-tree reap
├── ui/                # GUI views and panels (Figma 3.0 custom-drawn)
│   ├── workbench.rs            # Workbench shell: sidebar module nav, preset dropdown, top anchors, global search, telemetry rail, toast
│   ├── launch_page.rs          # Launch page: server status, loading progress, quick start/stop, Open Web UI, runtime summary
│   ├── server_page.rs          # Server config page: Caldera root/runtime check/Python/host/port/alias/API security
│   ├── model_page.rs           # Models page: model folder, .basalt scanning, HuggingFace downloads, current model
│   ├── params_page.rs          # Parameters page: overview/validation/clear + 14 group cards + extra args
│   ├── presets_page.rs         # Presets page: save/apply/overwrite/delete/JSON import-export, auto-apply on startup
│   ├── mcp_panel.rs            # MCP page: mcpServers JSON visual editor and enable/disable
│   ├── logs_page.rs            # Server logs page and shared log card component
│   ├── command_page.rs         # Launch command preview and parameter notes
│   ├── build_panel.rs          # Build page: env check, source fetch, CMake options, build and package actions
│   ├── build_logs_page.rs      # Build logs page
│   ├── settings_page.rs        # Settings page: launcher/appearance/runtime check/config/about & updates
│   ├── search_index.rs         # Global cross-page fuzzy search index
│   ├── common.rs               # Shared drawing helpers (text/progress bar/status chip/open URL)
│   ├── widgets.rs              # Figma 3.0 base widget library (inputs/toggles/chip groups/cards/scrollbar, etc.)
│   └── mod.rs                  # Module declarations
├── config/mod.rs      # Module declaration
├── engine/mod.rs      # Module declaration
├── i18n.rs            # Internationalization (Chinese/English key map)
├── net_proxy.rs       # ureq Agent (connect timeout + system proxy) and User-Agent
├── geo.rs             # Geo location detection (mirror source priority)
├── shortcut.rs        # Desktop shortcuts (.lnk / .desktop) and Linux integration self-healing
└── updater.rs         # Self-update module (check/download GitHub Releases assets, self-replace & restart, waiter process, leftover cleanup)
```

**Tech Stack:**
- 🦀 Rust 2021 (eframe/egui 0.38, glow OpenGL backend, X11 on Linux)
- 🎨 Custom-drawn Figma 3.0 widget library + SVG-path rasterized icons (no fluent-egui / iconflow)
- 📦 serde / serde_json (settings & presets serialization, HuggingFace JSON parsing)
- 📁 rfd 0.17 (file dialogs, xdg-portal on Linux)
- ⬇️ ureq 3 (gzip) / tar / flate2 / zip 9 / sha2 (downloads, archives, SHA-256 verification)
- 🔄 poll-promise (async tasks), chrono, dirs, sys-locale, log
- 🖼️ image (ico/png window icon)
- 🪟 Windows: windows-sys (DWM/GDI/Job Object/process, etc.), adlx-lite (AMD GPU monitoring), shortcuts-rs, raw-window-handle
- 🧪 Dev dependency: tempfile; build dependency: winres (Windows icon/version resources)

**Supported Platforms:**
- ✅ Windows 10/11 (x64 / arm64; official prebuilt artifacts)
- 🟡 Linux (X11, x64 / aarch64): Linux code paths exist (GCC check, `/proc` telemetry, process-group reaping, `.desktop` integration), but the release workflow does not currently publish Linux artifacts; embedded Python packaging is Windows-only

**Related Links:**
- [Caldera](https://github.com/yassinsolim/caldera) — Inference engine (Basalt, AMD HIP)
- [egui](https://github.com/emilk/egui) — GUI framework
- [eframe](https://github.com/emilk/egui/tree/master/crates/eframe) — Native application framework
