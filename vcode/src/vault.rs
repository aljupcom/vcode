//! Central Safe Code Vault, Anti-Hallucination Guard, Project Memory & Symbol Cache.
//!
//! Protects the workspace from AI hallucinations, accidental file truncation,
//! broken syntax overwrites, and provides persistent snapshots/checkpoints,
//! per-project memory rules, and a fast symbol/file cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config;

/// Configuration for the Anti-Hallucination & Code Integrity Guard.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardConfig {
    pub enabled: bool,
    pub block_placeholders: bool,
    pub max_shrink_percent: u8,
    pub check_syntax_balance: bool,
    pub auto_snapshot: bool,
    pub max_snapshots: usize,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            block_placeholders: true,
            max_shrink_percent: 55,
            check_syntax_balance: true,
            auto_snapshot: true,
            max_snapshots: 40,
        }
    }
}

impl GuardConfig {
    pub fn sanitize(&mut self) {
        self.max_shrink_percent = self.max_shrink_percent.clamp(15, 95);
        self.max_snapshots = self.max_snapshots.clamp(5, 200);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyLevel {
    Safe,
    Warning,
    Blocked,
}

#[derive(Debug, Clone)]
pub struct SafetyReport {
    pub level: SafetyLevel,
    pub reasons: Vec<String>,
}

impl SafetyReport {
    pub fn safe() -> Self {
        Self {
            level: SafetyLevel::Safe,
            reasons: Vec::new(),
        }
    }

    pub fn is_blocked(&self) -> bool {
        self.level == SafetyLevel::Blocked
    }
}

/// Validate an AI-proposed file edit against hallucination, truncation,
/// placeholder stubs, path escape, and syntax corruption.
pub fn validate_file_edit(
    workspace_root: Option<&Path>,
    rel_path: &str,
    original: Option<&str>,
    new_content: &str,
    cfg: &GuardConfig,
) -> SafetyReport {
    if !cfg.enabled {
        return SafetyReport::safe();
    }

    let mut level = SafetyLevel::Safe;
    let mut reasons: Vec<String> = Vec::new();
    let mut elevate = |target: SafetyLevel, msg: String| {
        reasons.push(msg);
        if target == SafetyLevel::Blocked
            || (target == SafetyLevel::Warning && level == SafetyLevel::Safe)
        {
            level = target;
        }
    };

    // 1. Path traversal / workspace escape check
    let trimmed_path = rel_path.trim();
    if trimmed_path.is_empty() {
        elevate(SafetyLevel::Blocked, "Empty target file path.".to_owned());
    } else if let Some(_root) = workspace_root {
        let p = Path::new(trimmed_path);
        let has_parent = p
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
        if has_parent {
            elevate(
                SafetyLevel::Blocked,
                format!("Path `{trimmed_path}` attempts to escape workspace root (`..`)."),
            );
        }
    }

    // 2. Prevent wiping an existing non-empty file to empty
    if let Some(orig) = original {
        let orig_non_empty = orig.lines().filter(|l| !l.trim().is_empty()).count();
        if orig_non_empty >= 5 && new_content.trim().is_empty() {
            elevate(
                SafetyLevel::Blocked,
                "Proposal wipes an existing non-empty file to empty.".to_owned(),
            );
        }
    }

    // 3. Detect lazy AI placeholder / omission comments (hallucination truncation)
    if let Some(marker) = find_new_placeholder_marker(original, new_content) {
        let target = if cfg.block_placeholders {
            SafetyLevel::Blocked
        } else {
            SafetyLevel::Warning
        };
        elevate(
            target,
            format!("Detected placeholder/omission comment (`{marker}`): AI may have truncated code."),
        );
    }

    // 4. Detect catastrophic file shrinkage (truncation hallucination)
    if let Some(orig) = original {
        let orig_lines = orig.lines().count();
        let new_lines = new_content.lines().count();
        if orig_lines >= 20 && new_lines < orig_lines {
            let dropped = orig_lines - new_lines;
            let drop_pct = (dropped * 100) / orig_lines;
            if drop_pct >= 75 {
                elevate(
                    SafetyLevel::Blocked,
                    format!(
                        "Severe truncation: file shrank by {drop_pct}% ({orig_lines} -> {new_lines} lines)."
                    ),
                );
            } else if drop_pct > cfg.max_shrink_percent as usize {
                elevate(
                    SafetyLevel::Warning,
                    format!(
                        "Large code reduction: file shrank by {drop_pct}% ({orig_lines} -> {new_lines} lines)."
                    ),
                );
            }
        }
    }

    // 5. Syntax / bracket balance integrity check
    if cfg.check_syntax_balance {
        let ext = Path::new(trimmed_path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "json" && !new_content.trim().is_empty() {
            if let Err(err) = serde_json::from_str::<serde_json::Value>(new_content) {
                elevate(
                    SafetyLevel::Blocked,
                    format!("Invalid JSON syntax in proposed edit: {err}"),
                );
            }
        } else if matches!(
            ext.as_str(),
            "rs" | "js" | "ts" | "jsx" | "tsx" | "php" | "css" | "c" | "cpp" | "java" | "go" | "cs"
        ) {
            let new_bal = delimiter_imbalance(new_content);
            let orig_bal = original.map(delimiter_imbalance).unwrap_or((0, 0, 0));
            if orig_bal == (0, 0, 0) && new_bal != (0, 0, 0) {
                elevate(
                    SafetyLevel::Warning,
                    format!(
                        "Unbalanced delimiters introduced (braces:{}, parens:{}, brackets:{}).",
                        new_bal.0, new_bal.1, new_bal.2
                    ),
                );
            }
        }
    }

    SafetyReport { level, reasons }
}

fn find_new_placeholder_marker(original: Option<&str>, new_content: &str) -> Option<String> {
    const PATTERNS: &[&str] = &[
        "... rest of",
        "... existing code",
        "... existing ",
        "... unchanged",
        "... same as before",
        "... omitted",
        "... remaining",
        "/* ... */",
        "// ...",
        "# ... rest",
        "<!-- ... -->",
        "keep existing code",
        "rest of the file remains",
        "rest of code unchanged",
    ];
    let orig_lower = original.unwrap_or("").to_ascii_lowercase();
    for line in new_content.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        let looks_like_comment = lower.starts_with("//")
            || lower.starts_with("/*")
            || lower.starts_with('#')
            || lower.starts_with("<!--")
            || lower.starts_with("--");
        if !looks_like_comment {
            continue;
        }
        for pat in PATTERNS {
            if lower.contains(pat) && !orig_lower.contains(pat) {
                let sample: String = trimmed.chars().take(48).collect();
                return Some(sample);
            }
        }
    }
    None
}

/// Counts net `(braces, parens, brackets)` imbalance outside simple quotes and `//` comments.
fn delimiter_imbalance(src: &str) -> (i32, i32, i32) {
    let mut braces = 0i32;
    let mut parens = 0i32;
    let mut brackets = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_block_comment = false;

    for line in src.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let next = chars.get(i + 1).copied();

            if in_block_comment {
                if c == '*' && next == Some('/') {
                    in_block_comment = false;
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }
            if !in_single && !in_double {
                if c == '/' && next == Some('/') {
                    break;
                }
                if c == '/' && next == Some('*') {
                    in_block_comment = true;
                    i += 2;
                    continue;
                }
            }
            if c == '\\' && (in_single || in_double) {
                i += 2;
                continue;
            }
            if c == '"' && !in_single {
                in_double = !in_double;
            } else if c == '\'' && !in_double {
                in_single = !in_single;
            } else if !in_single && !in_double {
                match c {
                    '{' => braces += 1,
                    '}' => braces -= 1,
                    '(' => parens += 1,
                    ')' => parens -= 1,
                    '[' => brackets += 1,
                    ']' => brackets -= 1,
                    _ => {}
                }
            }
            i += 1;
        }
    }
    (braces, parens, brackets)
}

// ----------------------------------------------------------------------
// Central Persistent Snapshot Vault
// ----------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultSnapshot {
    pub id: u64,
    pub timestamp_secs: u64,
    pub label: String,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub content_hash: String,
    pub existed: bool,
    pub line_count: usize,
    pub byte_len: usize,
    pub blob_file: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct SnapshotIndex {
    next_id: u64,
    snapshots: Vec<VaultSnapshot>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn fnv1a_hex(data: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn workspace_vault_dir(workspace: Option<&Path>) -> Option<PathBuf> {
    let base = config::config_dir()?.join("vault");
    let key = match workspace {
        Some(root) => fnv1a_hex(root.to_string_lossy().to_ascii_lowercase().as_bytes()),
        None => "global".to_owned(),
    };
    Some(base.join(key))
}

fn load_index(dir: &Path) -> SnapshotIndex {
    let path = dir.join("snapshots.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| SnapshotIndex {
            next_id: 1,
            snapshots: Vec::new(),
        })
}

fn save_index(dir: &Path, idx: &SnapshotIndex) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(idx).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("snapshots.json"), json).map_err(|e| e.to_string())
}

pub fn list_snapshots(workspace: Option<&Path>) -> Vec<VaultSnapshot> {
    let Some(dir) = workspace_vault_dir(workspace) else {
        return Vec::new();
    };
    let mut snaps = load_index(&dir).snapshots;
    snaps.sort_by(|a, b| b.id.cmp(&a.id));
    snaps
}

pub fn create_snapshot(
    workspace: Option<&Path>,
    abs_path: &Path,
    rel_path: &str,
    label: &str,
    max_snapshots: usize,
) -> Result<VaultSnapshot, String> {
    let dir = workspace_vault_dir(workspace).ok_or_else(|| "Config directory unavailable".to_owned())?;
    let blobs_dir = dir.join("blobs");
    std::fs::create_dir_all(&blobs_dir).map_err(|e| e.to_string())?;

    let mut idx = load_index(&dir);
    let id = idx.next_id.max(1);
    idx.next_id = id + 1;

    let (existed, bytes, line_count) = if abs_path.is_file() {
        let data = std::fs::read(abs_path).map_err(|e| e.to_string())?;
        let lines = String::from_utf8_lossy(&data).lines().count();
        (true, data, lines)
    } else {
        (false, Vec::new(), 0)
    };

    let content_hash = fnv1a_hex(&bytes);
    let blob_file = format!("snap_{id}.bak");
    if existed {
        std::fs::write(blobs_dir.join(&blob_file), &bytes).map_err(|e| e.to_string())?;
    }

    let snap = VaultSnapshot {
        id,
        timestamp_secs: now_secs(),
        label: label.to_owned(),
        rel_path: rel_path.to_owned(),
        abs_path: abs_path.to_path_buf(),
        content_hash,
        existed,
        line_count,
        byte_len: bytes.len(),
        blob_file,
    };
    idx.snapshots.push(snap.clone());

    // Enforce retention limit
    let limit = max_snapshots.max(5);
    while idx.snapshots.len() > limit {
        let removed = idx.snapshots.remove(0);
        let _ = std::fs::remove_file(blobs_dir.join(&removed.blob_file));
    }

    save_index(&dir, &idx)?;
    Ok(snap)
}

/// Restores a snapshot back to disk. Returns `(abs_path, Some(restored_text))` if file existed,
/// or `(abs_path, None)` if the file did not exist before the edit (and was removed).
pub fn restore_snapshot(
    workspace: Option<&Path>,
    snap_id: u64,
) -> Result<(PathBuf, Option<String>), String> {
    let dir = workspace_vault_dir(workspace).ok_or_else(|| "Config directory unavailable".to_owned())?;
    let idx = load_index(&dir);
    let snap = idx
        .snapshots
        .iter()
        .find(|s| s.id == snap_id)
        .ok_or_else(|| format!("Snapshot #{snap_id} not found"))?;

    if snap.existed {
        let blob_path = dir.join("blobs").join(&snap.blob_file);
        let bytes = std::fs::read(&blob_path).map_err(|e| format!("Backup blob missing: {e}"))?;
        if let Some(parent) = snap.abs_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&snap.abs_path, &bytes).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Ok((snap.abs_path.clone(), Some(text)))
    } else {
        if snap.abs_path.exists() {
            let _ = std::fs::remove_file(&snap.abs_path);
        }
        Ok((snap.abs_path.clone(), None))
    }
}

pub fn delete_snapshot(workspace: Option<&Path>, snap_id: u64) {
    let Some(dir) = workspace_vault_dir(workspace) else {
        return;
    };
    let mut idx = load_index(&dir);
    if let Some(pos) = idx.snapshots.iter().position(|s| s.id == snap_id) {
        let removed = idx.snapshots.remove(pos);
        let _ = std::fs::remove_file(dir.join("blobs").join(&removed.blob_file));
        let _ = save_index(&dir, &idx);
    }
}

/// Read the stored content of a Vault snapshot without modifying the workspace on disk,
/// so the AI agent (or user) can inspect previous code versions and recover lost logic.
pub fn read_snapshot_content(
    workspace: Option<&Path>,
    snap_id: u64,
) -> Result<(VaultSnapshot, String), String> {
    let dir =
        workspace_vault_dir(workspace).ok_or_else(|| "Config directory unavailable".to_owned())?;
    let idx = load_index(&dir);
    let snap = idx
        .snapshots
        .iter()
        .find(|s| s.id == snap_id)
        .cloned()
        .ok_or_else(|| format!("Snapshot #{snap_id} not found in Vault"))?;
    if !snap.existed {
        return Ok((
            snap,
            "[File did not exist prior to this checkpoint]".to_owned(),
        ));
    }
    let blob_path = dir.join("blobs").join(&snap.blob_file);
    let bytes = std::fs::read(&blob_path).map_err(|e| format!("Snapshot blob unreadable: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok((snap, text))
}

pub fn clear_snapshots(workspace: Option<&Path>) {
    let Some(dir) = workspace_vault_dir(workspace) else {
        return;
    };
    let _ = std::fs::remove_dir_all(dir.join("blobs"));
    let _ = save_index(
        &dir,
        &SnapshotIndex {
            next_id: 1,
            snapshots: Vec::new(),
        },
    );
}

// ----------------------------------------------------------------------
// Persistent Project Memory (Rules + Verified Notes)
// ----------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryNote {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub updated_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectMemory {
    pub next_id: u64,
    pub rules: Vec<String>,
    pub notes: Vec<MemoryNote>,
}

impl Default for ProjectMemory {
    fn default() -> Self {
        Self {
            next_id: 1,
            rules: vec![
                "Never truncate files or use placeholder comments like `// ... existing code ...`."
                    .to_owned(),
                "Preserve all existing functions, routes, and imports unless explicitly asked to remove them."
                    .to_owned(),
            ],
            notes: Vec::new(),
        }
    }
}

impl ProjectMemory {
    pub fn load(workspace: Option<&Path>) -> Self {
        let Some(dir) = workspace_vault_dir(workspace) else {
            return Self::default();
        };
        std::fs::read_to_string(dir.join("memory.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, workspace: Option<&Path>) {
        let Some(dir) = workspace_vault_dir(workspace) else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("memory.json"), json);
        }
    }

    pub fn add_rule(&mut self, rule: String) {
        let trimmed = rule.trim().to_owned();
        if !trimmed.is_empty() && !self.rules.contains(&trimmed) {
            self.rules.push(trimmed);
        }
    }

    pub fn add_note(&mut self, title: String, content: String) {
        let title = title.trim().to_owned();
        let content = content.trim().to_owned();
        if title.is_empty() || content.is_empty() {
            return;
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.notes.push(MemoryNote {
            id,
            title,
            content,
            updated_secs: now_secs(),
        });
    }

    pub fn format_for_prompt(&self) -> String {
        if self.rules.is_empty() && self.notes.is_empty() {
            return String::new();
        }
        let mut out = String::from("\n=== PROJECT MEMORY & STRICT RULES ===\n");
        if !self.rules.is_empty() {
            out.push_str("Mandatory rules:\n");
            for r in &self.rules {
                out.push_str("- ");
                out.push_str(r);
                out.push('\n');
            }
        }
        if !self.notes.is_empty() {
            out.push_str("Verified project notes:\n");
            for n in self.notes.iter().take(20) {
                out.push_str(&format!("- [{}]: {}\n", n.title, n.content));
            }
        }
        out
    }
}

// ----------------------------------------------------------------------
// Smart Workspace File & Symbol Cache (Anti-Hallucination Ground Truth)
// ----------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFile {
    pub rel_path: String,
    pub mtime_secs: u64,
    pub byte_len: u64,
    pub line_count: usize,
    pub content_hash: String,
    pub symbols: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct WorkspaceCache {
    pub files: HashMap<String, CachedFile>,
}

impl WorkspaceCache {
    pub fn load(workspace: Option<&Path>) -> Self {
        let Some(dir) = workspace_vault_dir(workspace) else {
            return Self::default();
        };
        std::fs::read_to_string(dir.join("cache.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, workspace: Option<&Path>) {
        let Some(dir) = workspace_vault_dir(workspace) else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("cache.json"), json);
        }
    }

    /// Incrementally refreshes changed files and extracts real symbols.
    pub fn refresh_from_files(&mut self, file_list: &[(String, PathBuf)], max_files: usize) {
        let mut seen = std::collections::HashSet::new();
        for (rel, abs) in file_list.iter().take(max_files) {
            seen.insert(rel.clone());
            let Ok(meta) = std::fs::metadata(abs) else {
                continue;
            };
            if meta.len() > 256 * 1024 {
                continue;
            }
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let byte_len = meta.len();

            if let Some(existing) = self.files.get(rel) {
                if existing.mtime_secs == mtime && existing.byte_len == byte_len {
                    continue; // Cache hit!
                }
            }

            if let Ok(text) = std::fs::read_to_string(abs) {
                let symbols = extract_symbols(&text, 16);
                let line_count = text.lines().count();
                let content_hash = fnv1a_hex(text.as_bytes());
                self.files.insert(
                    rel.clone(),
                    CachedFile {
                        rel_path: rel.clone(),
                        mtime_secs: mtime,
                        byte_len,
                        line_count,
                        content_hash,
                        symbols,
                    },
                );
            }
        }
        self.files.retain(|k, _| seen.contains(k));
    }

    pub fn total_symbols(&self) -> usize {
        self.files.values().map(|f| f.symbols.len()).sum()
    }

    pub fn format_for_prompt(&self, max_chars: usize) -> String {
        if self.files.is_empty() {
            return String::new();
        }
        let mut keys: Vec<&String> = self.files.keys().collect();
        keys.sort();
        let mut out = String::from("\n=== VERIFIED WORKSPACE SYMBOL CACHE ===\n");
        for k in keys {
            if let Some(cf) = self.files.get(k) {
                if cf.symbols.is_empty() {
                    continue;
                }
                let line = format!(
                    "- {} ({}L): {}\n",
                    cf.rel_path,
                    cf.line_count,
                    cf.symbols.join(", ")
                );
                if out.len() + line.len() > max_chars {
                    break;
                }
                out.push_str(&line);
            }
        }
        out
    }

    pub fn clear(&mut self, workspace: Option<&Path>) {
        self.files.clear();
        if let Some(dir) = workspace_vault_dir(workspace) {
            let _ = std::fs::remove_file(dir.join("cache.json"));
        }
    }
}

/// Lightweight multi-language symbol extractor (Rust, JS/TS, PHP, Python, Go, Java/C#).
pub fn extract_symbols(src: &str, max_symbols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') || line.starts_with('*') {
            continue;
        }
        let sym = extract_symbol_from_line(line);
        if let Some(name) = sym {
            if !out.contains(&name) {
                out.push(name);
                if out.len() >= max_symbols {
                    break;
                }
            }
        }
    }
    out
}

fn extract_symbol_from_line(line: &str) -> Option<String> {
    let prefixes = [
        "pub async fn ",
        "pub fn ",
        "async fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub trait ",
        "trait ",
        "export async function ",
        "export function ",
        "async function ",
        "function ",
        "public function ",
        "private function ",
        "protected function ",
        "public static function ",
        "class ",
        "export class ",
        "export default class ",
        "interface ",
        "export interface ",
        "def ",
        "async def ",
        "func ",
    ];
    for pref in prefixes {
        if let Some(rest) = line.strip_prefix(pref) {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if ident.len() >= 2 {
                return Some(ident);
            }
        }
    }
    None
}

pub fn format_relative_age(ts_secs: u64) -> String {
    let now = now_secs();
    let diff = now.saturating_sub(ts_secs);
    if diff < 60 {
        format!("{diff}s ago")
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_placeholder_hallucination() {
        let cfg = GuardConfig::default();
        let orig = "fn a() {}\nfn b() {}\nfn c() {}\n";
        let bad = "fn a() {}\n// ... existing code unchanged ...\n";
        let rep = validate_file_edit(None, "src/lib.rs", Some(orig), bad, &cfg);
        assert_eq!(rep.level, SafetyLevel::Blocked);
        assert!(!rep.reasons.is_empty());
    }

    #[test]
    fn detects_catastrophic_truncation() {
        let cfg = GuardConfig::default();
        let orig = (0..40).map(|i| format!("let x{i} = {i};")).collect::<Vec<_>>().join("\n");
        let bad = "let x0 = 0;\nlet x1 = 1;\n";
        let rep = validate_file_edit(None, "src/main.rs", Some(&orig), bad, &cfg);
        assert_eq!(rep.level, SafetyLevel::Blocked);
    }

    #[test]
    fn detects_invalid_json_edit() {
        let cfg = GuardConfig::default();
        let orig = "{\n  \"ok\": true\n}";
        let bad = "{\n  \"ok\": true,\n";
        let rep = validate_file_edit(None, "config.json", Some(orig), bad, &cfg);
        assert_eq!(rep.level, SafetyLevel::Blocked);
    }

    #[test]
    fn allows_clean_valid_edit() {
        let cfg = GuardConfig::default();
        let orig = "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        let good = "fn add(a: i32, b: i32) -> i32 {\n    a.saturating_add(b)\n}\n";
        let rep = validate_file_edit(None, "src/math.rs", Some(orig), good, &cfg);
        assert_eq!(rep.level, SafetyLevel::Safe);
        assert!(rep.reasons.is_empty());
    }

    #[test]
    fn extracts_symbols_from_code() {
        let src = "pub fn handle_req() {}\nstruct Router {}\nfunction saveDebt() {}\ndef sync_db():\n";
        let syms = extract_symbols(src, 10);
        assert_eq!(syms, vec!["handle_req", "Router", "saveDebt", "sync_db"]);
    }
}
