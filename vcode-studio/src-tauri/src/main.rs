#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod transport;

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_COMMIT: &str = env!("VCODE_BUILD_COMMIT");
const GITHUB_REPO: &str = "aljupcom/vcode";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UpdateCheckDto {
    current_version: String,
    latest_version: String,
    current_commit: String,
    latest_commit: String,
    update_available: bool,
    release_notes: String,
    download_url: String,
    published_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DirEntryDto {
    name: String,
    path: String,
    is_dir: bool,
    child_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SearchHit {
    file_path: String,
    rel_path: String,
    line: usize,
    preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotMeta {
    id: String,
    file_path: String,
    rel_path: String,
    reason: String,
    timestamp: u64,
    bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TerminalOutput {
    stdout: String,
    stderr: String,
    exit_code: i32,
    new_cwd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WorkspaceFileDto {
    name: String,
    rel_path: String,
    full_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SymbolDto {
    kind: String,
    name: String,
    line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct StudioSettings {
    provider: String,
    api_url: String,
    api_key: String,
    model: String,
    transport_mode: String,
    socketio_event: String,
    last_folder: Option<String>,
    font_size: u32,
    font_family: String,
    theme: String,
    word_wrap: bool,
    minimap: bool,
    line_numbers: bool,
    tab_size: u32,
    auto_save: bool,
    default_shell: String,
}

impl Default for StudioSettings {
    fn default() -> Self {
        Self {
            provider: "OpenRouter".to_owned(),
            api_url: "https://openrouter.ai/api/v1/chat/completions".to_owned(),
            api_key: String::new(),
            model: "openrouter/free".to_owned(),
            transport_mode: "auto".to_owned(),
            socketio_event: "ai:chat".to_owned(),
            last_folder: None,
            font_size: 14,
            font_family: "Consolas, 'Cascadia Mono', monospace".to_owned(),
            theme: "quantum-obsidian".to_owned(),
            word_wrap: false,
            minimap: false,
            line_numbers: true,
            tab_size: 2,
            auto_save: false,
            default_shell: "pwsh".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChatAttachmentDto {
    file_name: String,
    rel_path: String,
    start_line: usize,
    end_line: usize,
    code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChatHistoryMsg {
    role: String,
    content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AiChatRequest {
    prompt: String,
    history: Vec<ChatHistoryMsg>,
    attachments: Vec<ChatAttachmentDto>,
    workspace_root: Option<String>,
    active_file: Option<String>,
    active_content: Option<String>,
    settings: StudioSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AiProposalDto {
    path: String,
    full_path: String,
    original: String,
    proposed: String,
    added: usize,
    removed: usize,
    warning: Option<String>,
}

struct AppCancelState {
    ai_cancel: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct MemoryNote {
    title: String,
    content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ProjectMemory {
    rules: Vec<String>,
    notes: Vec<MemoryNote>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedFileSummary {
    rel_path: String,
    lines: usize,
    symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct WorkspaceCacheDto {
    file_count: usize,
    symbol_count: usize,
    updated_at: u64,
    files: Vec<CachedFileSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AiChatResponse {
    reply: String,
    proposals: Vec<AiProposalDto>,
}

fn studio_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vcode-studio")
        .join("settings.json")
}

fn vault_dir_for(workspace_root: &str) -> PathBuf {
    let mut hash: u64 = 14695981039346656037;
    for b in workspace_root.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vcode-studio")
        .join("vault")
        .join(format!("{hash:016x}"))
}

fn is_ignored_name(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | "target" | ".git" | "dist" | "__pycache__" | ".next" | ".cache"
    )
}

#[tauri::command]
fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.display().to_string())
}

#[tauri::command]
fn pick_file() -> Option<String> {
    rfd::FileDialog::new()
        .pick_file()
        .map(|p| p.display().to_string())
}

#[tauri::command]
fn get_parent_dir(path: String) -> Option<String> {
    let p = PathBuf::from(path);
    p.parent()
        .filter(|parent| *parent != p.as_path())
        .map(|parent| parent.display().to_string())
}

#[tauri::command]
async fn list_dir(path: String, show_hidden: bool) -> Result<Vec<DirEntryDto>, String> {
    tauri::async_runtime::spawn_blocking(move || list_dir_sync(&path, show_hidden))
        .await
        .map_err(|e| e.to_string())?
}

fn list_dir_sync(path: &str, show_hidden: bool) -> Result<Vec<DirEntryDto>, String> {
    let rd = fs::read_dir(path).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if is_ignored_name(&name) {
            continue;
        }
        let Ok(ft) = item.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let is_dir = ft.is_dir();
        let entry_path = item.path();
        let child_count = if is_dir {
            fs::read_dir(&entry_path)
                .map(|r| {
                    r.flatten()
                        .filter(|c| {
                            let cn = c.file_name().to_string_lossy().to_string();
                            (show_hidden || !cn.starts_with('.')) && !is_ignored_name(&cn)
                        })
                        .count()
                })
                .unwrap_or(0)
        } else {
            0
        };
        entries.push(DirEntryDto {
            name,
            path: entry_path.display().to_string(),
            is_dir,
            child_count,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

#[tauri::command]
async fn read_text_file(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let body = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            &bytes[3..]
        } else {
            &bytes[..]
        };
        Ok(String::from_utf8_lossy(body).into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn write_text_file(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&path);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&p, content).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn create_item(dir: String, name: String, is_dir: bool) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() || clean.contains("..") {
        return Err("Invalid item name".to_owned());
    }
    let target = PathBuf::from(dir).join(clean);
    if is_dir {
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    } else {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if !target.exists() {
            fs::write(&target, "").map_err(|e| e.to_string())?;
        }
    }
    Ok(target.display().to_string())
}

#[tauri::command]
fn rename_item(old_path: String, new_name: String) -> Result<String, String> {
    let clean = new_name.trim();
    if clean.is_empty() || clean.contains("..") {
        return Err("Invalid name".to_owned());
    }
    let old = PathBuf::from(&old_path);
    let parent = old.parent().ok_or("Missing parent folder")?;
    let target = parent.join(clean);
    fs::rename(&old, &target).map_err(|e| e.to_string())?;
    Ok(target.display().to_string())
}

#[tauri::command]
fn delete_item(path: String, workspace_root: Option<String>) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if target.is_file() {
        if let Some(root) = workspace_root {
            let _ = create_snapshot(root, path.clone(), "Auto-backup before delete".to_owned());
        }
        fs::remove_file(&target).map_err(|e| e.to_string())
    } else if target.is_dir() {
        fs::remove_dir_all(&target).map_err(|e| e.to_string())
    } else {
        Err("Path not found".to_owned())
    }
}

#[tauri::command]
async fn search_workspace(
    root: String,
    query: String,
    case_sensitive: bool,
) -> Result<Vec<SearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let needle = if case_sensitive {
            q.to_owned()
        } else {
            q.to_lowercase()
        };
        let root_path = PathBuf::from(&root);
        let mut hits = Vec::new();
        walk_search(&root_path, &root_path, &needle, case_sensitive, 0, &mut hits);
        Ok(hits)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn walk_search(
    root: &Path,
    dir: &Path,
    needle: &str,
    case_sensitive: bool,
    depth: usize,
    out: &mut Vec<SearchHit>,
) {
    if depth > 10 || out.len() >= 200 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if out.len() >= 200 {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || is_ignored_name(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk_search(root, &path, needle, case_sensitive, depth + 1, out);
        } else if ft.is_file() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > 512_000 {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else { continue };
            let rel = path
                .strip_prefix(root)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| name.clone());
            for (idx, line) in content.lines().enumerate() {
                let matched = if case_sensitive {
                    line.contains(needle)
                } else {
                    line.to_lowercase().contains(needle)
                };
                if matched {
                    out.push(SearchHit {
                        file_path: path.display().to_string(),
                        rel_path: rel.clone(),
                        line: idx + 1,
                        preview: line.trim().chars().take(140).collect(),
                    });
                    if out.len() >= 200 {
                        return;
                    }
                }
            }
        }
    }
}

fn default_projects_dir() -> PathBuf {
    dirs::document_dir().unwrap_or_else(|| {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Documents")
    })
}

#[tauri::command]
fn get_default_projects_dir() -> String {
    default_projects_dir().display().to_string()
}

#[tauri::command]
fn create_snapshot(
    workspace_root: String,
    file_path: String,
    reason: String,
) -> Result<Option<SnapshotMeta>, String> {
    if !Path::new(&file_path).is_file() {
        return Ok(None);
    }
    let content = fs::read(&file_path).map_err(|e| e.to_string())?;
    let vdir = vault_dir_for(&workspace_root);
    let blobs = vdir.join("blobs");
    fs::create_dir_all(&blobs).map_err(|e| e.to_string())?;

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let id = format!("snap-{ts}-{}", content.len());
    fs::write(blobs.join(&id), &content).map_err(|e| e.to_string())?;

    let rel_path = Path::new(&file_path)
        .strip_prefix(&workspace_root)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| file_path.clone());

    let meta = SnapshotMeta {
        id,
        file_path,
        rel_path,
        reason,
        timestamp: ts,
        bytes: content.len(),
    };

    let idx_path = vdir.join("index.json");
    let mut list: Vec<SnapshotMeta> = fs::read_to_string(&idx_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    list.insert(0, meta.clone());
    list.truncate(120);
    if let Ok(json) = serde_json::to_string_pretty(&list) {
        let _ = fs::write(&idx_path, json);
    }
    Ok(Some(meta))
}

#[tauri::command]
fn list_snapshots(workspace_root: String) -> Result<Vec<SnapshotMeta>, String> {
    let idx_path = vault_dir_for(&workspace_root).join("index.json");
    let list: Vec<SnapshotMeta> = fs::read_to_string(&idx_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    Ok(list)
}

#[tauri::command]
fn restore_snapshot(snapshot_id: String, workspace_root: String) -> Result<String, String> {
    let vdir = vault_dir_for(&workspace_root);
    let list = list_snapshots(workspace_root.clone())?;
    let meta = list
        .into_iter()
        .find(|s| s.id == snapshot_id)
        .ok_or("Snapshot not found")?;
    let bytes = fs::read(vdir.join("blobs").join(&snapshot_id)).map_err(|e| e.to_string())?;
    let p = PathBuf::from(&meta.file_path);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&p, &bytes).map_err(|e| e.to_string())?;
    Ok(meta.file_path)
}

#[tauri::command]
async fn run_terminal_cmd(
    shell: String,
    cwd: String,
    command: String,
) -> Result<TerminalOutput, String> {
    tauri::async_runtime::spawn_blocking(move || run_terminal_cmd_sync(shell, cwd, command))
        .await
        .map_err(|e| e.to_string())?
}

fn run_terminal_cmd_sync(shell: String, cwd: String, command: String) -> Result<TerminalOutput, String> {
    let trimmed = command.trim();
    let cur_dir = if cwd.trim().is_empty() {
        std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| ".".to_owned())
    } else {
        cwd
    };

    if trimmed.is_empty() {
        return Ok(TerminalOutput {
            stdout: String::new(),
            stderr: String::new(),
            exit_code: 0,
            new_cwd: cur_dir,
        });
    }

    if let Some(rest) = trimmed
        .strip_prefix("cd ")
        .or_else(|| trimmed.strip_prefix("CD "))
    {
        let target = rest.trim().trim_matches('"').trim_matches('\'');
        let base = PathBuf::from(&cur_dir);
        let candidate = if target == ".." {
            base.parent().map(|p| p.to_path_buf()).unwrap_or(base)
        } else if target == "~" {
            dirs::home_dir().unwrap_or(base)
        } else {
            let p = PathBuf::from(target);
            if p.is_absolute() { p } else { base.join(p) }
        };
        if candidate.is_dir() {
            let canon = fs::canonicalize(&candidate).unwrap_or(candidate);
            let s = canon.display().to_string();
            let clean = s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned();
            return Ok(TerminalOutput {
                stdout: String::new(),
                stderr: String::new(),
                exit_code: 0,
                new_cwd: clean,
            });
        } else {
            return Ok(TerminalOutput {
                stdout: String::new(),
                stderr: format!("cd: path not found '{}'\n", candidate.display()),
                exit_code: 1,
                new_cwd: cur_dir,
            });
        }
    }

    let mut cmd = if shell.eq_ignore_ascii_case("cmd") {
        let mut c = Command::new("cmd");
        c.args(["/C", trimmed]);
        c
    } else {
        let wrapped = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; {trimmed}"
        );
        let mut c = Command::new("powershell");
        c.args([
            "-NoLogo",
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &wrapped,
        ]);
        c
    };

    cmd.current_dir(&cur_dir)
        .env("TERM", "xterm-256color")
        .env("FORCE_COLOR", "1")
        .env("CARGO_TERM_COLOR", "always");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("Failed to run shell: {e}"))?;
    Ok(TerminalOutput {
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        exit_code: out.status.code().unwrap_or(-1),
        new_cwd: cur_dir,
    })
}

#[tauri::command]
fn get_run_command_for_file(path: String) -> Option<String> {
    let p = Path::new(&path);
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    let q = format!("\"{}\"", p.display());
    match ext.as_str() {
        "py" => Some(format!("python {q}")),
        "js" | "mjs" | "cjs" => Some(format!("node {q}")),
        "ts" => Some(format!("npx ts-node {q}")),
        "php" => Some(format!("php {q}")),
        "rs" => Some("cargo run".to_owned()),
        "go" => Some(format!("go run {q}")),
        "ps1" => Some(format!("powershell -ExecutionPolicy Bypass -File {q}")),
        "bat" | "cmd" => Some(q),
        _ => None,
    }
}

#[tauri::command]
fn load_settings() -> StudioSettings {
    let path = studio_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(s) = serde_json::from_str::<StudioSettings>(&raw) {
            return s;
        }
    }
    // Auto-import API key & last folder from classic vcode if present!
    let mut s = StudioSettings::default();
    let legacy = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vcode")
        .join("settings.json");
    if let Ok(raw) = fs::read_to_string(&legacy) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(folder) = v.get("last_folder").and_then(|x| x.as_str()) {
                s.last_folder = Some(folder.to_owned());
            }
            if let Some(profs) = v.get("ai_profiles").and_then(|x| x.as_array()) {
                let idx = v
                    .get("active_ai_profile")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0) as usize;
                if let Some(p) = profs.get(idx).or_else(|| profs.first()) {
                    if let Some(key) = p.get("api_key").and_then(|x| x.as_str()) {
                        if !key.is_empty() {
                            s.api_key = key.to_owned();
                        }
                    }
                    if let Some(url) = p.get("base_url").and_then(|x| x.as_str()) {
                        if !url.is_empty() {
                            s.api_url = if url.ends_with("/chat/completions") {
                                url.to_owned()
                            } else {
                                format!("{}/chat/completions", url.trim_end_matches('/'))
                            };
                        }
                    }
                    if let Some(model) = p.get("model").and_then(|x| x.as_str()) {
                        if !model.is_empty() {
                            s.model = model.to_owned();
                        }
                    }
                }
            }
        }
    }
    s
}

#[tauri::command]
fn save_settings(settings: StudioSettings) -> Result<(), String> {
    let path = studio_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_ai_stream(state: State<'_, AppCancelState>) {
    state.ai_cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn load_memory(workspace_root: String) -> ProjectMemory {
    let path = vault_dir_for(&workspace_root).join("memory.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[tauri::command]
fn save_memory(workspace_root: String, memory: ProjectMemory) -> Result<(), String> {
    let dir = vault_dir_for(&workspace_root);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&memory).map_err(|e| e.to_string())?;
    fs::write(dir.join("memory.json"), json).map_err(|e| e.to_string())
}

#[tauri::command]
async fn rebuild_workspace_cache(workspace_root: String) -> Result<WorkspaceCacheDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root_path = PathBuf::from(&workspace_root);
        let mut all = Vec::new();
        walk_all_files(&root_path, &root_path, 0, &mut all);

        let mut cached_files = Vec::new();
        let mut total_symbols = 0usize;
        for f in all.into_iter().take(200) {
            let Ok(meta) = fs::metadata(&f.full_path) else { continue };
            if meta.len() > 256_000 {
                continue;
            }
            let Ok(content) = fs::read_to_string(&f.full_path) else { continue };
            let lines = content.lines().count();
            let syms: Vec<String> = extract_symbols(content)
                .into_iter()
                .take(16)
                .map(|s| s.name)
                .collect();
            total_symbols += syms.len();
            cached_files.push(CachedFileSummary {
                rel_path: f.rel_path,
                lines,
                symbols: syms,
            });
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let cache = WorkspaceCacheDto {
            file_count: cached_files.len(),
            symbol_count: total_symbols,
            updated_at: ts,
            files: cached_files,
        };
        let dir = vault_dir_for(&workspace_root);
        let _ = fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(&cache) {
            let _ = fs::write(dir.join("cache.json"), json);
        }
        Ok(cache)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn load_workspace_cache(workspace_root: String) -> WorkspaceCacheDto {
    let path = vault_dir_for(&workspace_root).join("cache.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[tauri::command]
async fn send_ai_chat(
    app: AppHandle,
    state: State<'_, AppCancelState>,
    req: AiChatRequest,
) -> Result<AiChatResponse, String> {
    let cancel = state.ai_cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || send_ai_chat_stream(app, cancel, req))
        .await
        .map_err(|e| e.to_string())?
}

fn send_ai_chat_stream(
    app: AppHandle,
    cancel: Arc<AtomicBool>,
    req: AiChatRequest,
) -> Result<AiChatResponse, String> {
    let api_url = req.settings.api_url.trim();
    if api_url.is_empty() {
        return Err("Please configure an AI API URL in Settings.".to_owned());
    }
    if req.settings.api_key.trim().is_empty()
        && !api_url.contains("localhost")
        && !api_url.contains("127.0.0.1")
    {
        return Err("Please set your API Key in Settings (Ctrl+,) before chatting.".to_owned());
    }

    let _ = app.emit("ai-stream-status", "Connecting to AI provider...");

    let mut system = concat!(
        "You are vcode Studio AI, an elite senior software engineer embedded inside a native IDE.\n",
        "CRITICAL RULES:\n",
        "1. NEVER output <tool_call>, <function>, <arg_key>, <arg_value>, <think>, or shell commands to inspect files.\n",
        "2. All available workspace files, project memory, cache index, and active file contents are ALREADY provided.\n",
        "3. Format your answer in clean, well-structured Markdown (headings, bullet points, fenced code blocks).\n",
        "4. Respond in the same language as the user (Arabic or English).\n",
        "5. Only when proposing exact file edits, wrap surgical search/replace edits in:\n",
        "<patch_file path=\"relative/or/full/path\">\n",
        "<<<<<<< SEARCH\nexact existing lines\n=======\nreplacement lines\n>>>>>>> REPLACE\n",
        "</patch_file>\n",
        "Or full file edits in:\n",
        "<file_edit path=\"relative/or/full/path\">\ncomplete file content\n</file_edit>\n",
        "NEVER use placeholder comments like `// ... existing code ...`."
    )
    .to_owned();

    // Inject Persistent Project Memory (rules + notes) & Workspace Cache summary!
    if let Some(root) = &req.workspace_root {
        let mem = load_memory(root.clone());
        if !mem.rules.is_empty() {
            system.push_str("\n\nSTRICT PROJECT MEMORY RULES (ALWAYS FOLLOW):\n");
            for r in &mem.rules {
                system.push_str(&format!("- {r}\n"));
            }
        }
        if !mem.notes.is_empty() {
            system.push_str("\nPROJECT NOTES:\n");
            for n in mem.notes.iter().take(8) {
                system.push_str(&format!("- {}: {}\n", n.title, n.content));
            }
        }
        let cache = load_workspace_cache(root.clone());
        if !cache.files.is_empty() {
            system.push_str("\nINDEXED WORKSPACE CACHE (files & key symbols):\n");
            for f in cache.files.iter().take(35) {
                if f.symbols.is_empty() {
                    system.push_str(&format!("- {} ({}L)\n", f.rel_path, f.lines));
                } else {
                    system.push_str(&format!(
                        "- {} ({}L): {}\n",
                        f.rel_path,
                        f.lines,
                        f.symbols.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
                    ));
                }
            }
        }
    }

    let mut messages = vec![serde_json::json!({
        "role": "system",
        "content": system
    })];

    for h in req.history.iter().rev().take(10).rev() {
        messages.push(serde_json::json!({
            "role": h.role,
            "content": h.content
        }));
    }

    let mut user_content = String::new();
    if let Some(root) = &req.workspace_root {
        user_content.push_str(&format!("Workspace root: `{root}`\n"));
        if let Ok(entries) = list_dir_sync(root, false) {
            let names: Vec<String> = entries
                .into_iter()
                .take(30)
                .map(|e| if e.is_dir { format!("{}/", e.name) } else { e.name })
                .collect();
            if !names.is_empty() {
                user_content.push_str(&format!("Top-level workspace items: {}\n", names.join(", ")));
            }
        }
    }
    if !req.attachments.is_empty() {
        user_content.push_str("Attached code selections:\n");
        for att in &req.attachments {
            user_content.push_str(&format!(
                "- `{}` (L{}-L{}):\n```\n{}\n```\n",
                att.rel_path, att.start_line, att.end_line, att.code
            ));
        }
    } else if let (Some(af), Some(ac)) = (&req.active_file, &req.active_content) {
        let preview: String = ac.chars().take(12_000).collect();
        user_content.push_str(&format!(
            "Currently open active file `{af}`:\n```\n{preview}\n```\n"
        ));
    } else {
        user_content.push_str("Note: No file is currently open in the editor.\n");
    }
    user_content.push_str("\nUser request:\n");
    user_content.push_str(&req.prompt);

    messages.push(serde_json::json!({
        "role": "user",
        "content": user_content
    }));

    let body = serde_json::json!({
        "model": req.settings.model,
        "messages": messages,
        "temperature": 0.2,
        "stream": true
    });

    let active_transport = transport::resolve_transport(&req.settings.transport_mode, api_url);
    let full_raw = match active_transport {
        "socketio" => transport::stream_via_socketio(
            &app,
            &cancel,
            api_url,
            &req.settings.api_key,
            &req.settings.socketio_event,
            &body,
        )?,
        "websocket" => {
            transport::stream_via_websocket(&app, &cancel, api_url, &req.settings.api_key, &body)?
        }
        _ => transport::stream_via_sse(&app, &cancel, api_url, &req.settings.api_key, &body)?,
    };

    let proposals = extract_proposals(&full_raw, req.workspace_root.as_deref());
    let clean_reply = strip_edit_tags(&full_raw);

    Ok(AiChatResponse {
        reply: clean_reply,
        proposals,
    })
}

fn extract_proposals(reply: &str, workspace_root: Option<&str>) -> Vec<AiProposalDto> {
    let mut out = Vec::new();
    let re_patch = regex::Regex::new(r#"(?s)<patch_file\s+path="([^"]+)">\s*(.*?)\s*</patch_file>"#).unwrap();
    let re_edit = regex::Regex::new(r#"(?s)<file_edit\s+path="([^"]+)">\s*(.*?)\s*</file_edit>"#).unwrap();
    let re_block = regex::Regex::new(r#"(?s)<<<<<<< SEARCH\r?\n(.*?)\r?\n=======\r?\n(.*?)\r?\n>>>>>>> REPLACE"#).unwrap();

    for cap in re_patch.captures_iter(reply) {
        let rel = cap[1].trim().to_owned();
        let body = &cap[2];
        let full = resolve_path(&rel, workspace_root);
        let original = fs::read_to_string(&full).unwrap_or_default();
        let mut proposed = original.clone();
        let mut applied = 0usize;
        for b in re_block.captures_iter(body) {
            let search = &b[1];
            let replace = &b[2];
            if proposed.contains(search) {
                proposed = proposed.replacen(search, replace, 1);
                applied += 1;
            }
        }
        if applied > 0 {
            let (added, removed) = count_diff_lines(&original, &proposed);
            let display_rel = pretty_rel_path(&full, workspace_root);
            out.push(AiProposalDto {
                path: display_rel,
                full_path: full.display().to_string(),
                original,
                proposed,
                added,
                removed,
                warning: None,
            });
        }
    }

    for cap in re_edit.captures_iter(reply) {
        let rel = cap[1].trim().to_owned();
        let proposed = cap[2].to_owned();
        let full = resolve_path(&rel, workspace_root);
        let original = fs::read_to_string(&full).unwrap_or_default();
        let warning = if proposed.contains("// ... existing") || proposed.contains("/* ... existing") {
            Some("Warning: detected placeholder comment in AI edit".to_owned())
        } else {
            None
        };
        let (added, removed) = count_diff_lines(&original, &proposed);
        let display_rel = pretty_rel_path(&full, workspace_root);
        out.push(AiProposalDto {
            path: display_rel,
            full_path: full.display().to_string(),
            original,
            proposed,
            added,
            removed,
            warning,
        });
    }

    out
}

fn resolve_path(raw: &str, workspace_root: Option<&str>) -> PathBuf {
    let clean = raw
        .trim()
        .replace('/', "\\")
        .trim_start_matches(".\\")
        .to_owned();
    let p = PathBuf::from(&clean);
    let mut joined = if p.is_absolute() {
        p
    } else if let Some(root) = workspace_root.filter(|r| !r.trim().is_empty()) {
        PathBuf::from(root).join(&p)
    } else {
        default_projects_dir().join(&p)
    };
    // Normalize any mixed separators cleanly
    let normalized = joined.display().to_string().replace('/', "\\");
    joined = PathBuf::from(normalized);
    joined
}

fn pretty_rel_path(full: &Path, workspace_root: Option<&str>) -> String {
    if let Some(root) = workspace_root.filter(|r| !r.trim().is_empty()) {
        if let Ok(rel) = full.strip_prefix(root) {
            return rel.display().to_string().replace('\\', "/");
        }
    }
    let docs = default_projects_dir();
    if let Ok(rel) = full.strip_prefix(&docs) {
        return rel.display().to_string().replace('\\', "/");
    }
    full.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_owned())
        .unwrap_or_else(|| full.display().to_string().replace('\\', "/"))
}

fn count_diff_lines(old: &str, new: &str) -> (usize, usize) {
    let diff = TextDiff::from_lines(old, new);
    let mut added = 0;
    let mut removed = 0;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    (added, removed)
}

fn strip_edit_tags(reply: &str) -> String {
    let patterns = [
        r#"(?s)<patch_file\s+path="[^"]+">.*?</patch_file>"#,
        r#"(?s)<file_edit\s+path="[^"]+">.*?</file_edit>"#,
        r#"(?s)<tool_call>.*?</tool_call>"#,
        r#"(?s)<think>.*?</think>"#,
        r#"(?s)<arg_key>.*?</arg_key>"#,
        r#"(?s)<arg_value>.*?</arg_value>"#,
        r#"(?s)<parameter[^>]*>.*?</parameter>"#,
        r#"</?(?:tool_call|think|arg_key|arg_value|parameter|function)[^>]*>"#,
    ];
    let mut s = reply.to_owned();
    for pat in patterns {
        if let Ok(re) = regex::Regex::new(pat) {
            s = re.replace_all(&s, "").into_owned();
        }
    }
    s.trim().to_owned()
}

#[tauri::command]
async fn list_all_files(root: String) -> Result<Vec<WorkspaceFileDto>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root_path = PathBuf::from(&root);
        let mut out = Vec::new();
        walk_all_files(&root_path, &root_path, 0, &mut out);
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn walk_all_files(root: &Path, dir: &Path, depth: usize, out: &mut Vec<WorkspaceFileDto>) {
    if depth > 10 || out.len() >= 500 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if out.len() >= 500 {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || is_ignored_name(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk_all_files(root, &path, depth + 1, out);
        } else if ft.is_file() {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| name.clone());
            out.push(WorkspaceFileDto {
                name,
                rel_path: rel,
                full_path: path.display().to_string(),
            });
        }
    }
}

#[tauri::command]
fn extract_symbols(content: String) -> Vec<SymbolDto> {
    let re_fn = regex::Regex::new(
        r#"^\s*(?:export\s+)?(?:default\s+)?(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:function|fn|def|func)\s+([A-Za-z_][A-Za-z0-9_]*)"#,
    )
    .unwrap();
    let re_const_fn = regex::Regex::new(
        r#"^\s*(?:export\s+)?const\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?::[^=]+)?=\s*(?:React\.memo\()?(?:async\s*)?\("#,
    )
    .unwrap();
    let re_type = regex::Regex::new(
        r#"^\s*(?:export\s+)?(?:pub(?:\([^)]*\))?\s+)?(?:class|struct|enum|trait|interface|type)\s+([A-Za-z_][A-Za-z0-9_]*)"#,
    )
    .unwrap();
    let re_md = regex::Regex::new(r#"^(#{1,3})\s+(.+)$"#).unwrap();

    let mut symbols = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let ln = idx + 1;
        if let Some(c) = re_fn.captures(line) {
            symbols.push(SymbolDto {
                kind: "fn".to_owned(),
                name: c[1].to_owned(),
                line: ln,
            });
        } else if let Some(c) = re_const_fn.captures(line) {
            symbols.push(SymbolDto {
                kind: "fn".to_owned(),
                name: c[1].to_owned(),
                line: ln,
            });
        } else if let Some(c) = re_type.captures(line) {
            symbols.push(SymbolDto {
                kind: "type".to_owned(),
                name: c[1].to_owned(),
                line: ln,
            });
        } else if let Some(c) = re_md.captures(line) {
            symbols.push(SymbolDto {
                kind: "heading".to_owned(),
                name: c[2].trim().to_owned(),
                line: ln,
            });
        }
        if symbols.len() >= 250 {
            break;
        }
    }
    symbols
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let clean = s.trim().trim_start_matches('v').trim_start_matches('V');
        let mut parts = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(latest) > parse(current)
}

#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckDto, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(15)))
                .build(),
        );

        // Helper: fetch latest commit SHA from GitHub main branch (optional, non-fatal)
        let fetch_main_commit = || -> String {
            let url = format!("https://api.github.com/repos/{GITHUB_REPO}/commits/main");
            agent
                .get(&url)
                .header("User-Agent", "vcode-studio-updater")
                .header("Accept", "application/vnd.github+json")
                .call()
                .ok()
                .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
                .and_then(|v| {
                    v.get("sha")
                        .and_then(|s| s.as_str())
                        .map(|s| s.chars().take(7).collect::<String>())
                })
                .unwrap_or_default()
        };

        let is_commit_newer = |latest_commit: &str| -> bool {
            !latest_commit.is_empty()
                && !BUILD_COMMIT.is_empty()
                && BUILD_COMMIT != "unknown"
                && !latest_commit.eq_ignore_ascii_case(BUILD_COMMIT)
        };

        // 1. Check cache-busted `latest.json` manifest in `main` (commit-linked & instant)
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let manifest_url = format!(
            "https://raw.githubusercontent.com/{GITHUB_REPO}/main/latest.json?t={now_secs}"
        );
        if let Ok(mut resp) = agent
            .get(&manifest_url)
            .header("User-Agent", "vcode-studio-updater")
            .header("Cache-Control", "no-cache")
            .call()
        {
            if let Ok(v) = resp.body_mut().read_json::<serde_json::Value>() {
                let latest = v
                    .get("version")
                    .and_then(|x| x.as_str())
                    .unwrap_or(APP_VERSION)
                    .trim_start_matches('v')
                    .to_owned();
                let mut latest_commit = v
                    .get("commit")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                if latest_commit.is_empty() {
                    latest_commit = fetch_main_commit();
                }
                let notes = v
                    .get("notes")
                    .and_then(|x| x.as_str())
                    .unwrap_or("Latest version of vcode Studio.")
                    .to_owned();
                let download_url = v
                    .get("download_url")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_owned();
                let published_at = v
                    .get("published_at")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_owned();
                let update_available =
                    is_newer_version(&latest, APP_VERSION) || is_commit_newer(&latest_commit);
                return Ok(UpdateCheckDto {
                    current_version: APP_VERSION.to_owned(),
                    latest_version: latest,
                    current_commit: BUILD_COMMIT.to_owned(),
                    latest_commit,
                    update_available,
                    release_notes: notes,
                    download_url,
                    published_at,
                });
            }
        }

        // 2. Fallback to GitHub Releases latest API
        let rel_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
        let mut resp = agent
            .get(&rel_url)
            .header("User-Agent", "vcode-studio-updater")
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| format!("Could not reach update server: {e}"))?;
        let v: serde_json::Value = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("Invalid GitHub release payload: {e}"))?;
        let latest = v
            .get("tag_name")
            .and_then(|t| t.as_str())
            .unwrap_or(APP_VERSION)
            .trim_start_matches('v')
            .to_owned();
        let latest_commit = fetch_main_commit();
        let notes = v
            .get("body")
            .and_then(|b| b.as_str())
            .unwrap_or("New release available on GitHub.")
            .to_owned();
        let published_at = v
            .get("published_at")
            .and_then(|p| p.as_str())
            .unwrap_or("")
            .to_owned();
        let mut download_url = v
            .get("html_url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .to_owned();
        if let Some(assets) = v.get("assets").and_then(|a| a.as_array()) {
            for a in assets {
                let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
                if name.eq_ignore_ascii_case("vcode-studio.exe") {
                    if let Some(u) = a.get("browser_download_url").and_then(|u| u.as_str()) {
                        download_url = u.to_owned();
                        break;
                    }
                }
            }
        }
        let update_available =
            is_newer_version(&latest, APP_VERSION) || is_commit_newer(&latest_commit);

        Ok(UpdateCheckDto {
            current_version: APP_VERSION.to_owned(),
            latest_version: latest,
            current_commit: BUILD_COMMIT.to_owned(),
            latest_commit,
            update_available,
            release_notes: notes,
            download_url,
            published_at,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn download_and_install_update(app: AppHandle, download_url: String) -> Result<String, String> {
    if !download_url.to_ascii_lowercase().ends_with(".exe") {
        return Err(format!(
            "Release asset is not a direct .exe binary. Open manually: {download_url}"
        ));
    }
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Read;
        let _ = app.emit("update-progress", 5u32);
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .timeout_global(Some(std::time::Duration::from_secs(180)))
                .build(),
        );
        let resp = agent
            .get(&download_url)
            .header("User-Agent", "vcode-studio-updater")
            .call()
            .map_err(|e| format!("Download failed: {e}"))?;

        let total = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);

        let mut reader = resp.into_body().into_reader();
        let mut bytes = Vec::with_capacity(total.max(1024 * 1024));
        let mut buf = [0u8; 65536];
        let mut last_pct = 5u32;
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            if total > 0 {
                let pct = ((bytes.len() as f64 / total as f64) * 90.0) as u32 + 5;
                if pct > last_pct {
                    last_pct = pct.min(95);
                    let _ = app.emit("update-progress", last_pct);
                }
            }
        }

        if bytes.len() < 1_000_000 || &bytes[..2] != b"MZ" {
            return Err("Downloaded file is not a valid Windows executable.".to_owned());
        }

        let temp_dir = std::env::temp_dir();
        let staged_exe = temp_dir.join("vcode-studio-update.exe");
        fs::write(&staged_exe, &bytes).map_err(|e| e.to_string())?;
        let _ = app.emit("update-progress", 100u32);

        let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let script_path = temp_dir.join("vcode-studio-apply-update.ps1");
        let ps = format!(
            "Start-Sleep -Milliseconds 1200\nCopy-Item -Path '{}' -Destination '{}' -Force\nStart-Process -FilePath '{}'\nRemove-Item -Path '{}' -Force -ErrorAction SilentlyContinue\n",
            staged_exe.display().to_string().replace('\'', "''"),
            current_exe.display().to_string().replace('\'', "''"),
            current_exe.display().to_string().replace('\'', "''"),
            staged_exe.display().to_string().replace('\'', "''"),
        );
        fs::write(&script_path, ps).map_err(|e| e.to_string())?;

        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script_path.display().to_string(),
        ]);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| format!("Failed to launch updater: {e}"))?;

        app.exit(0);
        Ok("Updating and restarting vcode Studio...".to_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .manage(AppCancelState {
            ai_cancel: Arc::new(AtomicBool::new(false)),
        })
        .invoke_handler(tauri::generate_handler![
            pick_folder,
            pick_file,
            get_default_projects_dir,
            get_parent_dir,
            list_dir,
            list_all_files,
            extract_symbols,
            read_text_file,
            write_text_file,
            create_item,
            rename_item,
            delete_item,
            search_workspace,
            create_snapshot,
            list_snapshots,
            restore_snapshot,
            load_memory,
            save_memory,
            rebuild_workspace_cache,
            load_workspace_cache,
            run_terminal_cmd,
            get_run_command_for_file,
            load_settings,
            save_settings,
            send_ai_chat,
            cancel_ai_stream,
            check_for_updates,
            download_and_install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running vcode Studio");
}
