//! Router 模式 HTTP 控制客户端
//!
//! llama.cpp 2025-12+ 的 `llama-server` 在 router 模式下（不带 `-m` 启动）
//! 通过 HTTP 端点动态加载/卸载模型。本模块封装这些端点，供 UI 层调用。
//!
//! 设计遵循项目 Handle 模式：`Arc<AtomicBool>` 取消 + `Arc<Mutex<Status>>` +
//! 后台 worker 线程，UI 每帧 `snapshot()` 取状态，绝不阻塞主线程。
//!
//! 注意：所有请求走 `net_proxy::build_local_agent()`（无系统代理），
//! 否则 Clash 等代理会把 localhost 请求错误转发。

use crate::net_proxy;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

/// 单个模型的运行态（对应 GET /models 返回项）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouterModelInfo {
    pub id: String,
    /// loaded / loading / unloaded（上游可能返回其他值，原样保留）
    pub status: String,
}

/// Router 客户端对外状态快照
#[derive(Clone, Debug, Default)]
pub struct RouterStatus {
    pub models: Vec<RouterModelInfo>,
    /// 是否有 load/unload 请求进行中
    pub busy: bool,
    /// 最近一次错误（英文原文，UI 层按需拼 i18n 前缀）
    pub last_error: Option<String>,
    /// 当前 server 是否支持 router 模式：None=未探测，Some(true/false)=探测结果
    pub supported: Option<bool>,
    /// 状态变更版本号，UI 可据此做增量刷新
    pub revision: u64,
}

/// load 请求携带的加载期参数（None 表示不覆盖，沿用 router 全局设置）
#[derive(Clone, Debug, Default)]
pub struct LoadParams {
    pub n_ctx: Option<i64>,
    pub n_gpu_layers: Option<i64>,
    pub n_parallel: Option<i64>,
}

enum Command {
    Probe {
        server_path: std::path::PathBuf,
    },
    Refresh {
        base_url: String,
    },
    Load {
        base_url: String,
        model: String,
        params: LoadParams,
    },
    Unload {
        base_url: String,
        model: String,
    },
}

/// Router 客户端句柄（Clone 后共享同一后台 worker）
#[derive(Clone)]
pub struct RouterHandle {
    tx: Sender<Command>,
    status: Arc<Mutex<RouterStatus>>,
    cancel: Arc<AtomicBool>,
    worker: Arc<Mutex<Option<JoinHandle<()>>>>,
}

impl Default for RouterHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl RouterHandle {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Command>();
        let status = Arc::new(Mutex::new(RouterStatus::default()));
        let cancel = Arc::new(AtomicBool::new(false));

        let status_worker = Arc::clone(&status);
        let cancel_worker = Arc::clone(&cancel);
        let worker = thread::spawn(move || {
            run_worker(rx, status_worker, cancel_worker);
        });

        Self {
            tx,
            status,
            cancel,
            worker: Arc::new(Mutex::new(Some(worker))),
        }
    }

    /// 当前状态快照（UI 每帧调用，O(n) 克隆模型列表，n 通常 <= 数十）
    pub fn snapshot(&self) -> RouterStatus {
        self.status.lock().unwrap().clone()
    }

    /// 仅当版本号变化时返回新快照（避免稳态帧重复克隆）
    pub fn snapshot_if_changed(&self, last_rev: &mut u64) -> Option<RouterStatus> {
        let s = self.status.lock().unwrap();
        if s.revision == *last_rev {
            None
        } else {
            *last_rev = s.revision;
            Some(s.clone())
        }
    }

    /// 探测当前 server 是否支持 router 模式（异步，跑 `llama-server --help`）
    pub fn probe_support(&self, server_path: std::path::PathBuf) {
        let _ = self.tx.send(Command::Probe { server_path });
    }

    /// 触发刷新模型列表：GET /models
    pub fn refresh(&self, base_url: String) {
        let _ = self.tx.send(Command::Refresh { base_url });
    }

    /// 加载模型（可覆盖加载期参数）：POST /models/load
    pub fn load(&self, base_url: String, model: String, params: LoadParams) {
        let _ = self.tx.send(Command::Load {
            base_url,
            model,
            params,
        });
    }

    /// 卸载模型释放显存：POST /models/unload
    pub fn unload(&self, base_url: String, model: String) {
        let _ = self.tx.send(Command::Unload { base_url, model });
    }
}

impl Drop for RouterHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

fn run_worker(rx: Receiver<Command>, status: Arc<Mutex<RouterStatus>>, cancel: Arc<AtomicBool>) {
    let agent = net_proxy::build_local_agent();
    while !cancel.load(Ordering::Relaxed) {
        // 200ms 轮询，保证 cancel 能及时响应
        let cmd = match rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(c) => c,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        match cmd {
            Command::Probe { server_path } => {
                let supported = probe_router_support(&server_path);
                let mut s = status.lock().unwrap();
                s.supported = Some(supported);
                s.revision = s.revision.wrapping_add(1);
            }
            Command::Refresh { base_url } => match fetch_models(&agent, &base_url) {
                Ok(models) => {
                    let mut s = status.lock().unwrap();
                    s.models = models;
                    s.last_error = None;
                    s.revision = s.revision.wrapping_add(1);
                }
                Err(e) => {
                    let mut s = status.lock().unwrap();
                    s.last_error = Some(e);
                    s.revision = s.revision.wrapping_add(1);
                }
            },
            Command::Load {
                base_url,
                model,
                params,
            } => {
                {
                    let mut s = status.lock().unwrap();
                    s.busy = true;
                    s.revision = s.revision.wrapping_add(1);
                }
                match post_model(&agent, &base_url, "load", &model, &params) {
                    Ok(()) => {
                        let mut s = status.lock().unwrap();
                        s.busy = false;
                        s.last_error = None;
                        s.revision = s.revision.wrapping_add(1);
                    }
                    Err(e) => {
                        let mut s = status.lock().unwrap();
                        s.busy = false;
                        s.last_error = Some(e);
                        s.revision = s.revision.wrapping_add(1);
                    }
                }
                // load 后立即刷新，拿到最新 loaded 状态
                if let Ok(models) = fetch_models(&agent, &base_url) {
                    let mut s = status.lock().unwrap();
                    s.models = models;
                    s.revision = s.revision.wrapping_add(1);
                }
            }
            Command::Unload { base_url, model } => {
                {
                    let mut s = status.lock().unwrap();
                    s.busy = true;
                    s.revision = s.revision.wrapping_add(1);
                }
                match post_model(&agent, &base_url, "unload", &model, &LoadParams::default()) {
                    Ok(()) => {
                        let mut s = status.lock().unwrap();
                        s.busy = false;
                        s.last_error = None;
                        s.revision = s.revision.wrapping_add(1);
                    }
                    Err(e) => {
                        let mut s = status.lock().unwrap();
                        s.busy = false;
                        s.last_error = Some(e);
                        s.revision = s.revision.wrapping_add(1);
                    }
                }
                if let Ok(models) = fetch_models(&agent, &base_url) {
                    let mut s = status.lock().unwrap();
                    s.models = models;
                    s.revision = s.revision.wrapping_add(1);
                }
            }
        }
    }
}

/// 探测 server 是否支持 router 模式：跑 `--help` 看是否含 `--models-dir`。
/// 只探测一次由调用方控制（避免每次启动都 fork 进程）。
fn probe_router_support(server_path: &std::path::Path) -> bool {
    if server_path.as_os_str().is_empty() || !server_path.exists() {
        return false;
    }
    let mut cmd = std::process::Command::new(server_path);
    cmd.arg("--help")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let Ok(output) = cmd.output() else {
        return false;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let text_err = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{}{}", text, text_err);
    combined.contains("--models-dir") || combined.contains("--models-max")
}

/// GET /models → Vec<RouterModelInfo>
/// 上游格式可能为 `{"models":[...]}` 或直接数组，做兼容解析
fn fetch_models(agent: &ureq::Agent, base_url: &str) -> Result<Vec<RouterModelInfo>, String> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let mut resp = agent
        .get(&url)
        .call()
        .map_err(|e| format!("GET {} failed: {}", url, e))?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("read /models body failed: {}", e))?;
    let value: Value =
        serde_json::from_str(&body).map_err(|e| format!("parse /models JSON failed: {}", e))?;

    let arr: &Vec<Value> = if let Some(a) = value.get("models").and_then(|v| v.as_array()) {
        a
    } else if let Some(a) = value.as_array() {
        a
    } else {
        return Err(format!(
            "unexpected /models shape: {}",
            body.chars().take(120).collect::<String>()
        ));
    };

    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let id = item
            .get("id")
            .or_else(|| item.get("model"))
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            continue;
        }
        let status = item
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        out.push(RouterModelInfo { id, status });
    }
    Ok(out)
}

/// POST /models/{load|unload}，load 时附带加载期参数
fn post_model(
    agent: &ureq::Agent,
    base_url: &str,
    action: &str,
    model: &str,
    params: &LoadParams,
) -> Result<(), String> {
    let url = format!("{}/models/{}", base_url.trim_end_matches('/'), action);
    let mut body = serde_json::json!({ "model": model });
    if action == "load" {
        if let Some(v) = params.n_ctx {
            body["n_ctx"] = serde_json::json!(v);
        }
        if let Some(v) = params.n_gpu_layers {
            body["n_gpu_layers"] = serde_json::json!(v);
        }
        if let Some(v) = params.n_parallel {
            body["n_parallel"] = serde_json::json!(v);
        }
    }
    agent
        .post(&url)
        .content_type("application/json")
        .send(body.to_string())
        .map_err(|e| format!("POST {} failed: {}", url, e))?;
    Ok(())
}

/// 由 settings 里的 host/port 拼出 router 的 base url
pub fn base_url_from_settings(host: &str, port: u16) -> String {
    let host = if host.is_empty() || host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        host
    };
    format!("http://{}:{}", host, port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_normalizes_wildcard_host() {
        assert_eq!(
            base_url_from_settings("0.0.0.0", 8080),
            "http://127.0.0.1:8080"
        );
        assert_eq!(base_url_from_settings("", 9931), "http://127.0.0.1:9931");
        assert_eq!(
            base_url_from_settings("192.168.1.5", 1234),
            "http://192.168.1.5:1234"
        );
    }
}
