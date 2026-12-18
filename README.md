<div align="center">

# llama.cpp-launcher

[![English](https://img.shields.io/badge/English-blue)](README_EN.md) [![中文](https://img.shields.io/badge/中文-red)](README.md)

</div>

❓ **这是什么？**

这是一个用 Rust 构建的轻量级桌面启动器，用于管理 llama.cpp（含官方、KVMem、Lemonade ROCm、TurboQuant 等分支）与 ggml-rpc-server。界面基于 eframe/egui 0.38 自绘（Figma 3.0 风格，启动页 + 工作台），支持进程管理、预设系统、可视化参数配置、llama.cpp 一键下载与源码编译、Router 多模型路由、硬件实时监控、应用自更新、实时日志与中英文界面。

📸 **屏幕截图**

**服务器配置面板**
![Server Panel](screenshot/screenshot_server.png)

**服务器日志面板**
![Server Log Panel](screenshot/screenshot_server_log.png)

**模型管理面板**
![Model Panel](screenshot/screenshot_model.png)

✨ **有什么特点？**

- 🎨 基于 eframe/egui 0.38 的 Figma 3.0 风格自绘 GUI：启动页 ⇄ 工作台双模式、深色/浅色主题、6 套主题色、弹簧过渡动效、SVG 矢量图标（不依赖图标字体）
- ⚙️ 可视化配置 llama-server 参数：15+1 张参数卡片（端口、线程、GPU 层数、Flash Attention、采样器、多模态、投机解码等）
- 🧠 支持 KVMem（llama-kvmem-server 分支，KV 内存优化及配套参数）
- 🔀 Router 多模型路由模式：动态加载/卸载模型、`--models-max`、`--no-models-autoload`、逐模型 INI 预设（`--models-preset`）导出
- 📁 文件浏览器选择模型文件（.gguf），支持 GGUF 分片聚合、模型详情查看、分割/合并（`llama-gguf-split`）
- 🔍 模型文件彩色标签解析（9 色自动识别参数量、量化类型、版本号等）
- 📊 KV 缓存估算 - 自动计算显存可用最大上下文
- 💾 预设系统 - 保存和加载常用配置（常用/引入临时分栏、12 色色标、分类复制/粘贴），支持开机自动应用
- 📤 预设共享 - `LCP2-` 压缩编码（兼容 `LCP1-`）与 JSON 导出/导入、共享窗口、RPC 卡片
- 📊 实时日志显示（Server / RPC / 编译日志独立缓冲，支持日志等级着色、进度解析、拖选复制与文件日志记录）
- 📋 启动命令预览（只读展示最终命令，支持一键复制）
- 🎯 支持 Web UI 集成（一键打开网页客户端）
- 📱 支持 RPC 模式（ggml-rpc-server，分布式推理）与 RPC 客户端配置
- 📈 工作台实时硬件监控（CPU / RAM / GPU / VRAM）：Windows 走 Win32 API + NVIDIA `nvidia-smi` + AMD ADLX，Linux 读 `/proc` 与 `/sys`
- 🛠️ llama.cpp 源码编译：一键 `git clone`/更新源码（`llama-source-code/`）、编译环境检测（git/cmake/编译器/ninja/python/CUDA/ROCm/NCCL/RCCL）、CMake 选项预览与构建、编译日志与产物记录
- 🔌 MCP 服务器配置（兼容 Cursor 风格的 `mcpServers` 配置可视化编辑）
- 🔎 全局跨页模糊搜索（页面、参数卡片与核心 CLI 参数直达）
- 🖥️ Linux 集成：xdg autostart 开机自启、`.desktop` 快捷方式、systemd 服务文件生成、Systemd 服务安装/卸载
- 🌐 支持中英文界面（自动检测系统语言，实时切换）
- 🚀 开机自启支持（Windows 注册表 HKCU Run / Linux XDG autostart）
- 🔗 桌面快捷方式创建（Windows `.lnk` / Linux `.desktop`）
- ⬇️ llama.cpp 一键下载（官方/镜像/nightly，按地理位置自动选择镜像源；多分支：官方主分支、Lemonade ROCm、TurboQuant；多后端变体：CPU / CUDA / ROCm / Vulkan / SYCL / OpenVINO，覆盖 Windows 与 Linux x64/arm64）
- 🔄 应用自更新（Windows/Linux 自替换等待进程，无需脚本）

🚀 **如何安装？**

### 下载预构建版本（推荐）

从 [GitHub Releases](https://github.com/yihuishou/llama.cpp-launcher/releases) 下载对应平台二进制（Windows x64/arm64、Linux x64/aarch64）。

### 从源码构建

```bash
# 克隆仓库
git clone https://github.com/yihuishou/llama.cpp-launcher.git
cd llama.cpp-launcher

# 构建发布版本
cargo build --release

# 可执行文件位于
# target/release/llama_cpp_launcher.exe
```

### 依赖要求

- Rust 稳定版工具链（edition 2021，建议使用较新的 stable）
- Windows: 需要 Visual Studio Build Tools 或 MinGW
- Linux: 需要 X11 开发库（文件对话框走 xdg-portal，无需 GTK）
- 运行时图形环境: 需要支持 **OpenGL 2.0 及以上** 的显卡驱动（Windows 未安装显卡驱动时系统仅提供 OpenGL 1.1，程序无法启动）

> 💡 **双击后没有反应 / 界面无法打开？** 本程序基于 eframe/egui（OpenGL 渲染），要求显卡驱动支持 OpenGL 2.0+。若在虚拟机、远程桌面或未安装显卡驱动的 Windows 上无法启动，请先安装显卡厂商驱动（或在虚拟机中开启 3D 加速）。实在无法安装驱动时，可将 [mesa-dist-win](https://github.com/pal1000/mesa-dist-win) 中的 `opengl32.dll` 与 `libgallium_wgl.dll`（x64，llvmpipe 软件渲染）复制到程序所在目录后再启动。

⚡ **快速使用？**

1. 下载 [llama.cpp 发布版](https://github.com/ggml-org/llama.cpp/releases) 并解压（或使用内置下载器自动获取，或在「llama.cpp 编译」页从源码构建）
2. 将启动器放在和 llama.cpp 同级目录（或任意目录，启动器会自动查找/记忆路径）
3. 启动应用程序，进入「服务器」页
4. 点击自动检测按钮，程序将自动查找 llama.cpp 服务器执行程序
5. 配置服务器参数（端口、线程数等）
6. 进入「模型」页，点击自动检测按钮，程序将自动查找模型目录并显示其中的模型文件
7. 选择要运行的模型文件（.gguf 格式）
8. 点击启动 Server 按钮
9. 待「打开网页客户端」按钮亮起，即可点击按钮打开 Web 界面

📖 **详细文档在哪里？**

- 📄 [项目架构文档](AGENTS.md) - 了解项目结构和模块设计
- 📚 [llama-server 参数参考（v1.1.1）](doc/server-parameter-v1.1.1.txt)
- 📚 [llama-server 参数变更：v0.6.0 → v0.7.0](doc/server-parameter-changelog-v0.6.0-to-v0.7.0.md)
- 📚 [llama-server 参数变更：v0.6.0 → v1.1.0](doc/server-parameter-changelog-v0.6.0-to-v1.1.0.md)
- 📚 [rpc-server 参数参考](doc/rpc-server-parameter-v0.6.0.txt)
- 📚 [kvmem-server 参数参考](doc/kvmem-server-parameter-beta2.txt)
- 🐛 [问题反馈](https://github.com/yihuishou/llama.cpp-launcher/issues)
- 💬 [讨论区](https://github.com/yihuishou/llama.cpp-launcher/discussions)

🤝 **如何贡献？**

1. Fork 项目
2. 创建功能分支 (`git checkout -b feature/AmazingFeature`)
3. 提交更改 (`git commit -m 'Add some AmazingFeature'`)
4. 推送到分支 (`git push origin feature/AmazingFeature`)
5. 创建 Pull Request

### 开发设置

```bash
# 安装依赖
cargo build

# 运行测试
cargo test

# 代码格式化
cargo fmt

# 代码检查
cargo clippy
```

📄 **用什么许可证？**

本项目采用 [MIT 许可证](LICENSE) - 查看 LICENSE 文件了解详情。

---

**项目结构：**
```
src/
├── main.rs            # 入口：logger、--updater-switch、--minimized、无边框透明窗口、字体加载
├── app.rs             # LlamaLauncherApp：状态根/路由/启动页⇄工作台过渡/DWM 标题栏/开机自启/浏览器打开
├── theme.rs           # Figma 3.0 调色板（深/浅色）、6 套主题色、字体安装、渐变绘制
├── motion.rs          # 动画原语：临界阻尼弹簧、三次贝塞尔缓动、颜色插值
├── icons.rs           # SVG 路径解析与光栅化图标缓存（零图标字体依赖）
├── telemetry.rs       # 后台硬件监控：CPU/RAM/GPU/VRAM（Win32 + nvidia-smi + ADLX / Linux /proc /sys）
├── build.rs           # 源码克隆/更新与 CMake 配置、构建执行（含进程树终止）
├── env_check.rs       # 编译环境检测：git/cmake/编译器/ninja/python + CUDA/ROCm/NCCL/RCCL
├── gguf_tools.rs      # GGUF 分割/合并后台任务（封装 llama-gguf-split）
├── config/            # 配置管理
│   ├── settings.rs    # AppSettings, Preset, GpuLayersMode, LlamaCppType 与读写/自动检测
│   └── router_preset.rs  # 预设 → llama.cpp Router INI 预设（--models-preset）导出
├── engine/            # 进程管理
│   ├── server.rs      # ServerManager - llama-server 生命周期/日志/命令构建（含 KVMem、Router）
│   ├── rpc.rs         # RpcManager - ggml-rpc-server 生命周期管理
│   ├── router.rs      # RouterHandle - Router 模式 HTTP 控制客户端（探测/加载/卸载）
│   └── mod.rs         # ErrorInfo 错误类型（i18n 键）
├── ui/                # GUI 视图与面板（Figma 3.0 自绘）
│   ├── workbench.rs            # 工作台壳层：侧边栏导航、顶栏、全局搜索、遥测、弹窗
│   ├── launch_screen.rs        # 启动界面：预设、上下文档位、启停与状态动画
│   ├── shell_state.rs          # 运行时 UI 状态（页面/导航/过渡/弹窗/日志版本缓存）
│   ├── search_index.rs         # 全局跨页模糊搜索索引
│   ├── presets_panel.rs        # 预设管理面板
│   ├── preset_share.rs         # 预设共享（LCP2 压缩编码 / JSON 导出导入 / 共享与配置弹窗）
│   ├── server_panel.rs         # 服务器配置面板（配置/网络/功能/API 安全与部署）
│   ├── rpc_panel.rs            # RPC 配置面板
│   ├── router_panel.rs         # Router 模式控制面板（开关、模型列表、加载/卸载）
│   ├── model_panel.rs          # 模型选择面板（彩色标签、详情、分割/合并）
│   ├── params_panel.rs         # 参数配置面板（15+1 张卡片）
│   ├── log_panel.rs            # 实时日志面板（Server / RPC / 编译日志）
│   ├── launch_commands_panel.rs  # 启动命令预览
│   ├── build_panel.rs          # llama.cpp 编译面板
│   ├── mcp_panel.rs            # MCP 配置面板
│   ├── settings_panel.rs       # 设置面板（通用/外观/调试与 systemd/关于与更新）
│   ├── widgets.rs              # Figma 3.0 基础控件库
│   └── helper.rs               # 帮助徽标组件
├── i18n.rs            # 国际化支持（中英文）
├── kv_cache.rs        # KV 缓存 / 最大上下文估算
├── downloader.rs      # llama.cpp 下载器（多分支/多后端变体、镜像回退）
├── updater.rs         # 应用自更新（自替换等待进程）
├── geo.rs             # 地理位置检测（镜像源优先级）
├── net_proxy.rs       # ureq Agent（连接超时 + 系统代理 + 本地直连 Agent）
├── shortcut.rs        # 桌面快捷方式创建（.lnk / .desktop）
└── spacing_debugger.rs  # UI 间距调试工具
```

**技术栈：**
- 🦀 Rust 2021（eframe/egui 0.38，glow OpenGL 后端，Linux 使用 X11）
- 🎨 自绘 Figma 3.0 风格控件库 + SVG 路径光栅图标（已移除 fluent-egui / iconflow）
- 📦 serde/serde_json（配置序列化）
- 📁 rfd（文件对话框，Linux 走 xdg-portal）
- ⬇️ ureq 3 / zip / tar / flate2 / regex（llama.cpp 下载、解压与解析）
- 🔄 poll-promise（异步任务）
- 🔧 gguf-rs（GGUF 模型文件解析）
- 🖼️ image（ico/png 窗口图标）、arboard（剪贴板）、log（日志）、chrono、dirs、sys-locale
- 🪟 Windows: windows-sys（DWM/GDI/进程等）、shortcuts-rs、raw-window-handle、adlx-lite（AMD GPU 监控）
- 🧪 开发依赖: tempfile；构建依赖: winres（Windows 图标/版本资源）

**支持的平台：**
- ✅ Windows 10/11（x64 / arm64）
- ✅ Linux（X11，x64 / aarch64）

**相关链接：**
- [llama.cpp](https://github.com/ggml-org/llama.cpp) - 核心推理引擎
- [egui](https://github.com/emilk/egui) - GUI 框架
- [eframe](https://github.com/emilk/egui/tree/master/crates/eframe) - 原生应用框架
