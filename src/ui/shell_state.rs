//! 3.0 UI 运行时状态与导航模型（非持久化；与持久化 `AppSettings` 严格解耦）

use crate::config::settings::{AppSettings, Preset, PresetCopyScope};
use crate::i18n::{self, Language};
use egui::{Color32, Pos2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScreenMode {
    Launch,
    Workbench,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransitionKind {
    None,
    /// 从右侧“启动 Server / 正在运行 Server”滑入启动页（+H -> 0）
    EnterLaunchFromBottom,
    /// 从启动页顶部“继续设置 ^”向下退回工作台（0 -> +H）
    ExitLaunchToSetupDown,
    /// 从启动页底部“查看日志 v”向上切入日志页（0 -> -H）
    ExitLaunchToLogsUp,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LaunchPhase {
    Idle,
    Starting,
    Running,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ModuleId {
    Presets,
    Service,
    Model,
    Logs,
    Build,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum NavPage {
    Presets,
    Server,
    RemoteRpc,
    Model,
    Params,
    Mcp,
    ServerLogs,
    RpcLogs,
    LaunchCommand,
    Build,
    BuildLogs,
    Settings,
}

impl NavPage {
    pub fn as_index(self) -> usize {
        match self {
            Self::Presets => 0,
            Self::Server => 1,
            Self::RemoteRpc => 2,
            Self::Model => 3,
            Self::Params => 4,
            Self::Mcp => 5,
            Self::ServerLogs => 6,
            Self::RpcLogs => 7,
            Self::LaunchCommand => 8,
            Self::Build => 9,
            Self::BuildLogs => 10,
            Self::Settings => 11,
        }
    }

    pub fn module(self) -> ModuleId {
        match self {
            Self::Presets => ModuleId::Presets,
            Self::Server | Self::RemoteRpc => ModuleId::Service,
            Self::Model | Self::Params | Self::Mcp => ModuleId::Model,
            Self::ServerLogs | Self::RpcLogs | Self::LaunchCommand => ModuleId::Logs,
            Self::Build | Self::BuildLogs => ModuleId::Build,
            Self::Settings => ModuleId::Settings,
        }
    }

    pub fn module_title(self, lang: &Language) -> &'static str {
        match (self.module(), lang) {
            (ModuleId::Presets, Language::Zh) => "预设管理",
            (ModuleId::Presets, Language::En) => "Presets",
            (ModuleId::Service, Language::Zh) => "服务配置",
            (ModuleId::Service, Language::En) => "Service",
            (ModuleId::Model, Language::Zh) => "模型配置",
            (ModuleId::Model, Language::En) => "Model Config",
            (ModuleId::Logs, Language::Zh) => "日志管理",
            (ModuleId::Logs, Language::En) => "Logs",
            (ModuleId::Build, Language::Zh) => "编译配置",
            (ModuleId::Build, Language::En) => "Build Config",
            (ModuleId::Settings, Language::Zh) => "设置",
            (ModuleId::Settings, Language::En) => "Settings",
        }
    }
}

pub const CTX_PRESET_LABELS_ZH: [&str; 6] = ["预设值", "10K", "125K", "256K", "512K", "1M"];
pub const CTX_PRESET_LABELS_EN: [&str; 6] = ["Preset", "10K", "125K", "256K", "512K", "1M"];
/// 与上面 6 个档位一一对应的 `context`（以 k=1024 为单位），`None` 表示跟随当前预设
pub const CTX_PRESET_KS: [Option<usize>; 6] = [None, Some(10), Some(125), Some(256), Some(512), Some(1024)];

/// 预设色标轮播调色板（12 色）
pub const PRESET_COLOR_SWATCHES: [&str; 12] = [
    "#34C759", "#FF8C1A", "#3B7BFF", "#E6324B",
    "#A855F7", "#06B6D4", "#EC4899", "#EAB308",
    "#10B981", "#6366F1", "#F97316", "#64748B",
];

pub fn default_preset_color(index: usize) -> Color32 {
    crate::theme::parse_hex(PRESET_COLOR_SWATCHES[index % PRESET_COLOR_SWATCHES.len()])
}

pub fn preset_display_color(preset: &Preset, index: usize) -> Color32 {
    if preset.color.trim().is_empty() {
        default_preset_color(index)
    } else {
        crate::theme::parse_hex(&preset.color)
    }
}

pub struct UiShellState {
    pub screen: ScreenMode,
    pub active_page: NavPage,
    pub transition_kind: TransitionKind,
    pub transition_started_at: f64,
    pub transition_progress: f32,
    pub transition_warmed: bool,

    /// 启动页与侧边栏选中的预设名称（若仍存在）
    pub active_preset_name: Option<String>,
    /// 启动页上下文档位 0..=5（0=预设值）
    pub launch_ctx_index: usize,
    /// Server 开始就绪的时间戳（用于 `00 : 09` 计时）
    pub running_since: Option<f64>,
    /// Server 开始启动的时间戳（超过 10 秒时在启动页展示「取消启动」）
    pub starting_since: Option<f64>,
    /// 异步错误防重复 Toast 标记
    pub notified_srv_err: bool,
    pub notified_rpc_err: bool,

    /// 侧边栏一级折叠状态：[服务配置, 模型配置, 日志管理, 编译配置]
    pub accordion: [bool; 4],

    /// 各页面滚动偏移量
    pub scroll_offsets: [f32; 12],
    pub pending_scroll_target: Option<f32>,
    pub pending_jump_anchor: Option<usize>,

    /// 顶部跑马灯当前锚点索引
    pub server_anchor_idx: usize,
    pub rpc_anchor_idx: usize,
    pub model_anchor_idx: usize,
    pub params_anchor_idx: usize,
    pub mcp_anchor_idx: usize,
    pub build_anchor_idx: usize,
    pub settings_anchor_idx: usize,

    /// 弹窗与交互覆盖层状态
    pub launch_preset_dropdown_open: bool,
    pub sidebar_preset_dropdown_open: bool,
    pub search_popup_open: bool,
    pub search_query: String,

    /// 在线更新 5 秒确认警告弹窗
    pub download_warning_open: bool,
    pub download_warning_opened_at: f64,
    pub download_warning_dont_ask: bool,

    /// RPC 互斥确认弹窗（开启服务器 rpc_mode 时本机 RPC 正在运行）
    pub rpc_conflict_modal_open: bool,

    /// 预设页分组（0 = 常用预设，1 = 引入/临时）
    pub presets_tab: usize,
    /// 新建预设弹窗
    pub new_preset_modal_open: bool,
    pub new_preset_input: String,
    /// 删除预设二次确认弹窗 `(index, name)`
    pub delete_preset_confirm: Option<(usize, String)>,
    /// 预设卡片内联重命名 `(index, draft)`
    pub editing_preset_name: Option<(usize, String)>,
    /// 预设卡片颜色选择弹出层 `(index, anchor_pos)`
    pub color_picker_preset: Option<(usize, Pos2)>,
    pub color_custom_hex: String,
    /// 分项复制剪贴板 `(作用域, 源预设快照)`
    pub preset_clipboard: Option<(PresetCopyScope, Preset)>,

    /// 启动页右下角主题/语言胶囊自动隐藏时间戳
    pub hud_wake_until: Option<f64>,
    /// 底部轻提示 `(消息, 过期时间)`
    pub toast: Option<(String, f64)>,

    /// 编译 logs / server logs 增量缓存版本号
    pub server_log_rev: u64,
    pub server_log_cache: Vec<crate::engine::server::LogEntry>,
    pub rpc_log_rev: u64,
    pub rpc_log_cache: Vec<crate::engine::server::LogEntry>,
}

impl Default for UiShellState {
    fn default() -> Self {
        Self {
            screen: ScreenMode::Workbench,
            active_page: NavPage::Presets,
            transition_kind: TransitionKind::None,
            transition_started_at: -10.0,
            transition_progress: 0.0,
            transition_warmed: false,
            active_preset_name: None,
            launch_ctx_index: 0,
            running_since: None,
            starting_since: None,
            notified_srv_err: false,
            notified_rpc_err: false,
            accordion: [true, true, true, true],
            scroll_offsets: [0.0; 12],
            pending_scroll_target: None,
            pending_jump_anchor: None,
            server_anchor_idx: 0,
            rpc_anchor_idx: 0,
            model_anchor_idx: 0,
            params_anchor_idx: 0,
            mcp_anchor_idx: 0,
            build_anchor_idx: 0,
            settings_anchor_idx: 0,
            launch_preset_dropdown_open: false,
            sidebar_preset_dropdown_open: false,
            search_popup_open: false,
            search_query: String::new(),
            download_warning_open: false,
            download_warning_opened_at: 0.0,
            download_warning_dont_ask: false,
            rpc_conflict_modal_open: false,
            presets_tab: 0,
            new_preset_modal_open: false,
            new_preset_input: String::new(),
            delete_preset_confirm: None,
            editing_preset_name: None,
            color_picker_preset: None,
            color_custom_hex: String::new(),
            preset_clipboard: None,
            hud_wake_until: None,
            toast: None,
            server_log_rev: u64::MAX,
            server_log_cache: Vec::new(),
            rpc_log_rev: u64::MAX,
            rpc_log_cache: Vec::new(),
        }
    }
}

impl UiShellState {
    pub fn push_toast(&mut self, msg: impl Into<String>, now: f64) {
        self.toast = Some((msg.into(), now + 3.0));
    }

    pub fn transition_to_launch(&mut self, now: f64) {
        self.screen = ScreenMode::Launch;
        self.transition_kind = TransitionKind::EnterLaunchFromBottom;
        self.transition_started_at = now;
        self.transition_progress = 0.0;
        self.transition_warmed = false;
        self.hud_wake_until = Some(now + 3.6);
        self.launch_preset_dropdown_open = false;
        self.sidebar_preset_dropdown_open = false;
        self.search_popup_open = false;
    }

    pub fn transition_to_workbench(&mut self, page: NavPage, to_logs_up: bool, now: f64) {
        self.active_page = page;
        self.screen = ScreenMode::Workbench;
        self.transition_kind = if to_logs_up {
            TransitionKind::ExitLaunchToLogsUp
        } else {
            TransitionKind::ExitLaunchToSetupDown
        };
        self.transition_started_at = now;
        self.transition_progress = 0.0;
        self.transition_warmed = false;
        self.launch_preset_dropdown_open = false;
        // 自动展开所属分组
        match page.module() {
            ModuleId::Service => self.accordion[0] = true,
            ModuleId::Model => self.accordion[1] = true,
            ModuleId::Logs => self.accordion[2] = true,
            ModuleId::Build => self.accordion[3] = true,
            ModuleId::Presets | ModuleId::Settings => {}
        }
    }

    pub fn set_page(&mut self, page: NavPage) {
        self.active_page = page;
        self.search_popup_open = false;
        self.sidebar_preset_dropdown_open = false;
        self.color_picker_preset = None;
        match page.module() {
            ModuleId::Service => self.accordion[0] = true,
            ModuleId::Model => self.accordion[1] = true,
            ModuleId::Logs => self.accordion[2] = true,
            ModuleId::Build => self.accordion[3] = true,
            ModuleId::Presets | ModuleId::Settings => {}
        }
    }

    pub fn effective_settings_for_launch(&self, settings: &AppSettings) -> AppSettings {
        let mut eff = settings.clone();
        if let Some(ctx_k) = CTX_PRESET_KS.get(self.launch_ctx_index).copied().flatten() {
            eff.context = ctx_k;
        }
        eff
    }

    /// 依据名称查找当前选中预设，若无选中则回落第 0 个（如果存在）
    pub fn active_preset_index(&self, settings: &AppSettings) -> Option<usize> {
        if let Some(ref name) = self.active_preset_name {
            if let Some(i) = settings.presets.iter().position(|p| &p.name == name) {
                return Some(i);
            }
        }
        if settings.presets.is_empty() {
            None
        } else {
            Some(0)
        }
    }

    pub fn select_preset(&mut self, settings: &mut AppSettings, idx: usize) {
        if idx < settings.presets.len() {
            let p = settings.presets[idx].clone();
            self.active_preset_name = Some(p.name.clone());
            p.apply_to(settings);
        }
    }
}

pub fn preset_model_short_label(preset: &Preset) -> String {
    let fname = preset
        .model_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if fname.is_empty() {
        preset.name.clone()
    } else {
        fname
    }
}

pub fn current_model_short_label(settings: &AppSettings, lang: &Language) -> String {
    if !settings.model_path.as_os_str().is_empty() {
        if let Some(f) = settings.model_path.file_name() {
            return f.to_string_lossy().to_string();
        }
    }
    i18n::t(i18n::Key::V3NoModelSelected, lang).to_string()
}

pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}
