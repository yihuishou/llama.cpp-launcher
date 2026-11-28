# llama-server 参数变更：v0.6.0 → v1.1.0

**对比文件**：`doc/server-parameter-v0.6.0.txt` vs `doc/server-parameter-v1.1.0.txt`
**生成日期**：2026-11-28
**参数条目数**：257 → 268
**前置文档**：[v0.6.0 → v0.7.0 详细变更](server-parameter-changelog-v0.6.0-to-v0.7.0.md)

> 中间还存在 `server-parameter-v0.7.0.txt` 与 `server-parameter-v0.8.0.txt`，下表「引入版本」列标注每个变更首次出现的版本，三段增量合计与总差异一致。

## ❌ 移除的参数（4 个）

| 参数 | 引入删除的版本 | v0.6.0 状态 |
|---|---|---|
| `--mlock` | v0.7.0 | DEPRECATED in favor of `--load-mode` |
| `--mmap` / `--no-mmap` | v0.7.0 | DEPRECATED in favor of `--load-mode` |
| `-dio` / `--direct-io` / `-ndio` / `--no-direct-io` | v0.7.0 | DEPRECATED in favor of `--load-mode` |
| `-dt` / `--defrag-thold N` | v1.1.0 | DEPRECATED（KV cache 碎片整理阈值） |

均已被 `--load-mode`（`-lm`，默认 `auto`）取代。

> 注：本项目 `engine/server.rs` 已不再拼接 `--mlock`/`--no-mmap`，与新行为一致。新版二进制传入已删除参数会报未知参数错误。

## ➕ 新增的参数（15 个）

### v0.7.0 引入（4 个）

| 参数 | 说明 |
|---|---|
| `--log-jsonl` / `--no-log-jsonl` | 以 JSONL 格式（每行一个 JSON 对象）输出日志到 stdout，同时关闭彩色日志（默认禁用，env: `LLAMA_ARG_LOG_JSONL`） |
| `--moe-cache-mib N` | CPU 驻留 MoE 专家的 GPU 缓存大小（MiB），多 GPU 时按 `--tensor-split` 分配（默认 0 禁用，env: `LLAMA_ARG_MOE_CACHE_MIB`） |
| `--spec-draft-n-ubatch N` | draft 上下文物理最大 batch size，调小可省 VRAM（默认 0 = 同 `--n-ubatch`，env: `LLAMA_ARG_SPEC_DRAFT_N_UBATCH`） |
| `--spec-draft-sampling {greedy,probabilistic}` | draft 采样方式：greedy 取 argmax；probabilistic 采样后由 target 拒绝采样验证（默认 greedy，env: `LLAMA_ARG_SPEC_DRAFT_SAMPLING`） |

### v0.8.0 引入（3 个）

| 参数 | 说明 |
|---|---|
| `--connect` | （实验性）通过 llama-connect 为 server 开启 P2P 隧道（默认禁用，env: `LLAMA_ARG_CONNECT`） |
| `--connect-code CODE` | 手动指定 `--connect` 使用的 40 字符码（默认每次运动生成新码，env: `LLAMA_ARG_CONNECT_CODE`） |
| `--models-memory-margin N` | router server 专用：每设备保留空闲显存 MiB，不足时按 LRU 卸载模型（默认 0 禁用，env: `LLAMA_ARG_MODELS_MEMORY_MARGIN`） |

### v1.1.0 引入（8 个）

| 参数 | 说明 |
|---|---|
| `--allow-unauthenticated-tools` | 允许在非 loopback 地址上免 API key 使用 server 工具 / MCP 服务器 / MCP 代理——仅限可信网络（默认禁用，env: `LLAMA_ARG_ALLOW_UNAUTHENTICATED_TOOLS`） |
| `--media-allow-private-urls` | 允许 http(s) 媒体 URL（如 `image_url`）指向本地/私有地址（默认禁用，仅允许公网地址，env: `LLAMA_ARG_MEDIA_ALLOW_PRIVATE_URLS`） |
| `--moe-cache-cpu-share F` | MoE 缓存满后，未命中由 CPU 从 host experts 计算（而非上传 GPU）的份额，0~1（默认 0.00，env: `LLAMA_ARG_MOE_CACHE_CPU_SHARE`） |
| `--ple` / `--shard FNAME,...` | 模型的额外 GGUF 分片，逗号分隔，可多次给出；路径可跨盘符；`--ple` 是 `--shard` 别名（env: `LLAMA_ARG_SHARD`） |
| `--tts-lang FNAME` | 音频生成语言（ISO 639-1），详见 `docs/multimodal/tts.md` |
| `--tts-voice VOICE` | 音频生成音色（随模型而异），详见 `docs/multimodal/tts.md` |
| `--ui-agent` | 在 Llama Chat 中启用 agent 模式（仅浏览器侧工具 + 浏览器直连 MCP，不含 server 工具/MCP 代理）；已用 `--agent`/`--tools`/`--ui-mcp-proxy` 时无需此参数（默认禁用，env: `LLAMA_ARG_UI_AGENT`） |
| `--ui-mcp-proxy-allow-private-urls` | 允许 MCP CORS 代理访问本地/私有地址（如 localhost 或 LAN 上的 MCP）——能触达代理者即可触达本地网络；仅在 `--ui-mcp-proxy` 生效时有用（默认禁用，env: `LLAMA_ARG_UI_MCP_PROXY_ALLOW_PRIVATE_URLS`） |

## 🔄 默认值 / 语义变化（22 个）

### v0.7.0 变化（14 个）

| 参数 | v0.6.0 | v0.7.0 |
|---|---|---|
| `--port` | 默认 **8080** | 默认 **9931** ⚠️ |
| `--host` | 单 IP，或以 `.sock` 结尾绑定 UNIX socket（默认 127.0.0.1） | 支持**逗号分隔多地址**监听；多个 TCP 地址时 `::` 仅绑 IPv6；重叠地址行为未定义（默认 127.0.0.1） |
| `-devd` / `--spec-draft-device` | none = 不 offload（默认不 offload） | 默认**跟随 `--device`** |
| `-mmdev` / `--mmproj-device` | 默认 auto | 默认**跟随 `--device`** |
| `-cram` / `--cache-ram` | 默认 8192，-1 无限制，0 禁用 | 新增：decision 模型默认 0（其余不变） |
| `--json-schema` / `--json-schema-file` | 示例 `{}` 表示任意 JSON 对象；外部 `$ref` 需用 `--grammar` + `json_schema_to_grammar.py` 转换 | 示例改为 `{"type": "object"}`；删除外部 `$ref` 限制说明 |

采样类参数新增环境变量支持（参数本身不变）：

| 参数 | 新增环境变量 |
|---|---|
| `--temp` / `--temperature` | `LLAMA_ARG_TEMPERATURE` |
| `--top-p` | `LLAMA_ARG_TOP_P` |
| `--min-p` | `LLAMA_ARG_MIN_P` |
| `--repeat-penalty` | `LLAMA_ARG_REPEAT_PENALTY` |
| `--presence-penalty` | `LLAMA_ARG_PRESENCE_PENALTY` |
| `--frequency-penalty` | `LLAMA_ARG_FREQUENCY_PENALTY` |
| `--slot-save-path` | `LLAMA_ARG_SLOT_SAVE_PATH` |

### v1.1.0 变化（8 个）

| 参数 | 变更 |
|---|---|
| `--cache-type-k` / `--cache-type-v` | KV 量化允许值新增 **`f8_e4m3`** |
| `--spec-draft-type-k` / `--spec-draft-type-v` | draft 模型 KV 量化允许值新增 **`f8_e4m3`** |
| `--spec-type` | 可选值新增 **`draft-dflash2`**、**`draft-lilicorr`** |
| `--cors-origins` | 特殊值 `localhost` 语义改为「仅允许同源请求（如内置 UI）」，不再反射 Origin 头 |
| `--ui` / `--no-ui` / `--no-webui` | 描述改名：Web UI → **Llama Chat, the built-in chat app** |
| `--ui-mcp-proxy` | 新增说明：本地/私有地址默认拒绝（除非加 `--ui-mcp-proxy-allow-private-urls`）；出于安全，默认把 `--cors-origins` 限制为 localhost |

## 对启动器的影响

1. **`--port` 默认值 8080 → 9931**（v0.7.0 起）：若 `llama_cpp_launcher_settings.json` 中有沿用旧默认值的配置需注意。
2. **`--mlock` / `--no-mmap` / `--direct-io` 彻底失效**（v0.7.0 起）、**`--defrag-thold` 失效**（v1.1.0 起）：传入会报未知参数（本项目已改用 `--load-mode`，无需改动）。
3. **`--host` 支持多地址**、**`--mmproj-device`/`--spec-draft-device` 默认跟随 `--device`**：涉及启动参数拼接与设备选择逻辑时需对照新语义。
4. **`--ui` 文案改为 Llama Chat**：UI 中「Web UI」相关按钮/文案如需跟上游命名可考虑同步。
5. rpc-server 与 kvmem 文档无对应新版本，本次仅对比 server。
