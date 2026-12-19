//! 轻量级系统硬件监控模块（CPU / RAM / GPU / VRAM）
//!
//! 设计原则（低内存 / 低开销）：
//! - 后台单线程按 1.5s 周期采样，通过 `Arc<Mutex<TelemetrySnapshot>>` 发布快照（`Copy` 结构体，UI 每帧读取零堆分配）。
//! - UI 仅在右侧状态栏可见时激活采样；窗口最小化或退出时停止/不空转。
//! - Windows 使用 Win32 API（`GetSystemTimes` + `GlobalMemoryStatusEx`）零进程开销采集 CPU/RAM；
//!   GPU/VRAM 同时接入两条数据源并在快照中合并：NVIDIA 走 `nvidia-smi`（`CREATE_NO_WINDOW`，失败跳过），
//!   AMD 走 ADLX（`adlx-lite`，加载驱动自带的 `amdadlx64.dll`，初始化失败则跳过）；均不可用时优雅回退为 `None`。
//! - Linux 读取 `/proc/stat`、`/proc/meminfo` 与 `/sys/class/drm/card*`（仅整卡节点）：DRM sysfs 各卡 + `nvidia-smi` 同样按多源合并（核心取最大、显存累加），与 Windows 口径一致。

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
        self.snapshot.try_lock().map(|g| *g).unwrap_or_default()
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
        let mem_used = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v.max(0.0) as u64);
        let mem_total = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v.max(0.0) as u64);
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

/// 合并多个监控源（NVIDIA / AMD，多卡）的采样：核心利用率取最大值，显存已用/总量累加后再算整体占比。
/// 入参/返回值均为 `(gpu_percent, vram_used_mib, vram_total_mib)`。
pub(crate) fn merge_gpu_stats(
    samples: &[(Option<f32>, u64, u64)],
) -> (Option<f32>, Option<f32>, Option<u64>, Option<u64>) {
    let mut gpu_pct: Option<f32> = None;
    let mut sum_used: u64 = 0;
    let mut sum_total: u64 = 0;
    for &(gpu, used, total) in samples {
        if let Some(g) = gpu {
            let g = g.clamp(0.0, 100.0);
            gpu_pct = Some(gpu_pct.map_or(g, |prev| prev.max(g)));
        }
        sum_used = sum_used.saturating_add(used);
        sum_total = sum_total.saturating_add(total);
    }
    if sum_total == 0 {
        (gpu_pct, None, None, None)
    } else {
        let vram_pct = ((sum_used as f64 / sum_total as f64) * 100.0).clamp(0.0, 100.0) as f32;
        (gpu_pct, Some(vram_pct), Some(sum_used), Some(sum_total))
    }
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
    amd: Option<amd_adlx::AmdMonitor>,
}

#[cfg(target_os = "windows")]
impl PlatformCollector {
    fn new() -> Self {
        // ADLX 初始化失败（无 AMD 显卡/驱动、旧驱动缺接口）或内部 panic 时直接禁用 AMD 采集，不影响其他指标
        let amd = std::panic::catch_unwind(std::panic::AssertUnwindSafe(amd_adlx::AmdMonitor::new))
            .ok()
            .flatten();
        Self {
            prev_cpu: read_win_cpu_times(),
            nvidia_smi_path: find_nvidia_smi(),
            amd,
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
                    snap.cpu_percent =
                        ((busy as f64 / d_total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                }
            }
            self.prev_cpu = Some((idle, kernel, user));
        }

        if let Some((ram_pct, used_gb, total_gb)) = read_win_memory() {
            snap.ram_percent = ram_pct;
            snap.ram_used_gb = used_gb;
            snap.ram_total_gb = total_gb;
        }

        // 收集所有 GPU 数据源：NVIDIA（nvidia-smi）+ AMD（ADLX），统一合并进快照
        let mut gpu_samples: Vec<(Option<f32>, u64, u64)> = Vec::with_capacity(2);
        if let Some(ref smi) = self.nvidia_smi_path {
            if let Some((gpu, used_mib, total_mib)) = sample_nvidia_smi(smi) {
                gpu_samples.push((Some(gpu), used_mib, total_mib));
            }
        }
        if let Some(ref mut amd) = self.amd {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| amd.sample())) {
                Ok(Some((gpu, used_mib, total_mib))) => {
                    gpu_samples.push((gpu, used_mib, total_mib));
                }
                Ok(None) => {}
                // 驱动/ADLX 异常导致 panic 时停用 AMD 采集，避免拖垮整个 telemetry 线程
                Err(_) => self.amd = None,
            }
        }
        let (gpu_pct, vram_pct, vram_used, vram_total) = merge_gpu_stats(&gpu_samples);
        snap.gpu_percent = gpu_pct;
        snap.vram_percent = vram_pct;
        snap.vram_used_mib = vram_used;
        snap.vram_total_mib = vram_total;

        snap
    }
}

/// AMD GPU 监控：经 ADLX（`amdadlx64.dll`，由 AMD 驱动随系统目录提供）读取 GPU 利用率与显存占用。
/// 该模块创建于 telemetry 后台线程内，所有 ADLX 调用都在同一线程上完成。
#[cfg(target_os = "windows")]
mod amd_adlx {
    use adlx_lite::gpu::Gpu;
    use adlx_lite::helper::AdlxHelper;
    use adlx_lite::performance_monitoring_services::PerformanceMonitoringServices;

    struct AmdGpu {
        gpu: Gpu,
        usage_supported: bool,
        vram_supported: bool,
        total_vram_mib: u64,
    }

    pub(super) struct AmdMonitor {
        gpus: Vec<AmdGpu>,
        pms: PerformanceMonitoringServices,
        // 声明在最后：字段按声明顺序 drop，必须确保 `pms`/`gpus` 先于 ADLX Terminate 释放
        _helper: AdlxHelper,
    }

    impl AmdMonitor {
        /// 初始化 ADLX 并枚举 AMD GPU；无可用 GPU 或驱动不支持监控时返回 `None`。
        pub(super) fn new() -> Option<Self> {
            let helper = AdlxHelper::new().ok()?;
            let system = helper.system();
            let gpu_list = system.gpus().ok()?;
            let pms = system.performance_monitoring_services().ok()?;

            let mut gpus = Vec::new();
            for gpu in gpu_list.iter() {
                let Ok(support) = pms.supported_gpu_metrics(&gpu) else {
                    continue;
                };
                let usage_supported = support.is_supported_gpu_usage().unwrap_or(false);
                let vram_supported = support.is_supported_gpu_vram().unwrap_or(false);
                if !usage_supported && !vram_supported {
                    continue;
                }
                let total_vram_mib = gpu.total_vram().unwrap_or(0) as u64;
                gpus.push(AmdGpu {
                    gpu,
                    usage_supported,
                    vram_supported,
                    total_vram_mib,
                });
            }
            if gpus.is_empty() {
                return None;
            }
            Some(Self {
                gpus,
                pms,
                _helper: helper,
            })
        }

        /// 采样所有 AMD GPU：返回 `(最大核心利用率 %, 已用显存 MiB 合计, 总显存 MiB 合计)`。
        pub(super) fn sample(&mut self) -> Option<(Option<f32>, u64, u64)> {
            let mut gpu_pct: Option<f32> = None;
            let mut used_mib: u64 = 0;
            let mut total_mib: u64 = 0;
            let mut any = false;

            for g in &self.gpus {
                let Ok(metrics) = self.pms.current_gpu_metrics(&g.gpu) else {
                    continue;
                };
                if g.usage_supported {
                    if let Ok(v) = metrics.usage() {
                        if v.is_finite() {
                            let v = (v as f32).clamp(0.0, 100.0);
                            gpu_pct = Some(gpu_pct.map_or(v, |prev| prev.max(v)));
                            any = true;
                        }
                    }
                }
                if g.vram_supported && g.total_vram_mib > 0 {
                    if let Ok(v) = metrics.vram() {
                        if v >= 0 {
                            used_mib = used_mib.saturating_add(v as u64);
                            total_mib = total_mib.saturating_add(g.total_vram_mib);
                            any = true;
                        }
                    }
                }
            }

            any.then_some((gpu_pct, used_mib, total_mib))
        }
    }
}

/// 采一次 `nvidia-smi`：返回 `(最高核心利用率 %, 已用显存 MiB 合计, 总显存 MiB 合计)`，失败返回 `None`。
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn sample_nvidia_smi(smi: &std::path::Path) -> Option<(f32, u64, u64)> {
    let mut cmd = std::process::Command::new(smi);
    cmd.args([
        "--query-gpu=utilization.gpu,memory.used,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    parse_nvidia_smi_csv(&s).map(|(gpu, _vram_pct, used_mib, total_mib)| (gpu, used_mib, total_mib))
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
fn find_nvidia_smi() -> Option<std::path::PathBuf> {
    let candidates = [
        "/usr/bin/nvidia-smi",
        "/usr/local/bin/nvidia-smi",
        "/usr/local/nvidia/bin/nvidia-smi",
        "/usr/lib/wsl/lib/nvidia-smi",
    ];
    for c in candidates {
        let p = std::path::PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    // 兜底依赖 PATH（如 NixOS / 自定义安装路径）
    if let Ok(status) = std::process::Command::new("nvidia-smi")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        if status.success() {
            return Some(std::path::PathBuf::from("nvidia-smi"));
        }
    }
    None
}

/// 判断 `/sys/class/drm` 条目是否为整卡节点（`card0`、`card1`…），
/// 过滤掉连接器节点（`card0-DP-1`）、`renderD128`、`version` 等，避免重复累加同一张卡。
#[cfg(any(target_os = "linux", test))]
pub(crate) fn is_drm_card_entry(name: &str) -> bool {
    name.strip_prefix("card")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// 采样本机所有 Linux DRM 显卡（如 amdgpu 暴露的 sysfs 计数）：返回 `(core%, used_mib, total_mib)` 样本列表。
#[cfg(target_os = "linux")]
fn sample_linux_drm_gpus() -> Vec<(Option<f32>, u64, u64)> {
    fn read_u64(p: std::path::PathBuf) -> Option<u64> {
        std::fs::read_to_string(p).ok()?.trim().parse::<u64>().ok()
    }
    let mut samples = Vec::new();
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return samples;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        if !is_drm_card_entry(&name.to_string_lossy()) {
            continue;
        }
        let dev = e.path().join("device");
        let busy = std::fs::read_to_string(dev.join("gpu_busy_percent"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, 100.0));
        let used = read_u64(dev.join("mem_info_vram_used"));
        let total = read_u64(dev.join("mem_info_vram_total")).filter(|&t| t > 0);
        match (busy, used, total) {
            (Some(b), Some(u), Some(t)) => {
                samples.push((Some(b), u / (1024 * 1024), t / (1024 * 1024)))
            }
            (Some(b), _, _) => samples.push((Some(b), 0, 0)),
            (None, Some(u), Some(t)) => samples.push((None, u / (1024 * 1024), t / (1024 * 1024))),
            _ => {}
        }
    }
    samples
}

#[cfg(target_os = "linux")]
struct PlatformCollector {
    prev_cpu: Option<(u64, u64)>,
    nvidia_smi_path: Option<std::path::PathBuf>,
}

#[cfg(target_os = "linux")]
impl PlatformCollector {
    fn new() -> Self {
        let prev_cpu = std::fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|s| parse_proc_stat_totals(&s));
        Self {
            prev_cpu,
            nvidia_smi_path: find_nvidia_smi(),
        }
    }

    fn sample(&mut self) -> TelemetrySnapshot {
        let mut snap = TelemetrySnapshot::default();
        if let Ok(stat) = std::fs::read_to_string("/proc/stat") {
            if let Some((idle, total)) = parse_proc_stat_totals(&stat) {
                if let Some((p_idle, p_total)) = self.prev_cpu {
                    let d_total = total.saturating_sub(p_total);
                    let d_idle = idle.saturating_sub(p_idle);
                    if d_total > 0 {
                        snap.cpu_percent =
                            ((d_total.saturating_sub(d_idle) as f64 / d_total as f64) * 100.0)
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

        // 与 Windows 同口径：枚举所有显卡数据源（DRM sysfs 各卡 + NVIDIA 的 nvidia-smi），统一合并
        let mut gpu_samples = sample_linux_drm_gpus();
        if let Some(ref smi) = self.nvidia_smi_path {
            if let Some((gpu, used_mib, total_mib)) = sample_nvidia_smi(smi) {
                gpu_samples.push((Some(gpu), used_mib, total_mib));
            }
        }
        let (gpu_pct, vram_pct, vram_used, vram_total) = merge_gpu_stats(&gpu_samples);
        snap.gpu_percent = gpu_pct;
        snap.vram_percent = vram_pct;
        snap.vram_used_mib = vram_used;
        snap.vram_total_mib = vram_total;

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
    fn merge_gpu_stats_combines_sources() {
        assert_eq!(merge_gpu_stats(&[]), (None, None, None, None));

        let (gpu, vram_pct, used, total) =
            merge_gpu_stats(&[(Some(30.0), 1000, 4000), (Some(80.0), 3000, 8000)]);
        assert_eq!(gpu, Some(80.0));
        assert_eq!((used, total), (Some(4000), Some(12000)));
        assert!((vram_pct.unwrap() - 100.0 / 3.0).abs() < 1e-3);

        // 仅有显存、无核心利用率的来源
        let (gpu, vram_pct, used, total) = merge_gpu_stats(&[(None, 500, 1000)]);
        assert_eq!(gpu, None);
        assert_eq!(vram_pct, Some(50.0));
        assert_eq!((used, total), (Some(500), Some(1000)));
    }

    #[test]
    fn drm_card_entry_filters_connectors() {
        assert!(is_drm_card_entry("card0"));
        assert!(is_drm_card_entry("card12"));
        assert!(!is_drm_card_entry("card0-DP-1"));
        assert!(!is_drm_card_entry("renderD128"));
        assert!(!is_drm_card_entry("card"));
        assert!(!is_drm_card_entry("version"));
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
