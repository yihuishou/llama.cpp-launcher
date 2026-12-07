#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#![allow(deprecated)]

pub mod app;
pub mod build;
pub mod config;
pub mod downloader;
pub mod engine;
pub mod env_check;
pub mod geo;
pub mod gguf_tools;
pub mod i18n;
pub mod icons;
pub mod kv_cache;
pub mod motion;
pub mod net_proxy;
pub mod shortcut;
mod spacing_debugger;
pub mod telemetry;
pub mod theme;
pub mod ui;
pub mod updater;

use app::LlamaLauncherApp;
use chrono::Local;
use log::{LevelFilter, Log, Metadata, Record};
use std::env;
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// 文件日志写入开关（全局标志，由设置面板复选框控制）
static LOG_TO_FILE_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_log_to_file(enabled: bool) {
    LOG_TO_FILE_ENABLED.store(enabled, Ordering::Relaxed);
}

struct FileLogger {
    writer: Mutex<BufWriter<std::fs::File>>,
}

impl Log for FileLogger {
    fn enabled(&self, _metadata: &Metadata) -> bool {
        true
    }
    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) && LOG_TO_FILE_ENABLED.load(Ordering::Relaxed) {
            let mut w = self.writer.lock().unwrap();
            writeln!(
                w,
                "[{}] {}",
                Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.args()
            )
            .ok();
            w.flush().ok();
        }
    }
    fn flush(&self) {
        self.writer.lock().unwrap().flush().ok();
    }
}

fn init_logger() {
    let exe_path = env::current_exe().unwrap_or_default();
    let exe_dir = exe_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let config_path = exe_dir.join("llama_cpp_launcher_settings.json");
    let log_enabled = if config_path.exists() {
        match std::fs::read_to_string(&config_path) {
            Ok(content) => serde_json::from_str::<crate::config::settings::AppSettings>(&content)
                .map(|s| s.log_to_file)
                .unwrap_or(false),
            Err(_) => false,
        }
    } else {
        false
    };

    if log_enabled {
        let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
        let log_path = exe_dir.join(format!("llama_launcher_{}.log", timestamp));

        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .expect("Failed to create log file");

        let logger = FileLogger {
            writer: Mutex::new(BufWriter::new(file)),
        };

        if log::set_boxed_logger(Box::new(logger)).is_ok() {
            log::set_max_level(LevelFilter::Info);
        }

        LOG_TO_FILE_ENABLED.store(true, Ordering::Relaxed);
    } else {
        struct NoOpLogger;
        impl Log for NoOpLogger {
            fn enabled(&self, _metadata: &Metadata) -> bool {
                false
            }
            fn log(&self, _record: &Record) {}
            fn flush(&self) {}
        }
        let _ = log::set_boxed_logger(Box::new(NoOpLogger));
        log::set_max_level(LevelFilter::Info);

        LOG_TO_FILE_ENABLED.store(false, Ordering::Relaxed);
    }
}

fn load_window_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../llama-cpp-launcher.png"))
        .ok()?
        .to_rgba8();
    Some(egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

fn main() -> eframe::Result {
    init_logger();

    // 自更新等待者进程（--updater-switch <pid> <path>）
    if std::env::args().nth(1).as_deref() == Some("--updater-switch") {
        let args: Vec<_> = std::env::args_os().collect();
        let pid = args
            .get(2)
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<u32>().ok());
        let launch_path = args.get(3).map(std::path::PathBuf::from);
        match (pid, launch_path) {
            (Some(pid), Some(path)) => {
                crate::updater::run_updater_waiter(pid, path);
                std::process::exit(0);
            }
            _ => {
                log::warn!("[updater] invalid waiter arguments, exiting");
                std::process::exit(1);
            }
        }
    }

    crate::updater::cleanup_leftovers_on_startup();

    let start_minimized = env::args().any(|arg| arg == "--minimized");

    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id("com.yihuishou.llama_cpp_launcher")
        .with_title(concat!("llama.cpp Launcher v", env!("CARGO_PKG_VERSION")))
        .with_inner_size([theme::DESIGN_W, theme::DESIGN_H])
        .with_min_inner_size([1120.0, 720.0])
        .with_decorations(false)
        .with_transparent(true);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "llama.cpp launcher",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            Ok(Box::new(LlamaLauncherApp::new(cc, start_minimized)))
        }),
    )
}
