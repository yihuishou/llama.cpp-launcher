//! 全局跨模块搜索索引（支持中文 / 英文与 CLI flag 模糊匹配，并精准跳转至页面与卡片）

use crate::i18n::Language;
use crate::ui::shell_state::NavPage;

#[derive(Clone, Debug)]
pub struct SearchEntry {
    pub title: &'static str,
    pub module_sub: &'static str,
    pub keywords: &'static str,
    pub page: NavPage,
    pub section_idx: usize,
    pub highlight_query: &'static str,
}

pub fn all_entries(lang: &Language, is_kvmem: bool) -> Vec<SearchEntry> {
    let zh = matches!(lang, Language::Zh);
    // KVMem 卡仅在选中 kvmem 构建时渲染在 index 4，导致后续 Params 卡索引 +1
    let p_off = if is_kvmem { 1usize } else { 0usize };

    let mut out = Vec::with_capacity(64);

    macro_rules! push {
        ($zh_t:expr, $en_t:expr, $zh_s:expr, $en_s:expr, $kw:expr, $page:expr, $sec:expr, $hl:expr) => {
            out.push(SearchEntry {
                title: if zh { $zh_t } else { $en_t },
                module_sub: if zh { $zh_s } else { $en_s },
                keywords: $kw,
                page: $page,
                section_idx: $sec,
                highlight_query: $hl,
            });
        };
    }

    // ── 预设管理 ──
    push!(
        "预设管理 · 常用 / 临时 / 颜色与分享",
        "Presets · Common / Imported / Color & Share",
        "预设管理",
        "Presets",
        "preset share import export color copy paste 预设 分享 导入 颜色 复制 粘贴 新建",
        NavPage::Presets,
        0,
        ""
    );

    // ── 服务器配置 ──
    push!(
        "llama-server 可执行文件路径 / 自动探测 / 检查版本",
        "llama-server Executable Path / Auto Detect / Check Version",
        "服务器 · 配置",
        "Service · Config",
        "server binary path auto detect version 可执行文件 路径 自动探测 版本",
        NavPage::Server,
        0,
        ""
    );
    push!(
        "llama.cpp 类型 / 分支 / 发布渠道 / 硬件后端变体 / 下载",
        "llama.cpp Type / Branch / Channel / Variant / Download",
        "服务器 · 配置",
        "Service · Config",
        "official lemonade turboquant cuda rocm vulkan sycl openvino stable nightly download 下载 分支 类型 后端",
        NavPage::Server,
        0,
        ""
    );
    push!(
        "监听地址 --host / 监听端口 --port / 并发槽位 --parallel / 模型别名 --alias",
        "Listen Host --host / Port --port / Parallel --parallel / Alias --alias",
        "服务器 · 网络",
        "Service · Network",
        "host port parallel slots alias 监听 地址 端口 并发 别名 0.0.0.0 127.0.0.1",
        NavPage::Server,
        1,
        ""
    );
    push!(
        "详细输出 --verbose / 日志时间戳 / 离线模式 --offline / RPC 模式",
        "Verbose --verbose / Timestamps / Offline --offline / RPC Mode",
        "服务器 · 功能",
        "Service · Features",
        "verbose timestamps offline rpc endpoints 详细 日志 时间戳 离线 远程",
        NavPage::Server,
        2,
        ""
    );
    push!(
        "网页客户端 --webui / 静态目录 --path / 日志级别 --log-verbosity",
        "WebUI Client --webui / Static Dir --path / Log Verbosity",
        "服务器 · 功能",
        "Service · Features",
        "webui no-webui static path log verbosity 网页 客户端 日志级别",
        NavPage::Server,
        2,
        ""
    );
    push!(
        "API Key --api-key / API 前缀 / CORS --cors-origins / 端口复用 / SSL 证书",
        "API Key / Prefix / CORS / Reuse Port / SSL Cert & Key",
        "服务器 · API安全",
        "Service · API Security",
        "api-key api-prefix cors reuse-port ssl cert key 安全 密钥 证书 跨域",
        NavPage::Server,
        3,
        ""
    );

    // ── 远程调用 RPC ──
    push!(
        "rpc-server 路径 / 主机 / 端口 / 线程数 / 设备 --device",
        "rpc-server Path / Host / Port / Threads / Device --device",
        "远程调用 · RPC",
        "Remote · RPC",
        "rpc-server host port threads device 远程 调用 设备 节点",
        NavPage::RemoteRpc,
        0,
        ""
    );
    push!(
        "RPC 本地缓存 --cache / 查看与清理缓存目录",
        "RPC Local Cache --cache / Inspect & Clear Cache Dir",
        "远程调用 · 缓存",
        "Remote · Cache",
        "rpc cache clear size 缓存 清理",
        NavPage::RemoteRpc,
        1,
        ""
    );

    // ── 模型文件 ──
    push!(
        "模型目录选择 / 自动检测 / 创建 models 目录",
        "Model Directory / Auto Detect / Create models Folder",
        "模型 · 目录",
        "Model · Directory",
        "model dir folder detect 模型 文件夹 目录",
        NavPage::Model,
        0,
        ""
    );
    push!(
        "GGUF 主模型文件选择 / 查看详情 / 分割与分片合并",
        "GGUF Main Model File / Details / Split & Merge Shards",
        "模型 · 文件",
        "Model · GGUF Files",
        "gguf model details split merge shard 主模型 分片 分割 合并 详情",
        NavPage::Model,
        1,
        ""
    );
    push!(
        "多模态投影文件 --mmproj 选择",
        "Multimodal Projector --mmproj Selection",
        "模型 · mmproj",
        "Model · mmproj",
        "mmproj vision clip 多模态 视觉",
        NavPage::Model,
        2,
        ""
    );
    push!(
        "DFlash 草稿模型文件选择",
        "DFlash Draft Model Selection",
        "模型 · DFlash",
        "Model · DFlash",
        "dflash draft 草稿",
        NavPage::Model,
        3,
        ""
    );

    // ── 参数全集（15+1 张卡片）──
    push!(
        "上下文大小 --ctx-size / 最大上下文测算 / Batch -b / UBatch -ub / 超时 --timeout",
        "Context Size --ctx-size / Max Context VRAM / Batch / UBatch / Timeout",
        "参数 · 上下文与批处理",
        "Params · Context & Batch",
        "ctx-size context batch-size ubatch-size timeout 上下文 批次 超时 显存测算",
        NavPage::Params,
        0,
        "--ctx-size"
    );
    push!(
        "KV 缓存比例估算 / Flash Attention --flash-attn / 自动显存适配 --fit / --fit-target / --fit-ctx",
        "KV Cache Ratio / Flash Attention --flash-attn / Auto Fit --fit / --fit-target / --fit-ctx",
        "参数 · 上下文与批处理",
        "Params · Context & Batch",
        "kv-cache flash-attn fa fit fit-target fit-ctx 显存 适配 注意力",
        NavPage::Params,
        0,
        "--flash-attn"
    );
    push!(
        "深度思考 --reasoning / 思考格式 --reasoning-format / 思考强度 / Budget / Jinja 对话模板",
        "Reasoning --reasoning / Format / Effort / Budget / Jinja Chat Template",
        "参数 · 思考与对话",
        "Params · Thinking & Chat",
        "reasoning format effort preserve budget jinja chat-template chat-template-file 思考 推理 深度 对话 模板",
        NavPage::Params,
        1,
        "--reasoning"
    );
    push!(
        "GPU 卸载层数 -ngl / 懒加载 / Split Mode / Tensor Split 比例",
        "GPU Layers -ngl / Lazy Read / Split Mode / Tensor Split",
        "参数 · GPU与设备",
        "Params · GPU & Device",
        "n-gpu-layers ngl tensor-read-lazy split-mode tensor-split gpu 卸载 层数 分割 张量",
        NavPage::Params,
        2,
        "--n-gpu-layers"
    );
    push!(
        "MoE CPU 卸载 --cpu-moe / --override-tensor / NUMA / CPU Mask / Main GPU / 设备探针 --device",
        "MoE CPU Offload / Override Tensor / NUMA / CPU Mask / Main GPU / Device Probe",
        "参数 · GPU与设备",
        "Params · GPU & Device",
        "cpu-moe n-cpu-moe n-cpu-ffn override-tensor numa cpu-mask cpu-range main-gpu device list-devices ffn ngram rpc",
        NavPage::Params,
        2,
        "--device"
    );
    push!(
        "模型加载模式 --load-mode (mmap / mlock / dio) / Cache Prompt / Reuse / Context Shift / SWA Full",
        "Load Mode --load-mode (mmap / mlock / dio) / Cache Prompt / Reuse / Context Shift",
        "参数 · KV缓存与内存",
        "Params · KV Cache & Mem",
        "load-mode mmap mlock dio cache-prompt cache-reuse context-shift cache-ram no-host kv-offload swa-full",
        NavPage::Params,
        3,
        "--load-mode"
    );
    push!(
        "KV Cache 量化类型 --cache-type-k / --cache-type-v / turbo2 / turbo3 / turbo4 / --kv-unified",
        "KV Cache Types --cache-type-k / --cache-type-v / turbo2 / turbo3 / turbo4 / --kv-unified",
        "参数 · KV缓存与内存",
        "Params · KV Cache & Mem",
        "cache-type-k cache-type-v turbo2 turbo3 turbo4 kv-unified kv-dtype moe-cache-mib ctx-checkpoints",
        NavPage::Params,
        3,
        "--cache-type-k"
    );
    if is_kvmem {
        push!(
            "KVMem 分级记忆配置 --kvmem / Budget / GPU Ratio / CPU GB / NVMe Offload",
            "KVMem Tiered Memory --kvmem / Budget / GPU Ratio / CPU GB / NVMe",
            "参数 · KVMem",
            "Params · KVMem",
            "kvmem budget block-tokens sink-tokens gen-reserve gpu-ratio cpu-gb nvme harvest",
            NavPage::Params,
            4,
            "--kvmem"
        );
    }
    push!(
        "推测解码 Speculative Decoding (--spec-type: draft-* / ngram-simple / eagle3 / mtp / dflash)",
        "Speculative Decoding (--spec-type: draft-* / ngram-* / eagle3 / mtp / dflash)",
        "参数 · 投机解码",
        "Params · Speculative",
        "spec-type spec-draft eagle3 mtp dflash dspark lilicorr ngram-simple ngram-map ngram-mod speculative 投机 推测 解码",
        NavPage::Params,
        4 + p_off,
        "--spec-type"
    );
    push!(
        "多模态视觉与视频 (--mmproj-auto / --mmproj-device / Image Tokens / Video FPS / FFmpeg)",
        "Multimodal Vision & Video (--mmproj-auto / --mmproj-device / Image Tokens / Video FPS)",
        "参数 · 多模态",
        "Params · Multimodal",
        "mmproj-auto mmproj-offload mmproj-device image-min-tokens image-max-tokens mtmd video-fps ffmpeg 多模态 图像 视频",
        NavPage::Params,
        5 + p_off,
        "--mmproj"
    );
    push!(
        "CPU 线程数 --threads / --threads-batch / --predict / --keep / --seed",
        "CPU Threads --threads / --threads-batch / --predict / --keep / --seed",
        "参数 · 线程",
        "Params · Threads",
        "threads threads-batch predict n-predict keep seed 线程 生成长度 随机种子",
        NavPage::Params,
        6 + p_off,
        "--threads"
    );
    push!(
        "基础采样参数 (--temp / --top-p / --top-k / --repeat-penalty / DRY / Logit Bias)",
        "Sampling (--temp / --top-p / --top-k / --repeat-penalty / DRY / Logit Bias)",
        "参数 · 基础采样",
        "Params · Sampling",
        "temp temperature top-p top-k repeat-penalty frequency-penalty presence-penalty repeat-last-n dry-multiplier logit-bias 温度 采样 惩罚",
        NavPage::Params,
        7 + p_off,
        "--temp"
    );
    push!(
        "高级采样器 (--min-p / --top-n-sigma / XTC / Typical-P / Mirostat / Dynatemp / --sampler-seq)",
        "Advanced Samplers (--min-p / --top-n-sigma / XTC / Typical-P / Mirostat / Dynatemp)",
        "参数 · 高级采样器",
        "Params · Samplers",
        "min-p top-n-sigma xtc typical mirostat dynatemp sampler-seq 高级 采样器",
        NavPage::Params,
        8 + p_off,
        "--min-p"
    );
    push!(
        "结构化输出 (--json-schema / --grammar / --grammar-file / --json-schema-file)",
        "Structured Output (--json-schema / --grammar / --grammar-file)",
        "参数 · 结构化输出",
        "Params · Structured",
        "json-schema grammar grammar-file json-schema-file 结构化 语法",
        NavPage::Params,
        9 + p_off,
        "--json-schema"
    );
    push!(
        "长上下文与 RoPE / YaRN 缩放 (--rope-scaling / --rope-freq-base / --yarn-*)",
        "Long Context & RoPE / YaRN Scaling (--rope-scaling / --rope-freq-base / --yarn-*)",
        "参数 · 长上下文",
        "Params · Long Context",
        "rope-scaling rope-scale rope-freq-base rope-freq-scale yarn 长上下文 旋转位置",
        NavPage::Params,
        10 + p_off,
        "--rope-scaling"
    );
    push!(
        "适配器与微调向量 (--lora / --lora-scaled / --control-vector)",
        "Adapters (--lora / --lora-scaled / --control-vector)",
        "参数 · 适配器",
        "Params · Adapters",
        "lora lora-scaled control-vector 适配器 控制向量",
        NavPage::Params,
        11 + p_off,
        "--lora"
    );
    push!(
        "运行时控制与指标 (--slot-save-path / --sleep-idle-seconds / --threads-http / --metrics / --log-jsonl)",
        "Runtime & Telemetry (--slot-save-path / --sleep-idle-seconds / --metrics / --log-jsonl)",
        "参数 · 运行时",
        "Params · Runtime",
        "slot-save-path sleep-idle-seconds threads-http metrics log-jsonl 运行时 休眠 指标",
        NavPage::Params,
        12 + p_off,
        "--metrics"
    );
    push!(
        "加载校验与调度 (--check-tensors / --shard / --no-warmup / --cont-batching / --override-kv / --prio)",
        "Loading & Scheduling (--check-tensors / --shard / --no-warmup / --cont-batching / --prio)",
        "参数 · 加载调度",
        "Params · Loading",
        "check-tensors shard warmup no-warmup cont-batching override-kv prio 加载 预热 连续批处理 优先级",
        NavPage::Params,
        13 + p_off,
        "--check-tensors"
    );
    push!(
        "嵌入向量与重排序 (--embeddings / --pooling / --rerank)",
        "Embeddings & Reranking (--embeddings / --pooling / --rerank)",
        "参数 · 嵌入与重排序",
        "Params · Embeddings",
        "embeddings pooling rerank 嵌入 池化 重排序",
        NavPage::Params,
        14 + p_off,
        "--embeddings"
    );

    // ── MCP / 日志 / 编译 / 设置 ──
    push!(
        "MCP 服务器代理开关 / 编辑 mcpServers JSON",
        "MCP Proxy Toggle / Edit mcpServers JSON",
        "MCP 管理",
        "MCP",
        "mcp mcpServers json 代理 工具",
        NavPage::Mcp,
        0,
        ""
    );
    push!(
        "服务器运行日志 / 清空 / 最大行数 / 自动滚动",
        "Server Logs / Clear / Max Lines / Auto Scroll",
        "日志 · Server",
        "Logs · Server",
        "server logs clear autoscroll 服务器 日志",
        NavPage::ServerLogs,
        0,
        ""
    );
    push!(
        "远程 RPC 运行日志",
        "Remote RPC Logs",
        "日志 · RPC",
        "Logs · RPC",
        "rpc logs 远程 日志",
        NavPage::RpcLogs,
        0,
        ""
    );
    push!(
        "完整启动命令行预览与复制 (Server & RPC CLI)",
        "Full Launch CLI Command Preview & Copy",
        "日志 · 命令",
        "Logs · Command",
        "cli command preview copy 启动 命令 预览 复制",
        NavPage::LaunchCommand,
        0,
        ""
    );
    push!(
        "编译环境检测 (Git / CMake / MSVC / CUDA / ROCm)",
        "Build Environment Check (Git / CMake / MSVC / CUDA / ROCm)",
        "编译 · 环境",
        "Build · Environment",
        "build env check git cmake msvc cuda rocm hipcc 编译 环境 检测",
        NavPage::Build,
        0,
        ""
    );
    push!(
        "源码仓库克隆与分支 / Tag 拉取",
        "Git Repository Clone / Branch & Tag Update",
        "编译 · 源码",
        "Build · Source",
        "git clone update branch tag 克隆 更新 仓库 源码",
        NavPage::Build,
        1,
        ""
    );
    push!(
        "CMake 编译选项 (General / CUDA / ROCm / WebUI)",
        "CMake Options (General / CUDA / ROCm / WebUI)",
        "编译 · CMake",
        "Build · CMake",
        "cmake options ggml_cuda llama_build_ui 编译 选项",
        NavPage::Build,
        2,
        ""
    );
    push!(
        "CMake 命令预览与开始编译",
        "CMake Preview & Start Compile",
        "编译 · 执行",
        "Build · Compile",
        "compile build start command preview 编译 执行",
        NavPage::Build,
        3,
        ""
    );
    push!(
        "llama.cpp 编译日志",
        "llama.cpp Build Logs",
        "编译 · 日志",
        "Build · Logs",
        "build logs 编译 日志",
        NavPage::BuildLogs,
        0,
        ""
    );
    push!(
        "默认启动界面 / 语言 / 开机自启 / 实时保存 / 快捷方式",
        "Default Start View / Language / Auto-Start / Realtime Save / Shortcut",
        "设置 · 常规",
        "Settings · General",
        "default start view language auto start realtime save shortcut 默认 启动 语言 自启 保存 快捷方式",
        NavPage::Settings,
        0,
        ""
    );
    push!(
        "主题强调色 (6 色) / 浅色与深色模式",
        "Accent Theme Colors / Light & Dark Mode",
        "设置 · 外观",
        "Settings · Appearance",
        "theme color accent light dark 主题 颜色 深色 浅色",
        NavPage::Settings,
        1,
        ""
    );
    push!(
        "日志落盘 / 调试模式 / Linux Systemd 系统服务管理",
        "Log to File / Debug Mode / Linux Systemd Service",
        "设置 · 调试与服务",
        "Settings · Debug & Service",
        "log file debug systemd linux service 调试 服务 守护进程",
        NavPage::Settings,
        2,
        ""
    );
    push!(
        "关于启动器 / 检查自更新",
        "About Launcher / Check for Self-Update",
        "设置 · 关于",
        "Settings · About",
        "about update version repository 关于 更新 版本",
        NavPage::Settings,
        3,
        ""
    );

    out
}

pub fn search(lang: &Language, query: &str, is_kvmem: bool) -> Vec<SearchEntry> {
    let entries = all_entries(lang, is_kvmem);
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries;
    }
    entries
        .into_iter()
        .filter(|e| {
            e.title.to_lowercase().contains(&q)
                || e.module_sub.to_lowercase().contains(&q)
                || e.keywords.to_lowercase().contains(&q)
        })
        .collect()
}
