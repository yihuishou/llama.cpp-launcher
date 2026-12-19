# src/ 根散模块

## OVERVIEW

src 根下包含 app 外壳与核心子系统：i18n、下载/自更新、Figma 3.0 主题调色板与动态动效、SVG 图标缓存、硬件遥测、KV 估算、网络/地理、快捷方式、调试工具、编译环境检测/源码克隆。面板与视图壳层见 `ui/`，进程见 `engine/`，配置见 `config/`。

## STRUCTURE

- main.rs: 入口（`windows_subsystem = "windows"` 无控制台）：init_logger（FileLogger/NoOpLogger 由配置 `log_to_file` 决定）、`--updater-switch <pid>` waiter 分支、`--minimized` 检测、纯 `eframe::NativeOptions` + 无边框透明 `1301x830`（最小 `1120x720`）窗口、`theme::install_fonts`、`load_window_icon`
- app.rs: `LlamaLauncherApp`（`settings`/`settings_manager`/`server_manager`/`rpc_manager`/`downloader`/`updater`/`env_check`/`clone_handle`/`build_handle`/`telemetry`/`shell`/`icons`）+ 垂直过渡动效（启动页 ⇄ 工作台）+ `default_start_view` 路由 + DWM 标题栏同步 + 350ms 节流实时保存 + 开机自启（HKCU Run）+ 浏览器打开
- telemetry.rs: 轻量级后台硬件监控模块（`TelemetryHandle` / `TelemetrySnapshot`，1.5s 周期；Windows `GetSystemTimes` + `GlobalMemoryStatusEx` + 节流 `nvidia-smi` + ADLX(`adlx-lite`) AMD GPU 采集，`merge_gpu_stats` 合并多源；Linux `/proc` + `/sys/class/drm/card*`（仅整卡节点）+ `nvidia-smi`，同样经 `merge_gpu_stats` 多卡合并；仅工作台可见且未最小化时活跃）
- motion.rs: 纯动画原语（临界阻尼弹簧 `anim_spring`、三次贝塞尔 `CubicBezier::EASE`、`lerp`、`lerp_color`、`scale_rect_about_center`）
- icons.rs: 零字体依赖 SVG 路径光栅与矢量图标（`IconCache`、`Frame 17.svg` 品牌徽章、侧边栏图标、搜索、复制/粘贴、三角形、警告标志等）
- theme.rs: Dark/Light 双套 `Palette::from_config`、`AccentTheme`（6 套主题色）、`parse_hex` / `accent_color`、`install_fonts`、`apply_theme`、`paint_vertical_gradient`
- build.rs: `CloneHandle` + `BuildLog` + CMake 开关清单与预览/构建执行（含 `kill_tree` 整树终止）
- env_check.rs: `EnvCheckHandle` + 编译环境探测（git/cmake/compiler/ninja/python + CUDA/ROCm/NCCL/RCCL）
- i18n.rs: `Key` enum + `Language(Zh/En)` + `t()`（含 `V3*` 启动/全局搜索/预设/冲突弹窗键）
- downloader.rs: `DownloadHandle` + `DownloadVariant` + `DownloadState`（官方/镜像/Lemonade/TurboQuant 分支与运行时库下载）
- updater.rs: `UpdaterHandle` + `UpdateState` + 自替换安装器
- kv_cache.rs: `GgufInfo` + `calc_kv_cache_space` / `calc_max_context` / `calc_and_format`
- geo.rs: `should_use_mirror_first()` 地理位置与镜像源优先级
- net_proxy.rs: `build_agent()` 共享 ureq HTTP 客户端构造
- shortcut.rs: 跨平台桌面快捷方式与 `.desktop` 集成
- spacing_debugger.rs: `SpacingDebugger` 调试覆盖层

## CONVENTIONS

- 已彻底移除 `fluent-egui` 与 `iconflow` 外部依赖；字体仅通过 `theme::install_fonts` 静态嵌入一次 `assets/NotoSansSC-Regular.ttf`。
- 后台任务 `Handle` 模式（`downloader`/`updater`/`env_check`/`clone`/`build`/`telemetry`）：`Arc<AtomicBool>` 取消 + `Arc<Mutex<Status>>` + `JoinHandle`，`Drop` 时请求停止。
- 网络请求一律经 `net_proxy::build_agent()`；子进程一律由 `engine`/`downloader`/`updater`/`build`/`gguf_tools`/`telemetry`/设备探测管理。
- 新增顶层模块必须在 `main.rs` 注册 `pub mod`。

## ANTI-PATTERNS (THIS PROJECT)

- 在 `app.rs` / `ui/` 中绕过 `engine` 直接 spawn llama-server / rpc-server 进程
- 引入额外大体积 UI 图标字体导致内存暴涨（目标稳态工作集 `<= 90 MB`）
- 绕过 `net_proxy::build_agent()` 自建 HTTP client
