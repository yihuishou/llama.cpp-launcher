use crate::config::settings::AppSettings;
use crate::engine::server::{LogEntry, LogLevel, ServerManager};
use crate::engine::ErrorInfo;
use crate::i18n;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

/// RPC 服务器运行状态
#[derive(Debug, Clone, PartialEq)]
pub enum RpcState {
    Idle,
    Starting,
    Running,
    Stopping,
    Error(ErrorInfo),
}

/// RPC 连接状态
#[derive(Debug, Clone, PartialEq, Default)]
pub enum RpcConnection {
    #[default]
    Disconnected,
    Connected,
}

/// RPC 服务器内部状态
struct RpcInner {
    child: Option<Child>,
    logs: VecDeque<LogEntry>,
    log_revision: u64,
}

pub struct RpcManager {
    state: RpcState,
    connection: RpcConnection,
    inner: Arc<Mutex<RpcInner>>,
    launch_command: Option<String>,
    _threads: Vec<thread::JoinHandle<()>>,
}

impl Default for RpcManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RpcManager {
    pub fn new() -> Self {
        Self {
            state: RpcState::Idle,
            connection: RpcConnection::Disconnected,
            inner: Arc::new(Mutex::new(RpcInner {
                child: None,
                logs: VecDeque::new(),
                log_revision: 0,
            })),
            launch_command: None,
            _threads: Vec::new(),
        }
    }

    pub fn state(&self) -> RpcState {
        self.state.clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.state, RpcState::Running)
    }

    /// 获取 RPC 启动命令
    pub fn launch_command(&self) -> Option<String> {
        self.launch_command.clone()
    }

    /// RPC 日志缓冲对外接口（与 ServerManager::logs 一致：内部 VecDeque，对外返回 clone 的 Vec）
    pub fn logs(&self) -> Vec<LogEntry> {
        let inner = self.inner.lock().unwrap();
        inner.logs.iter().cloned().collect()
    }

    /// 仅当日志版本号变化时克隆返回全部日志（避免静态帧重复克隆日志）
    pub fn logs_if_changed(&self, last_rev: &mut u64) -> Option<Vec<LogEntry>> {
        let inner = self.inner.lock().unwrap();
        if inner.log_revision == *last_rev {
            return None;
        }
        *last_rev = inner.log_revision;
        Some(inner.logs.iter().cloned().collect())
    }

    /// 清空 RPC 日志（与 ServerManager::clear_logs 语义一致，不含 progress——RPC 无此状态）
    pub fn clear_logs(&mut self) {
        let mut inner = self.inner.lock().unwrap();
        inner.logs.clear();
        inner.log_revision = inner.log_revision.wrapping_add(1);
    }

    fn spawn_stream_reader<R: std::io::Read + Send + 'static>(
        inner_arc: Arc<Mutex<RpcInner>>,
        stream: Option<R>,
    ) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            let Some(stream) = stream else {
                return;
            };
            let reader = BufReader::new(stream);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        let level = ServerManager::detect_log_level(&l).unwrap_or_else(|| {
                            if l.contains("WARN") || l.contains("warn") {
                                LogLevel::Warn
                            } else if l.contains("ERROR") || l.contains("error") {
                                LogLevel::Error
                            } else {
                                LogLevel::Info
                            }
                        });
                        let mut inner = inner_arc.lock().unwrap();
                        if inner.logs.len() >= crate::engine::server::MAX_LOG_LINES {
                            inner.logs.pop_front();
                        }
                        inner.logs.push_back(LogEntry { text: l, level });
                        inner.log_revision = inner.log_revision.wrapping_add(1);
                    }
                    Err(_) => break,
                }
            }
        })
    }

    pub fn status_text(&self, lang: &i18n::Language) -> String {
        match &self.state {
            RpcState::Idle => i18n::t(i18n::Key::StatusIdle, lang).to_string(),
            RpcState::Starting => i18n::t(i18n::Key::StatusStarting, lang).to_string(),
            RpcState::Running => i18n::t(i18n::Key::StatusRunning, lang).to_string(),
            RpcState::Stopping => i18n::t(i18n::Key::StatusStopping, lang).to_string(),
            RpcState::Error(err) => {
                format!(
                    "{}: {}",
                    i18n::t(i18n::Key::StatusError, lang),
                    err.text(lang)
                )
            }
        }
    }

    /// 检查 ggml-rpc-server.exe 文件是否存在
    pub fn check_rpc_server(&self, path: &std::path::Path) -> bool {
        if path.as_os_str().is_empty() {
            return false;
        }
        std::path::Path::new(path).exists()
    }

    /// 对 ggml-rpc-server 文件授权读写权限（Linux 专用）
    #[cfg(target_os = "linux")]
    pub fn authorize_rpc_server(&self, path: &std::path::Path) -> Result<(), String> {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        if path.as_os_str().is_empty() {
            return Err("ggml-rpc-server 路径为空".to_string());
        }

        if !path.exists() {
            return Err("ggml-rpc-server 文件不存在".to_string());
        }

        // 设置读写执行权限 (rwxr-xr-x = 0o755)
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(path, perms)
            .map_err(|e| format!("设置 ggml-rpc-server 权限失败：{}", e))?;

        Ok(())
    }

    /// 启动 ggml-rpc-server
    pub fn start(&mut self, settings: &AppSettings) {
        if self.is_running() {
            return;
        }

        let rpc_path = settings.rpc_server_path.clone();

        if rpc_path.as_os_str().is_empty() {
            self.state = RpcState::Error(ErrorInfo::Key(i18n::Key::ErrRpcPathMissing));
            return;
        }

        if !self.check_rpc_server(&rpc_path) {
            self.state = RpcState::Error(ErrorInfo::Key(i18n::Key::ErrRpcFileNotFound));
            return;
        }

        if settings.port == settings.rpc_port {
            self.state = RpcState::Error(ErrorInfo::Key(i18n::Key::ErrPortConflict));
            return;
        }

        self.state = RpcState::Starting;
        self._threads.clear();

        // 每次启动前清空旧日志（与 ServerManager::start 行为一致，避免重启后新旧混杂）
        self.inner.lock().unwrap().logs.clear();

        let mut cmd = Command::new(&rpc_path);
        cmd.arg("--host")
            .arg(&settings.rpc_host)
            .arg("--port")
            .arg(settings.rpc_port.to_string())
            .arg("--threads")
            .arg(settings.rpc_threads.to_string());

        if !settings.rpc_device.is_empty() {
            cmd.arg("--device").arg(&settings.rpc_device);
        }

        if settings.rpc_cache {
            cmd.arg("--cache");
        }

        cmd.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        // Windows: 隐藏子进程的命令行窗口
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        // 捕获启动命令（在 spawn 消费 cmd 之前）
        let rpc_path_cloned = rpc_path.clone();
        let cmd_line = {
            let args: Vec<String> = cmd
                .get_args()
                .map(|a| a.to_string_lossy().to_string())
                .collect();
            format!("{} {}", rpc_path_cloned.display(), args.join(" "))
        };

        match cmd.spawn() {
            Ok(mut child) => {
                let stdout = child.stdout.take();
                let stderr = child.stderr.take();
                {
                    let mut inner = self.inner.lock().unwrap();
                    inner.child = Some(child);
                }
                self.launch_command = Some(cmd_line);
                self.connection = RpcConnection::Connected;

                self._threads
                    .push(Self::spawn_stream_reader(Arc::clone(&self.inner), stdout));
                self._threads
                    .push(Self::spawn_stream_reader(Arc::clone(&self.inner), stderr));
            }
            Err(e) => {
                self.state = RpcState::Error(ErrorInfo::WithDetail(
                    i18n::Key::ErrStartFailed,
                    e.to_string(),
                ));
                self.connection = RpcConnection::Disconnected;
                self.launch_command = None;
            }
        }
    }

    /// 停止 ggml-rpc-server
    pub fn stop(&mut self) {
        if let Some(mut child) = self.inner.lock().unwrap().child.take() {
            self.state = RpcState::Stopping;
            let _ = child.kill();
            let _ = child.wait();
            self.state = RpcState::Idle;
            self.connection = RpcConnection::Disconnected;
            self.launch_command = None;
        }
        self._threads.clear();
    }

    /// 检查 ggml-rpc-server 进程状态
    pub fn poll(&mut self) {
        let mut inner = self.inner.lock().unwrap();
        let mut exited = false;
        if let Some(ref mut child) = inner.child {
            if let Ok(Some(status)) = child.try_wait() {
                if status.success() {
                    self.state = RpcState::Idle;
                } else {
                    self.state = RpcState::Error(ErrorInfo::WithDetail(
                        i18n::Key::StatusRpcCrashed,
                        format!("{:?}", status.code()),
                    ));
                }
                inner.child = None;
                self.connection = RpcConnection::Disconnected;
                exited = true;
            }
        }
        drop(inner);
        if exited {
            self.launch_command = None;
        }

        if matches!(self.state, RpcState::Starting) {
            self.state = RpcState::Running;
        }
    }
}

impl Drop for RpcManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_start_rejects_empty_and_port_conflict() {
        let mut rpc = RpcManager::new();
        let mut s = AppSettings::default();
        s.rpc_server_path = std::path::PathBuf::new();
        rpc.start(&s);
        assert!(matches!(rpc.state(), RpcState::Error(_)));

        let tmp = tempfile::NamedTempFile::new().unwrap();
        s.rpc_server_path = tmp.path().to_path_buf();
        s.port = 8080;
        s.rpc_port = 8080;
        rpc.start(&s);
        assert!(matches!(
            rpc.state(),
            RpcState::Error(ErrorInfo::Key(i18n::Key::ErrPortConflict))
        ));
    }
}
