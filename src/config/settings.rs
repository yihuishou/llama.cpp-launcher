use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use crate::env_check::EnvCheckEntry;

const CONFIG_FILE: &str = "llama_cpp_launcher_settings.json";

/// llama.cpp server 发行版类型
///
/// 标准版与 KVMem 定制版的 CLI 参数集不兼容：KVMem 专有参数（`--kvmem*`）
/// 传给标准 llama-server 会因未知参数直接启动失败，反之亦然。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LlamaCppType {
    #[default]
    Standard,
    Kvmem,
}

impl LlamaCppType {
    /// 按 server 可执行文件名推断发行版类型
    pub fn from_server_path(path: &Path) -> Self {
        let is_kvmem = path
            .file_name()
            .map(|n| n.to_string_lossy().starts_with("llama-kvmem-server"))
            .unwrap_or(false);
        if is_kvmem {
            Self::Kvmem
        } else {
            Self::Standard
        }
    }

    pub fn is_kvmem(self) -> bool {
        matches!(self, Self::Kvmem)
    }

    pub fn to_arg(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Kvmem => "kvmem",
        }
    }
}

/// GPU 层数卸载模式
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GpuLayersMode {
    Cpu,           // 不卸载到 GPU（全部层留在 CPU）
    All,           // 全部卸载到 GPU
    Manual(usize), // 手动指定层数
}

impl serde::Serialize for GpuLayersMode {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            GpuLayersMode::Cpu => serializer.serialize_str("cpu"),
            GpuLayersMode::All => serializer.serialize_str("all"),
            GpuLayersMode::Manual(n) => n.serialize(serializer),
        }
    }
}

impl<'de> serde::Deserialize<'de> for GpuLayersMode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de;

        struct GpuLayersModeVisitor;

        impl<'de> de::Visitor<'de> for GpuLayersModeVisitor {
            type Value = GpuLayersMode;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("cpu, all, or a number")
            }

            fn visit_str<E>(self, value: &str) -> Result<GpuLayersMode, E>
            where
                E: de::Error,
            {
                let v = value.trim();
                if v == "cpu" {
                    Ok(GpuLayersMode::Cpu)
                } else if v == "all" || v == "999" {
                    Ok(GpuLayersMode::All)
                } else if let Ok(n) = v.parse::<usize>() {
                    Ok(GpuLayersMode::Manual(n))
                } else {
                    Err(de::Error::invalid_value(de::Unexpected::Str(value), &self))
                }
            }

            fn visit_u64<E>(self, v: u64) -> Result<GpuLayersMode, E>
            where
                E: de::Error,
            {
                Ok(GpuLayersMode::Manual(v as usize))
            }

            fn visit_i64<E>(self, v: i64) -> Result<GpuLayersMode, E>
            where
                E: de::Error,
            {
                // 负数直接转 usize 会溢出成天文数字（如 -1 → 18446744073709551615），按不卸载处理
                if v < 0 {
                    Ok(GpuLayersMode::Cpu)
                } else if v == 999 {
                    Ok(GpuLayersMode::All)
                } else {
                    Ok(GpuLayersMode::Manual(v as usize))
                }
            }
        }

        deserializer.deserialize_any(GpuLayersModeVisitor)
    }
}

impl GpuLayersMode {
    /// 生成 --gpu-layers 参数值
    pub fn to_arg(&self) -> String {
        match self {
            GpuLayersMode::Cpu => "0".to_string(),
            GpuLayersMode::All => "256".to_string(),
            GpuLayersMode::Manual(n) => n.to_string(),
        }
    }
}

fn default_flash_attn() -> String {
    "auto".to_string()
}

fn default_fit() -> String {
    "on".to_string() // --fit，"on" = 开启内存自动调优
}

fn default_fit_target() -> String {
    "1024".to_string() // --fit-target，默认 1024 MiB
}

fn default_fit_ctx() -> usize {
    4 // 4k = 4096
}

fn default_load_mode() -> String {
    "auto".to_string() // --load-mode，"auto" = 不拼接并沿用旧版 --mmap/--mlock
}

fn default_tensor_read_lazy() -> String {
    "auto".to_string()
}

// ── 新增参数（llama.cpp b10488+）默认值 ──

// 线程与生成长度
fn default_threads() -> i64 {
    -1 // --threads，-1 = 不拼接（沿用 llama 默认）
}

fn default_threads_batch() -> i64 {
    -1 // --threads-batch，-1 = 不拼接（沿用 llama 默认）
}

fn default_n_predict() -> i64 {
    -1 // --n-predict，-1 = 不拼接（无限生成）
}

fn default_keep_tokens() -> i64 {
    0 // --keep，0 = 不拼接
}

// 随机种子
fn default_seed() -> i64 {
    -1 // --seed，-1 = 不拼接（随机种子）
}

// 主 GPU（多卡时指定）
fn default_main_gpu() -> i64 {
    0 // --main-gpu，默认第一张卡；>=0 时拼接
}

// 采样器扩展
fn default_min_p() -> f32 {
    0.05 // --min-p，默认与 llama 一致
}

fn default_top_n_sigma() -> f32 {
    -1.0 // --top-n-sigma，-1 = 禁用（不拼接）
}

fn default_xtc_probability() -> f32 {
    0.0 // --xtc-probability，0 = 禁用（不拼接）
}

fn default_xtc_threshold() -> f32 {
    0.10
}

fn default_typical_p() -> f32 {
    1.0 // --typical-p，1.0 = 禁用（不拼接）
}

fn default_mirostat() -> i32 {
    0 // --mirostat，0 = 禁用
}

fn default_mirostat_lr() -> f32 {
    0.10
}

fn default_mirostat_ent() -> f32 {
    5.00
}

fn default_dynatemp_range() -> f32 {
    0.0 // --dynatemp-range，0 = 禁用（不拼接）
}

fn default_dynatemp_exp() -> f32 {
    1.0
}

fn default_sampler_seq() -> String {
    "".to_string() // --sampler-seq，空 = 不拼接（沿用 llama 默认 edskypmxt）
}

// 长上下文
fn default_cache_prompt() -> bool {
    true // --cache-prompt / --no-cache-prompt（llama 默认启用）
}

fn default_cache_reuse() -> i64 {
    0 // --cache-reuse，0 = 不拼接
}

fn default_context_shift() -> bool {
    false // --context-shift（llama 默认禁用）
}

// JSON/语法约束
fn default_json_schema() -> String {
    "".to_string() // --json-schema / --json-schema-file
}

fn default_grammar() -> String {
    "".to_string() // --grammar（空 = 不拼接）
}

fn default_api_key() -> String {
    "".to_string() // --api-key（空 = 不拼接）
}

fn default_api_prefix() -> String {
    "".to_string() // --api-prefix（空 = 不拼接）
}

fn default_cors_origins() -> String {
    "".to_string() // --cors-origins（空 = 不拼接）
}

fn default_numa() -> String {
    "".to_string() // --numa（空 = 不拼接）
}

fn default_cpu_mask() -> String {
    "".to_string() // --cpu-mask（空 = 不拼接，CPU 亲和性掩码）
}

fn default_cpu_range() -> String {
    "".to_string() // --cpu-range（空 = 不拼接，CPU 亲和性范围）
}

fn default_cpu_mask_batch() -> String {
    "".to_string() // --cpu-mask-batch（空 = 不拼接，批量/提示处理阶段 CPU 掩码）
}

fn default_cpu_range_batch() -> String {
    "".to_string() // --cpu-range-batch（空 = 不拼接，批量/提示处理阶段 CPU 范围）
}

fn default_cache_ram_enabled() -> bool {
    false // --cache-ram 启用开关 (prompt cache 内存上限)
}

fn default_cache_ram() -> i32 {
    32768 // --cache-ram N (MiB, -1 不限, 0 禁用)
}

fn default_no_host() -> bool {
    false // --no-host (绕过 host buffer 以使用额外缓冲区)
}

fn default_rope_scaling() -> String {
    String::new() // --rope-scaling {none,linear,yarn} (空不拼接)
}

fn default_rope_scale() -> f32 {
    1.0 // --rope-scale N (上下文扩展倍数)
}

fn default_rope_freq_base() -> f32 {
    0.0 // --rope-freq-base N (0 不拼接)
}

fn default_rope_freq_scale() -> f32 {
    0.0 // --rope-freq-scale N (0 不拼接)
}

fn default_yarn_orig_ctx() -> usize {
    0 // --yarn-orig-ctx N (0 不拼接)
}

fn default_yarn_ext_factor() -> f32 {
    -1.0 // --yarn-ext-factor N (-1 不拼接)
}

fn default_yarn_attn_factor() -> f32 {
    -1.0 // --yarn-attn-factor N (-1 不拼接)
}

fn default_yarn_beta_slow() -> f32 {
    -1.0 // --yarn-beta-slow N (-1 不拼接)
}

fn default_yarn_beta_fast() -> f32 {
    -1.0 // --yarn-beta-fast N (-1 不拼接)
}

fn default_frequency_penalty() -> f32 {
    0.0 // --frequency-penalty N (0 不拼接)
}

fn default_repeat_last_n() -> i64 {
    -1 // --repeat-last-n N (-1 不拼接)
}

fn default_dry_multiplier() -> f32 {
    0.0 // --dry-multiplier N (0 不拼接 = 禁用)
}

fn default_dry_base() -> f32 {
    1.75 // --dry-base N
}

fn default_dry_allowed_length() -> i64 {
    2 // --dry-allowed-length N
}

fn default_dry_penalty_last_n() -> i64 {
    64 // --dry-penalty-last-n N
}

fn default_dry_sequence_breaker() -> String {
    String::new() // --dry-sequence-breaker STRING (空不拼接)
}

fn default_logit_bias() -> String {
    String::new() // --logit-bias (如 EOS-inf, 空不拼接)
}

fn default_lora_path() -> String {
    String::new() // --lora FNAME (逗号分隔多个, 空不拼接)
}

fn default_lora_scaled() -> String {
    String::new() // --lora-scaled FNAME:SCALE,... (空不拼接)
}

fn default_control_vector() -> String {
    String::new() // --control-vector FNAME (空不拼接)
}

fn default_slot_save_path() -> String {
    String::new() // --slot-save-path PATH (空不拼接)
}

fn default_sleep_idle_seconds() -> i64 {
    -1 // --sleep-idle-seconds N (-1 不拼接)
}

fn default_threads_http() -> i64 {
    -1 // --threads-http N (-1 不拼接)
}

fn default_metrics_enabled() -> bool {
    false // --metrics (Prometheus 指标端点)
}

fn default_api_key_file() -> String {
    String::new() // --api-key-file FNAME (空不拼接)
}

fn default_check_tensors() -> bool {
    false // --check-tensors (加载时校验张量)
}

fn default_override_kv() -> String {
    String::new() // --override-kv KEY=TYPE:VALUE,... (空不拼接)
}

fn default_prio() -> i64 {
    0 // --prio N (0 不拼接)
}

fn default_warmup_enabled() -> bool {
    true // --warmup / --no-warmup (关闭时发 --no-warmup)
}

fn default_cont_batching() -> bool {
    true // --cont-batching / --no-cont-batching (关闭时发 --no-)
}

fn default_grammar_file() -> String {
    String::new() // --grammar-file FNAME (空不拼接)
}

fn default_json_schema_file() -> String {
    String::new() // --json-schema-file FILE (空不拼接)
}

fn default_embeddings_enabled() -> bool {
    false // --embeddings (嵌入模式)
}

fn default_pooling() -> String {
    "none".to_string() // --pooling {none,mean,cls,last,rank}；空串为旧配置遗留，视为不拼接
}

fn default_rerank_enabled() -> bool {
    false // --rerank / --reranking (重排模式)
}

fn default_web_ui_enabled() -> bool {
    true
}

fn default_log_timestamps() -> bool {
    true
}

fn default_log_verbosity() -> usize {
    3 // --log-verbosity 默认 info
}

fn default_session_timeout() -> usize {
    600 // 会话超时（秒）默认值
}

fn default_auto_scroll_logs() -> bool {
    true
}

fn default_max_log_lines() -> i32 {
    100
}

fn default_log_to_file() -> bool {
    false
}

// llama.cpp 1.1.0 新增参数默认值
fn default_moe_cache_mib() -> f64 {
    0.0
}

fn default_moe_cache_cpu_share() -> f64 {
    0.0
}

fn default_spec_draft_n_ubatch() -> usize {
    0
}

fn default_spec_draft_sampling() -> String {
    "greedy".to_string()
}

fn default_dark_mode() -> bool {
    true
}

fn default_theme_mode() -> String {
    "auto".to_string()
}

fn default_accent_color() -> String {
    "#FF2D55".to_string()
}

// llama.cpp 下载变体偏好默认值
fn default_download_variant() -> String {
    "cpu".to_string()
}

// llama.cpp 版本分支默认值
fn default_llama_branch() -> String {
    "main".to_string()
}

// ROCm GPU 目标型号默认值
fn default_rocm_gpu_target() -> String {
    "gfx103X".to_string()
}

// llama.cpp 编译配置默认值
fn default_build_git_repo() -> String {
    "https://github.com/ggml-org/llama.cpp.git".to_string()
}

fn default_build_branch() -> String {
    "master".to_string()
}

/// 默认勾选的编译开关。`GGML_RPC` 上游默认关闭，但本启动器要管理 ggml-rpc-server，故默认开启；
/// `LLAMA_BUILD_TESTS`/`LLAMA_BUILD_EXAMPLES`/`LLAMA_BUILD_APP` 上游默认开启，而启动器只用
/// server 与 rpc-server，故默认关闭以缩短编译时间；`GGML_CUDA`/`GGML_HIP` 默认启用对应后端，
/// `GGML_CUDA_FA_ALL_QUANTS`（通用组）默认开启以支持量化 KV 的 FlashAttention——界面保留上游
/// 旧名，拼参时由 `build::selected_cmake_args` 换成分组里的新名 `GGML_CUDA_FA_QUANTS=all`
/// （对应工具包缺失时由 `build::sync_options_with_env` 在环境检测后清掉勾选，避免隐藏的分组
/// 仍拼出 `-DGGML_CUDA=ON` 让 CMake 配置阶段失败）；`GGML_CUDA_NCCL`/`GGML_HIP_RCCL` 不在此列，
/// 它们完全由环境检测结果决定
fn default_build_cmake_options() -> Vec<String> {
    vec![
        "GGML_RPC".to_string(),
        "GGML_CUDA_FA_ALL_QUANTS".to_string(),
        "LLAMA_BUILD_TESTS=OFF".to_string(),
        "LLAMA_BUILD_EXAMPLES=OFF".to_string(),
        "LLAMA_BUILD_APP=OFF".to_string(),
        "GGML_CUDA".to_string(),
        "GGML_HIP".to_string(),
    ]
}

/// 默认 CMake 生成器。固定 Ninja：上游的 HIP 手动构建配方即 `-G Ninja`，且单配置生成器下
/// `CMAKE_BUILD_TYPE` 才真正生效（多配置生成器会忽略它，只认 `--config`）
pub(crate) fn default_build_generator() -> String {
    "Ninja".to_string()
}

fn default_build_type() -> String {
    "Release".to_string()
}

/// 手动编译整体状态（落盘，供下次启动展示）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildStatus {
    #[default]
    Idle,
    Cloning,
    Building,
    Done,
    Failed,
}

/// 编译产物条目（构建成功后记录，供展示/复用）
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildArtifact {
    /// 目标名，如 "llama-server"
    pub name: String,
    /// 二进制完整路径
    pub path: String,
}

// context / batch_size / ubatch_size 以 k 为单位存储 (1k = 1024)
// 反序列化时兼容旧版原始值（如 4096 → 自动转为 4）

fn default_context() -> usize {
    4 // 4k = 4096
}

fn default_batch_size() -> f32 {
    2.0 // 2k = 2048
}

fn default_ubatch_size() -> f32 {
    0.5 // 0.5k = 512
}

/// 值直接以 k 为单位存储，最小值为 1
fn from_raw_or_k(v: usize) -> usize {
    v.max(1)
}

mod deserialize_context {
    use super::from_raw_or_k;
    use serde::{self, Deserialize};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<usize, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let v = usize::deserialize(deserializer)?;
        Ok(from_raw_or_k(v))
    }
}

mod deserialize_batch_size {
    use serde::{self, Deserialize};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<f32, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // 兼容旧版 usize 值（如 2 → 2.0）
        let v = f32::deserialize(deserializer)?;
        Ok(v.max(0.0001))
    }
}

mod deserialize_ubatch_size {
    use serde::{self, Deserialize};

    pub fn deserialize<'de, D>(deserializer: D) -> Result<f32, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // 兼容旧版整数格式（如 1 → 1.0）和浮点格式（如 0.5）
        let v = serde_json::Value::deserialize(deserializer)?;
        match v.as_f64() {
            Some(n) => {
                let val = n as f32;
                // 若为较大原始值（如 1024），转换为 k 单位
                if val >= 128.0 {
                    Ok((val / 1024.0).max(0.5))
                } else {
                    Ok(val.max(0.5))
                }
            }
            None => Ok(0.5),
        }
    }
}

// 推测解码（Speculative Decoding）默认值
fn default_spec_type() -> String {
    "none".to_string()
}

fn default_spec_draft_n_max() -> usize {
    2
}

fn default_spec_draft_p_min() -> f32 {
    0.75
}

fn default_spec_draft_p_split() -> f32 {
    1.0
}

fn default_spec_draft_type_k() -> String {
    "f16".to_string()
}

fn default_spec_draft_type_v() -> String {
    "f16".to_string()
}

// ngram 参数默认值（各 ngram 类型的 size-n / size-m / min-hits 共用）
fn default_spec_ngram_size_n() -> usize {
    12
}

fn default_spec_ngram_size_m() -> usize {
    48
}

fn default_spec_ngram_min_hits() -> usize {
    1
}

// ngram-mod 参数默认值
fn default_spec_ngram_mod_n_min() -> usize {
    48
}

fn default_spec_ngram_mod_n_max() -> usize {
    64
}

fn default_spec_ngram_mod_n_match() -> usize {
    24
}

// KV 缓存比例默认值
fn default_kv_cache_ratio() -> f32 {
    0.95
}

// 上下文检查点默认值
fn default_ctx_checkpoints() -> usize {
    32
}

// 最小检查点步长默认值
fn default_checkpoint_min_step() -> usize {
    8192
}

// KVMem 默认值（仅 llama-kvmem-server 生效）
fn default_kvmem_enabled() -> bool {
    true // KVMem beta2 中 KVMem 默认开启
}

fn default_kvmem_trace() -> bool {
    false // KVMEM_* 原始诊断日志，默认关闭
}

fn default_kvmem_budget() -> i64 {
    0 // 0 = 跟随 n_ctx
}

fn default_kvmem_block_tokens() -> i64 {
    128
}

fn default_kvmem_sink_tokens() -> i64 {
    0 // 0 = 1 块
}

fn default_kvmem_gen_reserve() -> i64 {
    256
}

fn default_kvmem_gpu_ratio() -> f32 {
    0.50 // slot 池占显存比例上限
}

fn default_kvmem_cpu_gb() -> f64 {
    0.0 // 0 = 关闭 CPU spill arena
}

fn default_kvmem_nvme_gb() -> f64 {
    0.0 // 0 = 关闭 NVMe 落盘
}

fn default_kvmem_recent_tokens() -> i64 {
    0 // select 预算内始终保留的最新后缀长度
}

fn default_kvmem_method() -> String {
    "retrieval".to_string() // recency | retrieval
}

fn default_kvmem_query_last() -> i64 {
    64 // 末轮用户跨度缺失时的 query-last 回退值
}

fn default_kvmem_query_max_tokens() -> i64 {
    512 // qw3-style，从跨度末尾截断检索 query
}

fn default_kvmem_query_replay() -> String {
    "auto".to_string() // legacy | auto
}

fn default_kvmem_query_policy() -> String {
    "user".to_string() // legacy | user
}

fn default_kvmem_mtp_state() -> String {
    "replay".to_string() // snapshots | auto | replay（配 MTP）
}

fn default_kvmem_nvme_dir() -> String {
    // 空 = 不拼接，沿用 server 自身默认（beta2 为 /tmp/kvmem_nvme，Windows 下不可用）
    String::new()
}

fn default_kvmem_harvest_v() -> bool {
    false // prefill 阶段 D2H 落 V + raw-K
}

fn default_kvmem_raw_k_nvme() -> bool {
    false // raw-K/V 落 NVMe，需 kvmem_nvme_gb > 0
}

fn default_kv_dtype() -> String {
    "q8_0".to_string() // KVMem 的 K/V 统一类型（上游同名参数默认 f16，KVMem 下必须显式下发）
}

fn default_spec_kv_dtype() -> String {
    "f16".to_string() // MTP K/V 类型
}

// 思考与会话默认值
fn default_reasoning() -> String {
    "auto".to_string() // --reasoning: auto/on/off
}

fn default_reasoning_format() -> String {
    "auto".to_string() // --reasoning-format: auto/none/deepseek/deepseek-legacy
}

fn default_reasoning_effort() -> String {
    "default".to_string() // --reasoning-effort: 纯字符串值（如 high）；default = 不拼接
}

fn default_reasoning_budget() -> i32 {
    -1 // --reasoning-budget: -1 = 不限制
}

fn default_jinja_enabled() -> bool {
    true // --jinja / --no-jinja（新版 llama-server 默认启用）
}

fn default_release_channel() -> String {
    "stable".to_string()
}

fn default_true() -> bool {
    true
}

/// router 默认最大驻留模型数（对齐 llama.cpp --models-max 默认值）
fn default_router_models_max() -> usize {
    4
}

// 多模态（mmproj / mtmd / video）默认值
fn default_mmproj_auto() -> String {
    "auto".to_string()
}

fn default_mmproj_offload() -> bool {
    true
}

fn default_mmproj_device() -> String {
    String::new()
}

fn default_image_min_tokens() -> i64 {
    0
}

fn default_image_max_tokens() -> i64 {
    0
}

fn default_mtmd_batch_max_tokens() -> usize {
    1024
}

fn default_video_fps() -> f32 {
    4.0
}

fn default_video_timestamp_interval() -> usize {
    5000
}

// Duplicate definition removed - keeping only one instance above
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    // Server 配置
    pub host: String,
    pub port: u16,
    pub parallel_slots: i64,
    // 推理参数（以 k 为单位存储，1k = 1024）
    #[serde(
        default = "default_context",
        deserialize_with = "deserialize_context::deserialize"
    )]
    pub context: usize, // --ctx-size (k)
    #[serde(
        default = "default_batch_size",
        deserialize_with = "deserialize_batch_size::deserialize"
    )]
    pub batch_size: f32, // --batch-size (k, 0.0001 步进)
    #[serde(
        default = "default_ubatch_size",
        deserialize_with = "deserialize_ubatch_size::deserialize"
    )]
    pub ubatch_size: f32, // --ubatch-size (k, 0.0001 步进)
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub repeat_penalty: f32,
    pub presence_penalty: f32,
    // 批次/超时参数启用标志（勾选时拼接启动命令）
    #[serde(default)]
    pub enable_batch_size: bool,
    #[serde(default)]
    pub enable_ubatch_size: bool,
    #[serde(default)]
    pub enable_session_timeout: bool,
    // 采样参数启用标志（勾选时拼接启动命令）
    #[serde(default)]
    pub enable_temperature: bool,
    #[serde(default)]
    pub enable_top_p: bool,
    #[serde(default)]
    pub enable_top_k: bool,
    #[serde(default)]
    pub enable_repeat_penalty: bool,
    #[serde(default)]
    pub enable_presence_penalty: bool,
    #[serde(default = "default_true")]
    pub enable_flash_attn: bool,
    #[serde(default = "default_flash_attn")]
    pub flash_attn: String,
    // 内存自动调优 (--fit / --fit-target / --fit-ctx)
    #[serde(default = "default_true")]
    pub enable_fit: bool,
    #[serde(default = "default_fit")]
    pub fit: String, // --fit on/off
    #[serde(default = "default_fit_target")]
    pub fit_target: String, // --fit-target MiB（逗号分隔多卡）
    #[serde(default = "default_fit_ctx")]
    pub fit_ctx: usize, // --fit-ctx（最小上下文，k 单位）
    #[serde(default)]
    pub enable_fit_target: bool,
    #[serde(default)]
    pub enable_fit_ctx: bool,

    // KV 缓存与加载：独立启用开关（默认开启，关闭时不拼接对应参数）
    #[serde(default = "default_true")]
    pub enable_load_mode: bool,
    #[serde(default = "default_true")]
    pub enable_cache_prompt: bool,
    #[serde(default = "default_true")]
    pub enable_cache_reuse: bool,
    #[serde(default = "default_true")]
    pub enable_context_shift: bool,
    #[serde(default = "default_true")]
    pub enable_kv_offload: bool,
    #[serde(default = "default_true")]
    pub enable_kv_unified: bool,
    #[serde(default = "default_true")]
    pub enable_ctx_checkpoints: bool,
    #[serde(default = "default_true")]
    pub enable_checkpoint_min_step: bool,

    // 加载模式（新版 --load-mode；"auto" 时沿用旧版 --mmap/--mlock 行为）
    #[serde(default = "default_load_mode")]
    pub load_mode: String, // --load-mode
    // 加载与设备分配：独立启用开关（默认开启，关闭时不拼接对应参数）
    #[serde(default = "default_true")]
    pub enable_tensor_read_lazy: bool,
    #[serde(default = "default_true")]
    pub enable_split_mode: bool,
    #[serde(default = "default_true")]
    pub enable_override_tensor: bool,
    #[serde(default = "default_true")]
    pub enable_numa: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_mask: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_range: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_mask_batch: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_range_batch: bool,
    #[serde(default = "default_true")]
    pub enable_main_gpu: bool,
    #[serde(default = "default_tensor_read_lazy")]
    pub tensor_read_lazy: String, // --tensor-read-lazy

    // ── 线程与生成长度（llama.cpp b10488+）──
    #[serde(default = "default_threads")]
    pub threads: i64, // --threads (-1 不拼接)
    #[serde(default = "default_threads_batch")]
    pub threads_batch: i64, // --threads-batch (-1 不拼接)
    #[serde(default = "default_n_predict")]
    pub n_predict: i64, // --n-predict (-1 不拼接)
    #[serde(default = "default_keep_tokens")]
    pub keep: i64, // --keep (0 不拼接)
    #[serde(default = "default_seed")]
    pub seed: i64, // --seed (-1 不拼接)
    #[serde(default = "default_main_gpu")]
    pub main_gpu: i64, // --main-gpu
    #[serde(default)]
    pub device: String, // --device

    // ── 采样器扩展（近新版本加入）──
    #[serde(default)]
    pub enable_min_p: bool,
    #[serde(default = "default_min_p")]
    pub min_p: f32, // --min-p
    #[serde(default)]
    pub enable_top_n_sigma: bool,
    #[serde(default = "default_top_n_sigma")]
    pub top_n_sigma: f32, // --top-n-sigma
    #[serde(default)]
    pub enable_xtc: bool,
    #[serde(default = "default_xtc_probability")]
    pub xtc_probability: f32, // --xtc-probability
    #[serde(default = "default_xtc_threshold")]
    pub xtc_threshold: f32, // --xtc-threshold
    #[serde(default)]
    pub enable_typical_p: bool,
    #[serde(default = "default_typical_p")]
    pub typical_p: f32, // --typical-p
    #[serde(default)]
    pub enable_mirostat: bool,
    #[serde(default = "default_mirostat")]
    pub mirostat: i32, // --mirostat (0/1/2)
    #[serde(default = "default_mirostat_lr")]
    pub mirostat_lr: f32, // --mirostat-lr
    #[serde(default = "default_mirostat_ent")]
    pub mirostat_ent: f32, // --mirostat-ent
    #[serde(default)]
    pub enable_dynatemp: bool,
    #[serde(default = "default_dynatemp_range")]
    pub dynatemp_range: f32, // --dynatemp-range
    #[serde(default = "default_dynatemp_exp")]
    pub dynatemp_exp: f32, // --dynatemp-exp
    #[serde(default = "default_sampler_seq")]
    pub sampler_seq: String, // --sampler-seq (空不拼接)

    // ── 长上下文 / 提示缓存 ──
    #[serde(default = "default_cache_prompt")]
    pub cache_prompt: bool, // --cache-prompt / --no-cache-prompt
    #[serde(default = "default_cache_reuse")]
    pub cache_reuse: i64, // --cache-reuse (0 不拼接)
    #[serde(default = "default_context_shift")]
    pub context_shift: bool, // --context-shift

    // ── 结构化输出 ──
    #[serde(default = "default_json_schema")]
    pub json_schema: String, // --json-schema (空不拼接)
    #[serde(default = "default_grammar")]
    pub grammar: String, // --grammar (空不拼接)

    // ── API 安全 / 部署 ──
    #[serde(default = "default_api_key")]
    pub api_key: String, // --api-key (空不拼接)
    #[serde(default = "default_api_prefix")]
    pub api_prefix: String, // --api-prefix (空不拼接)
    #[serde(default = "default_cors_origins")]
    pub cors_origins: String, // --cors-origins (空不拼接)
    #[serde(default)]
    pub ssl_cert_file: PathBuf, // --ssl-cert-file (空不拼接)
    #[serde(default)]
    pub ssl_key_file: PathBuf, // --ssl-key-file (空不拼接)
    #[serde(default)]
    pub reuse_port: bool, // --reuse-port
    #[serde(default = "default_numa")]
    pub numa: String, // --numa (空不拼接)
    #[serde(default = "default_cpu_mask")]
    pub cpu_mask: String, // --cpu-mask (空不拼接, CPU 亲和性掩码)
    #[serde(default = "default_cpu_range")]
    pub cpu_range: String, // --cpu-range (空不拼接, CPU 亲和性范围)
    #[serde(default = "default_cpu_mask_batch")]
    pub cpu_mask_batch: String, // --cpu-mask-batch (空不拼接, 批量/提示处理阶段 CPU 掩码)
    #[serde(default = "default_cpu_range_batch")]
    pub cpu_range_batch: String, // --cpu-range-batch (空不拼接, 批量/提示处理阶段 CPU 范围)
    #[serde(default = "default_cache_ram_enabled")]
    pub cache_ram_enabled: bool, // --cache-ram 启用开关 (prompt cache 内存上限)
    #[serde(default = "default_cache_ram")]
    pub cache_ram: i32, // --cache-ram N (MiB, -1 不限, 0 禁用)
    #[serde(default = "default_no_host")]
    pub no_host: bool, // --no-host (绕过 host buffer 以使用额外缓冲区)
    // RoPE 缩放方式启用开关（关闭时不拼接 --rope-scaling，由模型自带配置决定）
    #[serde(default = "default_true")]
    pub enable_rope_scaling: bool,
    #[serde(default = "default_rope_scaling")]
    pub rope_scaling: String, // --rope-scaling {none,linear,yarn} (空不拼接)
    #[serde(default = "default_rope_scale")]
    pub rope_scale: f32, // --rope-scale N (上下文扩展倍数)
    #[serde(default = "default_rope_freq_base")]
    pub rope_freq_base: f32, // --rope-freq-base N (0 不拼接)
    #[serde(default = "default_rope_freq_scale")]
    pub rope_freq_scale: f32, // --rope-freq-scale N (0 不拼接)
    #[serde(default = "default_yarn_orig_ctx")]
    pub yarn_orig_ctx: usize, // --yarn-orig-ctx N (0 不拼接)
    #[serde(default = "default_yarn_ext_factor")]
    pub yarn_ext_factor: f32, // --yarn-ext-factor N (-1 不拼接)
    #[serde(default = "default_yarn_attn_factor")]
    pub yarn_attn_factor: f32, // --yarn-attn-factor N (-1 不拼接)
    #[serde(default = "default_yarn_beta_slow")]
    pub yarn_beta_slow: f32, // --yarn-beta-slow N (-1 不拼接)
    #[serde(default = "default_yarn_beta_fast")]
    pub yarn_beta_fast: f32, // --yarn-beta-fast N (-1 不拼接)
    #[serde(default = "default_frequency_penalty")]
    pub frequency_penalty: f32, // --frequency-penalty N (0 不拼接)
    #[serde(default = "default_repeat_last_n")]
    pub repeat_last_n: i64, // --repeat-last-n N (-1 不拼接)
    #[serde(default = "default_dry_multiplier")]
    pub dry_multiplier: f32, // --dry-multiplier N (0 不拼接 = 禁用)
    #[serde(default = "default_dry_base")]
    pub dry_base: f32, // --dry-base N
    #[serde(default = "default_dry_allowed_length")]
    pub dry_allowed_length: i64, // --dry-allowed-length N
    #[serde(default = "default_dry_penalty_last_n")]
    pub dry_penalty_last_n: i64, // --dry-penalty-last-n N
    #[serde(default = "default_dry_sequence_breaker")]
    pub dry_sequence_breaker: String, // --dry-sequence-breaker STRING (空不拼接)
    #[serde(default = "default_logit_bias")]
    pub logit_bias: String, // --logit-bias (如 EOS-inf, 空不拼接)
    #[serde(default = "default_lora_path")]
    pub lora_path: String, // --lora FNAME (逗号分隔多个, 空不拼接)
    #[serde(default = "default_lora_scaled")]
    pub lora_scaled: String, // --lora-scaled FNAME:SCALE,... (空不拼接)
    #[serde(default = "default_control_vector")]
    pub control_vector: String, // --control-vector FNAME (空不拼接)
    #[serde(default = "default_slot_save_path")]
    pub slot_save_path: String, // --slot-save-path PATH (空不拼接)
    #[serde(default = "default_sleep_idle_seconds")]
    pub sleep_idle_seconds: i64, // --sleep-idle-seconds N (-1 不拼接)
    #[serde(default = "default_threads_http")]
    pub threads_http: i64, // --threads-http N (-1 不拼接)
    #[serde(default = "default_metrics_enabled")]
    pub metrics_enabled: bool, // --metrics (Prometheus 指标端点)
    #[serde(default = "default_api_key_file")]
    pub api_key_file: String, // --api-key-file FNAME (空不拼接)
    #[serde(default = "default_check_tensors")]
    pub check_tensors: bool, // --check-tensors (加载时校验张量)
    #[serde(default = "default_override_kv")]
    pub override_kv: String, // --override-kv KEY=TYPE:VALUE,... (空不拼接)
    #[serde(default = "default_prio")]
    pub prio: i64, // --prio N (0 不拼接)
    #[serde(default = "default_true")]
    pub enable_warmup: bool,
    #[serde(default = "default_warmup_enabled")]
    pub warmup_enabled: bool, // --warmup / --no-warmup (关闭时发 --no-warmup)
    #[serde(default = "default_true")]
    pub enable_cont_batching: bool,
    #[serde(default = "default_cont_batching")]
    pub cont_batching: bool, // --cont-batching / --no-cont-batching (关闭时发 --no-)
    #[serde(default = "default_grammar_file")]
    pub grammar_file: String, // --grammar-file FNAME (空不拼接)
    #[serde(default = "default_json_schema_file")]
    pub json_schema_file: String, // --json-schema-file FILE (空不拼接)
    #[serde(default = "default_embeddings_enabled")]
    pub embeddings_enabled: bool, // --embeddings (嵌入模式)
    #[serde(default = "default_true")]
    pub enable_pooling: bool,
    #[serde(default = "default_pooling")]
    pub pooling: String, // --pooling {none,mean,cls,last,rank} (空不拼接)
    #[serde(default = "default_rerank_enabled")]
    pub rerank_enabled: bool, // --rerank / --reranking (重排模式)

    // 推测解码（Speculative Decoding）配置
    #[serde(default = "default_spec_type")]
    pub spec_type: String, // --spec-type
    #[serde(default = "default_spec_draft_n_max")]
    pub spec_draft_n_max: usize, // --spec-draft-n-max
    #[serde(default)]
    pub spec_draft_n_min: usize, // --spec-draft-n-min
    #[serde(default = "default_spec_draft_p_min")]
    pub spec_draft_p_min: f32, // --spec-draft-p-min
    #[serde(default = "default_spec_draft_p_split")]
    pub spec_draft_p_split: f32, // --spec-draft-p-split
    #[serde(default = "default_spec_draft_type_k")]
    pub spec_draft_type_k: String, // --spec-draft-type-k
    #[serde(default = "default_spec_draft_type_v")]
    pub spec_draft_type_v: String, // --spec-draft-type-v
    // draft-* 参数启用开关（关闭时忽略对应配置）
    #[serde(default)]
    pub enable_spec_draft_n_max: bool,
    #[serde(default)]
    pub enable_spec_draft_n_min: bool,
    #[serde(default)]
    pub enable_spec_draft_p_min: bool,
    #[serde(default)]
    pub enable_spec_draft_p_split: bool,
    #[serde(default)]
    pub enable_spec_draft_type_k: bool,
    #[serde(default)]
    pub enable_spec_draft_type_v: bool,
    // llama.cpp 1.1.0 新增
    #[serde(default)]
    pub enable_spec_draft_n_ubatch: bool,
    #[serde(default = "default_spec_draft_n_ubatch")]
    pub spec_draft_n_ubatch: usize, // --spec-draft-n-ubatch
    #[serde(default)]
    pub enable_spec_draft_sampling: bool,
    #[serde(default = "default_spec_draft_sampling")]
    pub spec_draft_sampling: String, // --spec-draft-sampling {greedy,probabilistic}
    // ngram 各类型独立参数（size-n / size-m / min-hits）
    #[serde(default = "default_spec_ngram_size_n")]
    pub spec_ngram_simple_size_n: usize, // --spec-ngram-simple-size-n
    #[serde(default = "default_spec_ngram_size_m")]
    pub spec_ngram_simple_size_m: usize, // --spec-ngram-simple-size-m
    #[serde(default = "default_spec_ngram_min_hits")]
    pub spec_ngram_simple_min_hits: usize, // --spec-ngram-simple-min-hits
    #[serde(default = "default_spec_ngram_size_n")]
    pub spec_ngram_map_k_size_n: usize, // --spec-ngram-map-k-size-n
    #[serde(default = "default_spec_ngram_size_m")]
    pub spec_ngram_map_k_size_m: usize, // --spec-ngram-map-k-size-m
    #[serde(default = "default_spec_ngram_min_hits")]
    pub spec_ngram_map_k_min_hits: usize, // --spec-ngram-map-k-min-hits
    #[serde(default = "default_spec_ngram_size_n")]
    pub spec_ngram_map_k4v_size_n: usize, // --spec-ngram-map-k4v-size-n
    #[serde(default = "default_spec_ngram_size_m")]
    pub spec_ngram_map_k4v_size_m: usize, // --spec-ngram-map-k4v-size-m
    #[serde(default = "default_spec_ngram_min_hits")]
    pub spec_ngram_map_k4v_min_hits: usize, // --spec-ngram-map-k4v-min-hits
    // ngram-mod 专用参数
    #[serde(default = "default_spec_ngram_mod_n_min")]
    pub spec_ngram_mod_n_min: usize, // --spec-ngram-mod-n-min
    #[serde(default = "default_spec_ngram_mod_n_max")]
    pub spec_ngram_mod_n_max: usize, // --spec-ngram-mod-n-max
    #[serde(default = "default_spec_ngram_mod_n_match")]
    pub spec_ngram_mod_n_match: usize, // --spec-ngram-mod-n-match

    // KV 缓存配置
    pub kv_offload: bool,
    pub cache_type_k: String,
    pub cache_type_v: String,
    // K/V 缓存类型启用开关（勾选时同时拼接 --cache-type-k 与 --cache-type-v）
    #[serde(default)]
    pub enable_cache_type_kv: bool,
    // llama.cpp 1.1.0 新增：MoE 专家缓存
    #[serde(default)]
    pub enable_moe_cache_mib: bool,
    #[serde(default = "default_moe_cache_mib")]
    pub moe_cache_mib: f64, // --moe-cache-mib
    #[serde(default)]
    pub enable_moe_cache_cpu_share: bool,
    #[serde(default = "default_moe_cache_cpu_share")]
    pub moe_cache_cpu_share: f64, // --moe-cache-cpu-share
    // llama.cpp 1.1.0 新增：结构化日志与多分片 GGUF
    #[serde(default)]
    pub log_jsonl: bool, // --log-jsonl
    #[serde(default)]
    pub shard: String, // --shard FNAME,... (空不拼接)
    pub kv_unified: bool, // --kv-unified
    #[serde(default)]
    pub swa_full: bool, // --swa-full
    #[serde(default = "default_kv_cache_ratio")]
    pub kv_cache_ratio: f32, // KV 缓存比例 (不拼接启动命令)
    #[serde(default = "default_ctx_checkpoints")]
    pub ctx_checkpoints: usize, // --ctx-checkpoints
    #[serde(default = "default_checkpoint_min_step")]
    pub checkpoint_min_step: usize, // --ctx-checkpoints

    // ── KVMem（仅 llama-kvmem-server 生效，标准 llama-server 会因未知参数启动失败）──
    #[serde(default = "default_kvmem_enabled")]
    pub kvmem_enabled: bool, // --kvmem / --no-kvmem
    #[serde(default = "default_kvmem_trace")]
    pub kvmem_trace: bool, // --kvmem-trace / --no-kvmem-trace
    #[serde(default = "default_kvmem_budget")]
    pub kvmem_budget: i64, // --kvmem-budget (0 = n_ctx)
    #[serde(default = "default_kvmem_block_tokens")]
    pub kvmem_block_tokens: i64, // --kvmem-block-tokens
    #[serde(default = "default_kvmem_sink_tokens")]
    pub kvmem_sink_tokens: i64, // --kvmem-sink-tokens (0 = 1 块)
    #[serde(default = "default_kvmem_gen_reserve")]
    pub kvmem_gen_reserve: i64, // --kvmem-gen-reserve
    #[serde(default = "default_kvmem_gpu_ratio")]
    pub kvmem_gpu_ratio: f32, // --kvmem-gpu-ratio
    #[serde(default = "default_kvmem_cpu_gb")]
    pub kvmem_cpu_gb: f64, // --kvmem-cpu-gb (0 = 关闭)
    #[serde(default = "default_kvmem_nvme_gb")]
    pub kvmem_nvme_gb: f64, // --kvmem-nvme-gb (0 = 关闭)
    #[serde(default = "default_kvmem_recent_tokens")]
    pub kvmem_recent_tokens: i64, // --kvmem-recent-tokens
    #[serde(default = "default_kvmem_method")]
    pub kvmem_method: String, // --kvmem-method (recency | retrieval)
    #[serde(default = "default_kvmem_query_last")]
    pub kvmem_query_last: i64, // --kvmem-query-last
    #[serde(default = "default_kvmem_query_max_tokens")]
    pub kvmem_query_max_tokens: i64, // --kvmem-query-max-tokens
    #[serde(default = "default_kvmem_query_replay")]
    pub kvmem_query_replay: String, // --kvmem-query-replay (legacy | auto)
    #[serde(default = "default_kvmem_query_policy")]
    pub kvmem_query_policy: String, // --kvmem-query-policy (legacy | user)
    #[serde(default = "default_kvmem_mtp_state")]
    pub kvmem_mtp_state: String, // --kvmem-mtp-state (snapshots | auto | replay)
    #[serde(default = "default_kvmem_nvme_dir")]
    pub kvmem_nvme_dir: String, // --kvmem-nvme-dir (空 = 不拼接)
    #[serde(default = "default_kvmem_harvest_v")]
    pub kvmem_harvest_v: bool, // --kvmem-harvest-v
    #[serde(default = "default_kvmem_raw_k_nvme")]
    pub kvmem_raw_k_nvme: bool, // --kvmem-raw-k-nvme (需 kvmem_nvme_gb > 0)
    #[serde(default = "default_kv_dtype")]
    pub kv_dtype: String, // --kv-dtype (KVMem 下 K/V 统一类型)
    #[serde(default = "default_spec_kv_dtype")]
    pub spec_kv_dtype: String, // --spec-kv-dtype (MTP K/V 类型)

    // GPU 与设备分配
    pub gpu_layers_mode: GpuLayersMode,
    // 独立启用开关（默认开启，关闭时不拼接 --gpu-layers）
    #[serde(default = "default_true")]
    pub enable_gpu_layers: bool,
    pub split_mode: String,
    pub tensor_split: String,
    pub cpu_moe: bool,
    pub n_cpu_moe: usize,
    // 前 N 层 dense FFN 权重保留在 CPU（dense 模型；MoE 专家权重用 n_cpu_moe）
    #[serde(default)]
    pub n_cpu_ffn: usize,
    #[serde(default)]
    pub override_tensor: String, // --override-tensor
    // 高级
    pub verbose: bool,
    // 离线模式
    #[serde(default)]
    pub offline_mode: bool,

    // RPC 模式
    pub rpc_mode: bool,
    pub rpc_endpoints: String,

    // 模型与 RPC 配置
    #[serde(default)]
    pub model_path: PathBuf,
    #[serde(default)]
    pub mmproj_path: PathBuf,
    // ── 多模态（mmproj / mtmd / video）──
    #[serde(default = "default_true")]
    pub enable_mmproj_auto: bool,
    #[serde(default = "default_mmproj_auto")]
    pub mmproj_auto: String,
    #[serde(default = "default_true")]
    pub enable_mmproj_offload: bool,
    #[serde(default = "default_mmproj_offload")]
    pub mmproj_offload: bool,
    #[serde(default = "default_mmproj_device")]
    pub mmproj_device: String,
    #[serde(default = "default_image_min_tokens")]
    pub image_min_tokens: i64,
    #[serde(default = "default_image_max_tokens")]
    pub image_max_tokens: i64,
    #[serde(default = "default_mtmd_batch_max_tokens")]
    pub mtmd_batch_max_tokens: usize,
    #[serde(default = "default_video_fps")]
    pub video_fps: f32,
    #[serde(default = "default_video_timestamp_interval")]
    pub video_timestamp_interval: usize,
    #[serde(default)]
    pub video_ffmpeg_dir: String,
    #[serde(default)]
    pub dflash_path: PathBuf,
    #[serde(default)]
    pub model_dir: PathBuf,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub rpc_threads: usize,
    #[serde(default)]
    pub rpc_device: String,
    #[serde(default)]
    pub rpc_cache: bool,

    // 网页客户端开关
    #[serde(default = "default_web_ui_enabled")]
    pub web_ui_enabled: bool,
    // 网页客户端静态文件目录（--path；留空用 llama-server 内置 Web UI）
    #[serde(default)]
    pub static_path: String,

    // 日志时间戳外层启用开关（未勾选时不拼接 --log-timestamps / --no-log-timestamps）
    #[serde(default = "default_true")]
    pub enable_log_timestamps: bool,
    // 原生日志时间戳
    #[serde(default = "default_log_timestamps")]
    pub log_timestamps: bool,

    // 日志级别（0=generic 1=error 2=warning 3=info 4=trace 5=debug）
    #[serde(default = "default_log_verbosity")]
    pub log_verbosity: usize,

    // 会话超时（秒）
    #[serde(default = "default_session_timeout")]
    pub session_timeout: usize,

    // 思考与会话（enable 开关：默认开启，关闭时不拼接对应参数）
    #[serde(default = "default_true")]
    pub enable_reasoning: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_format: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_effort: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_budget: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_preserve: bool,
    #[serde(default = "default_reasoning")]
    pub reasoning: String, // --reasoning: auto/on/off
    #[serde(default = "default_reasoning_format")]
    pub reasoning_format: String, // --reasoning-format
    #[serde(default = "default_reasoning_effort")]
    pub reasoning_effort: String, // --reasoning-effort：纯字符串值（如 high）
    #[serde(default = "default_reasoning_budget")]
    pub reasoning_budget: i32, // --reasoning-budget: -1 = 不限制
    #[serde(default = "default_true")]
    pub reasoning_preserve: bool, // --reasoning-preserve / --no-reasoning-preserve
    // --jinja 外层启用开关（未勾选时不拼接 --jinja / --no-jinja）
    #[serde(default = "default_true")]
    pub enable_jinja: bool,
    #[serde(default = "default_jinja_enabled")]
    pub jinja_enabled: bool, // --jinja / --no-jinja
    #[serde(default)]
    pub chat_template: String, // --chat-template（Jinja 模板文本）
    #[serde(default)]
    pub chat_template_file: PathBuf, // --chat-template-file（Jinja 模板文件）
    #[serde(default)]
    pub rocm_gpu_target: String, // --rocm-gpu-target

    // MCP 管理（llama.cpp --mcp-servers-config）
    #[serde(default)]
    pub mcp_enabled: bool, // MCP 功能总开关（无启用 server 时不拼接参数）
    #[serde(default)]
    pub mcp_server_states: std::collections::BTreeMap<String, bool>, // 每个 MCP server 的启用状态（按名称）

    // 预设颜色徽标（十六进制，如 #E6324B；空 = 使用默认主题色轮播）
    #[serde(default)]
    pub color: String,

    // 外部引入标记（通过分享码导入的预设 = true；用于列表显示"引入"标签
    // 与"配置"按钮；配置完成后保留标记，配置内容可随时再改。不进分享码）
    #[serde(default)]
    pub imported: bool,

    // 引入时的依赖声明 JSON（ShareDecl 序列化；感叹号阅读窗口用。不进分享码）
    #[serde(default)]
    pub imported_decl: Option<String>,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            name: String::new(),
            host: "127.0.0.1".to_string(),
            port: 9931,
            parallel_slots: -1,
            context: 4,       // 4k = 4096
            batch_size: 2.0,  // 2k = 2048
            ubatch_size: 0.5, // 0.5k = 512
            temperature: 0.8,
            top_p: 0.95,
            top_k: 40,
            repeat_penalty: 1.1,
            presence_penalty: 0.0,
            enable_batch_size: false,
            enable_ubatch_size: false,
            enable_session_timeout: false,
            enable_temperature: false,
            enable_top_p: false,
            enable_top_k: false,
            enable_repeat_penalty: false,
            enable_presence_penalty: false,
            enable_flash_attn: true,
            flash_attn: default_flash_attn(),
            enable_fit: true,
            fit: default_fit(),
            fit_target: default_fit_target(),
            fit_ctx: default_fit_ctx(),
            enable_fit_target: false,
            enable_fit_ctx: false,
            enable_load_mode: true,
            enable_cache_prompt: true,
            enable_cache_reuse: true,
            enable_context_shift: false,
            enable_kv_offload: true,
            enable_kv_unified: false,
            enable_ctx_checkpoints: false,
            enable_checkpoint_min_step: false,
            load_mode: default_load_mode(),
            enable_tensor_read_lazy: false,
            enable_split_mode: false,
            enable_override_tensor: false,
            enable_numa: false,
            enable_cpu_mask: false,
            enable_cpu_range: false,
            enable_cpu_mask_batch: false,
            enable_cpu_range_batch: false,
            enable_main_gpu: false,
            tensor_read_lazy: default_tensor_read_lazy(),
            threads: default_threads(),
            threads_batch: default_threads_batch(),
            n_predict: default_n_predict(),
            keep: default_keep_tokens(),
            seed: default_seed(),
            main_gpu: default_main_gpu(),
            device: String::new(),
            enable_min_p: false,
            min_p: default_min_p(),
            enable_top_n_sigma: false,
            top_n_sigma: default_top_n_sigma(),
            enable_xtc: false,
            xtc_probability: default_xtc_probability(),
            xtc_threshold: default_xtc_threshold(),
            enable_typical_p: false,
            typical_p: default_typical_p(),
            enable_mirostat: false,
            mirostat: default_mirostat(),
            mirostat_lr: default_mirostat_lr(),
            mirostat_ent: default_mirostat_ent(),
            enable_dynatemp: false,
            dynatemp_range: default_dynatemp_range(),
            dynatemp_exp: default_dynatemp_exp(),
            sampler_seq: default_sampler_seq(),
            cache_prompt: default_cache_prompt(),
            cache_reuse: default_cache_reuse(),
            context_shift: default_context_shift(),
            json_schema: default_json_schema(),
            grammar: default_grammar(),
            api_key: default_api_key(),
            api_prefix: default_api_prefix(),
            cors_origins: default_cors_origins(),
            ssl_cert_file: PathBuf::new(),
            ssl_key_file: PathBuf::new(),
            reuse_port: false,
            numa: default_numa(),
            cpu_mask: default_cpu_mask(),
            cpu_range: default_cpu_range(),
            cpu_mask_batch: default_cpu_mask_batch(),
            cpu_range_batch: default_cpu_range_batch(),
            cache_ram_enabled: default_cache_ram_enabled(),
            cache_ram: default_cache_ram(),
            no_host: default_no_host(),
            enable_rope_scaling: false,
            rope_scaling: default_rope_scaling(),
            rope_scale: default_rope_scale(),
            rope_freq_base: default_rope_freq_base(),
            rope_freq_scale: default_rope_freq_scale(),
            yarn_orig_ctx: default_yarn_orig_ctx(),
            yarn_ext_factor: default_yarn_ext_factor(),
            yarn_attn_factor: default_yarn_attn_factor(),
            yarn_beta_slow: default_yarn_beta_slow(),
            yarn_beta_fast: default_yarn_beta_fast(),
            frequency_penalty: default_frequency_penalty(),
            repeat_last_n: default_repeat_last_n(),
            dry_multiplier: default_dry_multiplier(),
            dry_base: default_dry_base(),
            dry_allowed_length: default_dry_allowed_length(),
            dry_penalty_last_n: default_dry_penalty_last_n(),
            dry_sequence_breaker: default_dry_sequence_breaker(),
            logit_bias: default_logit_bias(),
            lora_path: default_lora_path(),
            lora_scaled: default_lora_scaled(),
            control_vector: default_control_vector(),
            slot_save_path: default_slot_save_path(),
            sleep_idle_seconds: default_sleep_idle_seconds(),
            threads_http: default_threads_http(),
            metrics_enabled: default_metrics_enabled(),
            api_key_file: default_api_key_file(),
            check_tensors: default_check_tensors(),
            override_kv: default_override_kv(),
            prio: default_prio(),
            enable_warmup: true,
            warmup_enabled: default_warmup_enabled(),
            enable_cont_batching: true,
            cont_batching: default_cont_batching(),
            grammar_file: default_grammar_file(),
            json_schema_file: default_json_schema_file(),
            embeddings_enabled: default_embeddings_enabled(),
            enable_pooling: false,
            pooling: default_pooling(),
            rerank_enabled: default_rerank_enabled(),
            spec_type: default_spec_type(),
            spec_draft_n_max: default_spec_draft_n_max(),
            enable_spec_draft_n_max: false,
            spec_draft_n_min: 0,
            spec_draft_p_min: default_spec_draft_p_min(),
            spec_draft_p_split: default_spec_draft_p_split(),
            spec_draft_type_k: default_spec_draft_type_k(),
            spec_draft_type_v: default_spec_draft_type_v(),
            enable_spec_draft_n_min: false,
            enable_spec_draft_p_min: false,
            enable_spec_draft_p_split: false,
            enable_spec_draft_type_k: false,
            enable_spec_draft_type_v: false,
            enable_spec_draft_n_ubatch: false,
            spec_draft_n_ubatch: default_spec_draft_n_ubatch(),
            enable_spec_draft_sampling: false,
            spec_draft_sampling: default_spec_draft_sampling(),
            spec_ngram_simple_size_n: default_spec_ngram_size_n(),
            spec_ngram_simple_size_m: default_spec_ngram_size_m(),
            spec_ngram_simple_min_hits: default_spec_ngram_min_hits(),
            spec_ngram_map_k_size_n: default_spec_ngram_size_n(),
            spec_ngram_map_k_size_m: default_spec_ngram_size_m(),
            spec_ngram_map_k_min_hits: default_spec_ngram_min_hits(),
            spec_ngram_map_k4v_size_n: default_spec_ngram_size_n(),
            spec_ngram_map_k4v_size_m: default_spec_ngram_size_m(),
            spec_ngram_map_k4v_min_hits: default_spec_ngram_min_hits(),
            spec_ngram_mod_n_min: default_spec_ngram_mod_n_min(),
            spec_ngram_mod_n_max: default_spec_ngram_mod_n_max(),
            spec_ngram_mod_n_match: default_spec_ngram_mod_n_match(),
            kv_offload: true,
            cache_type_k: "q8_0".to_string(),
            cache_type_v: "q8_0".to_string(),
            enable_cache_type_kv: false,
            enable_moe_cache_mib: false,
            moe_cache_mib: default_moe_cache_mib(),
            enable_moe_cache_cpu_share: false,
            moe_cache_cpu_share: default_moe_cache_cpu_share(),
            log_jsonl: false,
            shard: String::new(),
            kv_unified: false,
            swa_full: false,
            kv_cache_ratio: default_kv_cache_ratio(),
            ctx_checkpoints: default_ctx_checkpoints(),
            checkpoint_min_step: default_checkpoint_min_step(),
            // KVMem
            kvmem_enabled: default_kvmem_enabled(),
            kvmem_trace: default_kvmem_trace(),
            kvmem_budget: default_kvmem_budget(),
            kvmem_block_tokens: default_kvmem_block_tokens(),
            kvmem_sink_tokens: default_kvmem_sink_tokens(),
            kvmem_gen_reserve: default_kvmem_gen_reserve(),
            kvmem_gpu_ratio: default_kvmem_gpu_ratio(),
            kvmem_cpu_gb: default_kvmem_cpu_gb(),
            kvmem_nvme_gb: default_kvmem_nvme_gb(),
            kvmem_recent_tokens: default_kvmem_recent_tokens(),
            kvmem_method: default_kvmem_method(),
            kvmem_query_last: default_kvmem_query_last(),
            kvmem_query_max_tokens: default_kvmem_query_max_tokens(),
            kvmem_query_replay: default_kvmem_query_replay(),
            kvmem_query_policy: default_kvmem_query_policy(),
            kvmem_mtp_state: default_kvmem_mtp_state(),
            kvmem_nvme_dir: default_kvmem_nvme_dir(),
            kvmem_harvest_v: default_kvmem_harvest_v(),
            kvmem_raw_k_nvme: default_kvmem_raw_k_nvme(),
            kv_dtype: default_kv_dtype(),
            spec_kv_dtype: default_spec_kv_dtype(),
            gpu_layers_mode: GpuLayersMode::All,
            enable_gpu_layers: true,
            split_mode: "none".to_string(),
            tensor_split: "".to_string(),
            cpu_moe: false,
            n_cpu_moe: 0,
            n_cpu_ffn: 0,
            override_tensor: String::new(),
            verbose: false,
            offline_mode: false,
            rpc_mode: false,
            rpc_endpoints: "127.0.0.1:50052".to_string(),
            model_path: PathBuf::new(),
            mmproj_path: PathBuf::new(),
            // 多模态
            enable_mmproj_auto: true,
            mmproj_auto: default_mmproj_auto(),
            enable_mmproj_offload: true,
            mmproj_offload: default_mmproj_offload(),
            mmproj_device: default_mmproj_device(),
            image_min_tokens: default_image_min_tokens(),
            image_max_tokens: default_image_max_tokens(),
            mtmd_batch_max_tokens: default_mtmd_batch_max_tokens(),
            video_fps: default_video_fps(),
            video_timestamp_interval: default_video_timestamp_interval(),
            video_ffmpeg_dir: String::new(),
            dflash_path: PathBuf::new(),
            model_dir: PathBuf::new(),
            alias: String::new(),
            rpc_threads: 8,
            rpc_device: String::new(),
            rpc_cache: false,
            web_ui_enabled: default_web_ui_enabled(),
            static_path: String::new(),
            enable_log_timestamps: true,
            log_timestamps: default_log_timestamps(),
            log_verbosity: default_log_verbosity(),
            session_timeout: default_session_timeout(),
            enable_reasoning: true,
            enable_reasoning_format: true,
            enable_reasoning_effort: true,
            enable_reasoning_budget: false,
            enable_reasoning_preserve: true,
            reasoning: default_reasoning(),
            reasoning_format: default_reasoning_format(),
            reasoning_effort: default_reasoning_effort(),
            reasoning_budget: default_reasoning_budget(),
            reasoning_preserve: true,
            enable_jinja: true,
            jinja_enabled: default_jinja_enabled(),
            chat_template: String::new(),
            chat_template_file: PathBuf::new(),
            rocm_gpu_target: default_rocm_gpu_target(),
            mcp_enabled: false,
            mcp_server_states: std::collections::BTreeMap::new(),
            color: String::new(),
            imported: false,
            imported_decl: None,
        }
    }
}

impl Preset {
    /// 生成适合跨设备分享/参数导出的脱敏副本：
    /// 保留全部推理/服务/KVMem/多模态/采样/MCP 开关等可迁移配置（及色标），
    /// 仅剥离本机绑定的模型文件路径与本地导入元信息。
    pub fn sanitized_for_share(&self) -> Self {
        let mut p = self.clone();
        p.name.clear();
        p.model_path = PathBuf::new();
        p.mmproj_path = PathBuf::new();
        p.dflash_path = PathBuf::new();
        p.model_dir = PathBuf::new();
        p.imported = false;
        p.imported_decl = None;
        p
    }

    /// 从当前 AppSettings 创建预设快照
    pub fn from_settings(settings: &AppSettings, name: String) -> Self {
        Self {
            name,
            host: settings.host.clone(),
            port: settings.port,
            parallel_slots: settings.parallel_slots,
            context: settings.context,
            batch_size: settings.batch_size,
            ubatch_size: settings.ubatch_size,
            temperature: settings.temperature,
            top_p: settings.top_p,
            top_k: settings.top_k,
            repeat_penalty: settings.repeat_penalty,
            presence_penalty: settings.presence_penalty,
            enable_batch_size: settings.enable_batch_size,
            enable_ubatch_size: settings.enable_ubatch_size,
            enable_session_timeout: settings.enable_session_timeout,
            enable_temperature: settings.enable_temperature,
            enable_top_p: settings.enable_top_p,
            enable_top_k: settings.enable_top_k,
            enable_repeat_penalty: settings.enable_repeat_penalty,
            enable_presence_penalty: settings.enable_presence_penalty,
            enable_flash_attn: settings.enable_flash_attn,
            flash_attn: settings.flash_attn.clone(),
            enable_fit: settings.enable_fit,
            fit: settings.fit.clone(),
            fit_target: settings.fit_target.clone(),
            fit_ctx: settings.fit_ctx,
            enable_fit_target: settings.enable_fit_target,
            enable_fit_ctx: settings.enable_fit_ctx,
            enable_load_mode: settings.enable_load_mode,
            enable_cache_prompt: settings.enable_cache_prompt,
            enable_cache_reuse: settings.enable_cache_reuse,
            enable_context_shift: settings.enable_context_shift,
            enable_kv_offload: settings.enable_kv_offload,
            enable_kv_unified: settings.enable_kv_unified,
            enable_ctx_checkpoints: settings.enable_ctx_checkpoints,
            enable_checkpoint_min_step: settings.enable_checkpoint_min_step,
            load_mode: settings.load_mode.clone(),
            enable_tensor_read_lazy: settings.enable_tensor_read_lazy,
            enable_split_mode: settings.enable_split_mode,
            enable_override_tensor: settings.enable_override_tensor,
            enable_numa: settings.enable_numa,
            enable_cpu_mask: settings.enable_cpu_mask,
            enable_cpu_range: settings.enable_cpu_range,
            enable_cpu_mask_batch: settings.enable_cpu_mask_batch,
            enable_cpu_range_batch: settings.enable_cpu_range_batch,
            enable_main_gpu: settings.enable_main_gpu,
            tensor_read_lazy: settings.tensor_read_lazy.clone(),
            threads: settings.threads,
            threads_batch: settings.threads_batch,
            n_predict: settings.n_predict,
            keep: settings.keep,
            seed: settings.seed,
            main_gpu: settings.main_gpu,
            device: settings.device.clone(),
            enable_min_p: settings.enable_min_p,
            min_p: settings.min_p,
            enable_top_n_sigma: settings.enable_top_n_sigma,
            top_n_sigma: settings.top_n_sigma,
            enable_xtc: settings.enable_xtc,
            xtc_probability: settings.xtc_probability,
            xtc_threshold: settings.xtc_threshold,
            enable_typical_p: settings.enable_typical_p,
            typical_p: settings.typical_p,
            enable_mirostat: settings.enable_mirostat,
            mirostat: settings.mirostat,
            mirostat_lr: settings.mirostat_lr,
            mirostat_ent: settings.mirostat_ent,
            enable_dynatemp: settings.enable_dynatemp,
            dynatemp_range: settings.dynatemp_range,
            dynatemp_exp: settings.dynatemp_exp,
            sampler_seq: settings.sampler_seq.clone(),
            cache_prompt: settings.cache_prompt,
            cache_reuse: settings.cache_reuse,
            context_shift: settings.context_shift,
            json_schema: settings.json_schema.clone(),
            grammar: settings.grammar.clone(),
            api_key: settings.api_key.clone(),
            api_prefix: settings.api_prefix.clone(),
            cors_origins: settings.cors_origins.clone(),
            ssl_cert_file: settings.ssl_cert_file.clone(),
            ssl_key_file: settings.ssl_key_file.clone(),
            reuse_port: settings.reuse_port,
            numa: settings.numa.clone(),
            cpu_mask: settings.cpu_mask.clone(),
            cpu_range: settings.cpu_range.clone(),
            cpu_mask_batch: settings.cpu_mask_batch.clone(),
            cpu_range_batch: settings.cpu_range_batch.clone(),
            cache_ram_enabled: settings.cache_ram_enabled,
            cache_ram: settings.cache_ram,
            no_host: settings.no_host,
            enable_rope_scaling: settings.enable_rope_scaling,
            rope_scaling: settings.rope_scaling.clone(),
            rope_scale: settings.rope_scale,
            rope_freq_base: settings.rope_freq_base,
            rope_freq_scale: settings.rope_freq_scale,
            yarn_orig_ctx: settings.yarn_orig_ctx,
            yarn_ext_factor: settings.yarn_ext_factor,
            yarn_attn_factor: settings.yarn_attn_factor,
            yarn_beta_slow: settings.yarn_beta_slow,
            yarn_beta_fast: settings.yarn_beta_fast,
            frequency_penalty: settings.frequency_penalty,
            repeat_last_n: settings.repeat_last_n,
            dry_multiplier: settings.dry_multiplier,
            dry_base: settings.dry_base,
            dry_allowed_length: settings.dry_allowed_length,
            dry_penalty_last_n: settings.dry_penalty_last_n,
            dry_sequence_breaker: settings.dry_sequence_breaker.clone(),
            logit_bias: settings.logit_bias.clone(),
            lora_path: settings.lora_path.clone(),
            lora_scaled: settings.lora_scaled.clone(),
            control_vector: settings.control_vector.clone(),
            slot_save_path: settings.slot_save_path.clone(),
            sleep_idle_seconds: settings.sleep_idle_seconds,
            threads_http: settings.threads_http,
            metrics_enabled: settings.metrics_enabled,
            api_key_file: settings.api_key_file.clone(),
            check_tensors: settings.check_tensors,
            override_kv: settings.override_kv.clone(),
            prio: settings.prio,
            enable_warmup: settings.enable_warmup,
            warmup_enabled: settings.warmup_enabled,
            enable_cont_batching: settings.enable_cont_batching,
            cont_batching: settings.cont_batching,
            grammar_file: settings.grammar_file.clone(),
            json_schema_file: settings.json_schema_file.clone(),
            embeddings_enabled: settings.embeddings_enabled,
            enable_pooling: settings.enable_pooling,
            pooling: settings.pooling.clone(),
            rerank_enabled: settings.rerank_enabled,
            spec_type: settings.spec_type.clone(),
            spec_draft_n_max: settings.spec_draft_n_max,
            enable_spec_draft_n_max: settings.enable_spec_draft_n_max,
            spec_draft_n_min: settings.spec_draft_n_min,
            spec_draft_p_min: settings.spec_draft_p_min,
            spec_draft_p_split: settings.spec_draft_p_split,
            spec_draft_type_k: settings.spec_draft_type_k.clone(),
            spec_draft_type_v: settings.spec_draft_type_v.clone(),
            enable_spec_draft_n_min: settings.enable_spec_draft_n_min,
            enable_spec_draft_p_min: settings.enable_spec_draft_p_min,
            enable_spec_draft_p_split: settings.enable_spec_draft_p_split,
            enable_spec_draft_type_k: settings.enable_spec_draft_type_k,
            enable_spec_draft_type_v: settings.enable_spec_draft_type_v,
            enable_spec_draft_n_ubatch: settings.enable_spec_draft_n_ubatch,
            spec_draft_n_ubatch: settings.spec_draft_n_ubatch,
            enable_spec_draft_sampling: settings.enable_spec_draft_sampling,
            spec_draft_sampling: settings.spec_draft_sampling.clone(),
            spec_ngram_simple_size_n: settings.spec_ngram_simple_size_n,
            spec_ngram_simple_size_m: settings.spec_ngram_simple_size_m,
            spec_ngram_simple_min_hits: settings.spec_ngram_simple_min_hits,
            spec_ngram_map_k_size_n: settings.spec_ngram_map_k_size_n,
            spec_ngram_map_k_size_m: settings.spec_ngram_map_k_size_m,
            spec_ngram_map_k_min_hits: settings.spec_ngram_map_k_min_hits,
            spec_ngram_map_k4v_size_n: settings.spec_ngram_map_k4v_size_n,
            spec_ngram_map_k4v_size_m: settings.spec_ngram_map_k4v_size_m,
            spec_ngram_map_k4v_min_hits: settings.spec_ngram_map_k4v_min_hits,
            spec_ngram_mod_n_min: settings.spec_ngram_mod_n_min,
            spec_ngram_mod_n_max: settings.spec_ngram_mod_n_max,
            spec_ngram_mod_n_match: settings.spec_ngram_mod_n_match,
            kv_offload: settings.kv_offload,
            cache_type_k: settings.cache_type_k.clone(),
            cache_type_v: settings.cache_type_v.clone(),
            enable_cache_type_kv: settings.enable_cache_type_kv,
            enable_moe_cache_mib: settings.enable_moe_cache_mib,
            moe_cache_mib: settings.moe_cache_mib,
            enable_moe_cache_cpu_share: settings.enable_moe_cache_cpu_share,
            moe_cache_cpu_share: settings.moe_cache_cpu_share,
            log_jsonl: settings.log_jsonl,
            shard: settings.shard.clone(),
            kv_unified: settings.kv_unified,
            swa_full: settings.swa_full,
            kv_cache_ratio: settings.kv_cache_ratio,
            ctx_checkpoints: settings.ctx_checkpoints,
            checkpoint_min_step: settings.checkpoint_min_step,
            // KVMem
            kvmem_enabled: settings.kvmem_enabled,
            kvmem_trace: settings.kvmem_trace,
            kvmem_budget: settings.kvmem_budget,
            kvmem_block_tokens: settings.kvmem_block_tokens,
            kvmem_sink_tokens: settings.kvmem_sink_tokens,
            kvmem_gen_reserve: settings.kvmem_gen_reserve,
            kvmem_gpu_ratio: settings.kvmem_gpu_ratio,
            kvmem_cpu_gb: settings.kvmem_cpu_gb,
            kvmem_nvme_gb: settings.kvmem_nvme_gb,
            kvmem_recent_tokens: settings.kvmem_recent_tokens,
            kvmem_method: settings.kvmem_method.clone(),
            kvmem_query_last: settings.kvmem_query_last,
            kvmem_query_max_tokens: settings.kvmem_query_max_tokens,
            kvmem_query_replay: settings.kvmem_query_replay.clone(),
            kvmem_query_policy: settings.kvmem_query_policy.clone(),
            kvmem_mtp_state: settings.kvmem_mtp_state.clone(),
            kvmem_nvme_dir: settings.kvmem_nvme_dir.clone(),
            kvmem_harvest_v: settings.kvmem_harvest_v,
            kvmem_raw_k_nvme: settings.kvmem_raw_k_nvme,
            kv_dtype: settings.kv_dtype.clone(),
            spec_kv_dtype: settings.spec_kv_dtype.clone(),
            gpu_layers_mode: settings.gpu_layers_mode,
            enable_gpu_layers: settings.enable_gpu_layers,
            split_mode: settings.split_mode.clone(),
            tensor_split: settings.tensor_split.clone(),
            cpu_moe: settings.cpu_moe,
            n_cpu_moe: settings.n_cpu_moe,
            n_cpu_ffn: settings.n_cpu_ffn,
            override_tensor: settings.override_tensor.clone(),
            verbose: settings.verbose,
            offline_mode: settings.offline_mode,
            rpc_mode: settings.rpc_mode,
            rpc_endpoints: settings.rpc_endpoints.clone(),
            model_path: settings.model_path.clone(),
            mmproj_path: settings.mmproj_path.clone(),
            enable_mmproj_auto: settings.enable_mmproj_auto,
            mmproj_auto: settings.mmproj_auto.clone(),
            enable_mmproj_offload: settings.enable_mmproj_offload,
            mmproj_offload: settings.mmproj_offload,
            mmproj_device: settings.mmproj_device.clone(),
            image_min_tokens: settings.image_min_tokens,
            image_max_tokens: settings.image_max_tokens,
            mtmd_batch_max_tokens: settings.mtmd_batch_max_tokens,
            video_fps: settings.video_fps,
            video_timestamp_interval: settings.video_timestamp_interval,
            video_ffmpeg_dir: settings.video_ffmpeg_dir.clone(),
            dflash_path: settings.dflash_path.clone(),
            model_dir: settings.model_dir.clone(),
            alias: settings.alias.clone(),
            rpc_threads: settings.rpc_threads,
            rpc_device: settings.rpc_device.clone(),
            rpc_cache: settings.rpc_cache,
            web_ui_enabled: settings.web_ui_enabled,
            static_path: settings.static_path.clone(),
            enable_log_timestamps: settings.enable_log_timestamps,
            log_timestamps: settings.log_timestamps,
            log_verbosity: settings.log_verbosity,
            session_timeout: settings.session_timeout,
            enable_reasoning: settings.enable_reasoning,
            enable_reasoning_format: settings.enable_reasoning_format,
            enable_reasoning_effort: settings.enable_reasoning_effort,
            enable_reasoning_budget: settings.enable_reasoning_budget,
            enable_reasoning_preserve: settings.enable_reasoning_preserve,
            reasoning: settings.reasoning.clone(),
            reasoning_format: settings.reasoning_format.clone(),
            reasoning_effort: settings.reasoning_effort.clone(),
            reasoning_budget: settings.reasoning_budget,
            reasoning_preserve: settings.reasoning_preserve,
            enable_jinja: settings.enable_jinja,
            jinja_enabled: settings.jinja_enabled,
            chat_template: settings.chat_template.clone(),
            chat_template_file: settings.chat_template_file.clone(),
            rocm_gpu_target: settings.rocm_gpu_target.clone(),
            mcp_enabled: settings.mcp_enabled,
            mcp_server_states: settings.mcp_server_states.clone(),
            color: String::new(),
            imported: false, // 新保存的预设非外部引入
            imported_decl: None,
        }
    }

    /// 将预设应用到 AppSettings
    pub fn apply_to(self, settings: &mut AppSettings) {
        settings.host = self.host;
        settings.port = self.port;
        settings.parallel_slots = self.parallel_slots;
        settings.context = self.context;
        settings.batch_size = self.batch_size;
        settings.ubatch_size = self.ubatch_size;
        settings.temperature = self.temperature;
        settings.top_p = self.top_p;
        settings.top_k = self.top_k;
        settings.repeat_penalty = self.repeat_penalty;
        settings.presence_penalty = self.presence_penalty;
        settings.enable_batch_size = self.enable_batch_size;
        settings.enable_ubatch_size = self.enable_ubatch_size;
        settings.enable_session_timeout = self.enable_session_timeout;
        settings.enable_temperature = self.enable_temperature;
        settings.enable_top_p = self.enable_top_p;
        settings.enable_top_k = self.enable_top_k;
        settings.enable_repeat_penalty = self.enable_repeat_penalty;
        settings.enable_presence_penalty = self.enable_presence_penalty;
        settings.enable_flash_attn = self.enable_flash_attn;
        settings.flash_attn = self.flash_attn;
        settings.enable_fit = self.enable_fit;
        settings.fit = self.fit;
        settings.fit_target = self.fit_target;
        settings.fit_ctx = self.fit_ctx;
        settings.enable_fit_target = self.enable_fit_target;
        settings.enable_fit_ctx = self.enable_fit_ctx;
        // 加载模式
        settings.enable_load_mode = self.enable_load_mode;
        settings.enable_cache_prompt = self.enable_cache_prompt;
        settings.enable_cache_reuse = self.enable_cache_reuse;
        settings.enable_context_shift = self.enable_context_shift;
        settings.enable_kv_offload = self.enable_kv_offload;
        settings.enable_kv_unified = self.enable_kv_unified;
        settings.enable_ctx_checkpoints = self.enable_ctx_checkpoints;
        settings.enable_checkpoint_min_step = self.enable_checkpoint_min_step;
        settings.load_mode = self.load_mode;
        settings.enable_tensor_read_lazy = self.enable_tensor_read_lazy;
        settings.enable_split_mode = self.enable_split_mode;
        settings.enable_override_tensor = self.enable_override_tensor;
        settings.enable_numa = self.enable_numa;
        settings.enable_cpu_mask = self.enable_cpu_mask;
        settings.enable_cpu_range = self.enable_cpu_range;
        settings.enable_cpu_mask_batch = self.enable_cpu_mask_batch;
        settings.enable_cpu_range_batch = self.enable_cpu_range_batch;
        settings.enable_main_gpu = self.enable_main_gpu;
        settings.tensor_read_lazy = self.tensor_read_lazy;
        // 线程与生成长度
        settings.threads = self.threads;
        settings.threads_batch = self.threads_batch;
        settings.n_predict = self.n_predict;
        settings.keep = self.keep;
        settings.seed = self.seed;
        settings.main_gpu = self.main_gpu;
        settings.device = self.device.clone();
        // 采样器扩展
        settings.enable_min_p = self.enable_min_p;
        settings.min_p = self.min_p;
        settings.enable_top_n_sigma = self.enable_top_n_sigma;
        settings.top_n_sigma = self.top_n_sigma;
        settings.enable_xtc = self.enable_xtc;
        settings.xtc_probability = self.xtc_probability;
        settings.xtc_threshold = self.xtc_threshold;
        settings.enable_typical_p = self.enable_typical_p;
        settings.typical_p = self.typical_p;
        settings.enable_mirostat = self.enable_mirostat;
        settings.mirostat = self.mirostat;
        settings.mirostat_lr = self.mirostat_lr;
        settings.mirostat_ent = self.mirostat_ent;
        settings.enable_dynatemp = self.enable_dynatemp;
        settings.dynatemp_range = self.dynatemp_range;
        settings.dynatemp_exp = self.dynatemp_exp;
        settings.sampler_seq = self.sampler_seq;
        // 长上下文 / 提示缓存
        settings.cache_prompt = self.cache_prompt;
        settings.cache_reuse = self.cache_reuse;
        settings.context_shift = self.context_shift;
        // 结构化输出
        settings.json_schema = self.json_schema;
        settings.grammar = self.grammar;
        // API 安全 / 部署
        settings.api_key = self.api_key;
        settings.api_prefix = self.api_prefix;
        settings.cors_origins = self.cors_origins;
        settings.ssl_cert_file = self.ssl_cert_file;
        settings.ssl_key_file = self.ssl_key_file;
        settings.reuse_port = self.reuse_port;
        settings.numa = self.numa;
        settings.cpu_mask = self.cpu_mask;
        settings.cpu_range = self.cpu_range;
        settings.cpu_mask_batch = self.cpu_mask_batch;
        settings.cpu_range_batch = self.cpu_range_batch;
        settings.cache_ram_enabled = self.cache_ram_enabled;
        settings.cache_ram = self.cache_ram;
        settings.no_host = self.no_host;
        settings.enable_rope_scaling = self.enable_rope_scaling;
        settings.rope_scaling = self.rope_scaling;
        settings.rope_scale = self.rope_scale;
        settings.rope_freq_base = self.rope_freq_base;
        settings.rope_freq_scale = self.rope_freq_scale;
        settings.yarn_orig_ctx = self.yarn_orig_ctx;
        settings.yarn_ext_factor = self.yarn_ext_factor;
        settings.yarn_attn_factor = self.yarn_attn_factor;
        settings.yarn_beta_slow = self.yarn_beta_slow;
        settings.yarn_beta_fast = self.yarn_beta_fast;
        settings.frequency_penalty = self.frequency_penalty;
        settings.repeat_last_n = self.repeat_last_n;
        settings.dry_multiplier = self.dry_multiplier;
        settings.dry_base = self.dry_base;
        settings.dry_allowed_length = self.dry_allowed_length;
        settings.dry_penalty_last_n = self.dry_penalty_last_n;
        settings.dry_sequence_breaker = self.dry_sequence_breaker;
        settings.logit_bias = self.logit_bias;
        settings.lora_path = self.lora_path;
        settings.lora_scaled = self.lora_scaled;
        settings.control_vector = self.control_vector;
        settings.slot_save_path = self.slot_save_path;
        settings.sleep_idle_seconds = self.sleep_idle_seconds;
        settings.threads_http = self.threads_http;
        settings.metrics_enabled = self.metrics_enabled;
        settings.api_key_file = self.api_key_file;
        settings.check_tensors = self.check_tensors;
        settings.override_kv = self.override_kv;
        settings.prio = self.prio;
        settings.enable_warmup = self.enable_warmup;
        settings.warmup_enabled = self.warmup_enabled;
        settings.enable_cont_batching = self.enable_cont_batching;
        settings.cont_batching = self.cont_batching;
        settings.grammar_file = self.grammar_file;
        settings.json_schema_file = self.json_schema_file;
        settings.embeddings_enabled = self.embeddings_enabled;
        settings.enable_pooling = self.enable_pooling;
        settings.pooling = self.pooling;
        settings.rerank_enabled = self.rerank_enabled;
        // 推测解码（Speculative Decoding）配置
        settings.spec_type = self.spec_type;
        settings.spec_draft_n_max = self.spec_draft_n_max;
        settings.enable_spec_draft_n_max = self.enable_spec_draft_n_max;
        settings.spec_draft_n_min = self.spec_draft_n_min;
        settings.spec_draft_p_min = self.spec_draft_p_min;
        settings.spec_draft_p_split = self.spec_draft_p_split;
        settings.spec_draft_type_k = self.spec_draft_type_k;
        settings.spec_draft_type_v = self.spec_draft_type_v;
        settings.enable_spec_draft_n_min = self.enable_spec_draft_n_min;
        settings.enable_spec_draft_p_min = self.enable_spec_draft_p_min;
        settings.enable_spec_draft_p_split = self.enable_spec_draft_p_split;
        settings.enable_spec_draft_type_k = self.enable_spec_draft_type_k;
        settings.enable_spec_draft_type_v = self.enable_spec_draft_type_v;
        settings.enable_spec_draft_n_ubatch = self.enable_spec_draft_n_ubatch;
        settings.spec_draft_n_ubatch = self.spec_draft_n_ubatch;
        settings.enable_spec_draft_sampling = self.enable_spec_draft_sampling;
        settings.spec_draft_sampling = self.spec_draft_sampling;
        settings.spec_ngram_simple_size_n = self.spec_ngram_simple_size_n;
        settings.spec_ngram_simple_size_m = self.spec_ngram_simple_size_m;
        settings.spec_ngram_simple_min_hits = self.spec_ngram_simple_min_hits;
        settings.spec_ngram_map_k_size_n = self.spec_ngram_map_k_size_n;
        settings.spec_ngram_map_k_size_m = self.spec_ngram_map_k_size_m;
        settings.spec_ngram_map_k_min_hits = self.spec_ngram_map_k_min_hits;
        settings.spec_ngram_map_k4v_size_n = self.spec_ngram_map_k4v_size_n;
        settings.spec_ngram_map_k4v_size_m = self.spec_ngram_map_k4v_size_m;
        settings.spec_ngram_map_k4v_min_hits = self.spec_ngram_map_k4v_min_hits;
        settings.spec_ngram_mod_n_min = self.spec_ngram_mod_n_min;
        settings.spec_ngram_mod_n_max = self.spec_ngram_mod_n_max;
        settings.spec_ngram_mod_n_match = self.spec_ngram_mod_n_match;
        settings.kv_offload = self.kv_offload;
        settings.cache_type_k = self.cache_type_k;
        settings.cache_type_v = self.cache_type_v;
        settings.enable_cache_type_kv = self.enable_cache_type_kv;
        settings.enable_moe_cache_mib = self.enable_moe_cache_mib;
        settings.moe_cache_mib = self.moe_cache_mib;
        settings.enable_moe_cache_cpu_share = self.enable_moe_cache_cpu_share;
        settings.moe_cache_cpu_share = self.moe_cache_cpu_share;
        settings.log_jsonl = self.log_jsonl;
        settings.shard = self.shard;
        settings.kv_unified = self.kv_unified;
        settings.swa_full = self.swa_full;
        settings.kv_cache_ratio = self.kv_cache_ratio;
        settings.ctx_checkpoints = self.ctx_checkpoints;
        settings.checkpoint_min_step = self.checkpoint_min_step;
        settings.kvmem_enabled = self.kvmem_enabled;
        settings.kvmem_trace = self.kvmem_trace;
        settings.kvmem_budget = self.kvmem_budget;
        settings.kvmem_block_tokens = self.kvmem_block_tokens;
        settings.kvmem_sink_tokens = self.kvmem_sink_tokens;
        settings.kvmem_gen_reserve = self.kvmem_gen_reserve;
        settings.kvmem_gpu_ratio = self.kvmem_gpu_ratio;
        settings.kvmem_cpu_gb = self.kvmem_cpu_gb;
        settings.kvmem_nvme_gb = self.kvmem_nvme_gb;
        settings.kvmem_recent_tokens = self.kvmem_recent_tokens;
        settings.kvmem_method = self.kvmem_method;
        settings.kvmem_query_last = self.kvmem_query_last;
        settings.kvmem_query_max_tokens = self.kvmem_query_max_tokens;
        settings.kvmem_query_replay = self.kvmem_query_replay;
        settings.kvmem_query_policy = self.kvmem_query_policy;
        settings.kvmem_mtp_state = self.kvmem_mtp_state;
        settings.kvmem_nvme_dir = self.kvmem_nvme_dir;
        settings.kvmem_harvest_v = self.kvmem_harvest_v;
        settings.kvmem_raw_k_nvme = self.kvmem_raw_k_nvme;
        settings.kv_dtype = self.kv_dtype;
        settings.spec_kv_dtype = self.spec_kv_dtype;
        settings.gpu_layers_mode = self.gpu_layers_mode;
        settings.enable_gpu_layers = self.enable_gpu_layers;
        settings.split_mode = self.split_mode;
        settings.tensor_split = self.tensor_split;
        settings.cpu_moe = self.cpu_moe;
        settings.n_cpu_moe = self.n_cpu_moe;
        settings.n_cpu_ffn = self.n_cpu_ffn;
        settings.override_tensor = self.override_tensor;
        settings.verbose = self.verbose;
        settings.offline_mode = self.offline_mode;
        settings.rpc_mode = self.rpc_mode;
        settings.rpc_endpoints = self.rpc_endpoints;
        settings.model_path = self.model_path;
        settings.mmproj_path = self.mmproj_path;
        settings.enable_mmproj_auto = self.enable_mmproj_auto;
        settings.mmproj_auto = self.mmproj_auto.clone();
        settings.enable_mmproj_offload = self.enable_mmproj_offload;
        settings.mmproj_offload = self.mmproj_offload;
        settings.mmproj_device = self.mmproj_device.clone();
        settings.image_min_tokens = self.image_min_tokens;
        settings.image_max_tokens = self.image_max_tokens;
        settings.mtmd_batch_max_tokens = self.mtmd_batch_max_tokens;
        settings.video_fps = self.video_fps;
        settings.video_timestamp_interval = self.video_timestamp_interval;
        settings.video_ffmpeg_dir = self.video_ffmpeg_dir.clone();
        settings.dflash_path = self.dflash_path;
        settings.model_dir = self.model_dir;
        settings.alias = self.alias;
        settings.rpc_threads = self.rpc_threads;
        settings.rpc_device = self.rpc_device;
        settings.rpc_cache = self.rpc_cache;
        settings.web_ui_enabled = self.web_ui_enabled;
        settings.static_path = self.static_path.clone();
        settings.enable_log_timestamps = self.enable_log_timestamps;
        settings.log_timestamps = self.log_timestamps;
        settings.log_verbosity = self.log_verbosity;
        settings.session_timeout = self.session_timeout;
        // 思考与会话
        settings.enable_reasoning = self.enable_reasoning;
        settings.enable_reasoning_format = self.enable_reasoning_format;
        settings.enable_reasoning_effort = self.enable_reasoning_effort;
        settings.enable_reasoning_budget = self.enable_reasoning_budget;
        settings.enable_reasoning_preserve = self.enable_reasoning_preserve;
        settings.reasoning = self.reasoning;
        settings.reasoning_format = self.reasoning_format;
        settings.reasoning_effort = self.reasoning_effort;
        settings.reasoning_budget = self.reasoning_budget;
        settings.reasoning_preserve = self.reasoning_preserve;
        settings.enable_jinja = self.enable_jinja;
        settings.jinja_enabled = self.jinja_enabled;
        settings.chat_template = self.chat_template;
        settings.chat_template_file = self.chat_template_file;
        settings.rocm_gpu_target = self.rocm_gpu_target.clone();
        // MCP 管理（原始 JSON 不属于 Preset，仅同步启用状态）
        settings.mcp_enabled = self.mcp_enabled;
        settings.mcp_server_states = self.mcp_server_states;
    }

    /// 按模块/子项粒度从另一预设拷贝配置（供 3.0 预设卡片复制/粘贴按钮使用）
    pub fn copy_scope_from(&mut self, src: &Preset, scope: PresetCopyScope) {
        match scope {
            PresetCopyScope::ServiceAll => {
                self.copy_scope_from(src, PresetCopyScope::Server);
                self.copy_scope_from(src, PresetCopyScope::Rpc);
            }
            PresetCopyScope::ModelAll => {
                self.copy_scope_from(src, PresetCopyScope::Model);
                self.copy_scope_from(src, PresetCopyScope::Params);
                self.copy_scope_from(src, PresetCopyScope::Mcp);
            }
            PresetCopyScope::Server => {
                self.host = src.host.clone();
                self.port = src.port;
                self.parallel_slots = src.parallel_slots;
                self.alias = src.alias.clone();
                self.verbose = src.verbose;
                self.offline_mode = src.offline_mode;
                self.rpc_mode = src.rpc_mode;
                self.rpc_endpoints = src.rpc_endpoints.clone();
                self.web_ui_enabled = src.web_ui_enabled;
                self.static_path = src.static_path.clone();
                self.enable_log_timestamps = src.enable_log_timestamps;
                self.log_timestamps = src.log_timestamps;
                self.log_verbosity = src.log_verbosity;
                self.enable_session_timeout = src.enable_session_timeout;
                self.session_timeout = src.session_timeout;
                self.rocm_gpu_target = src.rocm_gpu_target.clone();
                self.api_key = src.api_key.clone();
                self.api_prefix = src.api_prefix.clone();
                self.api_key_file = src.api_key_file.clone();
                self.cors_origins = src.cors_origins.clone();
                self.ssl_cert_file = src.ssl_cert_file.clone();
                self.ssl_key_file = src.ssl_key_file.clone();
                self.reuse_port = src.reuse_port;
            }
            PresetCopyScope::Rpc => {
                self.rpc_threads = src.rpc_threads;
                self.rpc_device = src.rpc_device.clone();
                self.rpc_cache = src.rpc_cache;
            }
            PresetCopyScope::Model => {
                self.model_dir = src.model_dir.clone();
                self.model_path = src.model_path.clone();
                self.mmproj_path = src.mmproj_path.clone();
                self.dflash_path = src.dflash_path.clone();
            }
            PresetCopyScope::Mcp => {
                self.mcp_enabled = src.mcp_enabled;
                self.mcp_server_states = src.mcp_server_states.clone();
            }
            PresetCopyScope::Params => {
                // 复制源预设除 name/color/imported/Service/Model/Mcp 外的全量推理参数：
                // 先快照我方其余区块，整体覆盖后再恢复我方其余区块，确保 200+ 参数永不遗漏。
                let saved = self.clone();
                let color = self.color.clone();
                let name = self.name.clone();
                let imported = self.imported;
                let imported_decl = self.imported_decl.clone();
                *self = src.clone();
                self.name = name;
                self.color = color;
                self.imported = imported;
                self.imported_decl = imported_decl;
                self.copy_scope_from(&saved, PresetCopyScope::Server);
                self.copy_scope_from(&saved, PresetCopyScope::Rpc);
                self.copy_scope_from(&saved, PresetCopyScope::Model);
                self.copy_scope_from(&saved, PresetCopyScope::Mcp);
            }
        }
    }
}

/// 预设卡分项复制/粘贴范围
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetCopyScope {
    ServiceAll,
    Server,
    Rpc,
    ModelAll,
    Model,
    Params,
    Mcp,
}

/// 最大上下文计算 Promise 的包装器（运行时缓存，不序列化）
/// 实现 Debug 和 Clone 以兼容 AppSettings 的 derive 宏
#[derive(Default)]
pub struct MaxContextPromiseWrapper(pub Option<poll_promise::Promise<Result<usize, String>>>);

impl Clone for MaxContextPromiseWrapper {
    fn clone(&self) -> Self {
        // Promise 不能克隆，每次克隆返回 None（新的空状态）
        Self(None)
    }
}

impl std::fmt::Debug for MaxContextPromiseWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(_) => write!(f, "MaxContextPromiseWrapper(Some(...))"),
            None => write!(f, "MaxContextPromiseWrapper(None)"),
        }
    }
}

/// KV 缓存计算 Promise 的包装器（运行时缓存，不序列化）
/// 实现 Debug 和 Clone 以兼容 AppSettings 的 derive 宏
#[derive(Default)]
pub struct KvCachePromiseWrapper(pub Option<poll_promise::Promise<Result<String, String>>>);

impl Clone for KvCachePromiseWrapper {
    fn clone(&self) -> Self {
        Self(None)
    }
}

impl std::fmt::Debug for KvCachePromiseWrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(_) => write!(f, "KvCachePromiseWrapper(Some(...))"),
            None => write!(f, "KvCachePromiseWrapper(None)"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    // Server 配置
    pub server_path: PathBuf,
    /// None = 按 server_path 文件名自动推断；Some = 用户手动锁定
    #[serde(default)]
    pub llama_cpp_type: Option<LlamaCppType>,
    pub host: String,
    pub port: u16,
    pub parallel_slots: i64,

    // 模型
    pub model_path: PathBuf,
    pub mmproj_path: PathBuf,
    // ── 多模态（mmproj / mtmd / video）──
    #[serde(default = "default_true")]
    pub enable_mmproj_auto: bool,
    #[serde(default = "default_mmproj_auto")]
    pub mmproj_auto: String,
    #[serde(default = "default_true")]
    pub enable_mmproj_offload: bool,
    #[serde(default = "default_mmproj_offload")]
    pub mmproj_offload: bool,
    #[serde(default = "default_mmproj_device")]
    pub mmproj_device: String,
    #[serde(default = "default_image_min_tokens")]
    pub image_min_tokens: i64,
    #[serde(default = "default_image_max_tokens")]
    pub image_max_tokens: i64,
    #[serde(default = "default_mtmd_batch_max_tokens")]
    pub mtmd_batch_max_tokens: usize,
    #[serde(default = "default_video_fps")]
    pub video_fps: f32,
    #[serde(default = "default_video_timestamp_interval")]
    pub video_timestamp_interval: usize,
    #[serde(default)]
    pub video_ffmpeg_dir: String,
    #[serde(default)]
    pub dflash_path: PathBuf,
    #[serde(default)]
    pub model_dir: PathBuf,
    #[serde(default)]
    pub alias: String, // --alias

    // ── Router 模式（llama.cpp 2025-12+，不带 -m 启动，按请求 model 字段路由）──
    /// 启用 router 模式：不传 --model，模型按请求 model 字段按需加载/卸载
    #[serde(default)]
    pub router_mode: bool,
    /// router 最大同时驻留模型数（--models-max，默认 4）
    #[serde(default = "default_router_models_max")]
    pub router_models_max: usize,
    /// 关闭按需自动加载，必须显式 POST /models/load（--no-models-autoload）
    #[serde(default)]
    pub router_no_autoload: bool,
    /// 逐模型 INI 预设文件路径（--models-preset）
    #[serde(default)]
    pub router_preset_path: PathBuf,

    // 推理参数（以 k 为单位存储，1k = 1024）
    #[serde(
        default = "default_context",
        deserialize_with = "deserialize_context::deserialize"
    )]
    pub context: usize, // --ctx-size (k)
    #[serde(
        default = "default_batch_size",
        deserialize_with = "deserialize_batch_size::deserialize"
    )]
    pub batch_size: f32, // --batch-size (k, 0.0001 步进)
    #[serde(
        default = "default_ubatch_size",
        deserialize_with = "deserialize_ubatch_size::deserialize"
    )]
    pub ubatch_size: f32, // --ubatch-size (k, 0.0001 步进)
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub repeat_penalty: f32,
    pub presence_penalty: f32,
    // 批次/超时参数启用标志（勾选时拼接启动命令）
    #[serde(default)]
    pub enable_batch_size: bool,
    #[serde(default)]
    pub enable_ubatch_size: bool,
    #[serde(default)]
    pub enable_session_timeout: bool,
    // 采样参数启用标志（勾选时拼接启动命令）
    #[serde(default)]
    pub enable_temperature: bool,
    #[serde(default)]
    pub enable_top_p: bool,
    #[serde(default)]
    pub enable_top_k: bool,
    #[serde(default)]
    pub enable_repeat_penalty: bool,
    #[serde(default)]
    pub enable_presence_penalty: bool,
    #[serde(default = "default_true")]
    pub enable_flash_attn: bool,
    #[serde(default = "default_flash_attn")]
    pub flash_attn: String,
    // 内存自动调优 (--fit / --fit-target / --fit-ctx)
    #[serde(default = "default_true")]
    pub enable_fit: bool,
    #[serde(default = "default_fit")]
    pub fit: String, // --fit on/off
    #[serde(default = "default_fit_target")]
    pub fit_target: String, // --fit-target MiB（逗号分隔多卡）
    #[serde(default = "default_fit_ctx")]
    pub fit_ctx: usize, // --fit-ctx（最小上下文，k 单位）
    #[serde(default)]
    pub enable_fit_target: bool,
    #[serde(default)]
    pub enable_fit_ctx: bool,

    // KV 缓存与加载：独立启用开关（默认开启，关闭时不拼接对应参数）
    #[serde(default = "default_true")]
    pub enable_load_mode: bool,
    #[serde(default = "default_true")]
    pub enable_cache_prompt: bool,
    #[serde(default = "default_true")]
    pub enable_cache_reuse: bool,
    #[serde(default = "default_true")]
    pub enable_context_shift: bool,
    #[serde(default = "default_true")]
    pub enable_kv_offload: bool,
    #[serde(default = "default_true")]
    pub enable_kv_unified: bool,
    #[serde(default = "default_true")]
    pub enable_ctx_checkpoints: bool,
    #[serde(default = "default_true")]
    pub enable_checkpoint_min_step: bool,

    // 加载模式（新版 --load-mode；"auto" 时沿用旧版 --mmap/--mlock 行为）
    #[serde(default = "default_load_mode")]
    pub load_mode: String, // --load-mode
    // 加载与设备分配：独立启用开关（默认开启，关闭时不拼接对应参数）
    #[serde(default = "default_true")]
    pub enable_tensor_read_lazy: bool,
    #[serde(default = "default_true")]
    pub enable_split_mode: bool,
    #[serde(default = "default_true")]
    pub enable_override_tensor: bool,
    #[serde(default = "default_true")]
    pub enable_numa: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_mask: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_range: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_mask_batch: bool,
    #[serde(default = "default_true")]
    pub enable_cpu_range_batch: bool,
    #[serde(default = "default_true")]
    pub enable_main_gpu: bool,
    #[serde(default = "default_tensor_read_lazy")]
    pub tensor_read_lazy: String, // --tensor-read-lazy

    // ── 线程与生成长度（llama.cpp b10488+）──
    #[serde(default = "default_threads")]
    pub threads: i64, // --threads (-1 不拼接)
    #[serde(default = "default_threads_batch")]
    pub threads_batch: i64, // --threads-batch (-1 不拼接)
    #[serde(default = "default_n_predict")]
    pub n_predict: i64, // --n-predict (-1 不拼接)
    #[serde(default = "default_keep_tokens")]
    pub keep: i64, // --keep (0 不拼接)
    #[serde(default = "default_seed")]
    pub seed: i64, // --seed (-1 不拼接)
    #[serde(default = "default_main_gpu")]
    pub main_gpu: i64, // --main-gpu
    #[serde(default)]
    pub device: String, // --device

    // ── 采样器扩展（近新版本加入）──
    #[serde(default)]
    pub enable_min_p: bool,
    #[serde(default = "default_min_p")]
    pub min_p: f32, // --min-p
    #[serde(default)]
    pub enable_top_n_sigma: bool,
    #[serde(default = "default_top_n_sigma")]
    pub top_n_sigma: f32, // --top-n-sigma
    #[serde(default)]
    pub enable_xtc: bool,
    #[serde(default = "default_xtc_probability")]
    pub xtc_probability: f32, // --xtc-probability
    #[serde(default = "default_xtc_threshold")]
    pub xtc_threshold: f32, // --xtc-threshold
    #[serde(default)]
    pub enable_typical_p: bool,
    #[serde(default = "default_typical_p")]
    pub typical_p: f32, // --typical-p
    #[serde(default)]
    pub enable_mirostat: bool,
    #[serde(default = "default_mirostat")]
    pub mirostat: i32, // --mirostat (0/1/2)
    #[serde(default = "default_mirostat_lr")]
    pub mirostat_lr: f32, // --mirostat-lr
    #[serde(default = "default_mirostat_ent")]
    pub mirostat_ent: f32, // --mirostat-ent
    #[serde(default)]
    pub enable_dynatemp: bool,
    #[serde(default = "default_dynatemp_range")]
    pub dynatemp_range: f32, // --dynatemp-range
    #[serde(default = "default_dynatemp_exp")]
    pub dynatemp_exp: f32, // --dynatemp-exp
    #[serde(default = "default_sampler_seq")]
    pub sampler_seq: String, // --sampler-seq (空不拼接)

    // ── 长上下文 / 提示缓存 ──
    #[serde(default = "default_cache_prompt")]
    pub cache_prompt: bool, // --cache-prompt / --no-cache-prompt
    #[serde(default = "default_cache_reuse")]
    pub cache_reuse: i64, // --cache-reuse (0 不拼接)
    #[serde(default = "default_context_shift")]
    pub context_shift: bool, // --context-shift

    // ── 结构化输出 ──
    #[serde(default = "default_json_schema")]
    pub json_schema: String, // --json-schema (空不拼接)
    #[serde(default = "default_grammar")]
    pub grammar: String, // --grammar (空不拼接)

    // ── API 安全 / 部署 ──
    #[serde(default = "default_api_key")]
    pub api_key: String, // --api-key (空不拼接)
    #[serde(default = "default_api_prefix")]
    pub api_prefix: String, // --api-prefix (空不拼接)
    #[serde(default = "default_cors_origins")]
    pub cors_origins: String, // --cors-origins (空不拼接)
    #[serde(default)]
    pub ssl_cert_file: PathBuf, // --ssl-cert-file (空不拼接)
    #[serde(default)]
    pub ssl_key_file: PathBuf, // --ssl-key-file (空不拼接)
    #[serde(default)]
    pub reuse_port: bool, // --reuse-port
    #[serde(default = "default_numa")]
    pub numa: String, // --numa (空不拼接)
    #[serde(default = "default_cpu_mask")]
    pub cpu_mask: String, // --cpu-mask (空不拼接, CPU 亲和性掩码)
    #[serde(default = "default_cpu_range")]
    pub cpu_range: String, // --cpu-range (空不拼接, CPU 亲和性范围)
    #[serde(default = "default_cpu_mask_batch")]
    pub cpu_mask_batch: String, // --cpu-mask-batch (空不拼接, 批量/提示处理阶段 CPU 掩码)
    #[serde(default = "default_cpu_range_batch")]
    pub cpu_range_batch: String, // --cpu-range-batch (空不拼接, 批量/提示处理阶段 CPU 范围)
    #[serde(default = "default_cache_ram_enabled")]
    pub cache_ram_enabled: bool, // --cache-ram 启用开关 (prompt cache 内存上限)
    #[serde(default = "default_cache_ram")]
    pub cache_ram: i32, // --cache-ram N (MiB, -1 不限, 0 禁用)
    #[serde(default = "default_no_host")]
    pub no_host: bool, // --no-host (绕过 host buffer 以使用额外缓冲区)
    // RoPE 缩放方式启用开关（关闭时不拼接 --rope-scaling，由模型自带配置决定）
    #[serde(default = "default_true")]
    pub enable_rope_scaling: bool,
    #[serde(default = "default_rope_scaling")]
    pub rope_scaling: String, // --rope-scaling {none,linear,yarn} (空不拼接)
    #[serde(default = "default_rope_scale")]
    pub rope_scale: f32, // --rope-scale N (上下文扩展倍数)
    #[serde(default = "default_rope_freq_base")]
    pub rope_freq_base: f32, // --rope-freq-base N (0 不拼接)
    #[serde(default = "default_rope_freq_scale")]
    pub rope_freq_scale: f32, // --rope-freq-scale N (0 不拼接)
    #[serde(default = "default_yarn_orig_ctx")]
    pub yarn_orig_ctx: usize, // --yarn-orig-ctx N (0 不拼接)
    #[serde(default = "default_yarn_ext_factor")]
    pub yarn_ext_factor: f32, // --yarn-ext-factor N (-1 不拼接)
    #[serde(default = "default_yarn_attn_factor")]
    pub yarn_attn_factor: f32, // --yarn-attn-factor N (-1 不拼接)
    #[serde(default = "default_yarn_beta_slow")]
    pub yarn_beta_slow: f32, // --yarn-beta-slow N (-1 不拼接)
    #[serde(default = "default_yarn_beta_fast")]
    pub yarn_beta_fast: f32, // --yarn-beta-fast N (-1 不拼接)
    #[serde(default = "default_frequency_penalty")]
    pub frequency_penalty: f32, // --frequency-penalty N (0 不拼接)
    #[serde(default = "default_repeat_last_n")]
    pub repeat_last_n: i64, // --repeat-last-n N (-1 不拼接)
    #[serde(default = "default_dry_multiplier")]
    pub dry_multiplier: f32, // --dry-multiplier N (0 不拼接 = 禁用)
    #[serde(default = "default_dry_base")]
    pub dry_base: f32, // --dry-base N
    #[serde(default = "default_dry_allowed_length")]
    pub dry_allowed_length: i64, // --dry-allowed-length N
    #[serde(default = "default_dry_penalty_last_n")]
    pub dry_penalty_last_n: i64, // --dry-penalty-last-n N
    #[serde(default = "default_dry_sequence_breaker")]
    pub dry_sequence_breaker: String, // --dry-sequence-breaker STRING (空不拼接)
    #[serde(default = "default_logit_bias")]
    pub logit_bias: String, // --logit-bias (如 EOS-inf, 空不拼接)
    #[serde(default = "default_lora_path")]
    pub lora_path: String, // --lora FNAME (逗号分隔多个, 空不拼接)
    #[serde(default = "default_lora_scaled")]
    pub lora_scaled: String, // --lora-scaled FNAME:SCALE,... (空不拼接)
    #[serde(default = "default_control_vector")]
    pub control_vector: String, // --control-vector FNAME (空不拼接)
    #[serde(default = "default_slot_save_path")]
    pub slot_save_path: String, // --slot-save-path PATH (空不拼接)
    #[serde(default = "default_sleep_idle_seconds")]
    pub sleep_idle_seconds: i64, // --sleep-idle-seconds N (-1 不拼接)
    #[serde(default = "default_threads_http")]
    pub threads_http: i64, // --threads-http N (-1 不拼接)
    #[serde(default = "default_metrics_enabled")]
    pub metrics_enabled: bool, // --metrics (Prometheus 指标端点)
    #[serde(default = "default_api_key_file")]
    pub api_key_file: String, // --api-key-file FNAME (空不拼接)
    #[serde(default = "default_check_tensors")]
    pub check_tensors: bool, // --check-tensors (加载时校验张量)
    #[serde(default = "default_override_kv")]
    pub override_kv: String, // --override-kv KEY=TYPE:VALUE,... (空不拼接)
    #[serde(default = "default_prio")]
    pub prio: i64, // --prio N (0 不拼接)
    #[serde(default = "default_true")]
    pub enable_warmup: bool,
    #[serde(default = "default_warmup_enabled")]
    pub warmup_enabled: bool, // --warmup / --no-warmup (关闭时发 --no-warmup)
    #[serde(default = "default_true")]
    pub enable_cont_batching: bool,
    #[serde(default = "default_cont_batching")]
    pub cont_batching: bool, // --cont-batching / --no-cont-batching (关闭时发 --no-)
    #[serde(default = "default_grammar_file")]
    pub grammar_file: String, // --grammar-file FNAME (空不拼接)
    #[serde(default = "default_json_schema_file")]
    pub json_schema_file: String, // --json-schema-file FILE (空不拼接)
    #[serde(default = "default_embeddings_enabled")]
    pub embeddings_enabled: bool, // --embeddings (嵌入模式)
    #[serde(default = "default_true")]
    pub enable_pooling: bool,
    #[serde(default = "default_pooling")]
    pub pooling: String, // --pooling {none,mean,cls,last,rank} (空不拼接)
    #[serde(default = "default_rerank_enabled")]
    pub rerank_enabled: bool, // --rerank / --reranking (重排模式)

    // 推测解码（Speculative Decoding）配置
    #[serde(default = "default_spec_type")]
    pub spec_type: String, // --spec-type
    #[serde(default = "default_spec_draft_n_max")]
    pub spec_draft_n_max: usize, // --spec-draft-n-max
    #[serde(default)]
    pub spec_draft_n_min: usize, // --spec-draft-n-min
    #[serde(default = "default_spec_draft_p_min")]
    pub spec_draft_p_min: f32, // --spec-draft-p-min
    #[serde(default = "default_spec_draft_p_split")]
    pub spec_draft_p_split: f32, // --spec-draft-p-split
    #[serde(default = "default_spec_draft_type_k")]
    pub spec_draft_type_k: String, // --spec-draft-type-k
    #[serde(default = "default_spec_draft_type_v")]
    pub spec_draft_type_v: String, // --spec-draft-type-v
    // draft-* 参数启用开关（关闭时忽略对应配置）
    #[serde(default)]
    pub enable_spec_draft_n_max: bool,
    #[serde(default)]
    pub enable_spec_draft_n_min: bool,
    #[serde(default)]
    pub enable_spec_draft_p_min: bool,
    #[serde(default)]
    pub enable_spec_draft_p_split: bool,
    #[serde(default)]
    pub enable_spec_draft_type_k: bool,
    #[serde(default)]
    pub enable_spec_draft_type_v: bool,
    // llama.cpp 1.1.0 新增
    #[serde(default)]
    pub enable_spec_draft_n_ubatch: bool,
    #[serde(default = "default_spec_draft_n_ubatch")]
    pub spec_draft_n_ubatch: usize,
    #[serde(default)]
    pub enable_spec_draft_sampling: bool,
    #[serde(default = "default_spec_draft_sampling")]
    pub spec_draft_sampling: String,
    // ngram 各类型独立参数（size-n / size-m / min-hits）
    #[serde(default = "default_spec_ngram_size_n")]
    pub spec_ngram_simple_size_n: usize,
    #[serde(default = "default_spec_ngram_size_m")]
    pub spec_ngram_simple_size_m: usize,
    #[serde(default = "default_spec_ngram_min_hits")]
    pub spec_ngram_simple_min_hits: usize,
    #[serde(default = "default_spec_ngram_size_n")]
    pub spec_ngram_map_k_size_n: usize,
    #[serde(default = "default_spec_ngram_size_m")]
    pub spec_ngram_map_k_size_m: usize,
    #[serde(default = "default_spec_ngram_min_hits")]
    pub spec_ngram_map_k_min_hits: usize,
    #[serde(default = "default_spec_ngram_size_n")]
    pub spec_ngram_map_k4v_size_n: usize,
    #[serde(default = "default_spec_ngram_size_m")]
    pub spec_ngram_map_k4v_size_m: usize,
    #[serde(default = "default_spec_ngram_min_hits")]
    pub spec_ngram_map_k4v_min_hits: usize,
    // ngram-mod 专用参数
    #[serde(default = "default_spec_ngram_mod_n_min")]
    pub spec_ngram_mod_n_min: usize,
    #[serde(default = "default_spec_ngram_mod_n_max")]
    pub spec_ngram_mod_n_max: usize,
    #[serde(default = "default_spec_ngram_mod_n_match")]
    pub spec_ngram_mod_n_match: usize,

    // KV 缓存配置
    pub kv_offload: bool,
    pub cache_type_k: String,
    pub cache_type_v: String,
    // K/V 缓存类型启用开关（勾选时同时拼接 --cache-type-k 与 --cache-type-v，未勾选都不拼接）
    #[serde(default)]
    pub enable_cache_type_kv: bool,
    // llama.cpp 1.1.0 新增：MoE 专家缓存
    #[serde(default)]
    pub enable_moe_cache_mib: bool,
    #[serde(default = "default_moe_cache_mib")]
    pub moe_cache_mib: f64,
    #[serde(default)]
    pub enable_moe_cache_cpu_share: bool,
    #[serde(default = "default_moe_cache_cpu_share")]
    pub moe_cache_cpu_share: f64,
    // llama.cpp 1.1.0 新增：结构化日志与多分片 GGUF
    #[serde(default)]
    pub log_jsonl: bool,
    #[serde(default)]
    pub shard: String,
    pub kv_unified: bool, // --kv-unified
    #[serde(default)]
    pub swa_full: bool, // --swa-full
    #[serde(default = "default_kv_cache_ratio")]
    pub kv_cache_ratio: f32, // KV 缓存比例 (不拼接启动命令)
    #[serde(default = "default_ctx_checkpoints")]
    pub ctx_checkpoints: usize, // --ctx-checkpoints
    #[serde(default = "default_checkpoint_min_step")]
    pub checkpoint_min_step: usize, // --checkpoint-min-step

    // ── KVMem（仅 llama-kvmem-server 生效，标准 llama-server 会因未知参数启动失败）──
    #[serde(default = "default_kvmem_enabled")]
    pub kvmem_enabled: bool, // --kvmem / --no-kvmem
    #[serde(default = "default_kvmem_trace")]
    pub kvmem_trace: bool, // --kvmem-trace / --no-kvmem-trace
    #[serde(default = "default_kvmem_budget")]
    pub kvmem_budget: i64, // --kvmem-budget (0 = n_ctx)
    #[serde(default = "default_kvmem_block_tokens")]
    pub kvmem_block_tokens: i64, // --kvmem-block-tokens
    #[serde(default = "default_kvmem_sink_tokens")]
    pub kvmem_sink_tokens: i64, // --kvmem-sink-tokens (0 = 1 块)
    #[serde(default = "default_kvmem_gen_reserve")]
    pub kvmem_gen_reserve: i64, // --kvmem-gen-reserve
    #[serde(default = "default_kvmem_gpu_ratio")]
    pub kvmem_gpu_ratio: f32, // --kvmem-gpu-ratio
    #[serde(default = "default_kvmem_cpu_gb")]
    pub kvmem_cpu_gb: f64, // --kvmem-cpu-gb (0 = 关闭)
    #[serde(default = "default_kvmem_nvme_gb")]
    pub kvmem_nvme_gb: f64, // --kvmem-nvme-gb (0 = 关闭)
    #[serde(default = "default_kvmem_recent_tokens")]
    pub kvmem_recent_tokens: i64, // --kvmem-recent-tokens
    #[serde(default = "default_kvmem_method")]
    pub kvmem_method: String, // --kvmem-method (recency | retrieval)
    #[serde(default = "default_kvmem_query_last")]
    pub kvmem_query_last: i64, // --kvmem-query-last
    #[serde(default = "default_kvmem_query_max_tokens")]
    pub kvmem_query_max_tokens: i64, // --kvmem-query-max-tokens
    #[serde(default = "default_kvmem_query_replay")]
    pub kvmem_query_replay: String, // --kvmem-query-replay (legacy | auto)
    #[serde(default = "default_kvmem_query_policy")]
    pub kvmem_query_policy: String, // --kvmem-query-policy (legacy | user)
    #[serde(default = "default_kvmem_mtp_state")]
    pub kvmem_mtp_state: String, // --kvmem-mtp-state (snapshots | auto | replay)
    #[serde(default = "default_kvmem_nvme_dir")]
    pub kvmem_nvme_dir: String, // --kvmem-nvme-dir (空 = 不拼接)
    #[serde(default = "default_kvmem_harvest_v")]
    pub kvmem_harvest_v: bool, // --kvmem-harvest-v
    #[serde(default = "default_kvmem_raw_k_nvme")]
    pub kvmem_raw_k_nvme: bool, // --kvmem-raw-k-nvme (需 kvmem_nvme_gb > 0)
    #[serde(default = "default_kv_dtype")]
    pub kv_dtype: String, // --kv-dtype (KVMem 下 K/V 统一类型)
    #[serde(default = "default_spec_kv_dtype")]
    pub spec_kv_dtype: String, // --spec-kv-dtype (MTP K/V 类型)

    // GPU 与设备分配
    pub gpu_layers_mode: GpuLayersMode,
    // 独立启用开关（默认开启，关闭时不拼接 --gpu-layers）
    #[serde(default = "default_true")]
    pub enable_gpu_layers: bool,
    pub split_mode: String,
    pub tensor_split: String,
    pub cpu_moe: bool,
    pub n_cpu_moe: usize,
    // 前 N 层 dense FFN 权重保留在 CPU（dense 模型；MoE 专家权重用 n_cpu_moe）
    #[serde(default)]
    pub n_cpu_ffn: usize,
    #[serde(default)]
    pub override_tensor: String, // --override-tensor

    // RPC 配置
    pub rpc_server_path: PathBuf,
    pub rpc_host: String,
    pub rpc_port: u16,
    pub rpc_threads: usize,
    pub rpc_device: String,
    pub rpc_cache: bool,

    // 高级
    pub verbose: bool,

    // 离线模式
    #[serde(default)]
    pub offline_mode: bool,

    // RPC 模式 (llama-server)
    #[serde(default)]
    pub rpc_mode: bool,
    #[serde(default)]
    pub rpc_endpoints: String,

    // 网页客户端开关（默认启用）
    #[serde(default = "default_web_ui_enabled")]
    pub web_ui_enabled: bool,
    // 网页客户端静态文件目录（--path）
    #[serde(default)]
    pub static_path: String,

    // 日志时间戳外层启用开关（未勾选时不拼接 --log-timestamps / --no-log-timestamps）
    #[serde(default = "default_true")]
    pub enable_log_timestamps: bool,
    // 原生日志时间戳（默认启用）
    #[serde(default = "default_log_timestamps")]
    pub log_timestamps: bool,

    // 日志级别（--log-verbosity，0=generic 1=error 2=warning 3=info 4=trace 5=debug）
    #[serde(default = "default_log_verbosity")]
    pub log_verbosity: usize,
    // 日志级别启用开关（勾选时拼接 --log-verbosity，未勾选不拼接）
    #[serde(default)]
    pub enable_log_verbosity: bool,

    // 会话超时（秒，追加 --timeout）
    #[serde(default = "default_session_timeout")]
    pub session_timeout: usize,

    // 思考与会话（enable 开关：默认开启，关闭时不拼接对应参数）
    #[serde(default = "default_true")]
    pub enable_reasoning: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_format: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_effort: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_budget: bool,
    #[serde(default = "default_true")]
    pub enable_reasoning_preserve: bool,
    #[serde(default = "default_reasoning")]
    pub reasoning: String, // --reasoning: auto/on/off
    #[serde(default = "default_reasoning_format")]
    pub reasoning_format: String, // --reasoning-format
    #[serde(default = "default_reasoning_effort")]
    pub reasoning_effort: String, // --reasoning-effort：纯字符串值（如 high）
    #[serde(default = "default_reasoning_budget")]
    pub reasoning_budget: i32, // --reasoning-budget: -1 = 不限制
    #[serde(default = "default_true")]
    pub reasoning_preserve: bool, // --reasoning-preserve / --no-reasoning-preserve
    // --jinja 外层启用开关（未勾选时不拼接 --jinja / --no-jinja）
    #[serde(default = "default_true")]
    pub enable_jinja: bool,
    #[serde(default = "default_jinja_enabled")]
    pub jinja_enabled: bool, // --jinja / --no-jinja
    #[serde(default)]
    pub chat_template: String, // --chat-template（Jinja 模板文本）
    #[serde(default)]
    pub chat_template_file: PathBuf, // --chat-template-file（Jinja 模板文件）

    // MCP 管理（llama.cpp --mcp-servers-config）
    #[serde(default)]
    pub mcp_enabled: bool, // MCP 功能总开关（无启用 server 时不拼接参数）
    #[serde(default)]
    pub mcp_server_states: std::collections::BTreeMap<String, bool>, // 每个 MCP server 的启用状态（按名称）

    // 用户原始 MCP 配置（Cursor-compatible mcpServers JSON 文本，仅全局设置，不进 Preset）
    #[serde(default)]
    pub mcp_config_json: String,

    // MCP 配置编辑器 UI 状态（不序列化）
    #[serde(skip, default)]
    pub mcp_editor_open: bool,
    #[serde(skip, default)]
    pub mcp_editor_text: String,
    #[serde(skip, default)]
    pub mcp_editor_error: String,

    // RPC 设备列表 UI 状态（不序列化）
    #[serde(skip, default)]
    pub show_device_list: bool,
    #[serde(skip, default)]
    pub device_list_output: String,

    // Server 设备列表 UI 状态（不序列化）
    #[serde(skip, default)]
    pub show_server_device_list: bool,
    #[serde(skip, default)]
    pub server_device_list_output: String,

    // 投影设备列表 UI 状态（不序列化）
    #[serde(skip, default)]
    pub show_mmproj_device_list: bool,
    #[serde(skip, default)]
    pub mmproj_device_list_output: String,

    // Linux 服务文件窗口 UI 状态（不序列化）
    #[serde(skip, default)]
    pub show_linux_service_file: bool,
    #[serde(skip, default)]
    pub linux_service_file_copied: bool,

    // RPC 节点地址输入框临时状态（不序列化）
    #[serde(skip, default)]
    pub rpc_endpoint_input: String,
    // RPC 多卡节点勾选框临时状态（不序列化）
    #[serde(skip, default)]
    pub rpc_endpoint_multi_gpu: bool,

    // 预设
    #[serde(default)]
    pub presets: Vec<Preset>,

    // 预设 UI 状态（不序列化）
    #[serde(skip, default)]
    pub new_preset_name: String,
    #[serde(skip, default)]
    pub rename_preset_index: Option<usize>,
    #[serde(skip, default)]
    pub rename_preset_new_name: String,

    // 自启动预设名称
    #[serde(default)]
    pub auto_start_preset_name: Option<String>,

    // 日志面板设置
    #[serde(default = "default_auto_scroll_logs")]
    pub auto_scroll_logs: bool,
    #[serde(default = "default_max_log_lines")]
    pub max_log_lines: i32,

    // 开机自启动
    #[serde(default)]
    pub auto_start: bool,

    #[serde(default)]
    pub realtime_save: bool, // 实时保存配置：开启后设置变更即时落盘（默认关闭）

    // 静默启动（开机自启时最小化到任务栏）
    #[serde(default)]
    pub silent_start: bool,

    // 文件日志开关（默认开启）
    #[serde(default = "default_log_to_file")]
    pub log_to_file: bool,

    // 界面主题：深色模式（默认开启）
    #[serde(default = "default_dark_mode")]
    pub dark_mode: bool,

    // 界面主题模式："light" / "dark" / "auto"
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,

    // 界面主题色（十六进制，如 #005FB8），全局强调色
    #[serde(default = "default_accent_color")]
    pub accent_color: String,

    // 界面语言（"zh" / "en"），空字符串表示首次运行按系统区域检测
    #[serde(default)]
    pub language: String,

    // llama.cpp 下载变体偏好：
    // "cpu" | "cuda124" | "cuda133" | "rocm_lemonade" | "rocm10" | "vulkan"
    // （兼容旧值 "gpu"：Windows→cuda124, Linux→vulkan）
    #[serde(default = "default_download_variant")]
    pub download_variant: String,

    // llama.cpp 版本分支："main" | "turboquant"
    // main: 官方 ggml-org/llama.cpp 仓库
    // turboquant: TurboQuant fork 仓库
    #[serde(default = "default_llama_branch")]
    pub llama_branch: String,

    // 发布通道："stable" | "preview"
    // stable: 读取 vX.Y.Z 的 nightly-tag.txt 获取对应 nightly 版本的预编译资产
    // preview: 直接获取最新 nightly release 的预编译资产
    #[serde(default = "default_release_channel")]
    pub release_channel: String,

    // ROCm GPU 目标型号（仅当 download_variant 为 rocm_lemonade 时生效）
    // 可选值："gfx103X" | "gfx110X" | "gfx1150" | "gfx1151" | "gfx120X" | "gfx908" | "gfx90a"
    #[serde(default = "default_rocm_gpu_target")]
    pub rocm_gpu_target: String,

    // 下载内嵌 CUDA 库开关（仅 Windows + CUDA 12/13 变体时有效）
    // 开启时额外下载 cudart-llama-bin-win-cuda-{version}-x64.zip 并解压到 llama/ 目录
    #[serde(default = "default_true")]
    pub download_cuda_lib: bool,

    // llama.cpp 版本信息（不序列化，运行时缓存）
    #[serde(skip, default)]
    pub llama_version: String,

    // 检查更新结果（不序列化，运行时缓存）
    // Some(true)=有新版本 Some(false)=已是最新 None=尚未检查
    #[serde(skip, default)]
    pub update_available: Option<bool>,

    // 新版本号（不序列化，运行时缓存）
    #[serde(skip, default)]
    pub new_version_tag: Option<String>,

    // KV 缓存计算结果（运行时缓存，不序列化）
    #[serde(skip, default)]
    pub kv_cache_result: Option<String>,

    // KV 缓存计算 Promise（运行时缓存，不序列化）
    #[serde(skip, default)]
    pub kv_cache_promise: KvCachePromiseWrapper,

    // 最大上下文计算 Promise（运行时缓存，不序列化）
    #[serde(skip, default)]
    pub max_context_promise: MaxContextPromiseWrapper,

    /// 系统服务面板选中的预设名称
    #[serde(default)]
    pub system_service_selected_preset: String,
    /// 是否显示服务详情弹窗（临时 UI 状态，不序列化）
    #[serde(skip, default)]
    pub show_system_service_details: bool,

    // ── llama.cpp 编译配置 ──
    /// Git 仓库 URL（默认 llama.cpp 官方仓库）
    #[serde(default = "default_build_git_repo")]
    pub build_git_repo: String,
    /// Git 分支名（默认 main）
    #[serde(default = "default_build_branch")]
    pub build_branch: String,
    /// Git tag 或 commit hash（空字符串表示使用分支最新）
    #[serde(default)]
    pub build_tag: String,
    /// 编译产物输出目录（空字符串表示默认路径）
    #[serde(default)]
    pub build_output_dir: String,
    /// 勾选的编译开关参数（拼为 `-D<参数>` 传给 CMake；不含 `=` 的补 `=ON`）
    #[serde(default = "default_build_cmake_options", alias = "build_ggml_options")]
    pub build_cmake_options: Vec<String>,

    // ── 编译环境检测结果（落盘，供下次启动展示）──
    /// 上次检测结果快照
    #[serde(default)]
    pub env_check_result: Vec<EnvCheckEntry>,
    /// 上次检测时间（本地时间字符串）
    #[serde(default)]
    pub env_check_checked_at: Option<String>,
    /// 上次检测必需项是否齐全（驱动「开始编译」可用性）
    #[serde(default)]
    pub env_check_all_required_ok: bool,

    // ── 手动编译输入配置 ──
    /// 源码工作目录（clone/checkout 位置；空=默认）
    #[serde(default)]
    pub build_work_dir: String,
    /// CMake 生成器（编译强制使用 Ninja：留空时回退 Ninja）
    #[serde(default = "default_build_generator")]
    pub build_generator: String,
    /// 构建类型（CMAKE_BUILD_TYPE）
    #[serde(default = "default_build_type")]
    pub build_type: String,
    /// 并行任务数（0=自动）
    #[serde(default)]
    pub build_jobs: u32,
    /// 额外 CMake 参数（原样追加）
    #[serde(default)]
    pub build_cmake_args: String,
    /// 要构建的目标（空格分隔；空=默认目标集）
    #[serde(default)]
    pub build_targets: String,
    /// CUDA 架构（CMAKE_CUDA_ARCHITECTURES）
    #[serde(default)]
    pub build_cuda_arch: String,
    /// ROCm GPU 目标（AMDGPU_TARGETS）
    #[serde(default)]
    pub build_amdgpu_targets: String,
    /// 是否使用 ccache
    #[serde(default)]
    pub build_use_ccache: bool,

    // ── 手动编译状态 / 产物（落盘，供展示）──
    /// 上次构建整体状态
    #[serde(default)]
    pub build_last_status: BuildStatus,
    /// 上次构建开始时间
    #[serde(default)]
    pub build_last_started_at: Option<String>,
    /// 上次构建结束时间
    #[serde(default)]
    pub build_last_finished_at: Option<String>,
    /// 上次实际 checkout 到的 commit（判断「已是最新」）
    #[serde(default)]
    pub build_last_commit: String,
    /// 上次构建失败原因（英文串，展示时拼 i18n 前缀）
    #[serde(default)]
    pub build_last_error: String,
    /// 上次构建日志文件路径
    #[serde(default)]
    pub build_last_log_path: String,
    /// 产物二进制清单
    #[serde(default)]
    pub build_artifacts: Vec<BuildArtifact>,
    /// 产物实际编入的后端（"cuda"/"rocm"/"vulkan"/"cpu"）
    #[serde(default)]
    pub build_artifact_backends: Vec<String>,
    /// 产物对应 commit/版本
    #[serde(default)]
    pub build_artifact_revision: String,

    /// 3.0 默认启动主界面（"launch" | "server"）
    #[serde(default = "default_start_view")]
    pub default_start_view: String,
    /// 跳过在线下载/更新 5 秒安全警告弹窗
    #[serde(default)]
    pub skip_download_warning: bool,
}

fn default_start_view() -> String {
    "server".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            server_path: PathBuf::new(),
            llama_cpp_type: None,
            host: "127.0.0.1".to_string(),
            port: 9931,
            parallel_slots: -1,
            model_path: PathBuf::new(),
            mmproj_path: PathBuf::new(),
            // 多模态
            enable_mmproj_auto: true,
            mmproj_auto: default_mmproj_auto(),
            enable_mmproj_offload: true,
            mmproj_offload: default_mmproj_offload(),
            mmproj_device: default_mmproj_device(),
            image_min_tokens: default_image_min_tokens(),
            image_max_tokens: default_image_max_tokens(),
            mtmd_batch_max_tokens: default_mtmd_batch_max_tokens(),
            video_fps: default_video_fps(),
            video_timestamp_interval: default_video_timestamp_interval(),
            video_ffmpeg_dir: String::new(),
            dflash_path: PathBuf::new(),
            model_dir: PathBuf::new(),
            alias: String::new(),
            router_mode: false,
            router_models_max: default_router_models_max(),
            router_no_autoload: false,
            router_preset_path: PathBuf::new(),
            context: 4,       // 4k = 4096
            batch_size: 2.0,  // 2k = 2048
            ubatch_size: 0.5, // 0.5k = 512
            temperature: 0.8,
            top_p: 0.95,
            top_k: 40,
            repeat_penalty: 1.1,
            presence_penalty: 0.0,
            enable_batch_size: false,
            enable_ubatch_size: false,
            enable_session_timeout: false,
            enable_temperature: false,
            enable_top_p: false,
            enable_top_k: false,
            enable_repeat_penalty: false,
            enable_presence_penalty: false,
            enable_flash_attn: true,
            flash_attn: default_flash_attn(),
            enable_fit: true,
            fit: default_fit(),
            fit_target: default_fit_target(),
            fit_ctx: default_fit_ctx(),
            enable_fit_target: false,
            enable_fit_ctx: false,
            enable_load_mode: true,
            enable_cache_prompt: true,
            enable_cache_reuse: true,
            enable_context_shift: false,
            enable_kv_offload: true,
            enable_kv_unified: false,
            enable_ctx_checkpoints: false,
            enable_checkpoint_min_step: false,
            load_mode: default_load_mode(),
            enable_tensor_read_lazy: false,
            enable_split_mode: false,
            enable_override_tensor: false,
            enable_numa: false,
            enable_cpu_mask: false,
            enable_cpu_range: false,
            enable_cpu_mask_batch: false,
            enable_cpu_range_batch: false,
            enable_main_gpu: false,
            tensor_read_lazy: default_tensor_read_lazy(),
            threads: default_threads(),
            threads_batch: default_threads_batch(),
            n_predict: default_n_predict(),
            keep: default_keep_tokens(),
            seed: default_seed(),
            main_gpu: default_main_gpu(),
            device: String::new(),
            enable_min_p: false,
            min_p: default_min_p(),
            enable_top_n_sigma: false,
            top_n_sigma: default_top_n_sigma(),
            enable_xtc: false,
            xtc_probability: default_xtc_probability(),
            xtc_threshold: default_xtc_threshold(),
            enable_typical_p: false,
            typical_p: default_typical_p(),
            enable_mirostat: false,
            mirostat: default_mirostat(),
            mirostat_lr: default_mirostat_lr(),
            mirostat_ent: default_mirostat_ent(),
            enable_dynatemp: false,
            dynatemp_range: default_dynatemp_range(),
            dynatemp_exp: default_dynatemp_exp(),
            sampler_seq: default_sampler_seq(),
            cache_prompt: default_cache_prompt(),
            cache_reuse: default_cache_reuse(),
            context_shift: default_context_shift(),
            json_schema: default_json_schema(),
            grammar: default_grammar(),
            api_key: default_api_key(),
            api_prefix: default_api_prefix(),
            cors_origins: default_cors_origins(),
            ssl_cert_file: PathBuf::new(),
            ssl_key_file: PathBuf::new(),
            reuse_port: false,
            numa: default_numa(),
            cpu_mask: default_cpu_mask(),
            cpu_range: default_cpu_range(),
            cpu_mask_batch: default_cpu_mask_batch(),
            cpu_range_batch: default_cpu_range_batch(),
            cache_ram_enabled: default_cache_ram_enabled(),
            cache_ram: default_cache_ram(),
            no_host: default_no_host(),
            enable_rope_scaling: false,
            rope_scaling: default_rope_scaling(),
            rope_scale: default_rope_scale(),
            rope_freq_base: default_rope_freq_base(),
            rope_freq_scale: default_rope_freq_scale(),
            yarn_orig_ctx: default_yarn_orig_ctx(),
            yarn_ext_factor: default_yarn_ext_factor(),
            yarn_attn_factor: default_yarn_attn_factor(),
            yarn_beta_slow: default_yarn_beta_slow(),
            yarn_beta_fast: default_yarn_beta_fast(),
            frequency_penalty: default_frequency_penalty(),
            repeat_last_n: default_repeat_last_n(),
            dry_multiplier: default_dry_multiplier(),
            dry_base: default_dry_base(),
            dry_allowed_length: default_dry_allowed_length(),
            dry_penalty_last_n: default_dry_penalty_last_n(),
            dry_sequence_breaker: default_dry_sequence_breaker(),
            logit_bias: default_logit_bias(),
            lora_path: default_lora_path(),
            lora_scaled: default_lora_scaled(),
            control_vector: default_control_vector(),
            slot_save_path: default_slot_save_path(),
            sleep_idle_seconds: default_sleep_idle_seconds(),
            threads_http: default_threads_http(),
            metrics_enabled: default_metrics_enabled(),
            api_key_file: default_api_key_file(),
            check_tensors: default_check_tensors(),
            override_kv: default_override_kv(),
            prio: default_prio(),
            enable_warmup: true,
            warmup_enabled: default_warmup_enabled(),
            enable_cont_batching: true,
            cont_batching: default_cont_batching(),
            grammar_file: default_grammar_file(),
            json_schema_file: default_json_schema_file(),
            embeddings_enabled: default_embeddings_enabled(),
            enable_pooling: false,
            pooling: default_pooling(),
            rerank_enabled: default_rerank_enabled(),
            spec_type: default_spec_type(),
            spec_draft_n_max: default_spec_draft_n_max(),
            enable_spec_draft_n_max: false,
            spec_draft_n_min: 0,
            spec_draft_p_min: default_spec_draft_p_min(),
            spec_draft_p_split: default_spec_draft_p_split(),
            spec_draft_type_k: default_spec_draft_type_k(),
            spec_draft_type_v: default_spec_draft_type_v(),
            enable_spec_draft_n_min: false,
            enable_spec_draft_p_min: false,
            enable_spec_draft_p_split: false,
            enable_spec_draft_type_k: false,
            enable_spec_draft_type_v: false,
            enable_spec_draft_n_ubatch: false,
            spec_draft_n_ubatch: default_spec_draft_n_ubatch(),
            enable_spec_draft_sampling: false,
            spec_draft_sampling: default_spec_draft_sampling(),
            spec_ngram_simple_size_n: default_spec_ngram_size_n(),
            spec_ngram_simple_size_m: default_spec_ngram_size_m(),
            spec_ngram_simple_min_hits: default_spec_ngram_min_hits(),
            spec_ngram_map_k_size_n: default_spec_ngram_size_n(),
            spec_ngram_map_k_size_m: default_spec_ngram_size_m(),
            spec_ngram_map_k_min_hits: default_spec_ngram_min_hits(),
            spec_ngram_map_k4v_size_n: default_spec_ngram_size_n(),
            spec_ngram_map_k4v_size_m: default_spec_ngram_size_m(),
            spec_ngram_map_k4v_min_hits: default_spec_ngram_min_hits(),
            spec_ngram_mod_n_min: default_spec_ngram_mod_n_min(),
            spec_ngram_mod_n_max: default_spec_ngram_mod_n_max(),
            spec_ngram_mod_n_match: default_spec_ngram_mod_n_match(),
            kv_offload: true,
            cache_type_k: "q8_0".to_string(),
            cache_type_v: "q8_0".to_string(),
            enable_cache_type_kv: false,
            enable_moe_cache_mib: false,
            moe_cache_mib: default_moe_cache_mib(),
            enable_moe_cache_cpu_share: false,
            moe_cache_cpu_share: default_moe_cache_cpu_share(),
            log_jsonl: false,
            shard: String::new(),
            kv_unified: false,
            swa_full: false,
            kv_cache_ratio: default_kv_cache_ratio(),
            ctx_checkpoints: default_ctx_checkpoints(),
            checkpoint_min_step: default_checkpoint_min_step(),
            // KVMem
            kvmem_enabled: default_kvmem_enabled(),
            kvmem_trace: default_kvmem_trace(),
            kvmem_budget: default_kvmem_budget(),
            kvmem_block_tokens: default_kvmem_block_tokens(),
            kvmem_sink_tokens: default_kvmem_sink_tokens(),
            kvmem_gen_reserve: default_kvmem_gen_reserve(),
            kvmem_gpu_ratio: default_kvmem_gpu_ratio(),
            kvmem_cpu_gb: default_kvmem_cpu_gb(),
            kvmem_nvme_gb: default_kvmem_nvme_gb(),
            kvmem_recent_tokens: default_kvmem_recent_tokens(),
            kvmem_method: default_kvmem_method(),
            kvmem_query_last: default_kvmem_query_last(),
            kvmem_query_max_tokens: default_kvmem_query_max_tokens(),
            kvmem_query_replay: default_kvmem_query_replay(),
            kvmem_query_policy: default_kvmem_query_policy(),
            kvmem_mtp_state: default_kvmem_mtp_state(),
            kvmem_nvme_dir: default_kvmem_nvme_dir(),
            kvmem_harvest_v: default_kvmem_harvest_v(),
            kvmem_raw_k_nvme: default_kvmem_raw_k_nvme(),
            kv_dtype: default_kv_dtype(),
            spec_kv_dtype: default_spec_kv_dtype(),
            gpu_layers_mode: GpuLayersMode::All,
            enable_gpu_layers: true,
            split_mode: "none".to_string(),
            tensor_split: "".to_string(),
            cpu_moe: false,
            n_cpu_moe: 0,
            n_cpu_ffn: 0,
            override_tensor: String::new(),
            rpc_server_path: PathBuf::new(),
            rpc_host: "127.0.0.1".to_string(),
            rpc_port: 50052,
            rpc_threads: 8,
            rpc_device: "".to_string(),
            rpc_cache: false,
            verbose: false,
            offline_mode: false,
            rpc_mode: false,
            rpc_endpoints: "127.0.0.1:50052".to_string(),
            web_ui_enabled: default_web_ui_enabled(),
            static_path: String::new(),
            enable_log_timestamps: true,
            log_timestamps: default_log_timestamps(),
            log_verbosity: default_log_verbosity(),
            enable_log_verbosity: false,
            session_timeout: default_session_timeout(),
            enable_reasoning: true,
            enable_reasoning_format: true,
            enable_reasoning_effort: true,
            enable_reasoning_budget: false,
            enable_reasoning_preserve: true,
            reasoning: default_reasoning(),
            reasoning_format: default_reasoning_format(),
            reasoning_effort: default_reasoning_effort(),
            reasoning_budget: default_reasoning_budget(),
            reasoning_preserve: true,
            enable_jinja: true,
            jinja_enabled: default_jinja_enabled(),
            chat_template: String::new(),
            chat_template_file: PathBuf::new(),
            mcp_enabled: false,
            mcp_server_states: std::collections::BTreeMap::new(),
            mcp_config_json: String::new(),
            mcp_editor_open: false,
            mcp_editor_text: String::new(),
            mcp_editor_error: String::new(),
            show_device_list: false,
            device_list_output: String::new(),
            show_server_device_list: false,
            server_device_list_output: String::new(),
            show_mmproj_device_list: false,
            mmproj_device_list_output: String::new(),
            show_linux_service_file: false,
            linux_service_file_copied: false,
            rpc_endpoint_input: String::new(),
            rpc_endpoint_multi_gpu: false,
            presets: Vec::new(),
            new_preset_name: String::new(),
            rename_preset_index: None,
            rename_preset_new_name: String::new(),
            auto_scroll_logs: default_auto_scroll_logs(),
            max_log_lines: default_max_log_lines(),
            auto_start: false,
            realtime_save: false,
            silent_start: false,
            log_to_file: default_log_to_file(),
            dark_mode: true,
            theme_mode: "auto".to_string(),
            accent_color: default_accent_color(),
            language: String::new(),
            download_variant: default_download_variant(),
            llama_branch: default_llama_branch(),
            release_channel: default_release_channel(),
            rocm_gpu_target: default_rocm_gpu_target(),
            download_cuda_lib: true,
            auto_start_preset_name: None,
            llama_version: String::new(),
            update_available: None,
            new_version_tag: None,
            kv_cache_result: None,
            kv_cache_promise: KvCachePromiseWrapper::default(),
            max_context_promise: MaxContextPromiseWrapper::default(),
            system_service_selected_preset: String::new(),
            show_system_service_details: false,
            // ── llama.cpp 编译配置 ──
            build_git_repo: default_build_git_repo(),
            build_branch: default_build_branch(),
            build_tag: String::new(),
            build_output_dir: String::new(),
            build_cmake_options: default_build_cmake_options(),
            env_check_result: Vec::new(),
            env_check_checked_at: None,
            env_check_all_required_ok: false,
            build_work_dir: String::new(),
            build_generator: default_build_generator(),
            build_type: default_build_type(),
            build_jobs: 0,
            build_cmake_args: String::new(),
            build_targets: String::new(),
            build_cuda_arch: String::new(),
            build_amdgpu_targets: String::new(),
            build_use_ccache: false,
            build_last_status: BuildStatus::default(),
            build_last_started_at: None,
            build_last_finished_at: None,
            build_last_commit: String::new(),
            build_last_error: String::new(),
            build_last_log_path: String::new(),
            build_artifacts: Vec::new(),
            build_artifact_backends: Vec::new(),
            build_artifact_revision: String::new(),
            default_start_view: default_start_view(),
            skip_download_warning: false,
        }
    }
}

impl AppSettings {
    /// k 值 → 实际参数值 (value * 1024)
    pub fn context_actual(&self) -> usize {
        self.context * 1024
    }
    pub fn batch_size_actual(&self) -> usize {
        (self.batch_size * 1024.0) as usize
    }
    pub fn ubatch_size_actual(&self) -> usize {
        (self.ubatch_size * 1024.0) as usize
    }
    /// k 值 → 实际 --fit-ctx 参数值 (value * 1024)
    pub fn fit_ctx_actual(&self) -> usize {
        self.fit_ctx * 1024
    }

    /// 生效的 llama.cpp 类型：用户手动锁定值优先，否则按 server_path 文件名推断。
    /// 保持 None（自动）时不回写字段，这样改 server_path 能立即改变推断结果。
    pub fn llama_cpp_type_effective(&self) -> LlamaCppType {
        self.llama_cpp_type
            .unwrap_or_else(|| LlamaCppType::from_server_path(&self.server_path))
    }

    /// 构造"当前启用"的 MCP 配置 JSON（纯逻辑，便于测试）。
    ///
    /// 规则（对齐 llama.cpp tools/server/server-mcp.cpp 的解析行为）：
    /// - 未开启 MCP / 无原始配置 / JSON 非法 / 无启用的 server → 返回 None（不拼接参数）
    /// - 只保留处于启用状态且带非空 `command`（stdio 型）的 server
    pub fn build_effective_mcp_json(&self) -> Option<serde_json::Value> {
        if !self.mcp_enabled || self.mcp_config_json.trim().is_empty() {
            return None;
        }
        let root: serde_json::Value = match serde_json::from_str(&self.mcp_config_json) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("[mcp] 配置 JSON 解析失败，跳过 MCP 参数: {}", e);
                return None;
            }
        };
        let servers = match root.get("mcpServers").and_then(|v| v.as_object()) {
            Some(s) => s,
            None => {
                log::warn!("[mcp] 配置缺少 mcpServers 对象，跳过 MCP 参数");
                return None;
            }
        };
        let mut effective = serde_json::Map::new();
        for (name, cfg) in servers {
            let enabled = self.mcp_server_states.get(name).copied().unwrap_or(false);
            let has_command = cfg
                .get("command")
                .and_then(|c| c.as_str())
                .is_some_and(|c| !c.is_empty());
            if enabled && has_command {
                effective.insert(name.clone(), cfg.clone());
            }
        }
        if effective.is_empty() {
            return None;
        }
        Some(serde_json::json!({ "mcpServers": effective }))
    }

    /// 生成"当前启用的 MCP 配置文件"并返回其路径
    /// （写入 launcher exe 同目录 `mcp_servers.json`，与 llama_cpp_launcher_settings.json 同级）。
    /// 无启用 server 或生成失败时返回 None（不拼接参数）。
    pub fn write_effective_mcp_config(&self) -> Option<PathBuf> {
        let out = self.build_effective_mcp_json()?;
        let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let path = dir.join("mcp_servers.json");
        let content = serde_json::to_string_pretty(&out).unwrap_or_default();
        match std::fs::write(&path, content) {
            Ok(_) => Some(path),
            Err(e) => {
                log::warn!("[mcp] 写入 MCP 配置文件失败: {}", e);
                None
            }
        }
    }
}

/// MCP server 概要（供 UI 列表展示，由 parse_mcp_servers 解析）
#[derive(Debug, Clone)]
pub struct McpServerSummary {
    pub name: String,
    /// stdio 启动命令；为空表示该条目 llama.cpp 无法启动（会被其跳过）
    pub command: String,
    pub args: Vec<String>,
    pub timeout_ms: i64,
    /// 条目本身是否为合法 JSON object
    pub is_object: bool,
}

/// 解析用户提供的 Cursor-compatible mcpServers JSON，返回 server 概要列表（保持 JSON 顺序）。
///
/// 错误情况（返回 Err 描述）：
/// - JSON 非法
/// - 顶层不是 object
/// - 缺少 `mcpServers` 或其不是 object
pub fn parse_mcp_servers(json_text: &str) -> Result<Vec<McpServerSummary>, String> {
    let root: serde_json::Value =
        serde_json::from_str(json_text).map_err(|e| format!("JSON: {}", e))?;
    let root_obj = root
        .as_object()
        .ok_or_else(|| "top-level must be an object".to_string())?;
    let servers = root_obj
        .get("mcpServers")
        .ok_or_else(|| "missing \"mcpServers\"".to_string())?;
    let servers = servers
        .as_object()
        .ok_or_else(|| "\"mcpServers\" must be an object".to_string())?;

    let mut result = Vec::new();
    for (name, cfg) in servers {
        let is_object = cfg.is_object();
        let command = cfg
            .get("command")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string();
        let args = cfg
            .get("args")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let timeout_ms = cfg
            .get("timeout_ms")
            .and_then(|t| t.as_i64())
            .unwrap_or(30000);
        result.push(McpServerSummary {
            name: name.clone(),
            command,
            args,
            timeout_ms,
            is_object,
        });
    }
    Ok(result)
}

pub struct SettingsManager {
    config_dir: PathBuf,
}

impl Default for SettingsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsManager {
    pub fn new() -> Self {
        let config_dir = std::env::current_exe()
            .map(|p| p.parent().unwrap_or(Path::new("")).to_path_buf())
            .unwrap_or_else(|_| PathBuf::from("."));

        Self { config_dir }
    }

    /// 返回配置目录路径（下载功能共用）
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn load(&self) -> Result<AppSettings, String> {
        let path = self.config_dir.join(CONFIG_FILE);
        if !path.exists() {
            return Ok(AppSettings::default());
        }
        let content = fs::read_to_string(&path).map_err(|e| format!("读取配置失败: {}", e))?;
        serde_json::from_str(&content).map_err(|e| format!("解析配置失败: {}", e))
    }

    pub fn save(&self, settings: &AppSettings) -> Result<(), String> {
        let path = self.config_dir.join(CONFIG_FILE);
        let content =
            serde_json::to_string_pretty(settings).map_err(|e| format!("序列化配置失败: {}", e))?;
        fs::write(&path, content).map_err(|e| format!("写入配置失败: {}", e))?;
        Ok(())
    }

    /// 在指定目录中查找指定名称的可执行文件
    fn find_exe_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
        let filename = if cfg!(target_os = "windows") {
            format!("{}.exe", name)
        } else {
            name.to_string()
        };
        let path = dir.join(&filename);
        if path.exists() {
            Some(path)
        } else {
            None
        }
    }

    /// 在指定目录及其子目录中 BFS 查找可执行文件（限深 MAX_DEPTH 层）
    /// 优先级：1. 目录本身  2. 浅层优先；同层中名称含 keyword（忽略大小写）的目录优先，
    /// 再按目录名忽略大小写字典序 —— 保证确定性。
    /// 兼容旧行为：keyword 子目录 1 层的匹配仍最先被检查。
    fn find_exe_recursive(&self, dir: &Path, exe_name: &str, keyword: &str) -> Option<PathBuf> {
        const MAX_DEPTH: usize = 4; // 相对给定目录的最大子目录深度

        // 1. 先在目录本身查找
        if let Some(path) = Self::find_exe_in_dir(dir, exe_name) {
            return Some(path);
        }

        // 2. BFS：入队 dir 的子目录（深度 1），逐层弹出检查
        let keyword_lower = keyword.to_lowercase();
        let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
        for d in Self::list_subdirs_sorted(dir, &keyword_lower) {
            queue.push_back((d, 1));
        }

        while let Some((current, depth)) = queue.pop_front() {
            if let Some(path) = Self::find_exe_in_dir(&current, exe_name) {
                return Some(path);
            }
            // 未超过最大深度时入队其子目录
            if depth < MAX_DEPTH {
                for sub in Self::list_subdirs_sorted(&current, &keyword_lower) {
                    queue.push_back((sub, depth + 1));
                }
            }
        }

        None
    }

    /// 列出指定目录下的子目录（read_dir 错误静默跳过）
    /// 排序规则：名称含 keyword（忽略大小写）者优先，再按目录名忽略大小写字典序（确定性）
    fn list_subdirs_sorted(dir: &Path, keyword_lower: &str) -> Vec<PathBuf> {
        let mut subdirs: Vec<PathBuf> = fs::read_dir(dir)
            .ok()
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        subdirs.sort_by(|a, b| {
            let name = |p: &Path| -> String {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            };
            let a_name = name(a);
            let b_name = name(b);
            let a_kw = a_name.contains(keyword_lower) as u8;
            let b_kw = b_name.contains(keyword_lower) as u8;
            b_kw.cmp(&a_kw).then_with(|| a_name.cmp(&b_name))
        });
        subdirs
    }

    /// 自动检测 llama-server 路径
    /// 搜索：exe 同级目录 → 含 "llama" 名称的子目录
    pub fn auto_detect_server_path(&self) -> Option<PathBuf> {
        self.find_exe_recursive(&self.config_dir, "llama-server", "llama")
    }

    /// 自动检测 rpc-server 路径
    /// 搜索：exe 同级目录 → 含 "llama" 名称的子目录（通常与 llama-server 同目录）
    pub fn auto_detect_rpc_path(&self) -> Option<PathBuf> {
        self.find_exe_recursive(&self.config_dir, "ggml-rpc-server", "llama")
    }

    /// 自动检测 llama-gguf-split（模型分割 / 合并工具）路径
    /// 搜索：exe 同级目录 → 含 "llama" 名称的子目录（通常与 llama-server 同目录）
    pub fn auto_detect_gguf_split(&self) -> Option<PathBuf> {
        self.find_exe_recursive(&self.config_dir, "llama-gguf-split", "llama")
    }
}

/// 判断文件名是否为 llama-server 可执行文件（跨平台）
pub fn is_server_binary_name(name: &str) -> bool {
    const STD: [&str; 2] = ["llama-server", "llama-server.exe"];
    const KVMEM: [&str; 2] = ["llama-kvmem-server", "llama-kvmem-server.exe"];
    STD.contains(&name) || KVMEM.contains(&name)
}

/// 判断文件名是否为 rpc-server（ggml-rpc-server）可执行文件（跨平台）
pub fn is_rpc_binary_name(name: &str) -> bool {
    if cfg!(target_os = "windows") {
        name == "ggml-rpc-server.exe" || name == "rpc-server.exe"
    } else {
        name == "ggml-rpc-server" || name == "rpc-server"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 拼接平台对应的 exe 文件名
    fn exe_filename(name: &str) -> String {
        if cfg!(target_os = "windows") {
            format!("{}.exe", name)
        } else {
            name.to_string()
        }
    }

    /// 创建目录（含父目录）并写入一个 dummy 可执行文件
    fn make_exe(dir: &Path, name: &str) -> PathBuf {
        fs::create_dir_all(dir).expect("create dir");
        let p = dir.join(name);
        fs::write(&p, b"fake exe").expect("write dummy exe");
        p
    }

    fn manager() -> SettingsManager {
        SettingsManager::new()
    }

    /// 回归：目录本身包含 exe → 直接返回
    #[test]
    fn find_exe_recursive_dir_itself() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let exe = make_exe(tmp.path(), &exe_filename("llama-server"));
        let found = manager().find_exe_recursive(tmp.path(), "llama-server", "llama");
        assert_eq!(found, Some(exe));
    }

    /// 回归：keyword 命名的子目录 1 层深度包含 exe → 返回
    #[test]
    fn find_exe_recursive_keyword_subdir_one_level() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let exe = make_exe(
            &tmp.path().join("llama-b10549"),
            &exe_filename("llama-server"),
        );
        let found = manager().find_exe_recursive(tmp.path(), "llama-server", "llama");
        assert_eq!(found, Some(exe));
    }

    /// 新能力：深路径 llama/llama-b10549/bin/llama-server（深度 3）→ 命中
    #[test]
    fn find_exe_recursive_deep_path_depth_3() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let exe = make_exe(
            &tmp.path().join("llama").join("llama-b10549").join("bin"),
            &exe_filename("llama-server"),
        );
        let found = manager().find_exe_recursive(tmp.path(), "llama-server", "llama");
        assert_eq!(found, Some(exe));
    }

    /// 限深生效：深度 5 的目录中的 exe → 不命中
    #[test]
    fn find_exe_recursive_depth_5_not_found() {
        let tmp = tempfile::tempdir().expect("tempdir");
        // 深度：a(1) / b(2) / c(3) / d(4) / e(5)，exe 位于深度 5 的目录
        let exe = make_exe(
            &tmp.path().join("a").join("b").join("c").join("d").join("e"),
            &exe_filename("llama-server"),
        );
        assert!(exe.exists());
        let found = manager().find_exe_recursive(tmp.path(), "llama-server", "llama");
        assert_eq!(found, None);
    }

    /// download_variant serde 默认值：旧配置（缺字段）反序列化后为 "cpu"
    #[test]
    fn app_settings_download_variant_default() {
        assert_eq!(default_download_variant(), "cpu");
        let json = r#"{"server_path":"","host":"127.0.0.1","port":9931,"parallel_slots":1,"model_path":"","mmproj_path":"","temperature":0.8,"top_p":0.95,"top_k":40,"repeat_penalty":1.1,"presence_penalty":0.0,"kv_offload":false,"cache_type_k":"f16","cache_type_v":"f16","kv_mlock":false,"kv_mmap":true,"kv_unified":false,"gpu_layers_mode":"cpu","split_mode":"none","tensor_split":"","cpu_moe":false,"n_cpu_moe":0,"rpc_server_path":"","rpc_host":"127.0.0.1","rpc_port":50052,"rpc_threads":8,"rpc_device":"","rpc_cache":false,"verbose":false}"#;
        let settings: AppSettings = serde_json::from_str(json).expect("旧格式配置应可反序列化");
        assert_eq!(settings.download_variant, "cpu");
    }

    // ──── llama.cpp 发行版类型 ────

    #[test]
    fn llama_cpp_type_from_server_path() {
        assert_eq!(
            LlamaCppType::from_server_path(Path::new("llama-kvmem-server.exe")),
            LlamaCppType::Kvmem
        );
        assert_eq!(
            LlamaCppType::from_server_path(Path::new(r"C:\AI\llama\llama-kvmem-server.exe")),
            LlamaCppType::Kvmem
        );
        assert_eq!(
            LlamaCppType::from_server_path(Path::new("llama-kvmem-server")),
            LlamaCppType::Kvmem
        );
        assert_eq!(
            LlamaCppType::from_server_path(Path::new("llama-server.exe")),
            LlamaCppType::Standard
        );
        assert_eq!(
            LlamaCppType::from_server_path(Path::new("")),
            LlamaCppType::Standard
        );
        assert_eq!(
            LlamaCppType::from_server_path(Path::new("not-an-exe.txt")),
            LlamaCppType::Standard
        );
    }

    #[test]
    fn llama_cpp_type_effective_auto_then_locked() {
        let mut s = AppSettings::default();
        assert_eq!(s.llama_cpp_type, None);
        s.server_path = PathBuf::from("llama-kvmem-server.exe");
        assert_eq!(s.llama_cpp_type_effective(), LlamaCppType::Kvmem);
        assert_eq!(s.llama_cpp_type, None, "自动模式下不应回写字段");

        s.server_path = PathBuf::from("llama-server.exe");
        assert_eq!(
            s.llama_cpp_type_effective(),
            LlamaCppType::Standard,
            "自动模式改路径后应立刻改变推断结果"
        );

        s.llama_cpp_type = Some(LlamaCppType::Kvmem);
        s.server_path = PathBuf::from("llama-server.exe");
        assert_eq!(
            s.llama_cpp_type_effective(),
            LlamaCppType::Kvmem,
            "手动锁定后不应被路径变化改写"
        );

        s.llama_cpp_type = Some(LlamaCppType::Standard);
        s.server_path = PathBuf::from("llama-kvmem-server.exe");
        assert_eq!(
            s.llama_cpp_type_effective(),
            LlamaCppType::Standard,
            "手动锁定应优先于路径推断"
        );
    }

    #[test]
    fn llama_cpp_type_old_json_defaults_to_auto() {
        let json = r#"{"server_path":"","host":"127.0.0.1","port":9931,"parallel_slots":1,"model_path":"","mmproj_path":"","temperature":0.8,"top_p":0.95,"top_k":40,"repeat_penalty":1.1,"presence_penalty":0.0,"kv_offload":false,"cache_type_k":"f16","cache_type_v":"f16","kv_mlock":false,"kv_mmap":true,"kv_unified":false,"gpu_layers_mode":"cpu","split_mode":"none","tensor_split":"","cpu_moe":false,"n_cpu_moe":0,"rpc_server_path":"","rpc_host":"127.0.0.1","rpc_port":50052,"rpc_threads":8,"rpc_device":"","rpc_cache":false,"verbose":false}"#;
        let settings: AppSettings =
            serde_json::from_str(json).expect("无 llama_cpp_type 键的旧配置应可反序列化");
        assert_eq!(settings.llama_cpp_type, None);
        assert_eq!(settings.llama_cpp_type_effective(), LlamaCppType::Standard);
        assert_eq!(settings.kvmem_enabled, default_kvmem_enabled());
        assert_eq!(settings.kvmem_block_tokens, default_kvmem_block_tokens());
        assert_eq!(settings.kvmem_gen_reserve, default_kvmem_gen_reserve());
        assert_eq!(settings.kvmem_gpu_ratio, default_kvmem_gpu_ratio());
    }

    /// 断言必须比对 default_* 而非硬编码字面量，否则改成字面量后测试仍绿、再也抓不到 serde 属性被改动。
    #[test]
    fn kvmem_fields_absent_from_old_json_fall_back_to_defaults() {
        let json = r#"{"server_path":"","host":"127.0.0.1","port":9931,"parallel_slots":1,"model_path":"","mmproj_path":"","temperature":0.8,"top_p":0.95,"top_k":40,"repeat_penalty":1.1,"presence_penalty":0.0,"kv_offload":false,"cache_type_k":"f16","cache_type_v":"f16","kv_mlock":false,"kv_mmap":true,"kv_unified":false,"gpu_layers_mode":"cpu","split_mode":"none","tensor_split":"","cpu_moe":false,"n_cpu_moe":0,"rpc_server_path":"","rpc_host":"127.0.0.1","rpc_port":50052,"rpc_threads":8,"rpc_device":"","rpc_cache":false,"verbose":false}"#;
        let s: AppSettings = serde_json::from_str(json).expect("无 kvmem 键的旧配置应可反序列化");

        assert_eq!(s.kvmem_enabled, default_kvmem_enabled());
        assert_eq!(s.kvmem_trace, default_kvmem_trace());
        assert_eq!(s.kvmem_budget, default_kvmem_budget());
        assert_eq!(s.kvmem_block_tokens, default_kvmem_block_tokens());
        assert_eq!(s.kvmem_sink_tokens, default_kvmem_sink_tokens());
        assert_eq!(s.kvmem_gen_reserve, default_kvmem_gen_reserve());
        assert_eq!(s.kvmem_gpu_ratio, default_kvmem_gpu_ratio());
        assert_eq!(s.kvmem_cpu_gb, default_kvmem_cpu_gb());
        assert_eq!(s.kvmem_nvme_gb, default_kvmem_nvme_gb());
        assert_eq!(s.kvmem_recent_tokens, default_kvmem_recent_tokens());
        assert_eq!(s.kvmem_method, default_kvmem_method());
        assert_eq!(s.kvmem_query_last, default_kvmem_query_last());
        assert_eq!(s.kvmem_query_max_tokens, default_kvmem_query_max_tokens());
        assert_eq!(s.kvmem_query_replay, default_kvmem_query_replay());
        assert_eq!(s.kvmem_query_policy, default_kvmem_query_policy());
        assert_eq!(s.kvmem_mtp_state, default_kvmem_mtp_state());
        assert_eq!(s.kvmem_nvme_dir, default_kvmem_nvme_dir());
        assert_eq!(s.kvmem_harvest_v, default_kvmem_harvest_v());
        assert_eq!(s.kvmem_raw_k_nvme, default_kvmem_raw_k_nvme());
        assert_eq!(s.kv_dtype, default_kv_dtype());
        assert_eq!(s.spec_kv_dtype, default_spec_kv_dtype());
    }

    #[test]
    fn server_binary_name_accepts_kvmem_build() {
        assert!(is_server_binary_name(&exe_filename("llama-server")));
        assert!(is_server_binary_name(&exe_filename("llama-kvmem-server")));
        assert!(!is_server_binary_name(&exe_filename("rpc-server")));
        assert!(!is_server_binary_name("llama-kvmem-server-helper.exe"));
    }

    /// kvmem 字段经 from_settings → apply_to 往返后必须逐项还原。
    /// Preset 不含 server_path，所以 llama_cpp_type 不参与往返；类型由路径实时推断，不受预设影响。
    #[test]
    fn kvmem_fields_survive_preset_roundtrip() {
        let mut src = AppSettings::default();
        src.kvmem_enabled = false;
        src.kvmem_trace = true;
        src.kvmem_budget = 8192;
        src.kvmem_block_tokens = 256;
        src.kvmem_sink_tokens = 1024;
        src.kvmem_gen_reserve = 512;
        src.kvmem_gpu_ratio = 0.8;
        src.kvmem_cpu_gb = 16.0;
        src.kvmem_nvme_gb = 128.0;
        src.kvmem_recent_tokens = 333;
        src.kvmem_method = "recency".to_string();
        src.kvmem_query_last = 11;
        src.kvmem_query_max_tokens = 222;
        src.kvmem_query_replay = "legacy".to_string();
        src.kvmem_query_policy = "legacy".to_string();
        src.kvmem_mtp_state = "snapshots".to_string();
        src.kvmem_nvme_dir = r"D:\kvmem".to_string();
        src.kvmem_harvest_v = true;
        src.kvmem_raw_k_nvme = true;
        src.kv_dtype = "q4_0".to_string();
        src.spec_kv_dtype = "q5_0".to_string();

        let preset = Preset::from_settings(&src, "kvmem 预设".to_string());

        let mut dst = AppSettings::default();
        preset.apply_to(&mut dst);

        assert!(!dst.kvmem_enabled, "kvmem_enabled 应随预设应用");
        assert!(dst.kvmem_trace);
        assert_eq!(dst.kvmem_budget, 8192);
        assert_eq!(dst.kvmem_block_tokens, 256);
        assert_eq!(dst.kvmem_sink_tokens, 1024);
        assert_eq!(dst.kvmem_gen_reserve, 512);
        assert_eq!(dst.kvmem_gpu_ratio, 0.8);
        assert_eq!(dst.kvmem_cpu_gb, 16.0);
        assert_eq!(dst.kvmem_nvme_gb, 128.0);
        assert_eq!(dst.kvmem_recent_tokens, 333);
        assert_eq!(dst.kvmem_method, "recency");
        assert_eq!(dst.kvmem_query_last, 11);
        assert_eq!(dst.kvmem_query_max_tokens, 222);
        assert_eq!(dst.kvmem_query_replay, "legacy");
        assert_eq!(dst.kvmem_query_policy, "legacy");
        assert_eq!(dst.kvmem_mtp_state, "snapshots");
        assert_eq!(dst.kvmem_nvme_dir, r"D:\kvmem");
        assert!(dst.kvmem_harvest_v);
        assert!(dst.kvmem_raw_k_nvme);
        assert_eq!(dst.kv_dtype, "q4_0");
        assert_eq!(dst.spec_kv_dtype, "q5_0");
    }

    // ──── MCP 解析 / 生效配置 ────

    const MCP_TEST_JSON: &str = r#"{
        "mcpServers": {
            "comfyui": {
                "command": "python",
                "args": ["C:\\AI\\MCP\\ComfyUI\\server.py"]
            },
            "filesystem": {
                "command": "npx",
                "args": ["-y", "@example/filesystem-mcp"],
                "timeout_ms": 60000
            },
            "remote-only": {
                "url": "https://example.com/mcp"
            }
        }
    }"#;

    /// 正常解析：提取全部 server 名称与关键字段，无 command 条目标记
    #[test]
    fn mcp_parse_ok() {
        let servers = parse_mcp_servers(MCP_TEST_JSON).expect("合法配置应解析成功");
        assert_eq!(servers.len(), 3);
        assert_eq!(servers[0].name, "comfyui");
        assert_eq!(servers[0].command, "python");
        assert_eq!(servers[0].args, vec!["C:\\AI\\MCP\\ComfyUI\\server.py"]);
        assert_eq!(servers[1].timeout_ms, 60000);
        assert!(
            servers[2].command.is_empty(),
            "无 command 条目应为空 command"
        );
    }

    /// 错误场景：非法 JSON / 顶层非对象 / 缺 mcpServers / mcpServers 非 object
    #[test]
    fn mcp_parse_errors() {
        assert!(parse_mcp_servers("{ not json").is_err());
        assert!(parse_mcp_servers("[1,2]").is_err());
        assert!(parse_mcp_servers(r#"{"foo":{}}"#).is_err());
        assert!(parse_mcp_servers(r#"{"mcpServers":[1]}"#).is_err());
        // 空 mcpServers 合法（返回空列表）
        assert!(parse_mcp_servers(r#"{"mcpServers":{}}"#)
            .expect("空对象应成功")
            .is_empty());
    }

    /// 生效配置：只保留启用且带 command 的 server；无启用时返回 None
    #[test]
    fn mcp_effective_partial_enable() {
        let mut settings = AppSettings::default();
        settings.mcp_enabled = true;
        settings.mcp_config_json = MCP_TEST_JSON.to_string();
        // 无任何启用 → None
        assert!(settings.build_effective_mcp_json().is_none());
        // 只启用 comfyui（stdio）与 remote-only（无 command，应被过滤）
        settings
            .mcp_server_states
            .insert("comfyui".to_string(), true);
        settings
            .mcp_server_states
            .insert("remote-only".to_string(), true);
        let out = settings
            .build_effective_mcp_json()
            .expect("存在启用的 stdio server");
        let servers = out
            .get("mcpServers")
            .and_then(|v| v.as_object())
            .expect("输出应含 mcpServers 对象");
        assert_eq!(servers.len(), 1, "remote-only 应被过滤");
        assert!(servers.contains_key("comfyui"));
        // 总开关关闭 → None
        settings.mcp_enabled = false;
        assert!(settings.build_effective_mcp_json().is_none());
    }

    /// 旧配置兼容：缺少 MCP 字段的配置反序列化后为默认值
    #[test]
    fn mcp_settings_default_compat() {
        let json = r#"{"server_path":"","host":"127.0.0.1","port":9931,"parallel_slots":1,"model_path":"","mmproj_path":"","temperature":0.8,"top_p":0.95,"top_k":40,"repeat_penalty":1.1,"presence_penalty":0.0,"kv_offload":false,"cache_type_k":"f16","cache_type_v":"f16","kv_mlock":false,"kv_mmap":true,"kv_unified":false,"gpu_layers_mode":"cpu","split_mode":"none","tensor_split":"","cpu_moe":false,"n_cpu_moe":0,"rpc_server_path":"","rpc_host":"127.0.0.1","rpc_port":50052,"rpc_threads":8,"rpc_device":"","rpc_cache":false,"verbose":false}"#;
        let settings: AppSettings = serde_json::from_str(json).expect("旧格式配置应可反序列化");
        assert!(!settings.mcp_enabled);
        assert!(settings.mcp_config_json.is_empty());
        assert!(settings.mcp_server_states.is_empty());
        assert!(settings.build_effective_mcp_json().is_none());
    }

    /// 默认勾选的开关名必须都在 build.rs 的清单内（防止清单改名后默认值变成无效项）
    #[test]
    fn build_cmake_options_defaults_are_all_in_catalog() {
        use crate::build::{cmake_options, OptionGroup};

        let catalog: Vec<&str> = [
            OptionGroup::General,
            OptionGroup::Cuda,
            OptionGroup::Hip,
            OptionGroup::Ui,
        ]
        .iter()
        .flat_map(|group| cmake_options(*group).iter().map(|(option, _)| *option))
        .collect();

        let defaults = default_build_cmake_options();
        assert!(
            defaults.contains(&"GGML_RPC".to_string()),
            "RPC 后端应默认开启"
        );
        for option in defaults {
            assert!(
                catalog.contains(&option.as_str()),
                "默认开关 {option} 不在编译开关清单中"
            );
        }
    }

    /// 默认值与旧配置兼容：缺少 build_cmake_options 字段的 JSON 反序列化后取默认勾选
    #[test]
    fn build_cmake_options_defaults_applied() {
        let mut value = serde_json::to_value(AppSettings::default()).expect("默认配置应可序列化");
        value
            .as_object_mut()
            .expect("配置应序列化为对象")
            .remove("build_cmake_options");

        let parsed: AppSettings = serde_json::from_value(value).expect("旧配置应可反序列化");
        assert_eq!(parsed.build_cmake_options, default_build_cmake_options());
        assert_eq!(
            AppSettings::default().build_cmake_options,
            default_build_cmake_options()
        );
    }
}
