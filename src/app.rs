use crate::build::{BuildHandle, BuildLog, CloneHandle};
use crate::config::settings::{AppSettings, SettingsManager};
use crate::downloader::DownloadHandle;
use crate::engine::router::RouterHandle;
use crate::engine::rpc::{RpcManager, RpcState};
use crate::engine::server::{ServerManager, ServerState};
use crate::env_check::{self, EnvCheckHandle, EnvCheckState};
use crate::i18n::{self, Language};
use crate::icons::IconCache;
use crate::motion::CubicBezier;
use crate::spacing_debugger::SpacingDebugger;
use crate::telemetry::TelemetryHandle;
use crate::theme::Palette;
use crate::ui::launch_screen::draw_launch_screen;
use crate::ui::model_panel;
use crate::ui::shell_state::{NavPage, ScreenMode, TransitionKind, UiShellState};
use crate::ui::workbench::{draw_workbench, WorkbenchContext};

pub struct LlamaLauncherApp {
    settings: AppSettings,
    settings_manager: SettingsManager,
    server_manager: ServerManager,
    rpc_manager: RpcManager,
    router_handle: RouterHandle,
    downloader: DownloadHandle,
    updater: crate::updater::UpdaterHandle,
    env_check: EnvCheckHandle,
    clone_handle: CloneHandle,
    build_handle: BuildHandle,
    telemetry: TelemetryHandle,
    shell: UiShellState,
    icons: IconCache,
    check_update: Option<poll_promise::Promise<(String, Option<String>)>>,
    install_exit_timer: f32,
    preset_share: crate::ui::preset_share::PresetShareUi,
    preset_config: crate::ui::preset_share::PresetConfigUi,
    preset_start_notice: Option<(bool, String, f64)>,
    preset_start_watch: Option<bool>,
    theme_applied: (bool, String),
    show_about: bool,
    lang: Language,
    auto_start_server_on_first_frame: bool,
    start_minimized: bool,
    debug_mode: bool,
    spacing_debugger: SpacingDebugger,
    native_theme_synced: bool,
    last_system_dark: Option<bool>,
    last_system_theme_check_at: f64,
    last_saved_snapshot: Vec<u8>,
    realtime_save_buf: Vec<u8>,
    last_realtime_check_at: f64,
    last_router_refresh: f64,
    router_probed: bool,
}

impl LlamaLauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_minimized: bool) -> Self {
        let settings_manager = SettingsManager::new();
        let mut settings = settings_manager.load().unwrap_or_default();

        // 应用自启动预设
        if let Some(ref preset_name) = settings.auto_start_preset_name {
            if let Some(preset) = settings.presets.iter().find(|p| p.name == *preset_name) {
                preset.clone().apply_to(&mut settings);
            }
        }

        let auto_start_server_on_first_frame = settings.auto_start_preset_name.is_some();

        // 语言：配置优先，其次按系统区域检测
        let locale = sys_locale::get_locale().unwrap_or_default();
        let lang = if !settings.language.is_empty() {
            if settings.language == "en" {
                Language::En
            } else {
                Language::Zh
            }
        } else if locale.starts_with("zh") {
            Language::Zh
        } else {
            Language::En
        };

        let server_manager = ServerManager::new();
        let rpc_manager = RpcManager::new();
        let router_handle = RouterHandle::new();

        // Figma 3.0 采用 1301x830 1:1 像素基准，无需 Zoom 倍率放大
        cc.egui_ctx.set_zoom_factor(1.0);

        // 无论初始模式为何，都检测一次系统主题并缓存，防止运行时切换到 "跟随系统" 时落入 Light 兜底
        let detected_sys_dark = detect_system_dark(&cc.egui_ctx);
        let last_system_dark = Some(detected_sys_dark);
        if settings.theme_mode == "auto" {
            settings.dark_mode = detected_sys_dark;
        } else {
            settings.dark_mode = settings.theme_mode == "dark";
        }

        // 应用主题
        let accent = crate::theme::parse_hex(&settings.accent_color);
        crate::theme::apply_theme(&cc.egui_ctx, settings.dark_mode, accent);

        // 同步日志开关状态到全局标志
        crate::set_log_to_file(settings.log_to_file);

        // 放到后台：修复失败不影响启动，`gio`/`update-desktop-database` 慢也不会卡首帧
        std::thread::spawn(crate::shortcut::ensure_linux_integration);

        let build_log = BuildLog::default();

        let initial_screen = if settings.default_start_view == "launch" {
            ScreenMode::Launch
        } else {
            ScreenMode::Workbench
        };
        let initial_page = if settings.default_start_view == "server" {
            NavPage::Server
        } else {
            NavPage::Presets
        };
        let active_preset_name = settings
            .auto_start_preset_name
            .clone()
            .filter(|n| settings.presets.iter().any(|p| &p.name == n))
            .or_else(|| {
                settings
                    .presets
                    .iter()
                    .find(|p| {
                        !p.model_path.as_os_str().is_empty() && p.model_path == settings.model_path
                    })
                    .map(|p| p.name.clone())
            })
            .or_else(|| settings.presets.first().map(|p| p.name.clone()));

        let shell = UiShellState {
            screen: initial_screen,
            active_page: initial_page,
            active_preset_name,
            ..Default::default()
        };

        // 实时保存快照：在自启动预设应用之后取，作为"已落盘"的基线
        let last_saved_snapshot = serde_json::to_vec(&settings).unwrap_or_default();
        let realtime_save_buf = Vec::with_capacity(last_saved_snapshot.len());

        Self {
            settings,
            settings_manager,
            server_manager,
            rpc_manager,
            router_handle,
            downloader: DownloadHandle::new(),
            updater: crate::updater::UpdaterHandle::new(),
            env_check: EnvCheckHandle::new(),
            clone_handle: CloneHandle::new(build_log.clone()),
            build_handle: BuildHandle::new(build_log),
            telemetry: TelemetryHandle::new(),
            shell,
            icons: IconCache::default(),
            check_update: None,
            install_exit_timer: 0.0,
            preset_share: crate::ui::preset_share::PresetShareUi::default(),
            preset_config: crate::ui::preset_share::PresetConfigUi::default(),
            preset_start_notice: None,
            preset_start_watch: None,
            theme_applied: (true, String::new()),
            show_about: false,
            lang,
            auto_start_server_on_first_frame,
            start_minimized,
            debug_mode: false,
            spacing_debugger: SpacingDebugger::new(),
            native_theme_synced: false,
            last_system_dark,
            last_system_theme_check_at: 0.0,
            last_saved_snapshot,
            realtime_save_buf,
            last_realtime_check_at: 0.0,
            last_router_refresh: 0.0,
            router_probed: false,
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.settings_manager.save(&self.settings) {
            log::error!("保存配置失败: {}", e);
        }
    }
}

impl eframe::App for LlamaLauncherApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));

        // 仅在工作台界面且未最小化时保持后台硬件采样
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        self.telemetry
            .set_active(self.shell.screen == ScreenMode::Workbench && !minimized);

        // 预设启动监听：状态机到终态后转为结果通知（Running=成功 / Error=失败 / Idle=取消）
        if let Some(is_server) = self.preset_start_watch {
            let terminal = if is_server {
                match self.server_manager.state() {
                    ServerState::Running => Some((true, None)),
                    ServerState::Error(e) => Some((false, Some(e.text(&self.lang)))),
                    // 用户手动停止等：静默取消监听，不误报失败
                    ServerState::Idle | ServerState::Stopping => {
                        self.preset_start_watch = None;
                        None
                    }
                    _ => None,
                }
            } else {
                match self.rpc_manager.state() {
                    RpcState::Running => Some((true, None)),
                    RpcState::Error(e) => Some((false, Some(e.text(&self.lang)))),
                    RpcState::Idle | RpcState::Stopping => {
                        self.preset_start_watch = None;
                        None
                    }
                    _ => None,
                }
            };
            if let Some((ok, err)) = terminal {
                self.preset_start_watch = None;
                let now = ctx.input(|i| i.time);
                let msg = match (ok, err) {
                    (true, _) => i18n::t(
                        if is_server {
                            i18n::Key::PresetStartServerOk
                        } else {
                            i18n::Key::PresetStartRpcOk
                        },
                        &self.lang,
                    )
                    .to_string(),
                    (false, Some(text)) => format!(
                        "{}: {}",
                        i18n::t(i18n::Key::PresetStartFail, &self.lang),
                        text
                    ),
                    (false, None) => i18n::t(i18n::Key::PresetStartFail, &self.lang).to_string(),
                };
                self.preset_start_notice = Some((ok, msg, now + 6.0));
            }
        }
        // 通知到期自动清除
        if let Some((_, _, expire)) = &self.preset_start_notice {
            if ctx.input(|i| i.time) >= *expire {
                self.preset_start_notice = None;
            }
        }

        // 自更新安装阶段：下载完成并启动自替换脚本后，短暂展示"正在安装"再关闭窗口
        // （Let 脚本等待主进程退出）
        if matches!(
            self.updater.snapshot().state,
            crate::updater::UpdateState::Installing
        ) {
            self.install_exit_timer += ctx.input(|i| i.stable_dt);
            if self.install_exit_timer > 1.5 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }

        // 根据调试模式开关，控制 egui Inspector（悬浮时显示内置检查器面板）
        #[cfg(debug_assertions)]
        {
            ctx.set_debug_on_hover(self.debug_mode);
            ctx.style_mut_of(ctx.theme(), |s| {
                s.debug.hover_shows_next = self.debug_mode;
            });
        }

        // 调试模式：每帧开始时清空间距记录
        if self.debug_mode {
            self.spacing_debugger.begin_frame();
        }

        // 语言：配置优先，空字符串保持启动检测值
        self.lang = match self.settings.language.as_str() {
            "en" => Language::En,
            "zh" => Language::Zh,
            _ => self.lang,
        };

        // 跟随系统模式：零子进程低开销轮询系统主题，并保证首次切换即刻同步
        if self.settings.theme_mode == "auto" {
            let now_theme = ctx.input(|i| i.time);
            if self.last_system_dark.is_none()
                || (now_theme - self.last_system_theme_check_at) >= 1.5
            {
                self.last_system_theme_check_at = now_theme;
                self.last_system_dark = Some(detect_system_dark(ctx));
            }
            self.settings.dark_mode = self.last_system_dark.unwrap_or(false);
        } else {
            self.settings.dark_mode = self.settings.theme_mode == "dark";
        }

        // 主题变更检测：深色模式或主题色变化时重新应用
        let sig = (self.settings.dark_mode, self.settings.accent_color.clone());
        if sig != self.theme_applied {
            let accent = crate::theme::parse_hex(&self.settings.accent_color);
            crate::theme::apply_theme(ctx, self.settings.dark_mode, accent);
            self.theme_applied = sig;
            // 主题变化时同步原生窗口属性（标题栏透明 + Mica 取色跟随）
            sync_native_window_theme(self.settings.dark_mode, frame);
        }

        // 应用启动时自动启动 Server
        if self.auto_start_server_on_first_frame {
            self.auto_start_server_on_first_frame = false;
            self.server_manager.start(&self.settings);
        }

        // ★ 首次帧保底：主题块通常也会在首帧触发，这里保证任意配置下原生属性都已同步
        if !self.native_theme_synced {
            self.native_theme_synced = true;
            sync_native_window_theme(self.settings.dark_mode, frame);
        }

        // 开机自启时最小化到任务栏（仅第一帧执行）
        if self.start_minimized {
            self.start_minimized = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        self.server_manager.poll_logs();
        self.rpc_manager.poll();

        // Router 能力探测（启用 router 后一次性探测 server 是否支持）
        if self.settings.router_mode
            && !self.router_probed
            && !self.settings.server_path.as_os_str().is_empty()
        {
            self.router_probed = true;
            self.router_handle
                .probe_support(self.settings.server_path.clone());
        }
        if !self.settings.router_mode {
            self.router_probed = false;
        }

        // Router 模式下周期性刷新模型列表（2s 节流，仅运行时）
        if self.settings.router_mode && self.server_manager.is_running() {
            let now = ctx.input(|i| i.time);
            if now - self.last_router_refresh >= 2.0 {
                self.last_router_refresh = now;
                let base = crate::engine::router::base_url_from_settings(
                    &self.settings.host,
                    self.settings.port,
                );
                self.router_handle.refresh(base);
            }
        }

        // 启动页运行计时器 / 启动超时计时器维护
        let now_app = ctx.input(|i| i.time);
        if self.server_manager.is_listening() {
            if self.shell.running_since.is_none() {
                self.shell.running_since = Some(now_app);
            }
            self.shell.starting_since = None;
        } else if matches!(
            self.server_manager.state(),
            ServerState::Starting | ServerState::Running
        ) {
            if self.shell.starting_since.is_none() {
                self.shell.starting_since = Some(now_app);
            }
        } else {
            self.shell.running_since = None;
            self.shell.starting_since = None;
        }

        // 进程异常退出或启动失败时触发边缘通知（防止每帧重复弹 Toast）
        match self.server_manager.state().clone() {
            ServerState::Error(err) => {
                if !self.shell.notified_srv_err {
                    self.shell.notified_srv_err = true;
                    let hint = if matches!(self.lang, Language::Zh) {
                        "请到「服务器日志」查看原因"
                    } else {
                        "check Server Logs for details"
                    };
                    self.shell
                        .push_toast(format!("{} · {}", err.text(&self.lang), hint), now_app);
                }
            }
            _ => self.shell.notified_srv_err = false,
        }
        match self.rpc_manager.state().clone() {
            RpcState::Error(err) => {
                if !self.shell.notified_rpc_err {
                    self.shell.notified_rpc_err = true;
                    let hint = if matches!(self.lang, Language::Zh) {
                        "请到「远程调用日志」查看原因"
                    } else {
                        "check RPC Logs for details"
                    };
                    self.shell
                        .push_toast(format!("{} · {}", err.text(&self.lang), hint), now_app);
                }
            }
            _ => self.shell.notified_rpc_err = false,
        }

        // 检查更新结果轮询
        if let Some(promise) = &self.check_update {
            if let Some((llama_version, new_version_tag)) = promise.ready() {
                self.settings.llama_version = llama_version.clone();
                self.settings.update_available = Some(new_version_tag.is_some());
                self.settings.new_version_tag = new_version_tag.clone();
                self.check_update = None;
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let pal = Palette::from_config(self.settings.dark_mode, &self.settings.accent_color);
        let telemetry_snap = self.telemetry.snapshot();

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::TRANSPARENT))
            .show(ui, |ui| {
                let full = ui.max_rect();
                ui.set_clip_rect(full);
                let h = full.height();
                const TRANSITION_SECS: f32 = 0.64;

                if self.shell.transition_kind != TransitionKind::None {
                    if !self.shell.transition_warmed {
                        // 首帧先按进度 0 预热双屏布局与字形缓存，避免冷布局耗时导致动画起跳丢帧
                        self.shell.transition_warmed = true;
                        self.shell.transition_progress = 0.0;
                    } else {
                        let dt = ctx.input(|i| i.unstable_dt).clamp(1.0 / 240.0, 1.0 / 24.0);
                        self.shell.transition_progress =
                            (self.shell.transition_progress + dt / TRANSITION_SECS).min(1.0);
                    }
                }
                let raw_p = self.shell.transition_progress.clamp(0.0, 1.0);
                let eased = CubicBezier::SHEET.eval(raw_p);

                let transitioning =
                    self.shell.transition_kind != TransitionKind::None && raw_p < 1.0;

                if transitioning {
                    let kind = self.shell.transition_kind;
                    match kind {
                        TransitionKind::EnterLaunchFromBottom => {
                            let wb_rect = full.translate(egui::vec2(0.0, 18.0 * eased));
                            let mut wb_ui = ui.new_child(egui::UiBuilder::new().max_rect(wb_rect));
                            wb_ui.set_clip_rect(full);
                            self.render_workbench_panel(&mut wb_ui, &pal, &telemetry_snap);
                            ui.painter().rect_filled(
                                full,
                                egui::CornerRadius::ZERO,
                                egui::Color32::from_rgba_unmultiplied(
                                    10,
                                    10,
                                    12,
                                    (eased * 135.0) as u8,
                                ),
                            );

                            let launch_rect = full.translate(egui::vec2(0.0, (1.0 - eased) * h));
                            let mut l_ui =
                                ui.new_child(egui::UiBuilder::new().max_rect(launch_rect));
                            l_ui.set_clip_rect(full);
                            draw_launch_screen(
                                &mut l_ui,
                                &mut self.settings,
                                &mut self.shell,
                                &mut self.server_manager,
                                &mut self.rpc_manager,
                                &mut self.lang,
                                &pal,
                                &mut self.icons,
                                &mut open_web_client_url,
                            );
                        }
                        TransitionKind::ExitLaunchToSetupDown => {
                            let wb_rect = full.translate(egui::vec2(0.0, -16.0 * (1.0 - eased)));
                            let mut wb_ui = ui.new_child(egui::UiBuilder::new().max_rect(wb_rect));
                            wb_ui.set_clip_rect(full);
                            self.render_workbench_panel(&mut wb_ui, &pal, &telemetry_snap);
                            ui.painter().rect_filled(
                                full,
                                egui::CornerRadius::ZERO,
                                egui::Color32::from_rgba_unmultiplied(
                                    10,
                                    10,
                                    12,
                                    ((1.0 - eased) * 120.0) as u8,
                                ),
                            );

                            let launch_rect = full.translate(egui::vec2(0.0, eased * h));
                            let mut l_ui =
                                ui.new_child(egui::UiBuilder::new().max_rect(launch_rect));
                            l_ui.set_clip_rect(full);
                            draw_launch_screen(
                                &mut l_ui,
                                &mut self.settings,
                                &mut self.shell,
                                &mut self.server_manager,
                                &mut self.rpc_manager,
                                &mut self.lang,
                                &pal,
                                &mut self.icons,
                                &mut open_web_client_url,
                            );
                        }
                        TransitionKind::ExitLaunchToLogsUp => {
                            let l_rect = full.translate(egui::vec2(0.0, -eased * h * 0.55));
                            let mut l_ui = ui.new_child(egui::UiBuilder::new().max_rect(l_rect));
                            l_ui.set_clip_rect(full);
                            draw_launch_screen(
                                &mut l_ui,
                                &mut self.settings,
                                &mut self.shell,
                                &mut self.server_manager,
                                &mut self.rpc_manager,
                                &mut self.lang,
                                &pal,
                                &mut self.icons,
                                &mut open_web_client_url,
                            );
                            ui.painter().rect_filled(
                                full,
                                egui::CornerRadius::ZERO,
                                egui::Color32::from_rgba_unmultiplied(
                                    10,
                                    10,
                                    12,
                                    (eased * 90.0) as u8,
                                ),
                            );

                            let wb_rect = full.translate(egui::vec2(0.0, (1.0 - eased) * h));
                            let mut wb_ui = ui.new_child(egui::UiBuilder::new().max_rect(wb_rect));
                            wb_ui.set_clip_rect(full);
                            self.render_workbench_panel(&mut wb_ui, &pal, &telemetry_snap);
                        }
                        TransitionKind::None => {}
                    }
                } else {
                    self.shell.transition_kind = TransitionKind::None;
                    self.shell.transition_progress = 0.0;
                    self.shell.transition_warmed = false;
                    match self.shell.screen {
                        ScreenMode::Launch => draw_launch_screen(
                            ui,
                            &mut self.settings,
                            &mut self.shell,
                            &mut self.server_manager,
                            &mut self.rpc_manager,
                            &mut self.lang,
                            &pal,
                            &mut self.icons,
                            &mut open_web_client_url,
                        ),
                        ScreenMode::Workbench => {
                            self.render_workbench_panel(ui, &pal, &telemetry_snap);
                        }
                    }
                }

                // 若本帧内刚刚触发过渡动画，立即请求下一帧避免工作台 500ms 节能间隔造成起手停顿
                if self.shell.transition_kind != TransitionKind::None {
                    ctx.request_repaint();
                }
            });

        // 环境检测完成后落盘（与当前所在页面无关）；仅在结果变化时写入，避免每帧写盘
        if let EnvCheckState::Done(results) = &self.env_check.snapshot().state {
            let entries = env_check::to_entries(results);
            if self.settings.env_check_result != entries {
                self.settings.env_check_all_required_ok = env_check::all_required_found(results);
                self.settings.env_check_result = entries;
                crate::build::sync_options_with_env(
                    &mut self.settings.build_cmake_options,
                    &self.settings.env_check_result,
                );
                self.settings.env_check_checked_at =
                    Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
                let _ = self.settings_manager.save(&self.settings);
            }
        }

        // 实时保存：开启时按 350ms 节流检测变更（复用字节缓冲，稳态帧零堆分配）
        if self.settings.realtime_save {
            let now = ctx.input(|i| i.time);
            if now - self.last_realtime_check_at >= 0.35 {
                self.last_realtime_check_at = now;
                self.realtime_save_buf.clear();
                if serde_json::to_writer(&mut self.realtime_save_buf, &self.settings).is_ok()
                    && self.realtime_save_buf != self.last_saved_snapshot
                {
                    match self.settings_manager.save(&self.settings) {
                        Ok(()) => {
                            self.last_saved_snapshot.clear();
                            self.last_saved_snapshot
                                .extend_from_slice(&self.realtime_save_buf);
                        }
                        Err(e) => log::error!("实时保存配置失败: {}", e),
                    }
                }
            }
        }

        // 调试模式：绘制控件间距可视化
        if self.debug_mode {
            self.spacing_debugger.visualize(&ctx);
        }
    }

    /// 透明窗口依赖全透明清屏色，避免无边框 16px 圆角外缘透出不透明边角。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }
}

impl LlamaLauncherApp {
    fn render_workbench_panel(
        &mut self,
        ui: &mut egui::Ui,
        pal: &Palette,
        telemetry_snap: &crate::telemetry::TelemetrySnapshot,
    ) {
        let mut wc = WorkbenchContext {
            settings: &mut self.settings,
            settings_manager: &self.settings_manager,
            shell: &mut self.shell,
            server_manager: &mut self.server_manager,
            rpc_manager: &mut self.rpc_manager,
            router_handle: &self.router_handle,
            telemetry: telemetry_snap,
            downloader: &self.downloader,
            check_update: &mut self.check_update,
            updater: &self.updater,
            env_check: &self.env_check,
            clone_handle: &self.clone_handle,
            build_handle: &mut self.build_handle,
            share: &mut self.preset_share,
            config: &mut self.preset_config,
            notice: &mut self.preset_start_notice,
            lang: &mut self.lang,
            show_about: &mut self.show_about,
            debug_mode: &mut self.debug_mode,
            icons: &mut self.icons,
        };
        draw_workbench(ui, &mut wc, pal);
    }
}

impl Drop for LlamaLauncherApp {
    fn drop(&mut self) {
        self.server_manager.stop();
        self.rpc_manager.stop();
        self.downloader.request_cancel();
        self.updater.request_cancel();
        self.env_check.request_cancel();
        self.clone_handle.request_cancel();
        self.build_handle.request_cancel();
        model_panel::cancel_tool_task();
        self.save();
    }
}

// 同步只有 DWM 知道、egui 侧无法表达的窗口主题信息：
// 1. 原生标题栏设为透明（DWMWA_COLOR_NONE），让 Mica 延伸进去；刷实色会与半透明客户区割裂。
// 2. DWMWA_USE_IMMERSIVE_DARK_MODE 让原生边框跟随应用主题。它只作用于非客户区（标题栏/
//    边框），管不到 Mica 着色——Mica 只跟随 Windows 系统主题，应用侧改不动。
// 属性不受支持时静默忽略，回退系统默认。
#[cfg(target_os = "windows")]
fn sync_native_window_theme(dark: bool, frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };

    let hwnd: HWND = match frame.window_handle() {
        Ok(h) => match h.as_raw() {
            RawWindowHandle::Win32(w) => w.hwnd.get() as HWND,
            _ => return, // 非 Win32 平台（如 wgpu/其它后端）直接跳过
        },
        Err(_) => return,
    };

    // DWM 只读这 32 位的 0/1，BOOL 在 Win32 上就是 i32
    let colorref: u32 = DWMWA_COLOR_NONE;
    let darkref: i32 = i32::from(dark);

    unsafe {
        // 忽略返回值：失败时（旧系统/无 DWM）保持系统默认即可
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            &colorref as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &darkref as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        // 只记这一项：写失败时界面不会有任何变化，靠日志区分「属性没写进去」与「写进去了但
        // 视觉没差别」
        log::info!("[backdrop] immersive_dark_mode={} hr={:#x}", darkref, hr);
    }
}

#[cfg(not(target_os = "windows"))]
fn sync_native_window_theme(_dark: bool, _frame: &eframe::Frame) {}

// Windows 开机自启动注册表操作函数
#[cfg(target_os = "windows")]
pub(crate) fn enable_auto_start(silent: bool) {
    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            log::error!("获取当前 exe 路径失败: {}", e);
            return;
        }
    };

    let path_str = exe_path.to_string_lossy().to_string();
    let arg = if silent {
        format!("\"{}\" --minimized", path_str)
    } else {
        format!("\"{}\"", path_str)
    };

    match std::process::Command::new("reg")
        .arg("add")
        .arg(r#"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run"#)
        .arg("/v")
        .arg("llama.cpp launcher")
        .arg("/d")
        .arg(arg)
        .arg("/f")
        .output()
    {
        Ok(output) => {
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                log::error!("reg add 失败: {}", stderr.trim());
            } else {
                log::info!("开机自启注册表项已添加");
            }
        }
        Err(e) => {
            log::error!("执行 reg 命令出错: {}", e);
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn disable_auto_start() {
    match std::process::Command::new("reg")
        .arg("delete")
        .arg(r#"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run"#)
        .arg("/v")
        .arg("llama.cpp launcher")
        .arg("/f")
        .output()
    {
        Ok(output) => {
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                log::error!("reg delete 失败: {}", stderr.trim());
            } else {
                log::info!("开机自启注册表项已移除");
            }
        }
        Err(e) => {
            log::error!("执行 reg 命令出错: {}", e);
        }
    }
}

// 非 Windows 平台的实现
#[cfg(not(target_os = "windows"))]
pub(crate) fn enable_auto_start(silent: bool) {
    use std::fs;

    let autostart_dir = dirs::config_dir()
        .map(|d| d.join("autostart"))
        .expect("无法获取 XDG config 目录");
    fs::create_dir_all(&autostart_dir).ok();

    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            log::error!("获取当前 exe 路径失败: {}", e);
            return;
        }
    };

    let exec_arg = if silent {
        format!("{} --minimized", exe_path.display())
    } else {
        format!("{}", exe_path.display())
    };

    let desktop_content = format!(
        r#"[Desktop Entry]
Type=Application
Name=LLama Launcher
Exec={}
Hidden=false
NoDisplay=false
X-GNOME-Autostart-enabled=true
"#,
        exec_arg
    );

    let desktop_path = autostart_dir.join("llama-cpp-launcher.desktop");
    match fs::write(&desktop_path, &desktop_content) {
        Ok(_) => log::info!("XDG autostart 文件已创建: {}", desktop_path.display()),
        Err(e) => log::error!("创建 autostart 文件失败: {}", e),
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn disable_auto_start() {
    use std::fs;

    let autostart_file = dirs::config_dir().map(|d| d.join("autostart/llama-cpp-launcher.desktop"));

    if let Some(path) = autostart_file {
        match fs::remove_file(&path) {
            Ok(_) => log::info!("XDG autostart 文件已删除: {}", path.display()),
            Err(e) => log::error!("删除 autostart 文件失败: {}", e),
        }
    }
}

// 用 ShellExecuteW 打开 URL，无黑窗口 (Windows)
#[cfg(target_os = "windows")]
mod shell_execute {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32", kind = "dylib")]
    extern "system" {
        fn ShellExecuteW(
            hind_window: *mut c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    const SW_SHOW_NORMAL: i32 = 1;

    pub(crate) fn open_url(url: &str) {
        let op_utf16 = OsStr::new("open")
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>();

        let file_utf16 = OsStr::new(url)
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>();

        let _res = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op_utf16.as_ptr(),
                file_utf16.as_ptr(),
                std::ptr::null::<u16>(),
                std::ptr::null::<u16>(),
                SW_SHOW_NORMAL,
            )
        };
    }
}

// WebClient: 用系统默认浏览器打开 http://<host>:<port>
// 当 host 为 0.0.0.0 时，使用 127.0.0.1 代替
#[cfg(target_os = "windows")]
fn open_web_client_url(host: &str, port: u16) {
    let actual_host = if host == "0.0.0.0" { "127.0.0.1" } else { host };
    let url = format!("http://{}:{}", actual_host, port);
    shell_execute::open_url(&url);
}

// macOS 没有 xdg-open，用 open 交给 LaunchServices
#[cfg(target_os = "macos")]
fn open_web_client_url(host: &str, port: u16) {
    use std::process::Command;
    let actual_host = if host == "0.0.0.0" { "127.0.0.1" } else { host };
    let url = format!("http://{}:{}", actual_host, port);
    let _ = Command::new("open").arg(&url).spawn();
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn open_web_client_url(host: &str, port: u16) {
    use std::process::Command;
    let actual_host = if host == "0.0.0.0" { "127.0.0.1" } else { host };
    let url = format!("http://{}:{}", actual_host, port);
    let _ = Command::new("xdg-open").arg(&url).spawn();
}

// GitHub 仓库页面
#[cfg(target_os = "windows")]
pub(crate) fn open_repo_url() {
    shell_execute::open_url("https://github.com/yihuishou/llama.cpp-launcher");
}

#[cfg(target_os = "macos")]
pub(crate) fn open_repo_url() {
    use std::process::Command;
    let url = "https://github.com/yihuishou/llama.cpp-launcher";
    let _ = Command::new("open").arg(url).spawn();
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub(crate) fn open_repo_url() {
    use std::process::Command;
    let url = "https://github.com/yihuishou/llama.cpp-launcher";
    let _ = Command::new("xdg-open").arg(url).spawn();
}

/// 零子进程查询系统深/浅色主题偏好（Windows 直读 `AppsUseLightTheme`，其余平台回退 egui system_theme）
fn detect_system_dark(ctx: &egui::Context) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::{c_void, OsStr};
        use std::os::windows::ffi::OsStrExt;
        const HKEY_CURRENT_USER: isize = (0x8000_0001_u32 as i32) as isize;
        const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

        #[link(name = "advapi32", kind = "dylib")]
        extern "system" {
            fn RegGetValueW(
                hkey: isize,
                lp_sub_key: *const u16,
                lp_value: *const u16,
                dw_flags: u32,
                pdw_type: *mut u32,
                pv_data: *mut c_void,
                pcb_data: *mut u32,
            ) -> i32;
        }

        let subkey: Vec<u16> =
            OsStr::new("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
                .encode_wide()
                .chain(Some(0))
                .collect();
        let val_name: Vec<u16> = OsStr::new("AppsUseLightTheme")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut data: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                val_name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut data as *mut u32).cast::<c_void>(),
                &mut size,
            )
        };
        if rc == 0 {
            return data == 0;
        }
    }
    ctx.input(|i| i.raw.system_theme) == Some(egui::Theme::Dark)
}
