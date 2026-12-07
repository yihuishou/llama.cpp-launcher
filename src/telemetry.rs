//! 轻量级系统硬件监控模块（CPU / RAM / GPU / VRAM）
//!
//! 设计原则（低内存 / 低开销）：
//! - 后台单线程按 1.5s 周期采样，通过 `Arc<Mutex<TelemetrySnapshot>>` 发布快照（`Copy` 结构体，UI 每帧读取零堆分配）。
//! - UI 仅在右侧状态栏可见时激活采样；窗口最小化或退出时停止/不空转。
//! - Windows 使用 Win32 API（`GetSystemTimes` + `GlobalMemoryStatusEx`）零进程开销采集 CPU/RAM；
//!   GPU/VRAM 优先探测本机 `nvidia-smi`（`CREATE_NO_WINDOW`，2.0s 采样），不可用时优雅回退为 `None`。
//! - Linux 读取 `/proc/stat`、`/proc/meminfo` 与 `/sys/class/drm/card*/device/`。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TelemetrySnapshot {
    pub cpu_percent: f32,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub gpu_percent: Option<f32>,
    pub vram_percent: Option<f32>,
    pub vram_used_mib: Option<u64>,
    pub vram_total_mib: Option<u64>,
}

pub struct TelemetryHandle {
    snapshot: Arc<Mutex<TelemetrySnapshot>>,
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Default for TelemetryHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryHandle {
    pub fn new() -> Self {
        let snapshot = Arc::new(Mutex::new(TelemetrySnapshot::default()));
        let active = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));

        let snap_tx = Arc::clone(&snapshot);
        let active_flag = Arc::clone(&active);
        let stop_flag = Arc::clone(&stop);

        let thread = thread::Builder::new()
            .name("telemetry-poller".to_string())
            .spawn(move || {
                let mut collector = PlatformCollector::new();
                while !stop_flag.load(Ordering::Relaxed) {
                    if active_flag.load(Ordering::Relaxed) {
                        let sample = collector.sample();
                        if let Ok(mut guard) = snap_tx.lock() {
                            *guard = sample;
                        }
                    }
                    // 分段睡眠，保证关闭程序时能在 <= 150ms 内唤醒退出
                    for _ in 0..10 {
                        if stop_flag.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(150));
                    }
                }
            })
            .ok();

        Self {
            snapshot,
            active,
            stop,
            thread,
        }
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        self.snapshot
            .try_lock()
            .map(|g| *g)
            .unwrap_or_default()
    }
}

impl Drop for TelemetryHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

/// 解析 `nvidia-smi --query-gpu=utilization.gpu,memory.used,memory.total --format=csv,noheader,nounits` 输出；
/// 多卡时取最高 GPU 核心占用、并累加已用/总显存计算整体显存百分比。
pub(crate) fn parse_nvidia_smi_csv(stdout: &str) -> Option<(f32, f32, u64, u64)> {
    let mut max_gpu: Option<f32> = None;
    let mut sum_used: u64 = 0;
    let mut sum_total: u64 = 0;
    let mut found = false;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split(',').map(|s| s.trim());
        let gpu_u = parts.next().and_then(|v| v.parse::<f32>().ok());
        let mem_used = parts.next().and_then(|v| v.parse::<f64>().ok()).map(|v| v.max(0.0) as u64);
        let mem_total = parts.next().and_then(|v| v.parse::<f64>().ok()).map(|v| v.max(0.0) as u64);
        if let (Some(g), Some(u), Some(t)) = (gpu_u, mem_used, mem_total) {
            max_gpu = Some(max_gpu.map_or(g, |prev| prev.max(g)));
            sum_used = sum_used.saturating_add(u);
            sum_total = sum_total.saturating_add(t);
            found = true;
        }
    }

    if !found || sum_total == 0 {
        return None;
    }
    let gpu_pct = max_gpu.unwrap_or(0.0).clamp(0.0, 100.0);
    let vram_pct = ((sum_used as f64 / sum_total as f64) * 100.0).clamp(0.0, 100.0) as f32;
    Some((gpu_pct, vram_pct, sum_used, sum_total))
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_proc_stat_totals(content: &str) -> Option<(u64, u64)> {
    let first = content.lines().find(|l| l.starts_with("cpu "))?;
    let nums: Vec<u64> = first
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
    let total: u64 = nums.iter().copied().sum();
    Some((idle, total))
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_proc_meminfo(content: &str) -> Option<(f32, f32, f32)> {
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<u64>().ok());
        }
    }
    let t = total_kb?;
    let a = avail_kb?;
    if t == 0 {
        return None;
    }
    let used = t.saturating_sub(a);
    let pct = ((used as f64 / t as f64) * 100.0).clamp(0.0, 100.0) as f32;
    let used_gb = used as f32 / (1024.0 * 1024.0);
    let total_gb = t as f32 / (1024.0 * 1024.0);
    Some((pct, used_gb, total_gb))
}

// ──────────────────── 平台实现 ────────────────────

#[cfg(target_os = "windows")]
struct PlatformCollector {
    prev_cpu: Option<(u64, u64, u64)>,
    nvidia_smi_path: Option<std::path::PathBuf>,
}

#[cfg(target_os = "windows")]
impl PlatformCollector {
    fn new() -> Self {
        Self {
            prev_cpu: read_win_cpu_times(),
            nvidia_smi_path: find_nvidia_smi(),
        }
    }

    fn sample(&mut self) -> TelemetrySnapshot {
        let mut snap = TelemetrySnapshot::default();

        if let Some((idle, kernel, user)) = read_win_cpu_times() {
            if let Some((p_idle, p_kernel, p_user)) = self.prev_cpu {
                let d_idle = idle.saturating_sub(p_idle);
                let d_total = kernel.saturating_sub(p_kernel) + user.saturating_sub(p_user);
                if d_total > 0 {
                    let busy = d_total.saturating_sub(d_idle);
                    snap.cpu_percent = ((busy as f64 / d_total as f64) * 100.0)
                        .clamp(0.0, 100.0) as f32;
                }
            }
            self.prev_cpu = Some((idle, kernel, user));
        }

        if let Some((ram_pct, used_gb, total_gb)) = read_win_memory() {
            snap.ram_percent = ram_pct;
            snap.ram_used_gb = used_gb;
            snap.ram_total_gb = total_gb;
        }

        if let Some(ref smi) = self.nvidia_smi_path {
            use std::os::windows::process::CommandExt;
            if let Ok(out) = std::process::Command::new(smi)
                .args([
                    "--query-gpu=utilization.gpu,memory.used,memory.total",
                    "--format=csv,noheader,nounits",
                ])
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    if let Some((gpu, vram_pct, used_mib, total_mib)) = parse_nvidia_smi_csv(&s) {
                        snap.gpu_percent = Some(gpu);
                        snap.vram_percent = Some(vram_pct);
                        snap.vram_used_mib = Some(used_mib);
                        snap.vram_total_mib = Some(total_mib);
                    }
                }
            }
        }

        snap
    }
}

#[cfg(target_os = "windows")]
fn find_nvidia_smi() -> Option<std::path::PathBuf> {
    let candidates = [
        std::path::PathBuf::from("nvidia-smi.exe"),
        std::path::PathBuf::from(r"C:\Windows\System32\nvidia-smi.exe"),
        std::path::PathBuf::from(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe"),
    ];
    for c in candidates {
        if c.is_absolute() {
            if c.exists() {
                return Some(c);
            }
        } else {
            use std::os::windows::process::CommandExt;
            if let Ok(status) = std::process::Command::new(&c)
                .arg("--version")
                .creation_flags(0x0800_0000)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
            {
                if status.success() {
                    return Some(c);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn read_win_cpu_times() -> Option<(u64, u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    #[inline]
    fn ft_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    let mut idle = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut kernel = idle;
    let mut user = idle;
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    Some((ft_u64(idle), ft_u64(kernel), ft_u64(user)))
}

#[cfg(target_os = "windows")]
fn read_win_memory() -> Option<(f32, f32, f32)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 || status.ullTotalPhys == 0 {
        return None;
    }
    let total = status.ullTotalPhys as f64;
    let avail = status.ullAvailPhys as f64;
    let used = (total - avail).max(0.0);
    let gb = 1024.0 * 1024.0 * 1024.0;
    let pct = ((used / total) * 100.0).clamp(0.0, 100.0) as f32;
    Some((pct, (used / gb) as f32, (total / gb) as f32))
}

#[cfg(target_os = "linux")]
struct PlatformCollector {
    prev_cpu: Option<(u64, u64)>,
}

#[cfg(target_os = "linux")]
impl PlatformCollector {
    fn new() -> Self {
        let prev_cpu = std::fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|s| parse_proc_stat_totals(&s));
        Self { prev_cpu }
    }

    fn sample(&mut self) -> TelemetrySnapshot {
        let mut snap = TelemetrySnapshot::default();
        if let Ok(stat) = std::fs::read_to_string("/proc/stat") {
            if let Some((idle, total)) = parse_proc_stat_totals(&stat) {
                if let Some((p_idle, p_total)) = self.prev_cpu {
                    let d_total = total.saturating_sub(p_total);
                    let d_idle = idle.saturating_sub(p_idle);
                    if d_total > 0 {
                        snap.cpu_percent = ((d_total.saturating_sub(d_idle) as f64 / d_total as f64)
                            * 100.0)
                            .clamp(0.0, 100.0) as f32;
                    }
                }
                self.prev_cpu = Some((idle, total));
            }
        }
        if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
            if let Some((pct, used_gb, total_gb)) = parse_proc_meminfo(&mem) {
                snap.ram_percent = pct;
                snap.ram_used_gb = used_gb;
                snap.ram_total_gb = total_gb;
            }
        }
        if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
            for e in entries.flatten() {
                let dev = e.path().join("device");
                let busy = std::fs::read_to_string(dev.join("gpu_busy_percent"))
                    .ok()
                    .and_then(|s| s.trim().parse::<f32>().ok());
                let used = std::fs::read_to_string(dev.join("mem_info_vram_used"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u64>().ok());
                let total = std::fs::read_to_string(dev.join("mem_info_vram_total"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u64>().ok());
                if busy.is_some() || (used.is_some() && total.is_some()) {
                    snap.gpu_percent = busy.map(|v| v.clamp(0.0, 100.0));
                    if let (Some(u), Some(t)) = (used, total) {
                        if t > 0 {
                            snap.vram_used_mib = Some(u / (1024 * 1024));
                            snap.vram_total_mib = Some(t / (1024 * 1024));
                            snap.vram_percent =
                                Some(((u as f64 / t as f64) * 100.0).clamp(0.0, 100.0) as f32);
                        }
                    }
                    break;
                }
            }
        }
        snap
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
struct PlatformCollector;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
impl PlatformCollector {
    fn new() -> Self {
        Self
    }
    fn sample(&mut self) -> TelemetrySnapshot {
        TelemetrySnapshot::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_nvidia_smi_handles_single_and_multi_gpu() {
        let single = "42, 6144, 24576\n";
        let (gpu, vram, used, total) = parse_nvidia_smi_csv(single).unwrap();
        assert!((gpu - 42.0).abs() < 1e-4);
        assert!((vram - 25.0).abs() < 1e-3);
        assert_eq!(used, 6144);
        assert_eq!(total, 24576);

        let multi = "15, 2000, 10000\n95, 6000, 10000\n";
        let (gpu, vram, used, total) = parse_nvidia_smi_csv(multi).unwrap();
        assert!((gpu - 95.0).abs() < 1e-4);
        assert!((vram - 40.0).abs() < 1e-3);
        assert_eq!(used, 8000);
        assert_eq!(total, 20000);

        assert!(parse_nvidia_smi_csv("").is_none());
        assert!(parse_nvidia_smi_csv("[N/A], [N/A], [N/A]").is_none());
    }

    #[test]
    fn parse_proc_stat_and_meminfo() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 50 0 25 400 25 0 0 0 0 0\n";
        let (idle, total) = parse_proc_stat_totals(stat).unwrap();
        assert_eq!(idle, 850);
        assert_eq!(total, 1000);

        let mem = "MemTotal:       33554432 kB\nMemFree:         4194304 kB\nMemAvailable:   16777216 kB\n";
        let (pct, used_gb, total_gb) = parse_proc_meminfo(mem).unwrap();
        assert!((pct - 50.0).abs() < 1e-3);
        assert!((used_gb - 16.0).abs() < 1e-3);
        assert!((total_gb - 32.0).abs() < 1e-3);
    }
}
