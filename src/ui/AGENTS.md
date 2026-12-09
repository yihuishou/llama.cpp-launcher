# src/ui/ — Figma 3.0 UI 视图与面板目录

## OVERVIEW

采用纯 `egui 0.38` 自绘的 Figma 3.0 架构：双模式全屏视图（`launch_screen` 启动界面 + `workbench` 居中弹簧工作台），配合 12 个功能面板、全局模糊搜索索引与共用原生风格圆角控件库。业务逻辑仍完全委托给 `app`/`config`/`engine`。

## STRUCTURE

- shell_state.rs: 非持久化运行时 UI 状态（`ScreenMode`、`TransitionKind`、`NavPage`、`UiShellState`、日志版本缓存、搜索弹窗、下载 5s 警告/RPC 冲突/颜色选择状态）
- workbench.rs: Figma 3.0 工作台主壳层（左侧 `250px` 品牌区与 25 字符自适应预设下拉 + 弹簧折叠导航；顶部 `123px` 渐隐顶栏 + 全局搜索 + 居中弹簧锚点跑马灯；右侧实时硬件遥测 + RPC/Server 启停切换；`1149x134` 细长滚动条；全局弹窗）
- launch_screen.rs: 启动界面（居中 Logo 与状态动画点、预设选择、4K..1M 拖动档位、潮汐渐变呼吸背景、WebUI/停止/继续设置/查看日志过渡）
- search_index.rs: 全局跨模块模糊搜索索引（覆盖所有页面、15+1 个参数卡片与核心 CLI flags，自动适配 KVMem 索引偏移）
- presets_panel.rs: 预设列表（常用 / 引入临时分栏、卡片矩阵、内联重命名、12 色色标与 Hex 色表、分类复制/粘贴矩阵、新建/导入/分享/配置/Linux service/启动）
- preset_share.rs: 无损 `LCP2-`（全量差异编码 + gzip + 解压上限保护，兼容 `LCP1-`）与 JSON 导出导入 + `share_window` / `config_window` / `decl_window`
- server_panel.rs: llama-server 路径、分支/渠道/后端变体、下载/检查更新、网络/功能/API 安全与部署（4 张卡片，`render(...) -> Vec<f32>`）
- rpc_panel.rs: ggml-rpc-server 路径/主机/端口/线程/设备与 3 秒节流目录缓存（2 张卡片）
- model_panel.rs: 模型目录（2 秒目录扫描缓存）、GGUF 分片聚合与 tags、Details/Split/Merge（4 张卡片 + `render_for_dialog`）
- params_panel.rs: 全 15+1 张参数卡片（含条件 KVMem 卡片、KV Cache / Max Context 测算、`--list-devices` 设备探针、Figma 滑块、`render_for_dialog`）
- mcp_panel.rs: MCP 代理开关、Server 状态切换与 JSON 多行编辑器（+ `render_for_dialog`）
- log_panel.rs: `render_server` / `render_rpc`（基于 `logs_if_changed` 实现零拷贝稳态刷新）/ `render_build` + 拖选越界自动滚动
- launch_commands_panel.rs: Server / RPC 完整启动 CLI 换行预览与复制
- build_panel.rs: 4 张编译卡片（环境检测、源码拉取、2 列 CMake 选项、命令预览与编译触发 + 跳转编译日志）
- settings_panel.rs: 4 张设置卡片（通用与默认启动视图、6 套主题色与深浅色模式、调试与 Linux Systemd 服务（3s 探针缓存）、关于与自更新）
- widgets.rs: Figma 3.0 基础组件（`figma_card`、`figma_toggle`、`figma_toggle_row`、`figma_input_box`、`figma_drag_value`、`figma_chip_group`、`figma_auto_pill`、`figma_dialog`、`figma_custom_scrollbar`、`figma_rail_*`、`paint_window_controls`）
- helper.rs: 帮助 `[?]` 徽标转发入口

## CONVENTIONS

- 各工作台子页面统一导出 `render(...) -> Vec<f32>` 返回卡片顶部屏幕 `y` 坐标，供顶部居中弹簧锚点跑马灯与滚动高亮对齐。
- 支持弹窗复用编辑的面板（`model_panel`、`params_panel`、`mcp_panel`）提供 `render_for_dialog`。
- UI 面向文案通过 `i18n::t(Key, lang)`（或明确局部 zh/en 状态标注），严禁阻塞 UI 主线程。
- 进程与后台生命周期严格由 `engine` / 各后台 `Handle` 管理；`Drop` 负责清理。

## ANTI-PATTERNS

- 直接使用旧版 `fluent_egui::winui` / `iconflow` 或硬编码每帧递归扫盘/spawn 命令
- 面板内部私自阻塞主线程或绕过 `UiShellState` / `ServerManager` / `RpcManager` 启动子进程
