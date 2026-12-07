use crate::config::settings::AppSettings;
use crate::gguf_tools::{self, Operation as ToolOperation, ToolHandle, ToolState};
use crate::i18n;
use crate::theme::Palette;
use crate::ui::widgets;
use poll_promise::Promise;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type ScanCacheMap = HashMap<(PathBuf, u8), (Instant, Vec<PathBuf>)>;

// 跨帧持有的异步加载任务（Promise 不实现 Clone/Sync，无法存入 egui 临时数据）
thread_local! {
    static DETAIL_PROMISE: RefCell<Option<Promise<Result<ModelDetails, String>>>> = const { RefCell::new(None) };
    /// 分割 / 合并后台任务（ToolHandle 含子进程，同样无法存入 egui 临时数据）
    static TOOL_HANDLE: RefCell<Option<ToolHandle>> = const { RefCell::new(None) };
    /// 模型目录递归扫描缓存（2 秒 TTL，避免高频滚动或动画帧重复遍历磁盘）
    static SCAN_CACHE: RefCell<ScanCacheMap> = RefCell::new(HashMap::new());
    /// 文件大小缓存（5 秒 TTL，避免每帧 stat 磁盘）
    static SIZE_CACHE: RefCell<HashMap<PathBuf, (Instant, u64)>> = RefCell::new(HashMap::new());
}

fn file_size_cached(path: &Path) -> u64 {
    let now = Instant::now();
    if let Some(sz) = SIZE_CACHE.with(|cell| {
        cell.borrow()
            .get(path)
            .filter(|(ts, _)| now.duration_since(*ts) < Duration::from_secs(5))
            .map(|(_, s)| *s)
    }) {
        return sz;
    }
    let sz = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    SIZE_CACHE.with(|cell| {
        cell.borrow_mut().insert(path.to_path_buf(), (now, sz));
    });
    sz
}

fn mode_key(mode: FileMode) -> u8 {
    match mode {
        FileMode::Main => 0,
        FileMode::Mmproj => 1,
        FileMode::Dflash => 2,
    }
}

fn collect_model_files_cached(dir: &Path, mode: FileMode) -> Vec<PathBuf> {
    let key = (dir.to_path_buf(), mode_key(mode));
    let now = Instant::now();
    if let Some(cached) = SCAN_CACHE.with(|cell| {
        let map = cell.borrow();
        map.get(&key)
            .filter(|(ts, _)| now.duration_since(*ts) < Duration::from_secs(2))
            .map(|(_, list)| list.clone())
    }) {
        return cached;
    }
    let fresh = collect_model_files(dir, mode);
    SCAN_CACHE.with(|cell| {
        cell.borrow_mut().insert(key, (now, fresh.clone()));
    });
    fresh
}

pub fn invalidate_scan_cache() {
    SCAN_CACHE.with(|cell| cell.borrow_mut().clear());
}

/// 自动检测模型文件夹
fn auto_detect_model_dir() -> Option<std::path::PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();

    let dirs: Vec<_> = match std::fs::read_dir(&exe_dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .collect(),
        Err(_) => return None,
    };

    let models_dir = dirs.iter().find(|e| {
        e.file_name()
            .to_string_lossy()
            .to_lowercase()
            .eq_ignore_ascii_case("models")
    });
    if let Some(dir) = models_dir {
        return Some(dir.path());
    }

    let model_dir = dirs.iter().find(|e| {
        e.file_name()
            .to_string_lossy()
            .to_lowercase()
            .eq_ignore_ascii_case("model")
    });
    if let Some(dir) = model_dir {
        return Some(dir.path());
    }

    None
}

/// 文件名解析为彩色标签（9 色方案）
fn parse_tags(filename: &str) -> Vec<(String, egui::Color32)> {
    let stem = filename.strip_suffix(".gguf").unwrap_or(filename);

    let purple = egui::Color32::from_rgb(180, 120, 255); // 参数量
    let orange = egui::Color32::from_rgb(255, 165, 0); // 量化类型
    let gray = egui::Color32::from_rgb(160, 160, 160); // 版本号
    let green = egui::Color32::from_rgb(100, 200, 100); // 训练方法
    let blue = egui::Color32::from_rgb(100, 150, 255); // 模型名称 (兜底)
    let yellow = egui::Color32::from_rgb(255, 215, 0); // 精度
    let pink = egui::Color32::from_rgb(255, 100, 130); // LoRA/Adapter
    let brown = egui::Color32::from_rgb(205, 133, 63); // 上下文长度
    let cyan = egui::Color32::from_rgb(0, 210, 210); // 架构类型

    let mut tags = Vec::new();
    for part in stem.split('-') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }

        let lower = trimmed.to_lowercase();
        let color = if is_param_size(&lower) {
            purple
        } else if is_quantization(&lower) {
            orange
        } else if trimmed.chars().all(|c| c.is_ascii_digit() || c == '.') {
            gray
        } else if is_training_method(&lower) {
            green
        } else if lower.contains("fp16")
            || lower.contains("bf16")
            || lower.contains("f32")
            || lower.contains("fp8")
        {
            yellow
        } else if lower.contains("lora") || lower.contains("adapter") || lower.contains("delta") {
            pink
        } else if is_context_length(&lower) {
            brown
        } else if lower.contains("mamba")
            || lower.contains("rwkv")
            || lower.contains("hyena")
            || lower.contains("decoder")
        {
            cyan
        } else {
            blue
        };

        tags.push((trimmed.to_string(), color));
    }

    tags
}

fn is_param_size(s: &str) -> bool {
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    has_digit && (s.ends_with('b') || s.ends_with('m'))
}

fn is_quantization(s: &str) -> bool {
    if s.starts_with("iq") && s.chars().nth(2).is_some_and(|c| c.is_ascii_digit()) {
        return true;
    }
    s.starts_with('q') && s.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
}

fn is_training_method(s: &str) -> bool {
    s.contains("instruct")
        || s.contains("chat")
        || s.contains("sft")
        || s.contains("rlhf")
        || s.contains("dpo")
        || s.contains("orpo")
        || s.contains("grpo")
}

fn is_context_length(s: &str) -> bool {
    if s.ends_with('k') && s.contains(|c: char| c.is_ascii_digit()) {
        return true;
    }
    s.contains("long") || s == "128" || s == "64" || s == "32"
}

fn is_mmproj_file(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    lower.contains("mmproj")
        || lower.contains("clip")
        || (lower.contains("proj") && lower.contains("vision"))
}

fn is_dflash_file(filename: &str) -> bool {
    filename.to_lowercase().contains("dflash")
}

/// 使用正则表达式匹配分片文件（标准格式：name-NNNNN-of-NNNNN.gguf）
fn is_shard_file(filename: &str) -> bool {
    // 匹配 "my-model-00001-of-00003.gguf" 格式
    // 标准命名：<name>-%05d-of-%05d.gguf
    regex::Regex::new(r"-\d{5}-of-\d{5}\.gguf$").is_ok_and(|re| re.is_match(filename))
}

/// 提取分片文件的组名（基础名称部分）
/// 用于分片合并：my-model-00001-of-00003.gguf → "my-model"
fn extract_shard_group(filename: &str) -> Option<String> {
    // 匹配标准格式：name-NNNNN-of-NNNNN.gguf
    regex::Regex::new(r"-(\d{5})-of-(\d{5})\.gguf$")
        .ok()?
        .find(filename)
        .and_then(|m| {
            let before_shard = &filename[..m.start()];
            Some(before_shard.to_string())
        })
}

/// 递归收集模型文件。选中的目录及其所有子目录都会被扫描，
/// 并跳过符号链接目录，避免循环引用导致界面卡住。
/// 返回所有模型相关文件（普通 .gguf + 分片文件 .partNofM.gguf），
/// 合并显示逻辑由 render_file_list 处理。
fn collect_model_files(dir: &std::path::Path, mode: FileMode) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            files.extend(collect_model_files(&path, mode));
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let name = entry
            .file_name()
            .to_string_lossy()
            .to_string()
            .to_lowercase();
        // 收集所有模型相关文件：普通 .gguf 和分片文件
        if name.ends_with(".gguf") || is_shard_file(&name) {
            let include = match mode {
                FileMode::Main => !is_mmproj_file(&name) && !is_dflash_file(&name),
                FileMode::Mmproj => is_mmproj_file(&name),
                FileMode::Dflash => is_dflash_file(&name),
            };
            if include {
                files.push(path);
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_is_shard_file() {
        // 标准格式：name-NNNNN-of-NNNNN.gguf
        assert!(is_shard_file("my-model-00001-of-00003.gguf"));
        assert!(is_shard_file("model-00002-of-00003.gguf"));
        assert!(!is_shard_file("model.gguf"));
        assert!(!is_shard_file("model.gguf.part-1"));
        assert!(!is_shard_file("model-001-of-003.gguf")); // 非 5 位数
    }

    #[test]
    fn test_collect_model_files_shard_and_gguf() {
        // 创建临时目录并写入测试文件
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();

        // 创建普通 .gguf 文件
        fs::write(path.join("model1.gguf"), b"test").unwrap();
        fs::write(path.join("model2.gguf"), b"test").unwrap();

        // 创建分片文件（标准格式）
        fs::write(path.join("my-model-00001-of-00003.gguf"), b"part1").unwrap();
        fs::write(path.join("my-model-00002-of-00003.gguf"), b"part2").unwrap();
        fs::write(path.join("my-model-00003-of-00003.gguf"), b"part3").unwrap();

        // 创建 mmproj 文件（Main 模式下应被过滤）
        fs::write(path.join("proj.gguf.mmproj"), b"test").unwrap();

        let collected = collect_model_files(path, FileMode::Main);

        // 验证：应该收集到 5 个文件（2 个普通 .gguf + 3 个分片文件）
        assert_eq!(collected.len(), 5);

        // 验证分片文件被正确收集
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("00001-of-00003.gguf")));
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("00002-of-00003.gguf")));
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("00003-of-00003.gguf")));

        // 验证普通 .gguf 文件被正确收集
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("model1.gguf")));
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("model2.gguf")));

        // mmproj 文件不应被收集
        assert!(!collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".mmproj")));
    }

    #[test]
    fn test_collect_model_files_subdir() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();

        // 创建子目录
        let subdir = path.join("subdir");
        fs::create_dir(&subdir).unwrap();

        // 在子目录中创建 .gguf 文件
        fs::write(subdir.join("sub_model.gguf"), b"test").unwrap();
        fs::write(subdir.join("sub_model-00001-of-00002.gguf"), b"part1").unwrap();

        let collected = collect_model_files(path, FileMode::Main);

        // 子目录中的文件也应该被收集
        assert_eq!(collected.len(), 2);
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("sub_model")));
        assert!(collected.iter().any(|p| p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("00001-of-00002")));
    }

    #[test]
    fn test_collect_model_files_empty_dir() {
        let temp_dir = TempDir::new().unwrap();
        let collected = collect_model_files(temp_dir.path(), FileMode::Main);
        assert!(collected.is_empty());
    }

    #[test]
    fn test_collect_model_files_nonexistent_dir() {
        let collected =
            collect_model_files(std::path::Path::new("/nonexistent/path"), FileMode::Main);
        assert!(collected.is_empty());
    }

    #[test]
    fn test_shard_merge_display_logic() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();

        // 创建分片文件（标准格式）
        fs::write(path.join("my-model-00001-of-00003.gguf"), b"part1").unwrap();
        fs::write(path.join("my-model-00002-of-00003.gguf"), b"part2").unwrap();
        fs::write(path.join("my-model-00003-of-00003.gguf"), b"part3").unwrap();
        // 创建普通 gguf 文件
        fs::write(path.join("another.gguf"), b"data").unwrap();

        let entries = collect_model_files(path, FileMode::Main);
        // collect_model_files 现在返回所有文件（包括分片），共 4 个
        assert_eq!(entries.len(), 4);

        // 验证 collect_model_files 返回了所有文件（包括分片）
        let filenames: Vec<_> = entries
            .iter()
            .map(|e| e.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert!(filenames.contains(&"my-model-00001-of-00003.gguf".to_string()));
        assert!(filenames.contains(&"my-model-00002-of-00003.gguf".to_string()));
        assert!(filenames.contains(&"my-model-00003-of-00003.gguf".to_string()));
        assert!(filenames.contains(&"another.gguf".to_string()));

        // 验证 render_file_list 中的分片合并逻辑：
        // 分片文件会被合并，普通文件单独显示
        // 验证 group 名提取逻辑
        let mut shard_map: HashMap<String, Vec<&PathBuf>> = HashMap::new();
        for entry in &entries {
            let filename = entry.file_name().unwrap().to_string_lossy().to_string();
            if is_shard_file(&filename) {
                let shard_group = extract_shard_group(&filename).unwrap_or(filename.clone());
                shard_map.entry(shard_group).or_default().push(entry);
            }
        }

        // 分片文件被分组到 "my-model"
        assert_eq!(shard_map.len(), 1);
        assert!(shard_map.contains_key("my-model"));
        assert_eq!(shard_map.get("my-model").unwrap().len(), 3);

        // 普通文件未被分组
        assert!(!shard_map.contains_key("another.gguf"));
    }

    #[test]
    fn test_shard_merge_total_size() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path();

        fs::write(path.join("my-model-00001-of-00003.gguf"), vec![0u8; 1024]).unwrap();
        fs::write(path.join("my-model-00002-of-00003.gguf"), vec![0u8; 2048]).unwrap();
        fs::write(path.join("my-model-00003-of-00003.gguf"), vec![0u8; 512]).unwrap();

        let entries = collect_model_files(path, FileMode::Main);

        let mut shard_map: HashMap<String, Vec<&PathBuf>> = HashMap::new();
        for entry in &entries {
            let filename = entry.file_name().unwrap().to_string_lossy().to_string();
            if is_shard_file(&filename) {
                let shard_group = extract_shard_group(&filename).unwrap_or(filename.clone());
                shard_map.entry(shard_group).or_default().push(entry);
            }
        }

        let shards = shard_map.get("my-model").unwrap();
        let total_size: u64 = shards
            .iter()
            .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
            .sum();
        assert_eq!(total_size, 3584); // 1024 + 2048 + 512
    }
}

#[derive(Clone, Copy, PartialEq)]
enum FileMode {
    Main,
    Mmproj,
    Dflash,
}

/// 模型条目上的工具操作
enum ToolRequest {
    Split(PathBuf),
    Merge {
        first_shard: PathBuf,
        shard_count: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolKind {
    Split,
    Merge,
}

/// 分割 / 合并表单弹窗的跨帧状态
#[derive(Clone)]
struct ToolDialogState {
    kind: ToolKind,
    /// 分割时为模型文件，合并时为第一个分片
    input: PathBuf,
    /// 打开弹窗时解析一次，避免每帧递归搜索工具目录
    tool: Option<PathBuf>,
    split_size: String,
    merge_name: String,
    shard_count: usize,
}

fn tool_dialog_id() -> egui::Id {
    egui::Id::new("gguf_tool_dialog")
}

/// 模型详情（点击 📋 按钮后读取的 GGUF 元数据）
#[derive(Debug, Clone, Default)]
struct ModelDetails {
    /// 文件名
    file_name: String,
    /// 文件大小（字节）
    file_size: u64,
    /// 架构 (general.architecture)
    architecture: String,
    /// 参数量（人类可读，如 "27B"）
    parameters: String,
    /// 量化类型（人类可读，如 "Mostly Q4_0"）
    quantization: String,
    /// 上下文长度（若存在）
    context_length: Option<u64>,
    /// 嵌入维度（若存在）
    embedding_length: Option<u64>,
    /// 层数（若存在）
    block_count: Option<u64>,
    /// 张量数量
    tensor_count: u64,
    /// N-gram 张量大小（字节），若存在 per_layer_token_embd.weight 则显示
    ngram_tensor_size: Option<u64>,
}

/// 模型详情弹窗的跨帧状态（存于 Ui 临时数据，按钮点击后保持打开）
#[derive(Clone, Default)]
struct DetailsPopupState {
    /// 弹窗是否打开
    open: bool,
    /// 弹窗展示的详情（异步加载完成前为 None）
    details: Option<ModelDetails>,
}

/// 读取 GGUF 模型详情（流式读取文件头元数据，不加载张量数据）
fn load_model_details(
    file_path: &std::path::Path,
    lang: &i18n::Language,
) -> Result<ModelDetails, String> {
    let file_name = file_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let file_size = std::fs::metadata(file_path)
        .map(|m| m.len())
        .map_err(|e| format!("{}: {}", i18n::t(i18n::Key::ModelDetailsError, lang), e))?;

    let file_str = file_path
        .to_str()
        .ok_or_else(|| i18n::t(i18n::Key::ModelDetailsError, lang).to_string())?;

    let mut container = gguf_rs::get_gguf_container(file_str)
        .map_err(|e| format!("{}: {}", i18n::t(i18n::Key::ModelDetailsError, lang), e))?;

    let model = container
        .decode()
        .map_err(|e| format!("{}: {}", i18n::t(i18n::Key::ModelDetailsError, lang), e))?;

    let kv = model.metadata();
    let architecture = model.model_family();

    // 上下文长度（general.context_length → {arch}.context_length）
    let context_length = kv
        .get("general.context_length")
        .or_else(|| kv.get(&format!("{}.context_length", architecture)))
        .and_then(|v| v.as_u64());

    // 嵌入维度
    let embedding_length = kv
        .get(&format!("{}.embedding_length", architecture))
        .and_then(|v| v.as_u64());

    // 层数
    let block_count = kv
        .get(&format!("{}.block_count", architecture))
        .and_then(|v| v.as_u64());

    // 查找 per_layer_token_embd.weight tensor（N-gram 表）
    let ngram_tensor_size = model
        .tensors()
        .iter()
        .find(|t| t.name == "per_layer_token_embd.weight")
        .map(|t| t.size);

    Ok(ModelDetails {
        file_name,
        file_size,
        architecture,
        parameters: model.model_parameters(),
        quantization: model.file_type(),
        context_length,
        embedding_length,
        block_count,
        tensor_count: model.num_tensor(),
        ngram_tensor_size,
    })
}

/// 人类可读的文件大小
fn format_file_size(bytes: u64) -> String {
    const UNITS: [&str; 3] = ["MB", "GB", "TB"];
    let mut size = bytes as f64 / (1024.0 * 1024.0);
    let mut unit = 0usize;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if size >= 100.0 {
        format!("{:.0} {}", size, UNITS[unit])
    } else {
        format!("{:.1} {}", size, UNITS[unit])
    }
}

fn mix_color(base: egui::Color32, overlay: egui::Color32, k: f32) -> egui::Color32 {
    let t = k.clamp(0.0, 1.0);
    let blend = |a: u8, b: u8| -> u8 {
        ((a as f32) * (1.0 - t) + (b as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgb(
        blend(base.r(), overlay.r()),
        blend(base.g(), overlay.g()),
        blend(base.b(), overlay.b()),
    )
}

fn lighten_accent(color: egui::Color32, amount: f32) -> egui::Color32 {
    mix_color(color, egui::Color32::WHITE, amount)
}

fn darken_for_light(color: egui::Color32) -> egui::Color32 {
    mix_color(color, egui::Color32::from_rgb(0x1C, 0x1C, 0x1E), 0.45)
}

#[allow(clippy::too_many_arguments)]
fn draw_model_card(
    ui: &mut egui::Ui,
    id_salt: egui::Id,
    file_path: &Path,
    filename: &str,
    total_bytes: u64,
    shard_badge: Option<String>,
    selected: bool,
    show_split_or_merge: Option<(&str, &str)>,
    details_short: &str,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
    on_select: &mut impl FnMut(std::path::PathBuf),
    on_show_details: &mut impl FnMut(std::path::PathBuf),
    on_tool_action: &mut impl FnMut(),
) {
    let border = if selected {
        egui::Stroke::new(1.2, pal.accent)
    } else {
        egui::Stroke::new(1.0, pal.border_input)
    };
    let inner_w = (card_w - 28.0).max(240.0);

    egui::Frame::NONE
        .fill(pal.bg_input)
        .corner_radius(egui::CornerRadius::same(12))
        .stroke(border)
        .inner_margin(egui::Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(inner_w);
                ui.set_max_width(inner_w);

                // Row 1: Radio + Filename  ...  Size + Info + Split/Merge
                ui.allocate_ui_with_layout(
                    egui::vec2(inner_w, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some((action_lbl, action_tip)) = show_split_or_merge {
                            if mini_action_pill(
                                ui,
                                id_salt.with("act"),
                                action_lbl,
                                action_tip,
                                pal,
                            ) {
                                on_tool_action();
                            }
                        }
                        if mini_action_pill(
                            ui,
                            id_salt.with("info"),
                            details_short,
                            i18n::t(i18n::Key::BtnShowDetails, lang),
                            pal,
                        ) {
                            on_show_details(file_path.to_path_buf());
                        }
                        if total_bytes > 0 {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format_file_size(total_bytes))
                                    .size(12.5)
                                    .color(pal.text_muted),
                            );
                        }

                        ui.with_layout(
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if figma_radio_circle(ui, selected, pal) {
                                    on_select(file_path.to_path_buf());
                                }
                                let title_rt = egui::RichText::new(filename)
                                    .size(13.5)
                                    .color(if selected {
                                        pal.text_primary
                                    } else {
                                        pal.text_soft
                                    });
                                let title_rt = if selected { title_rt.strong() } else { title_rt };
                                let lbl = ui.add(
                                    egui::Label::new(title_rt)
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                );
                                if lbl.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if lbl.clicked() {
                                    on_select(file_path.to_path_buf());
                                }
                            },
                        );
                    },
                );

                // Row 2: 9-Color Parsed Tags + Optional Shard Badge
                let mut tags = parse_tags(filename);
                if let Some(badge) = shard_badge {
                    tags.push((badge, egui::Color32::from_rgb(0, 195, 195)));
                }
                if !tags.is_empty() {
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        for (text, color) in &tags {
                            let tag_fill = mix_color(
                                pal.bg_card,
                                *color,
                                if pal.dark { 0.18 } else { 0.14 },
                            );
                            let tag_stroke = mix_color(
                                pal.bg_card,
                                *color,
                                if pal.dark { 0.65 } else { 0.58 },
                            );
                            let tag_text = if pal.dark {
                                lighten_accent(*color, 0.35)
                            } else {
                                darken_for_light(*color)
                            };
                            egui::Frame::NONE
                                .fill(tag_fill)
                                .stroke(egui::Stroke::new(1.0, tag_stroke))
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(text)
                                            .size(11.5)
                                            .color(tag_text),
                                    );
                                });
                        }
                    });
                }
            });
        });
}

fn figma_radio_circle(ui: &mut egui::Ui, selected: bool, pal: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
    let p = ui.painter();
    let center = rect.center();
    p.circle_filled(center, 7.5, pal.bg_input);
    p.circle_stroke(
        center,
        7.5,
        egui::Stroke::new(1.3, if selected { pal.accent } else { pal.border_input }),
    );
    if selected {
        p.circle_filled(center, 4.0, pal.accent);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn mini_action_pill(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    tooltip: &str,
    pal: &Palette,
) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.5),
        pal.text_soft,
    );
    let w = (galley.size().x + 14.0).max(34.0);
    let resp = widgets::figma_pill_button(
        ui,
        id,
        label,
        egui::vec2(w, 22.0),
        pal.bg_input,
        pal.text_soft,
        Some(egui::Stroke::new(1.0, pal.border_input)),
        6,
    );
    resp.on_hover_text(tooltip).clicked()
}

/// 详情弹窗中的一行：标签 + 加粗值
fn detail_row(ui: &mut egui::Ui, label: &str, value: &str, pal: &Palette) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(13.0).color(pal.text_muted));
        ui.label(
            egui::RichText::new(value)
                .size(13.0)
                .strong()
                .color(pal.text_primary),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn render_file_list(
    ui: &mut egui::Ui,
    dir: &std::path::Path,
    selected_path: std::path::PathBuf,
    on_select: &mut impl FnMut(std::path::PathBuf),
    on_show_details: &mut impl FnMut(std::path::PathBuf),
    on_tool: &mut impl FnMut(ToolRequest),
    lang: &i18n::Language,
    mode: FileMode,
    pal: &Palette,
) {
    let mut entries = collect_model_files_cached(dir, mode);
    entries.sort_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));

    // ── 分片合并逻辑 ──
    // 将分片文件按 base 名分组（model-00001-of-00003.gguf → model）
    let mut shard_groups: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut normal_entries: Vec<PathBuf> = Vec::new();

    for entry in entries {
        let filename = entry
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if is_shard_file(&filename) {
            let shard_group = extract_shard_group(&filename).unwrap_or(filename.clone());
            shard_groups.entry(shard_group).or_default().push(entry);
        } else if filename.ends_with(".gguf") {
            normal_entries.push(entry);
        }
    }

    if shard_groups.is_empty() && normal_entries.is_empty() {
        ui.label(
            egui::RichText::new(match mode {
                FileMode::Main => i18n::t(i18n::Key::NoGgufFiles, lang),
                FileMode::Mmproj => i18n::t(i18n::Key::NoMmprojFiles, lang),
                FileMode::Dflash => i18n::t(i18n::Key::NoDflashFiles, lang),
            })
            .size(13.0)
            .color(pal.text_muted),
        );
        return;
    }

    let is_zh = matches!(lang, i18n::Language::Zh);
    let details_short = if is_zh { "详情" } else { "Info" };
    let merge_short = if is_zh { "合并" } else { "Merge" };
    let split_short = if is_zh { "分割" } else { "Split" };
    let accent = pal.accent;
    let card_w = ui.available_width();

    const GROUP_GAP: f32 = 14.0;
    const HEADER_GAP: f32 = 8.0;
    const ITEM_GAP: f32 = 10.0;
    let mut last_parent_dir: Option<PathBuf> = None;
    let mut first_item = true;
    let mut pending_space = 0.0_f32;

    let draw_group_header = |ui: &mut egui::Ui,
                             pdir: Option<&PathBuf>,
                             last_parent_dir: &mut Option<PathBuf>,
                             first_item: bool,
                             pending_space: &mut f32| {
        if let Some(pdir) = pdir {
            if last_parent_dir.as_ref() != Some(pdir) {
                *last_parent_dir = Some(pdir.clone());
                if !first_item && *pending_space > 0.0 {
                    ui.add_space(GROUP_GAP);
                }
                let header_color = if pal.dark {
                    lighten_accent(accent, 0.25)
                } else {
                    accent
                };
                ui.label(
                    egui::RichText::new(
                        pdir.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                    )
                    .size(13.0)
                    .strong()
                    .color(header_color),
                );
                *pending_space = HEADER_GAP;
            }
        } else {
            *last_parent_dir = None;
        }
    };

    // 渲染分片合并条目（按 base_name 排序，确保顺序稳定）
    let mut sorted_shard_groups: Vec<_> = shard_groups.into_iter().collect();
    sorted_shard_groups.sort_by_key(|(base_name, _)| base_name.clone());
    let total_shards_re = regex::Regex::new(r"-\d{5}-of-(\d{5})\.gguf$").ok();
    for (row_idx, (_base_name, shards)) in sorted_shard_groups.into_iter().enumerate() {
        let total_count = shards.len();
        let first_shard = shards.first().cloned().unwrap_or_default();
        let shard_fname = first_shard
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let total_shards = total_shards_re
            .as_ref()
            .and_then(|re| {
                re.captures(&shard_fname)
                    .and_then(|caps| caps.get(1)?.as_str().parse::<usize>().ok())
            })
            .unwrap_or(total_count);

        let parent_dir = first_shard
            .parent()
            .filter(|p| *p != dir)
            .map(ToOwned::to_owned);
        draw_group_header(
            ui,
            parent_dir.as_ref(),
            &mut last_parent_dir,
            first_item,
            &mut pending_space,
        );

        if pending_space > 0.0 {
            ui.add_space(pending_space);
        }
        let total_bytes: u64 = shards.iter().map(|p| file_size_cached(p)).sum();
        let badge = if is_zh {
            format!("分片 {total_count}/{total_shards}")
        } else {
            format!("Shard {total_count}/{total_shards}")
        };
        let selected = selected_path == shards[0];
        let merge_opt = (mode == FileMode::Main)
            .then(|| (merge_short, i18n::t(i18n::Key::BtnMergeModel, lang)));
        draw_model_card(
            ui,
            ui.id().with(("shard_card", mode_key(mode), row_idx)),
            &first_shard,
            &shard_fname,
            total_bytes,
            Some(badge),
            selected,
            merge_opt,
            details_short,
            lang,
            pal,
            card_w,
            on_select,
            on_show_details,
            &mut || {
                on_tool(ToolRequest::Merge {
                    first_shard: shards[0].clone(),
                    shard_count: total_count,
                });
            },
        );
        first_item = false;
        pending_space = ITEM_GAP;
    }

    // 渲染普通文件
    for (row_idx, file_path) in normal_entries.into_iter().enumerate() {
        let filename = file_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let selected = selected_path == file_path;

        let parent_dir = file_path
            .parent()
            .filter(|p| *p != dir)
            .map(ToOwned::to_owned);
        draw_group_header(
            ui,
            parent_dir.as_ref(),
            &mut last_parent_dir,
            first_item,
            &mut pending_space,
        );

        if pending_space > 0.0 {
            ui.add_space(pending_space);
        }
        let total_bytes = file_size_cached(&file_path);
        let split_opt = (mode == FileMode::Main)
            .then(|| (split_short, i18n::t(i18n::Key::BtnSplitModel, lang)));
        draw_model_card(
            ui,
            ui.id().with(("file_card", mode_key(mode), row_idx)),
            &file_path,
            &filename,
            total_bytes,
            None,
            selected,
            split_opt,
            details_short,
            lang,
            pal,
            card_w,
            on_select,
            on_show_details,
            &mut || {
                on_tool(ToolRequest::Split(file_path.clone()));
            },
        );
        first_item = false;
        pending_space = ITEM_GAP;
    }
}

fn open_tool_dialog(ui: &egui::Ui, request: ToolRequest, settings: &AppSettings) {
    if TOOL_HANDLE.with(|cell| cell.borrow().is_some()) {
        return;
    }
    let tool = gguf_tools::find_tool(&settings.server_path);
    let state = match request {
        ToolRequest::Split(path) => ToolDialogState {
            kind: ToolKind::Split,
            input: path,
            tool,
            split_size: "20G".to_string(),
            merge_name: String::new(),
            shard_count: 0,
        },
        ToolRequest::Merge {
            first_shard,
            shard_count,
        } => {
            let merge_name = gguf_tools::default_merge_output(&first_shard)
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                })
                .unwrap_or_default();
            ToolDialogState {
                kind: ToolKind::Merge,
                input: first_shard,
                tool,
                split_size: String::new(),
                merge_name,
                shard_count,
            }
        }
    };
    ui.data_mut(|map| map.insert_temp(tool_dialog_id(), Some(state)));
}

/// 渲染分割 / 合并表单。valid 已包含工具存在、参数合法和目标不冲突三项校验。
fn render_tool_dialog(ctx: &egui::Context, lang: &i18n::Language, pal: &Palette) {
    let snapshot = TOOL_HANDLE.with(|cell| cell.borrow().as_ref().map(ToolHandle::snapshot));
    if let Some(snapshot) = snapshot {
        render_tool_status_dialog(ctx, &snapshot, lang, pal);
        return;
    }

    let Some(Some(state)) =
        ctx.data(|map| map.get_temp::<Option<ToolDialogState>>(tool_dialog_id()))
    else {
        return;
    };
    let tool = state.tool.clone();
    let output_path = state.input.with_file_name(state.merge_name.trim());

    let valid = tool.is_some()
        && match state.kind {
            ToolKind::Split => gguf_tools::validate_split_size(&state.split_size),
            ToolKind::Merge => {
                gguf_tools::validate_merge_file_name(&state.merge_name) && !output_path.exists()
            }
        };
    let title = match state.kind {
        ToolKind::Split => i18n::t(i18n::Key::SplitDialogTitle, lang),
        ToolKind::Merge => i18n::t(i18n::Key::MergeDialogTitle, lang),
    };
    let start_label = match state.kind {
        ToolKind::Split => i18n::t(i18n::Key::BtnStartSplit, lang),
        ToolKind::Merge => i18n::t(i18n::Key::BtnStartMerge, lang),
    }
    .to_string();

    let state_cell = RefCell::new(state);
    let tool_for_footer = tool.clone();
    let should_close = widgets::figma_dialog(
        ctx,
        "gguf_tool_dialog_window",
        title,
        460.0,
        ctx.content_rect().height() * 0.8,
        pal,
        |ui, _avail_h| {
            let state = &mut *state_cell.borrow_mut();
            let file_name = state
                .input
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            detail_row(ui, i18n::t(i18n::Key::DetailsFileName, lang), &file_name, pal);

            match state.kind {
                ToolKind::Split => {
                    detail_row(
                        ui,
                        i18n::t(i18n::Key::ToolOutputLabel, lang),
                        &state
                            .input
                            .parent()
                            .unwrap_or(Path::new(""))
                            .display()
                            .to_string(),
                        pal,
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(i18n::t(i18n::Key::SplitMaxSizeLabel, lang))
                                .size(13.0)
                                .color(pal.text_soft),
                        );
                        widgets::figma_input_box(
                            ui,
                            ui.id().with("split_max_size_input"),
                            &mut state.split_size,
                            160.0,
                            "20G",
                            pal,
                        );
                    });
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::SplitMaxSizeHint, lang))
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                    if !gguf_tools::validate_split_size(&state.split_size) {
                        ui.label(
                            egui::RichText::new(i18n::t(i18n::Key::ToolInvalidSize, lang))
                                .size(12.5)
                                .color(pal.danger_red),
                        );
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(i18n::t(i18n::Key::SplitOutputHint, lang))
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                }
                ToolKind::Merge => {
                    detail_row(
                        ui,
                        i18n::t(i18n::Key::MergeShardCountLabel, lang),
                        &state.shard_count.to_string(),
                        pal,
                    );
                    detail_row(
                        ui,
                        i18n::t(i18n::Key::ToolOutputLabel, lang),
                        &state
                            .input
                            .parent()
                            .unwrap_or(Path::new(""))
                            .display()
                            .to_string(),
                        pal,
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(i18n::t(i18n::Key::MergeOutputNameLabel, lang))
                                .size(13.0)
                                .color(pal.text_soft),
                        );
                        widgets::figma_input_box(
                            ui,
                            ui.id().with("merge_output_name_input"),
                            &mut state.merge_name,
                            240.0,
                            "",
                            pal,
                        );
                    });
                    if gguf_tools::validate_merge_file_name(&state.merge_name)
                        && output_path.exists()
                    {
                        ui.label(
                            egui::RichText::new(i18n::t(i18n::Key::ToolTargetExists, lang))
                                .size(12.5)
                                .color(pal.danger_red),
                        );
                    }
                }
            }

            if tool.is_none() {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::ToolNotFound, lang))
                        .size(12.5)
                        .color(pal.danger_red),
                );
            }
        },
        |ui| {
            let mut close = false;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("tool_dlg_start"),
                    start_label.as_str(),
                    true,
                    valid,
                    pal,
                )
                .clicked()
                {
                    let state = state_cell.borrow();
                    let tool_path = tool_for_footer
                        .clone()
                        .expect("tool presence checked by valid");
                    let handle = match state.kind {
                        ToolKind::Split => ToolHandle::start_split(
                            tool_path,
                            state.input.clone(),
                            state.split_size.trim().to_string(),
                        ),
                        ToolKind::Merge => {
                            ToolHandle::start_merge(tool_path, state.input.clone(), output_path.clone())
                        }
                    };
                    TOOL_HANDLE.with(|cell| *cell.borrow_mut() = Some(handle));
                    close = true;
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("tool_dlg_cancel"),
                    i18n::t(i18n::Key::BtnCancel, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    close = true;
                }
            });
            close
        },
    );

    if should_close {
        ctx.data_mut(|map| map.remove_temp::<Option<ToolDialogState>>(tool_dialog_id()));
    }
}

fn render_tool_status_dialog(
    ctx: &egui::Context,
    snapshot: &gguf_tools::ToolSnapshot,
    lang: &i18n::Language,
    pal: &Palette,
) {
    let running = matches!(snapshot.state, ToolState::Running);
    if matches!(snapshot.state, ToolState::Done { .. }) {
        invalidate_scan_cache();
    }
    let title = match &snapshot.state {
        ToolState::Running | ToolState::Cancelled => match snapshot.operation {
            ToolOperation::Split => i18n::t(i18n::Key::SplitDialogTitle, lang),
            ToolOperation::Merge => i18n::t(i18n::Key::MergeDialogTitle, lang),
        },
        ToolState::Done { .. } => i18n::t(i18n::Key::ToolDoneTitle, lang),
        ToolState::Error(_) => i18n::t(i18n::Key::ToolErrorTitle, lang),
    };

    let should_close = widgets::figma_dialog(
        ctx,
        "gguf_tool_status_dialog",
        title,
        460.0,
        ctx.content_rect().height() * 0.8,
        pal,
        |ui, _avail_h| match &snapshot.state {
            ToolState::Running => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(pal.accent));
                    let label = match snapshot.operation {
                        ToolOperation::Split => i18n::t(i18n::Key::ToolRunningSplit, lang),
                        ToolOperation::Merge => i18n::t(i18n::Key::ToolRunningMerge, lang),
                    };
                    ui.label(egui::RichText::new(label).size(13.0).color(pal.text_soft));
                    ui.label(
                        egui::RichText::new(format!(
                            "({} {:.1}s)",
                            i18n::t(i18n::Key::ToolElapsed, lang),
                            snapshot.elapsed_secs
                        ))
                        .size(12.0)
                        .color(pal.text_muted),
                    );
                });
                if !snapshot.last_line.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(&snapshot.last_line)
                            .size(12.0)
                            .monospace()
                            .color(pal.text_muted),
                    );
                }
            }
            ToolState::Done { output } => {
                detail_row(
                    ui,
                    i18n::t(i18n::Key::ToolOutputLabel, lang),
                    &output.display().to_string(),
                    pal,
                );
            }
            ToolState::Error(message) => {
                ui.label(
                    egui::RichText::new(message)
                        .size(13.0)
                        .color(pal.danger_red),
                );
            }
            ToolState::Cancelled => {
                ui.label(
                    egui::RichText::new(i18n::t(i18n::Key::ToolCancelled, lang))
                        .size(13.0)
                        .color(pal.text_soft),
                );
            }
        },
        |ui| {
            let mut close = false;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if running {
                    if widgets::figma_auto_pill(
                        ui,
                        ui.id().with("tool_status_cancel"),
                        i18n::t(i18n::Key::BtnCancel, lang),
                        false,
                        true,
                        pal,
                    )
                    .clicked()
                    {
                        TOOL_HANDLE.with(|cell| {
                            if let Some(handle) = cell.borrow().as_ref() {
                                handle.request_cancel();
                            }
                        });
                    }
                } else if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("tool_status_close"),
                    i18n::t(i18n::Key::BtnClose, lang),
                    true,
                    true,
                    pal,
                )
                .clicked()
                {
                    close = true;
                }
            });
            close
        },
    );

    if should_close && !running {
        TOOL_HANDLE.with(|cell| *cell.borrow_mut() = None);
    }
}

pub fn cancel_tool_task() {
    TOOL_HANDLE.with(|cell| {
        {
            if let Some(handle) = cell.borrow().as_ref() {
                handle.request_cancel();
            }
        }
        *cell.borrow_mut() = None;
    });
}

pub fn render_for_dialog(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) {
    let _ = render(ui, settings, lang, pal, card_w);
}

pub fn render(
    ui: &mut egui::Ui,
    settings: &mut AppSettings,
    lang: &i18n::Language,
    pal: &Palette,
    card_w: f32,
) -> Vec<f32> {
    let mut tops = Vec::new();
    let popup_id = ui.id().with("model_details_popup");
    let mut pending_promise: Option<Promise<Result<ModelDetails, String>>> = None;
    let mut tool_request: Option<ToolRequest> = None;

    // ── 模型文件夹 ──
    let (r_dir, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::PanelModelTitle, lang),
        pal,
        card_w,
        |ui| {
            widgets::figma_field_header(
                ui,
                i18n::t(i18n::Key::LabelModelDir, lang),
                None,
                pal,
            );
            ui.add_space(6.0);
            let mut dir_str = settings.model_dir.to_string_lossy().to_string();
            let input_w = (card_w - 118.0).max(240.0);
            if widgets::figma_input_box(
                ui,
                ui.id().with("model_dir_input"),
                &mut dir_str,
                input_w,
                "",
                pal,
            ) {
                settings.model_dir = PathBuf::from(&dir_str);
                invalidate_scan_cache();
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("model_dir_pick"),
                    i18n::t(i18n::Key::BtnSelectFolder, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title(i18n::t(i18n::Key::DialogSelectFolder, lang))
                        .pick_folder()
                    {
                        settings.model_dir = path;
                        invalidate_scan_cache();
                    }
                }
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("model_dir_detect"),
                    i18n::t(i18n::Key::BtnAutoDetect, lang),
                    false,
                    true,
                    pal,
                )
                .clicked()
                {
                    if let Some(path) = auto_detect_model_dir() {
                        settings.model_dir = path;
                    } else {
                        settings.model_dir = PathBuf::new();
                    }
                    invalidate_scan_cache();
                }
                let model_dir_exists = auto_detect_model_dir().is_some();
                if widgets::figma_auto_pill(
                    ui,
                    ui.id().with("model_dir_create"),
                    i18n::t(i18n::Key::BtnCreateModelDir, lang),
                    false,
                    !model_dir_exists,
                    pal,
                )
                .clicked()
                {
                    if let Ok(exe_dir) = std::env::current_exe() {
                        if let Some(parent) = exe_dir.parent() {
                            let models_dir = parent.join("models");
                            let _ = std::fs::create_dir_all(&models_dir);
                            settings.model_dir = models_dir;
                            invalidate_scan_cache();
                        }
                    }
                }
            });
        },
    );
    tops.push(r_dir.min.y);

    // 未选择模型文件夹时，下方区域留空
    if settings.model_dir.as_os_str().is_empty() {
        return tops;
    }

    ui.add_space(18.0);
    // ── 模型文件 ──
    let (r_main, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionModels, lang),
        pal,
        card_w,
        |ui| {
            let selected_model = settings.model_path.clone();
            render_file_list(
                ui,
                &settings.model_dir,
                selected_model,
                &mut |path| {
                    settings.model_path = path;
                },
                &mut |path| {
                    let lang = lang.clone();
                    pending_promise = Some(Promise::spawn_thread("load_model_details", move || {
                        load_model_details(&path, &lang)
                    }));
                },
                &mut |request| {
                    tool_request = Some(request);
                },
                lang,
                FileMode::Main,
                pal,
            );
        },
    );
    tops.push(r_main.min.y);

    ui.add_space(18.0);
    // ── mmproj ──
    let (r_mmproj, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionMmproj, lang),
        pal,
        card_w,
        |ui| {
            let selected_mmproj = settings.mmproj_path.clone();
            render_file_list(
                ui,
                &settings.model_dir,
                selected_mmproj.clone(),
                &mut |path| {
                    settings.mmproj_path = if selected_mmproj == path {
                        PathBuf::new()
                    } else {
                        path
                    };
                },
                &mut |path| {
                    let lang = lang.clone();
                    pending_promise = Some(Promise::spawn_thread("load_model_details", move || {
                        load_model_details(&path, &lang)
                    }));
                },
                &mut |_| {},
                lang,
                FileMode::Mmproj,
                pal,
            );
        },
    );
    tops.push(r_mmproj.min.y);

    ui.add_space(18.0);
    // ── DFlash ──
    let (r_dflash, _) = widgets::figma_card(
        ui,
        i18n::t(i18n::Key::SectionDflash, lang),
        pal,
        card_w,
        |ui| {
            let selected_dflash = settings.dflash_path.clone();
            render_file_list(
                ui,
                &settings.model_dir,
                selected_dflash.clone(),
                &mut |path| {
                    settings.dflash_path = if selected_dflash == path {
                        PathBuf::new()
                    } else {
                        path
                    };
                },
                &mut |path| {
                    let lang = lang.clone();
                    pending_promise = Some(Promise::spawn_thread("load_model_details", move || {
                        load_model_details(&path, &lang)
                    }));
                },
                &mut |_| {},
                lang,
                FileMode::Dflash,
                pal,
            );
        },
    );
    tops.push(r_dflash.min.y);

    // ── 模型详情弹窗 ──
    if let Some(promise) = pending_promise.take() {
        DETAIL_PROMISE.with(|cell| {
            *cell.borrow_mut() = Some(promise);
        });
        ui.data_mut(|map| {
            map.insert_temp(
                popup_id,
                DetailsPopupState {
                    open: true,
                    details: None,
                },
            );
        });
    }

    DETAIL_PROMISE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some(ref promise) = *guard {
            if let Some(result) = promise.ready() {
                match result {
                    Ok(details) => {
                        ui.data_mut(|map| {
                            if let Some(mut state) = map.get_temp::<DetailsPopupState>(popup_id) {
                                state.details = Some(details.clone());
                                map.insert_temp(popup_id, state);
                            }
                        });
                    }
                    Err(e) => {
                        log::error!(
                            "[model_panel] {}: {}",
                            i18n::t(i18n::Key::ModelDetailsError, lang),
                            e
                        );
                    }
                }
                *guard = None;
            }
        }
    });

    let mut popup = ui.data(|map| map.get_temp::<DetailsPopupState>(popup_id));
    if let Some(ref mut state) = popup {
        if state.open {
            let ctx = ui.ctx();
            let should_close = widgets::figma_dialog(
                ctx,
                "model_details_dialog",
                i18n::t(i18n::Key::DetailsWindowTitle, lang),
                380.0,
                ctx.content_rect().height() * 0.8,
                pal,
                |ui, _avail_h| {
                    if let Some(ref details) = state.details {
                        let unknown = i18n::t(i18n::Key::DetailsUnknown, lang).to_string();
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsFileName, lang),
                            &details.file_name,
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsFileSize, lang),
                            &format_file_size(details.file_size),
                            pal,
                        );
                        ui.separator();
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsArchitecture, lang),
                            &details.architecture,
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsParameters, lang),
                            &details.parameters,
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsQuantization, lang),
                            &details.quantization,
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsContextLength, lang),
                            &details
                                .context_length
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| unknown.clone()),
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsEmbeddingLength, lang),
                            &details
                                .embedding_length
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| unknown.clone()),
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsBlockCount, lang),
                            &details
                                .block_count
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| unknown.clone()),
                            pal,
                        );
                        detail_row(
                            ui,
                            i18n::t(i18n::Key::DetailsTensorCount, lang),
                            &details.tensor_count.to_string(),
                            pal,
                        );
                        if let Some(ngram_size) = details.ngram_tensor_size {
                            detail_row(
                                ui,
                                i18n::t(i18n::Key::DetailsNGramTensorSize, lang),
                                &format_file_size(ngram_size),
                                pal,
                            );
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().color(pal.accent));
                            ui.label(
                                egui::RichText::new(i18n::t(i18n::Key::Loading, lang))
                                    .size(13.0)
                                    .color(pal.text_soft),
                            );
                        });
                    }
                },
                |_ui| false,
            );
            state.open = !should_close;
        }
    }

    match popup {
        Some(state) if state.open => {
            ui.data_mut(|map| map.insert_temp(popup_id, state));
        }
        Some(_) => {
            ui.data_mut(|map| {
                map.remove_temp::<DetailsPopupState>(popup_id);
            });
        }
        None => {}
    }
    if let Some(request) = tool_request {
        open_tool_dialog(ui, request, settings);
    }
    render_tool_dialog(ui.ctx(), lang, pal);

    ui.add_space(2.0);
    tops
}
