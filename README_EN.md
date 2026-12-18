<div align="center">

# llama.cpp-launcher

[![English](https://img.shields.io/badge/English-blue)](README_EN.md) [![中文](https://img.shields.io/badge/中文-red)](README.md)

</div>

❓ **What is this?**

A lightweight desktop launcher built with Rust for managing llama.cpp (official, KVMem, Lemonade ROCm and TurboQuant branches) and ggml-rpc-server. The UI is custom-drawn with eframe/egui 0.38 in a Figma 3.0 style (launch screen + workbench), supporting process management, a preset system, visual parameter configuration, one-click llama.cpp downloads and source builds, Router multi-model routing, live hardware monitoring, app self-update, real-time logs, and a Chinese/English UI.

📸 **Screenshots**

**Server Configuration Panel**
![Server Panel](screenshot/screenshot_server_en.png)

**Server Log Panel**
![Server Log Panel](screenshot/screenshot_server_log_en.png)

**Model Management Panel**
![Model Panel](screenshot/screenshot_model_en.png)

✨ **Features**

- 🎨 Figma 3.0 style custom-drawn GUI on eframe/egui 0.38: dual-mode launch screen ⇄ workbench, dark/light themes, 6 accent themes, spring transitions, SVG vector icons (no icon font dependency)
- ⚙️ Visual configuration of llama-server parameters: 15+1 parameter cards (port, threads, GPU layers, Flash Attention, samplers, multimodal, speculative decoding, etc.)
- 🧠 KVMem support (llama-kvmem-server fork, KV memory optimization and related parameters)
- 🔀 Router mode: dynamic model load/unload, `--models-max`, `--no-models-autoload`, per-model INI preset export (`--models-preset`)
- 📁 File browser to select model files (.gguf), with GGUF shard aggregation, model details, and split/merge (`llama-gguf-split`)
- 🔍 Colorful model file tag parsing (9-color auto-identification of parameter count, quantization type, version, etc.)
- 📊 KV cache estimation — auto-calculate the maximum context available from VRAM
- 💾 Preset system — save and load frequently used configurations (common/imported tabs, 12 color labels, per-category copy/paste), with auto-apply on boot
- 📤 Preset sharing — `LCP2-` compressed encoding (compatible with `LCP1-`), JSON export/import, share window, RPC card
- 📊 Real-time log display (separate Server / RPC / build log buffers, log-level coloring, progress parsing, drag-select copy, file logging)
- 📋 Launch command preview (read-only view of the final command, one-click copy)
- 🎯 Web UI integration (one-click open of the web client)
- 📱 RPC mode support (ggml-rpc-server, distributed inference) and RPC client configuration
- 📈 Live hardware telemetry in the workbench (CPU / RAM / GPU / VRAM): Win32 API + NVIDIA `nvidia-smi` + AMD ADLX on Windows; `/proc` and `/sys` on Linux
- 🛠️ llama.cpp source builds: one-click `git clone`/update into `llama-source-code/`, build environment check (git/cmake/compiler/ninja/python/CUDA/ROCm/NCCL/RCCL), CMake option preview and build, build logs and artifacts
- 🔌 MCP server configuration (visual editor for Cursor-style `mcpServers` JSON)
- 🔎 Global cross-page fuzzy search (pages, parameter cards, and key CLI flags)
- 🖥️ Linux integration: XDG autostart, `.desktop` shortcut, systemd service file generation, systemd service install/uninstall
- 🌐 English and Chinese interface (auto-detect system language, live switching)
- 🚀 Auto-start on boot (Windows registry HKCU Run / Linux XDG autostart)
- 🔗 Desktop shortcut creation (Windows `.lnk` / Linux `.desktop`)
- ⬇️ One-click llama.cpp download (official/mirror/nightly, mirror auto-selected by geo location; branches: official main, Lemonade ROCm, TurboQuant; backends: CPU / CUDA / ROCm / Vulkan / SYCL / OpenVINO across Windows and Linux x64/arm64)
- 🔄 App self-update (self-replacing waiter process on Windows/Linux, no scripts)

🚀 **Installation**

### Download a Prebuilt Release (Recommended)

Download the binary for your platform from [GitHub Releases](https://github.com/yihuishou/llama.cpp-launcher/releases) (Windows x64/arm64, Linux x64/aarch64).

### Build from Source

```bash
# Clone the repository
git clone https://github.com/yihuishou/llama.cpp-launcher.git
cd llama.cpp-launcher

# Build release version
cargo build --release

# Executable located at
# target/release/llama_cpp_launcher.exe
```

### Requirements

- Rust stable toolchain (edition 2021; a recent stable release is recommended)
- Windows: Visual Studio Build Tools or MinGW
- Linux: X11 development libraries (file dialogs use xdg-portal, no GTK required)
- Runtime graphics: a GPU driver supporting **OpenGL 2.0 or newer** is required (Windows without a vendor GPU driver only provides OpenGL 1.1 and the app cannot start)

> 💡 **Nothing happens after double-clicking / window won't open?** This app is built on eframe/egui (OpenGL rendering) and requires OpenGL 2.0+. On virtual machines, remote desktop sessions, or Windows machines without a GPU driver, install the vendor graphics driver first (or enable 3D acceleration in the VM). If installing a driver is not an option, copy `opengl32.dll` and `libgallium_wgl.dll` (x64, llvmpipe software rendering) from [mesa-dist-win](https://github.com/pal1000/mesa-dist-win) next to the executable and start it again.

⚡ **Quick Start**

1. Download the [llama.cpp release](https://github.com/ggml-org/llama.cpp/releases) and extract it (or use the built-in downloader, or build from source on the "llama.cpp Build" page)
2. Place the launcher in the same directory as llama.cpp (or anywhere — the launcher auto-detects/remembers paths)
3. Launch the application and go to the Server page
4. Click the Auto Detect button — the program will automatically find the llama.cpp server executable
5. Configure server parameters (port, threads, etc.)
6. Go to the Model page, click Auto Detect — the program will find the model directory and display model files
7. Select the model file to run (.gguf format)
8. Click the Start Server button
9. Once the Open Web Client button lights up, click to open the Web UI

📖 **Documentation**

- 📄 [Project Architecture](AGENTS.md) — learn about project structure and module design
- 📚 [llama-server parameter reference (v1.1.1)](doc/server-parameter-v1.1.1.txt)
- 📚 [llama-server changes: v0.6.0 → v0.7.0](doc/server-parameter-changelog-v0.6.0-to-v0.7.0.md)
- 📚 [llama-server changes: v0.6.0 → v1.1.0](doc/server-parameter-changelog-v0.6.0-to-v1.1.0.md)
- 📚 [rpc-server parameter reference](doc/rpc-server-parameter-v0.6.0.txt)
- 📚 [kvmem-server parameter reference](doc/kvmem-server-parameter-beta2.txt)
- 🐛 [Issue Tracker](https://github.com/yihuishou/llama.cpp-launcher/issues)
- 💬 [Discussions](https://github.com/yihuishou/llama.cpp-launcher/discussions)

🤝 **Contributing**

1. Fork the project
2. Create a feature branch (`git checkout -b feature/AmazingFeature`)
3. Commit changes (`git commit -m 'Add some AmazingFeature'`)
4. Push to the branch (`git push origin feature/AmazingFeature`)
5. Create a Pull Request

### Development Setup

```bash
# Install dependencies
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
├── main.rs            # Entry: logger, --updater-switch, --minimized, borderless transparent window, font loading
├── app.rs             # LlamaLauncherApp: state root/routing/launch⇄workbench transition/DWM titlebar/auto-start/open URLs
├── theme.rs           # Figma 3.0 palettes (dark/light), 6 accent themes, font install, gradient painting
├── motion.rs          # Animation primitives: critically damped spring, cubic bezier easing, color lerp
├── icons.rs           # SVG path parsing & rasterized icon cache (zero icon-font dependency)
├── telemetry.rs       # Background telemetry: CPU/RAM/GPU/VRAM (Win32 + nvidia-smi + ADLX / Linux /proc /sys)
├── build.rs           # Source clone/update, CMake configure & build execution (with process-tree kill)
├── env_check.rs       # Build environment detection: git/cmake/compiler/ninja/python + CUDA/ROCm/NCCL/RCCL
├── gguf_tools.rs      # GGUF split/merge background task (wraps llama-gguf-split)
├── config/            # Configuration management
│   ├── settings.rs    # AppSettings, Preset, GpuLayersMode, LlamaCppType, persistence & auto-detect
│   └── router_preset.rs  # Preset → llama.cpp Router INI preset (--models-preset) exporter
├── engine/            # Process management
│   ├── server.rs      # ServerManager - llama-server lifecycle/logs/command builder (incl. KVMem, Router)
│   ├── rpc.rs         # RpcManager - ggml-rpc-server lifecycle management
│   ├── router.rs      # RouterHandle - Router mode HTTP control client (probe/load/unload)
│   └── mod.rs         # ErrorInfo error type (i18n keys)
├── ui/                # GUI views and panels (Figma 3.0 custom-drawn)
│   ├── workbench.rs            # Workbench shell: sidebar nav, top bar, global search, telemetry, dialogs
│   ├── launch_screen.rs        # Launch screen: presets, context presets, start/stop and status animations
│   ├── shell_state.rs          # Runtime UI state (page/nav/transition/dialogs/log revision cache)
│   ├── search_index.rs         # Global cross-page fuzzy search index
│   ├── presets_panel.rs        # Preset management panel
│   ├── preset_share.rs         # Preset sharing (LCP2 compressed encoding / JSON export-import / share & config dialogs)
│   ├── server_panel.rs         # Server configuration panel (config/network/features/API security & deployment)
│   ├── rpc_panel.rs            # RPC configuration panel
│   ├── router_panel.rs         # Router mode control panel (toggle, model list, load/unload)
│   ├── model_panel.rs          # Model selection panel (colorful tags, details, split/merge)
│   ├── params_panel.rs         # Parameter configuration panel (15+1 cards)
│   ├── log_panel.rs            # Real-time log panel (Server / RPC / build logs)
│   ├── launch_commands_panel.rs  # Launch command preview
│   ├── build_panel.rs          # llama.cpp build panel
│   ├── mcp_panel.rs            # MCP configuration panel
│   ├── settings_panel.rs       # Settings panel (general/appearance/debug & systemd/about & update)
│   ├── widgets.rs              # Figma 3.0 base widget library
│   └── helper.rs               # Help badge component
├── i18n.rs            # Internationalization (Chinese/English)
├── kv_cache.rs        # KV cache / max context estimation
├── downloader.rs      # llama.cpp downloader (multi-branch/multi-backend variants, mirror fallback)
├── updater.rs         # App self-update (self-replacing waiter process)
├── geo.rs             # Geo location detection (mirror source priority)
├── net_proxy.rs       # ureq Agents (connection timeout + system proxy + local direct agent)
├── shortcut.rs        # Desktop shortcut creation (.lnk / .desktop)
└── spacing_debugger.rs  # UI spacing debugging tool
```

**Tech Stack:**
- 🦀 Rust 2021 (eframe/egui 0.38, glow OpenGL backend, X11 on Linux)
- 🎨 Custom-drawn Figma 3.0 widget library + SVG-path rasterized icons (fluent-egui / iconflow removed)
- 📦 serde/serde_json (configuration serialization)
- 📁 rfd (file dialog, xdg-portal on Linux)
- ⬇️ ureq 3 / zip / tar / flate2 / regex (llama.cpp download, extraction and parsing)
- 🔄 poll-promise (async tasks)
- 🔧 gguf-rs (GGUF model file parsing)
- 🖼️ image (ico/png window icon), arboard (clipboard), log (logging), chrono, dirs, sys-locale
- 🪟 Windows: windows-sys (DWM/GDI/process, etc.), shortcuts-rs, raw-window-handle, adlx-lite (AMD GPU monitoring)
- 🧪 Dev dependency: tempfile; build dependency: winres (Windows icon/version resources)

**Supported Platforms:**
- ✅ Windows 10/11 (x64 / arm64)
- ✅ Linux (X11, x64 / aarch64)

**Related Links:**
- [llama.cpp](https://github.com/ggml-org/llama.cpp) — Core inference engine
- [egui](https://github.com/emilk/egui) — GUI framework
- [eframe](https://github.com/emilk/egui/tree/master/crates/eframe) — Native application framework
