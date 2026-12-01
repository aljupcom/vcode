//! AI Agent integration for vcode.
//!
//! Supports DeepSeek, OpenRouter, custom OpenAI-compatible endpoints,
//! custom Anthropic-compatible endpoints, and OpenCode (config import + CLI).
//! Runs asynchronously on a background thread and supports autonomous workspace
//! inspection (`<read_file>`, `<search_files>`) plus structured `<file_edit>`
//! proposals with VS Code-style diff preview and one-click Apply/Reject.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::vault::{self, GuardConfig, SafetyReport};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiProviderKind {
    DeepSeek,
    OpenRouter,
    OpenAiCompatible,
    AnthropicCompatible,
    SocketIo,
    WebSocket,
    OpenCodeCli,
}

impl AiProviderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek",
            Self::OpenRouter => "OpenRouter",
            Self::OpenAiCompatible => "OpenAI-Compatible",
            Self::AnthropicCompatible => "Anthropic-Compatible",
            Self::SocketIo => "Socket.IO (Realtime)",
            Self::WebSocket => "WebSocket (Realtime)",
            Self::OpenCodeCli => "OpenCode CLI",
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::DeepSeek,
        Self::OpenRouter,
        Self::OpenAiCompatible,
        Self::AnthropicCompatible,
        Self::SocketIo,
        Self::WebSocket,
        Self::OpenCodeCli,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProfile {
    pub name: String,
    pub kind: AiProviderKind,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl Default for AiProfile {
    fn default() -> Self {
        Self {
            name: "DeepSeek".to_owned(),
            kind: AiProviderKind::DeepSeek,
            base_url: "https://api.deepseek.com/v1".to_owned(),
            model: "deepseek-chat".to_owned(),
            api_key: String::new(),
        }
    }
}

pub fn default_profiles() -> Vec<AiProfile> {
    vec![
        AiProfile {
            name: "DeepSeek".to_owned(),
            kind: AiProviderKind::DeepSeek,
            base_url: "https://api.deepseek.com/v1".to_owned(),
            model: "deepseek-chat".to_owned(),
            api_key: String::new(),
        },
        AiProfile {
            name: "OpenRouter".to_owned(),
            kind: AiProviderKind::OpenRouter,
            base_url: "https://openrouter.ai/api/v1".to_owned(),
            model: "deepseek/deepseek-chat".to_owned(),
            api_key: String::new(),
        },
        AiProfile {
            name: "OpenAI Custom".to_owned(),
            kind: AiProviderKind::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            api_key: String::new(),
        },
        AiProfile {
            name: "Anthropic Custom".to_owned(),
            kind: AiProviderKind::AnthropicCompatible,
            base_url: "https://api.anthropic.com/v1".to_owned(),
            model: "claude-sonnet-4-20250514".to_owned(),
            api_key: String::new(),
        },
        AiProfile {
            name: "OpenCode CLI".to_owned(),
            kind: AiProviderKind::OpenCodeCli,
            base_url: String::new(),
            model: String::new(),
            api_key: String::new(),
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiPermissionMode {
    Ask,
    FullAuto,
}

impl AiPermissionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask Approval",
            Self::FullAuto => "Full Auto",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalKind {
    EditFile,
    DeleteFile,
    RunCommand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalStatus {
    Pending,
    Applied,
    Failed,
    Rejected,
    Reverted,
}

#[derive(Debug, Clone)]
pub struct FileProposal {
    pub kind: ProposalKind,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub original_content: Option<String>,
    pub new_content: String,
    pub command_output: Option<String>,
    pub diff: Vec<DiffLine>,
    pub added: usize,
    pub removed: usize,
    pub is_new_file: bool,
    pub status: ProposalStatus,
    pub safety: SafetyReport,
}

#[derive(Debug, Clone)]
pub struct AgentStep {
    pub kind: String, // "read" | "search" | "think" | "cmd" | "fix" | "vault" | "memory" | "cache" | "edit"
    pub label: String,
    pub detail: String,
    pub details: Vec<String>,
    pub done: bool,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: String, // "user" | "assistant" | "system"
    pub text: String,
    pub steps: Vec<AgentStep>,
    pub proposals: Vec<FileProposal>,
}

#[derive(Debug, Clone)]
pub struct ChatSession {
    pub title: String,
    pub messages: Vec<ChatMessage>,
}

impl ChatSession {
    pub fn new(_id: u64) -> Self {
        Self {
            title: "New Chat".to_owned(),
            messages: Vec::new(),
        }
    }
}

pub enum AiEvent {
    Status(String),
    Step(AgentStep),
    ClearStream,
    Delta(String),
    Done {
        text: String,
        steps: Vec<AgentStep>,
        proposals: Vec<FileProposal>,
    },
    Error(String),
}

pub fn default_openrouter_free_models() -> Vec<String> {
    vec![
        "deepseek/deepseek-chat-v3-0324:free".to_owned(),
        "qwen/qwen-2.5-coder-32b-instruct:free".to_owned(),
        "meta-llama/llama-3.3-70b-instruct:free".to_owned(),
        "google/gemini-2.0-flash-exp:free".to_owned(),
        "mistralai/mistral-small-3.1-24b-instruct:free".to_owned(),
    ]
}

/// Fetch live `:free` models from OpenRouter's public `/api/v1/models` endpoint.
pub fn spawn_fetch_openrouter_free_models(
    ctx: eframe::egui::Context,
) -> Receiver<Result<Vec<String>, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(20))
            .build();
        let res = agent
            .get("https://openrouter.ai/api/v1/models")
            .call()
            .map_err(format_ureq_err)
            .and_then(|r| {
                r.into_json::<Value>()
                    .map_err(|e| format!("Invalid models JSON: {e}"))
            })
            .map(|val| {
                let mut models = Vec::new();
                if let Some(arr) = val["data"].as_array() {
                    for item in arr {
                        let Some(id) = item["id"].as_str() else { continue };
                        let prompt_price = item["pricing"]["prompt"].as_str().unwrap_or("");
                        if id.ends_with(":free") || prompt_price == "0" {
                            models.push(id.to_owned());
                        }
                    }
                }
                models.sort();
                models.dedup();
                if models.is_empty() {
                    default_openrouter_free_models()
                } else {
                    models
                }
            });
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

pub struct AiRequest {
    pub profile: AiProfile,
    pub permission: AiPermissionMode,
    pub temperature: f32,
    pub max_rounds: usize,
    pub auto_verify_fix: bool,
    pub guard: GuardConfig,
    pub memory_context: String,
    pub cache_symbols: String,
    pub history: Vec<(String, String)>,
    pub workspace_root: Option<PathBuf>,
    pub workspace_files: Vec<String>,
    pub active_file: Option<(String, String, String)>, // (path, syntax, content)
}

/// Spawn a background worker thread for one streaming AI agent turn (with up to 4
/// autonomous workspace tool rounds for `<read_file>` / `<search_files>`).
pub fn spawn_agent_turn(
    req: AiRequest,
    cancel: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
) -> Receiver<AiEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let send = |event: AiEvent| {
            let _ = tx.send(event);
            ctx.request_repaint();
        };

        let system_prompt = build_system_prompt(&req);
        let mut messages = req.history.clone();
        let mut steps_log: Vec<AgentStep> = Vec::new();
        let max_rounds = req.max_rounds.clamp(2, 12);

        for round in 0..max_rounds {
            if cancel.load(Ordering::Relaxed) {
                send(AiEvent::Done {
                    text: "[Stopped]".to_owned(),
                    steps: steps_log,
                    proposals: Vec::new(),
                });
                return;
            }
            if round > 0 {
                send(AiEvent::ClearStream);
            }
            send(AiEvent::Status(if round == 0 {
                "Step 1 — Analyzing workspace & planning...".to_owned()
            } else {
                format!("Step {} — Continuing deep analysis...", round + 1)
            }));

            let on_delta = |chunk: &str| {
                let _ = tx.send(AiEvent::Delta(chunk.to_owned()));
                ctx.request_repaint();
            };

            let raw = match call_provider_streaming(
                &req.profile,
                &system_prompt,
                &messages,
                req.temperature,
                req.workspace_root.as_deref(),
                &cancel,
                &on_delta,
            ) {
                Ok(reply) => reply,
                Err(err) => {
                    send(AiEvent::Error(err));
                    return;
                }
            };

            let read_reqs = extract_tag_attr(&raw, "read_file", "path");
            let search_reqs = extract_tag_attr(&raw, "search_files", "query");
            let has_read_cache = contains_self_closing_or_open_tag(&raw, "read_cache");
            let cache_queries = extract_tag_attr(&raw, "read_cache", "query");
            let has_read_memory = contains_self_closing_or_open_tag(&raw, "read_memory");
            let save_memories = extract_two_attrs(&raw, "save_memory", "title", "note");
            let has_list_snaps = contains_self_closing_or_open_tag(&raw, "list_snapshots");
            let read_snap_ids = extract_tag_attr(&raw, "read_snapshot", "id");
            let patches = extract_file_patches(&raw);
            let mut edits = extract_file_edits(&raw);
            let deletes = extract_tag_attr(&raw, "delete_file", "path");
            let cmds = extract_tag_attr(&raw, "run_command", "cmd");

            let mut auto_cmd_feedback = String::new();
            let mut executed_cmds: Vec<FileProposal> = Vec::new();
            let mut had_cmd_error = false;
            let mut had_patch_error = false;

            // Apply surgical <patch_file> blocks against real base files on disk!
            if !patches.is_empty() {
                for (rel, body) in &patches {
                    let abs_opt = req
                        .workspace_root
                        .as_deref()
                        .and_then(|r| safe_join(r, rel))
                        .or_else(|| Some(PathBuf::from(rel)));
                    let Some(abs_path) = abs_opt else { continue };
                    match std::fs::read_to_string(&abs_path) {
                        Ok(base_raw) => {
                            let base_norm = base_raw.replace("\r\n", "\n");
                            match apply_search_replace_blocks(&base_norm, body) {
                                Ok((patched, count)) => {
                                    let step = AgentStep {
                                        kind: "edit".to_owned(),
                                        label: format!("Patched base file {rel}"),
                                        detail: format!("{count} hunk(s) matched"),
                                        details: vec![format!(
                                            "Surgically applied {count} SEARCH/REPLACE hunk(s) preserving untouched lines."
                                        )],
                                        done: true,
                                    };
                                    steps_log.push(step.clone());
                                    send(AiEvent::Step(step));
                                    edits.push((rel.clone(), patched));
                                }
                                Err(err_msg) => {
                                    had_patch_error = true;
                                    let clipped: String = base_norm.chars().take(4_500).collect();
                                    auto_cmd_feedback.push_str(&format!(
                                        "--- PATCH FAILED ON `{rel}`: {err_msg} ---\n\
                                         Actual current content of `{rel}`:\n{clipped}\n\
                                         Retry `<patch_file path=\"{rel}\">` using exact matching lines from above.\n"
                                    ));
                                    let step = AgentStep {
                                        kind: "fix".to_owned(),
                                        label: format!("Patch mismatch on {rel}"),
                                        detail: "Auto-retrying with exact base code".to_owned(),
                                        details: vec![err_msg],
                                        done: true,
                                    };
                                    steps_log.push(step.clone());
                                    send(AiEvent::Step(step));
                                }
                            }
                        }
                        Err(_) => {
                            had_patch_error = true;
                            auto_cmd_feedback.push_str(&format!(
                                "--- PATCH FAILED ON `{rel}`: file does not exist yet (use `<file_edit>` to create new files) ---\n"
                            ));
                        }
                    }
                }
            }

            // Capture intermediate round reasoning so step-by-step thinking is always visible!
            let clean_round_note = strip_tool_tags_for_display(&raw);
            let has_inspection_tools = !read_reqs.is_empty()
                || !search_reqs.is_empty()
                || has_read_cache
                || has_read_memory
                || !save_memories.is_empty()
                || has_list_snaps
                || !read_snap_ids.is_empty();
            if has_inspection_tools && !clean_round_note.is_empty() {
                let preview_lines: Vec<String> = clean_round_note
                    .lines()
                    .map(|l| l.trim().to_owned())
                    .filter(|l| !l.is_empty())
                    .take(4)
                    .collect();
                if !preview_lines.is_empty() {
                    let step = AgentStep {
                        kind: "think".to_owned(),
                        label: format!("Step {} — Plan & Reasoning", round + 1),
                        detail: format!("{} note(s)", preview_lines.len()),
                        details: preview_lines,
                        done: true,
                    };
                    steps_log.push(step.clone());
                    send(AiEvent::Step(step));
                }
            }

            // In Full Auto mode, execute <run_command> directly inside the loop so we can
            // verify exit status and feed any error straight back to the AI for auto-fixing!
            if req.permission == AiPermissionMode::FullAuto
                && req.auto_verify_fix
                && !cmds.is_empty()
                && round + 1 < max_rounds
                && !cancel.load(Ordering::Relaxed)
            {
                for cmd_str in &cmds {
                    send(AiEvent::Status(format!("Running & verifying: {cmd_str}")));
                    let (ok, output) = run_workspace_command(req.workspace_root.as_deref(), cmd_str);
                    let out_lines: Vec<String> = output
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .take(6)
                        .map(|l| l.chars().take(120).collect())
                        .collect();
                    let step = AgentStep {
                        kind: if ok { "cmd".to_owned() } else { "fix".to_owned() },
                        label: format!("Run: {cmd_str}"),
                        detail: if ok { "Exit 0 (OK)".to_owned() } else { "Failed — auto-diagnosing".to_owned() },
                        details: out_lines,
                        done: true,
                    };
                    steps_log.push(step.clone());
                    send(AiEvent::Step(step));

                    executed_cmds.push(FileProposal {
                        kind: ProposalKind::RunCommand,
                        rel_path: cmd_str.clone(),
                        abs_path: req.workspace_root.clone().unwrap_or_default(),
                        original_content: None,
                        new_content: cmd_str.clone(),
                        command_output: Some(output.clone()),
                        diff: Vec::new(),
                        added: 0,
                        removed: 0,
                        is_new_file: false,
                        status: if ok {
                            ProposalStatus::Applied
                        } else {
                            ProposalStatus::Failed
                        },
                        safety: SafetyReport::safe(),
                    });

                    if !ok {
                        had_cmd_error = true;
                        send(AiEvent::Status(
                            "Error detected — diagnosing root cause & auto-fixing...".to_owned(),
                        ));
                        auto_cmd_feedback.push_str(&format!(
                            "--- COMMAND FAILED: `{cmd_str}` ---\n{output}\n\
                             Diagnose the root cause (for example: check alternative tools/paths, missing files, or syntax errors) and fix or run a working alternative.\n"
                        ));
                    } else {
                        auto_cmd_feedback.push_str(&format!(
                            "--- COMMAND SUCCEEDED: `{cmd_str}` ---\n{output}\n"
                        ));
                    }
                }
            }

            // Execute Memory, Cache, and Vault Snapshot inspection tools (works with or without folder!)
            let ws_opt = req.workspace_root.as_deref();
            let mut vault_mem_out = String::new();
            if has_read_memory {
                let mem = vault::ProjectMemory::load(ws_opt);
                let formatted = mem.format_for_prompt();
                vault_mem_out.push_str(if formatted.is_empty() {
                    "--- PROJECT MEMORY: (empty) ---\n"
                } else {
                    &formatted
                });
                let mut det = Vec::new();
                for r in mem.rules.iter().take(4) {
                    det.push(format!("Rule: {r}"));
                }
                for n in mem.notes.iter().take(4) {
                    det.push(format!("Note [{}]: {}", n.title, n.content));
                }
                let step = AgentStep {
                    kind: "memory".to_owned(),
                    label: "Inspected Project Memory".to_owned(),
                    detail: format!("{} rules, {} notes", mem.rules.len(), mem.notes.len()),
                    details: det,
                    done: true,
                };
                steps_log.push(step.clone());
                send(AiEvent::Step(step));
            }
            for (title, note) in &save_memories {
                let mut mem = vault::ProjectMemory::load(ws_opt);
                mem.add_note(title.clone(), note.clone());
                mem.save(ws_opt);
                vault_mem_out.push_str(&format!("Saved memory note [{title}].\n"));
                let step = AgentStep {
                    kind: "memory".to_owned(),
                    label: format!("Saved to Memory: {title}"),
                    detail: "Persisted".to_owned(),
                    details: vec![note.chars().take(140).collect()],
                    done: true,
                };
                steps_log.push(step.clone());
                send(AiEvent::Step(step));
            }
            if has_read_cache {
                let cache = vault::WorkspaceCache::load(ws_opt);
                let filter = cache_queries.first().map(|s| s.to_lowercase()).unwrap_or_default();
                let mut det = Vec::new();
                vault_mem_out.push_str(&format!(
                    "--- WORKSPACE SYMBOL CACHE ({} files) ---\n",
                    cache.files.len()
                ));
                let mut keys: Vec<&String> = cache.files.keys().collect();
                keys.sort();
                for k in keys {
                    if let Some(cf) = cache.files.get(k) {
                        let sym_str = cf.symbols.join(", ");
                        if !filter.is_empty()
                            && !cf.rel_path.to_lowercase().contains(&filter)
                            && !sym_str.to_lowercase().contains(&filter)
                        {
                            continue;
                        }
                        let row = format!("{} ({}L): [{}]", cf.rel_path, cf.line_count, sym_str);
                        if det.len() < 8 {
                            det.push(row.clone());
                        }
                        vault_mem_out.push_str(&row);
                        vault_mem_out.push('\n');
                    }
                }
                let step = AgentStep {
                    kind: "cache".to_owned(),
                    label: if filter.is_empty() {
                        "Read Workspace Symbol Cache".to_owned()
                    } else {
                        format!("Queried Cache for \"{filter}\"")
                    },
                    detail: format!("{} matched", det.len()),
                    details: det,
                    done: true,
                };
                steps_log.push(step.clone());
                send(AiEvent::Step(step));
            }
            if has_list_snaps {
                let snaps = vault::list_snapshots(ws_opt);
                let mut det = Vec::new();
                vault_mem_out.push_str(&format!("--- VAULT SNAPSHOTS ({}) ---\n", snaps.len()));
                for s in snaps.iter().take(15) {
                    let row = format!(
                        "#{} | {} | {} | {} lines | {}",
                        s.id,
                        s.rel_path,
                        s.label,
                        s.line_count,
                        vault::format_relative_age(s.timestamp_secs)
                    );
                    if det.len() < 6 {
                        det.push(row.clone());
                    }
                    vault_mem_out.push_str(&row);
                    vault_mem_out.push('\n');
                }
                let step = AgentStep {
                    kind: "vault".to_owned(),
                    label: "Listed Central Vault Snapshots".to_owned(),
                    detail: format!("{} checkpoint(s)", snaps.len()),
                    details: det,
                    done: true,
                };
                steps_log.push(step.clone());
                send(AiEvent::Step(step));
            }
            for id_str in &read_snap_ids {
                if let Ok(snap_id) = id_str.trim().trim_start_matches('#').parse::<u64>() {
                    match vault::read_snapshot_content(ws_opt, snap_id) {
                        Ok((snap, content)) => {
                            let clipped: String = content.chars().take(5_000).collect();
                            vault_mem_out.push_str(&format!(
                                "--- VAULT SNAPSHOT #{} ({} — {} lines) ---\n{}\n--- END SNAPSHOT ---\n",
                                snap.id, snap.rel_path, snap.line_count, clipped
                            ));
                            let preview: Vec<String> = content
                                .lines()
                                .take(5)
                                .map(|l| l.chars().take(100).collect())
                                .collect();
                            let step = AgentStep {
                                kind: "vault".to_owned(),
                                label: format!("Read Snapshot #{} ({})", snap.id, snap.rel_path),
                                detail: format!("{} lines", snap.line_count),
                                details: preview,
                                done: true,
                            };
                            steps_log.push(step.clone());
                            send(AiEvent::Step(step));
                        }
                        Err(e) => {
                            vault_mem_out.push_str(&format!("Snapshot #{snap_id} error: {e}\n"));
                        }
                    }
                }
            }

            if (has_inspection_tools || had_cmd_error || had_patch_error)
                && edits.is_empty()
                && deletes.is_empty()
                && round + 1 < max_rounds
                && !cancel.load(Ordering::Relaxed)
            {
                let mut tool_out = auto_cmd_feedback;
                tool_out.push_str(&vault_mem_out);
                if let Some(root) = req.workspace_root.as_deref() {
                    if !read_reqs.is_empty() {
                        send(AiEvent::Status(format!(
                            "Reading {} file(s) from workspace...",
                            read_reqs.len()
                        )));
                    }
                    for rel in read_reqs.iter().take(10) {
                        let target = safe_join(root, rel);
                        match target.and_then(|p| std::fs::read_to_string(&p).ok()) {
                            Some(content) => {
                                let total_lines = content.lines().count();
                                let syms = vault::extract_symbols(&content, 8);
                                let clipped: String = content.chars().take(5_500).collect();
                                let truncated = if content.chars().count() > 5_500 {
                                    "\n... [truncated]"
                                } else {
                                    ""
                                };
                                tool_out.push_str(&format!(
                                    "--- FILE: {rel} ({total_lines} lines) ---\n{clipped}{truncated}\n--- END FILE ---\n"
                                ));
                                let mut det = Vec::new();
                                if !syms.is_empty() {
                                    det.push(format!("Symbols: {}", syms.join(", ")));
                                }
                                for (idx, l) in content.lines().filter(|l| !l.trim().is_empty()).take(4).enumerate() {
                                    let sample: String = l.trim().chars().take(96).collect();
                                    det.push(format!("L{}: {sample}", idx + 1));
                                }
                                let step = AgentStep {
                                    kind: "read".to_owned(),
                                    label: format!("Read {rel}"),
                                    detail: format!("{total_lines} lines"),
                                    details: det,
                                    done: true,
                                };
                                steps_log.push(step.clone());
                                send(AiEvent::Step(step));
                            }
                            None => {
                                tool_out.push_str(&format!(
                                    "--- FILE: {rel} (not found or unreadable) ---\n"
                                ));
                                let step = AgentStep {
                                    kind: "read".to_owned(),
                                    label: format!("Read {rel}"),
                                    detail: "not found".to_owned(),
                                    details: vec!["File does not exist at this relative path.".to_owned()],
                                    done: true,
                                };
                                steps_log.push(step.clone());
                                send(AiEvent::Step(step));
                            }
                        }
                    }
                    if !search_reqs.is_empty() {
                        send(AiEvent::Status("Searching across workspace files...".to_owned()));
                    }
                    for query in search_reqs.iter().take(4) {
                        let hits = crate::find::search_workspace(root, query, false, false, 30);
                        tool_out.push_str(&format!(
                            "--- SEARCH: {query} ({} hits) ---\n",
                            hits.len()
                        ));
                        let mut det = Vec::new();
                        for h in &hits {
                            let row = format!("{}:{}: {}", h.rel_path, h.line, h.preview);
                            if det.len() < 6 {
                                det.push(row.chars().take(110).collect());
                            }
                            tool_out.push_str(&row);
                            tool_out.push('\n');
                        }
                        let step = AgentStep {
                            kind: "search".to_owned(),
                            label: format!("Search \"{query}\""),
                            detail: format!("{} matches", hits.len()),
                            details: det,
                            done: true,
                        };
                        steps_log.push(step.clone());
                        send(AiEvent::Step(step));
                    }
                } else if !read_reqs.is_empty() || !search_reqs.is_empty() {
                    tool_out.push_str("No workspace folder is currently opened.\n");
                }

                let summary = format!(
                    "Step {} completed: {} read(s), {} search(es), {} vault/cache/memory op(s), {} cmd(s).",
                    round + 1,
                    read_reqs.len(),
                    search_reqs.len(),
                    usize::from(has_read_cache) + usize::from(has_read_memory) + usize::from(has_list_snaps) + read_snap_ids.len() + save_memories.len(),
                    cmds.len()
                );
                messages.push(("assistant".to_owned(), summary));
                let suffix = if round + 2 >= max_rounds {
                    "You now have enough context. Provide your complete, well-structured final answer WITHOUT calling inspection tools again."
                } else {
                    "Continue concisely: diagnose any errors, apply surgical fixes with `<patch_file>`, or present your final answer."
                };
                messages.push((
                    "user".to_owned(),
                    format!("Tool results:\n{tool_out}\n{suffix}"),
                ));
                continue;
            }

            if !edits.is_empty() {
                send(AiEvent::Status("Validating edits & computing diffs...".to_owned()));
            }
            let mut proposals = build_proposals(req.workspace_root.as_deref(), &edits, &req.guard);
            for p in &proposals {
                let step = AgentStep {
                    kind: "edit".to_owned(),
                    label: format!("Prepared diff: {}", p.rel_path),
                    detail: format!("+{} -{}", p.added, p.removed),
                    details: if p.safety.reasons.is_empty() {
                        vec!["Guard check passed: SAFE".to_owned()]
                    } else {
                        p.safety.reasons.clone()
                    },
                    done: true,
                };
                steps_log.push(step);
            }
            for rel in deletes {
                let abs_path = match req.workspace_root.as_deref().and_then(|r| safe_join(r, &rel)) {
                    Some(p) => p,
                    None => PathBuf::from(&rel),
                };
                let orig = std::fs::read_to_string(&abs_path).ok();
                let removed_lines = orig.as_deref().map(|s| s.lines().count()).unwrap_or(0);
                proposals.push(FileProposal {
                    kind: ProposalKind::DeleteFile,
                    rel_path: rel,
                    abs_path,
                    original_content: orig,
                    new_content: String::new(),
                    command_output: None,
                    diff: Vec::new(),
                    added: 0,
                    removed: removed_lines,
                    is_new_file: false,
                    status: ProposalStatus::Pending,
                    safety: SafetyReport {
                        level: vault::SafetyLevel::Warning,
                        reasons: vec!["Deletes file from disk (auto-backed up to Vault).".to_owned()],
                    },
                });
            }
            if !executed_cmds.is_empty() {
                proposals.extend(executed_cmds);
            } else {
                for cmd_str in cmds {
                    proposals.push(FileProposal {
                        kind: ProposalKind::RunCommand,
                        rel_path: cmd_str.clone(),
                        abs_path: req.workspace_root.clone().unwrap_or_default(),
                        original_content: None,
                        new_content: cmd_str,
                        command_output: None,
                        diff: Vec::new(),
                        added: 0,
                        removed: 0,
                        is_new_file: false,
                        status: ProposalStatus::Pending,
                        safety: SafetyReport::safe(),
                    });
                }
            }
            let display_text = strip_tool_tags_for_display(&raw);
            send(AiEvent::Done {
                text: display_text,
                steps: steps_log,
                proposals,
            });
            return;
        }
    });
    rx
}

fn build_system_prompt(req: &AiRequest) -> String {
    let mut s = String::from(
        "You are an expert AI coding assistant integrated inside vcode (a native Rust IDE).\n\
         Be concise, accurate, and strictly grounded in actual workspace files, Cache, Memory, and Vault snapshots.\n\
         STRICT ANTI-HALLUCINATION & BASE-CODE PROTECTION RULES:\n\
         1. NEVER invent file paths, functions, or APIs that do not exist in the workspace.\n\
         2. For modifying existing files, PREFER `<patch_file>` with exact `SEARCH`/`REPLACE` blocks so untouched base code is 100% preserved!\n\
         3. Only use `<file_edit>` for creating new files or rewriting tiny files — and NEVER write placeholder comments like `// ... existing code ...`.\n\
         4. You have full read access to Project Memory, Symbol Cache, and Central Vault Snapshots to review previous versions if an edit broke something.\n\
         Available tools:\n\
         - `<read_file path=\"relative/path\" />` (read any project file)\n\
         - `<search_files query=\"search term\" />` (search across project)\n\
         - `<read_cache query=\"optional_symbol_or_file\" />` (inspect cached files & extracted symbols)\n\
         - `<read_memory />` & `<save_memory title=\"Topic\" note=\"Verified fact\" />` (read/save persistent project memory)\n\
         - `<list_snapshots />` & `<read_snapshot id=\"1\" />` (list or read previous Vault backups to recover/compare code)\n\
         - `<patch_file path=\"relative/path\">\n<<<<<<< SEARCH\nexact existing lines\n=======\nupdated replacement lines\n>>>>>>> REPLACE\n</patch_file>` (RECOMMENDED surgical edit on existing base code)\n\
         - `<file_edit path=\"relative/path\">\n...COMPLETE file content...\n</file_edit>` (create new file or full rewrite)\n\
         - `<delete_file path=\"relative/path\" />` (delete a project file)\n\
         - `<run_command cmd=\"cargo check\" />` (run a build/test command in the workspace)\n\n",
    );

    if !req.memory_context.is_empty() {
        s.push_str(&req.memory_context);
        s.push('\n');
    }

    if let Some(root) = &req.workspace_root {
        s.push_str(&format!("Workspace root: {}\n", root.display()));
        if !req.workspace_files.is_empty() {
            s.push_str("Workspace files:\n");
            for f in req.workspace_files.iter().take(120) {
                s.push_str("- ");
                s.push_str(f);
                s.push('\n');
            }
        }
    }

    if !req.cache_symbols.is_empty() {
        s.push_str(&req.cache_symbols);
        s.push('\n');
    }

    if let Some((path, syntax, content)) = &req.active_file {
        let clipped: String = content.chars().take(14_000).collect();
        s.push_str(&format!(
            "\nCurrently open file: {path} ({syntax})\n```\n{clipped}\n```\n"
        ));
    }
    s
}

fn call_provider_streaming(
    profile: &AiProfile,
    system_prompt: &str,
    history: &[(String, String)],
    temperature: f32,
    workspace_root: Option<&Path>,
    cancel: &AtomicBool,
    on_delta: &dyn Fn(&str),
) -> Result<String, String> {
    let url_trimmed = profile.base_url.trim();
    if profile.kind == AiProviderKind::SocketIo
        || url_trimmed.starts_with("socketio://")
        || url_trimmed.starts_with("socketios://")
        || url_trimmed.contains("/socket.io/")
    {
        return call_socketio_streaming(profile, system_prompt, history, cancel, on_delta);
    }
    if profile.kind == AiProviderKind::WebSocket
        || url_trimmed.starts_with("ws://")
        || url_trimmed.starts_with("wss://")
    {
        return call_websocket_streaming(profile, system_prompt, history, cancel, on_delta);
    }
    match profile.kind {
        AiProviderKind::OpenCodeCli => {
            let reply = call_opencode_cli(system_prompt, history, workspace_root)?;
            on_delta(&reply);
            Ok(reply)
        }
        AiProviderKind::AnthropicCompatible => {
            call_anthropic_streaming(profile, system_prompt, history, cancel, on_delta)
        }
        AiProviderKind::DeepSeek
        | AiProviderKind::OpenRouter
        | AiProviderKind::OpenAiCompatible
        | AiProviderKind::SocketIo
        | AiProviderKind::WebSocket => {
            call_openai_streaming(profile, system_prompt, history, temperature, cancel, on_delta)
        }
    }
}

/// Native Socket.IO v4 / Engine.IO v4 streaming client over WebSocket.
/// Supports `socketio://host:port`, `socketios://host:port`, or any `/socket.io/` URL.
fn call_socketio_streaming(
    profile: &AiProfile,
    system_prompt: &str,
    history: &[(String, String)],
    cancel: &AtomicBool,
    on_delta: &dyn Fn(&str),
) -> Result<String, String> {
    use tungstenite::client::IntoClientRequest;
    use tungstenite::Message;

    let raw_url = profile.base_url.trim();
    let ws_base = if let Some(rest) = raw_url.strip_prefix("socketios://") {
        format!("wss://{rest}")
    } else if let Some(rest) = raw_url.strip_prefix("socketio://") {
        format!("ws://{rest}")
    } else {
        raw_url.to_owned()
    };
    let ws_url = if ws_base.contains("EIO=") {
        ws_base
    } else if ws_base.contains("/socket.io/") {
        format!("{ws_base}?EIO=4&transport=websocket")
    } else {
        format!("{}/socket.io/?EIO=4&transport=websocket", ws_base.trim_end_matches('/'))
    };

    let mut req = ws_url
        .into_client_request()
        .map_err(|e| format!("Invalid Socket.IO URL: {e}"))?;
    if !profile.api_key.trim().is_empty() {
        if let Ok(val) = format!("Bearer {}", profile.api_key.trim()).parse() {
            req.headers_mut().insert("Authorization", val);
        }
    }

    let (mut socket, _) =
        tungstenite::connect(req).map_err(|e| format!("Socket.IO connect error: {e}"))?;

    // Send Socket.IO namespace CONNECT (`40`) and emit `chat` event (`42[...]`)
    let mut msgs = Vec::with_capacity(history.len() + 1);
    msgs.push(json!({ "role": "system", "content": system_prompt }));
    for (role, content) in history {
        msgs.push(json!({ "role": role, "content": content }));
    }
    let emit_frame = format!(
        "42{}",
        json!(["chat", {
            "model": profile.model.trim(),
            "messages": msgs,
            "stream": true
        }])
    );

    let mut emitted = false;
    let mut full = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            break;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                if text == "2" {
                    // Engine.IO ping -> respond with pong `3`
                    let _ = socket.send(Message::Text("3".to_owned()));
                } else if text.starts_with('0') {
                    // Engine.IO OPEN -> send Socket.IO CONNECT `40`
                    let _ = socket.send(Message::Text("40".to_owned()));
                } else if text.starts_with("40") && !emitted {
                    emitted = true;
                    socket
                        .send(Message::Text(emit_frame.clone()))
                        .map_err(|e| format!("Socket.IO emit error: {e}"))?;
                } else if let Some(json_part) = text.strip_prefix("42") {
                    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(json_part) {
                        let ev = arr.first().and_then(|v| v.as_str()).unwrap_or("");
                        if ev == "done" || ev == "end" || ev == "complete" {
                            break;
                        }
                        if let Some(payload) = arr.get(1) {
                            let chunk = payload
                                .as_str()
                                .or_else(|| payload["delta"].as_str())
                                .or_else(|| payload["content"].as_str())
                                .or_else(|| payload["text"].as_str());
                            if let Some(c) = chunk {
                                if !c.is_empty() {
                                    full.push_str(c);
                                    on_delta(c);
                                }
                            }
                        }
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::ConnectionClosed) => break,
            Err(e) => {
                if full.is_empty() {
                    return Err(format!("Socket.IO read error: {e}"));
                }
                break;
            }
        }
    }
    Ok(full)
}

/// Real-time WebSocket streaming transport (`ws://` or `wss://`) for low-latency
/// interactive AI servers and custom WebSocket agents.
fn call_websocket_streaming(
    profile: &AiProfile,
    system_prompt: &str,
    history: &[(String, String)],
    cancel: &AtomicBool,
    on_delta: &dyn Fn(&str),
) -> Result<String, String> {
    use tungstenite::client::IntoClientRequest;
    use tungstenite::Message;

    let mut req = profile
        .base_url
        .trim()
        .into_client_request()
        .map_err(|e| format!("Invalid WebSocket URL: {e}"))?;
    if !profile.api_key.trim().is_empty() {
        if let Ok(val) = format!("Bearer {}", profile.api_key.trim()).parse() {
            req.headers_mut().insert("Authorization", val);
        }
    }

    let (mut socket, _) =
        tungstenite::connect(req).map_err(|e| format!("WebSocket connect error: {e}"))?;

    let mut msgs = Vec::with_capacity(history.len() + 1);
    msgs.push(json!({ "role": "system", "content": system_prompt }));
    for (role, content) in history {
        msgs.push(json!({ "role": role, "content": content }));
    }
    let payload = json!({
        "type": "chat.request",
        "model": profile.model.trim(),
        "messages": msgs,
        "stream": true
    });
    socket
        .send(Message::Text(payload.to_string()))
        .map_err(|e| format!("WebSocket send error: {e}"))?;

    let mut full = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            break;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if val["done"].as_bool() == Some(true)
                        || val["type"].as_str() == Some("response.done")
                    {
                        break;
                    }
                    let chunk = val["delta"]
                        .as_str()
                        .or_else(|| val["choices"][0]["delta"]["content"].as_str())
                        .or_else(|| val["content"].as_str())
                        .or_else(|| val["text"].as_str());
                    if let Some(c) = chunk {
                        if !c.is_empty() {
                            full.push_str(c);
                            on_delta(c);
                        }
                    }
                } else if !text.is_empty() {
                    full.push_str(&text);
                    on_delta(&text);
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::ConnectionClosed) => break,
            Err(e) => {
                if full.is_empty() {
                    return Err(format!("WebSocket read error: {e}"));
                }
                break;
            }
        }
    }
    Ok(full)
}

fn call_openai_streaming(
    profile: &AiProfile,
    system_prompt: &str,
    history: &[(String, String)],
    temperature: f32,
    cancel: &AtomicBool,
    on_delta: &dyn Fn(&str),
) -> Result<String, String> {
    let base = profile.base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Base URL is empty. Configure it in AI Settings.".to_owned());
    }
    let url = if base.ends_with("/chat/completions") {
        base.to_owned()
    } else {
        format!("{base}/chat/completions")
    };

    let mut msgs = Vec::with_capacity(history.len() + 1);
    msgs.push(json!({ "role": "system", "content": system_prompt }));
    for (role, content) in history {
        msgs.push(json!({ "role": role, "content": content }));
    }

    let body = json!({
        "model": profile.model.trim(),
        "messages": msgs,
        "temperature": temperature,
        "stream": true
    });

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    let mut req = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Accept", "text/event-stream");
    if !profile.api_key.trim().is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", profile.api_key.trim()));
    }
    if profile.kind == AiProviderKind::OpenRouter {
        req = req
            .set("HTTP-Referer", "https://github.com/vcode-editor")
            .set("X-Title", "vcode");
    }

    let resp = req.send_json(body).map_err(format_ureq_err)?;
    let content_type = resp.content_type().to_ascii_lowercase();
    if !content_type.contains("event-stream") {
        let val: Value = resp
            .into_json()
            .map_err(|e| format!("Invalid JSON response: {e}"))?;
        let text = val["choices"][0]["message"]["content"]
            .as_str()
            .map(|s| s.to_owned())
            .ok_or_else(|| format!("Unexpected API response: {val}"))?;
        on_delta(&text);
        return Ok(text);
    }

    let reader = BufReader::new(resp.into_reader());
    let mut full = String::new();
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let payload = data.trim();
        if payload == "[DONE]" {
            break;
        }
        if let Ok(val) = serde_json::from_str::<Value>(payload) {
            if let Some(chunk) = val["choices"][0]["delta"]["content"].as_str() {
                if !chunk.is_empty() {
                    full.push_str(chunk);
                    on_delta(chunk);
                }
            }
        }
    }
    Ok(full)
}

fn call_anthropic_streaming(
    profile: &AiProfile,
    system_prompt: &str,
    history: &[(String, String)],
    cancel: &AtomicBool,
    on_delta: &dyn Fn(&str),
) -> Result<String, String> {
    let base = profile.base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Anthropic Base URL is empty.".to_owned());
    }
    let url = if base.ends_with("/messages") {
        base.to_owned()
    } else {
        format!("{base}/messages")
    };

    let msgs: Vec<Value> = history
        .iter()
        .map(|(role, content)| {
            let r = if role == "assistant" { "assistant" } else { "user" };
            json!({ "role": r, "content": content })
        })
        .collect();

    let body = json!({
        "model": profile.model.trim(),
        "max_tokens": 4096,
        "system": system_prompt,
        "messages": msgs,
        "stream": true
    });

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    let resp = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Accept", "text/event-stream")
        .set("x-api-key", profile.api_key.trim())
        .set("anthropic-version", "2023-06-01")
        .send_json(body)
        .map_err(format_ureq_err)?;

    let content_type = resp.content_type().to_ascii_lowercase();
    if !content_type.contains("event-stream") {
        let val: Value = resp
            .into_json()
            .map_err(|e| format!("Invalid Anthropic JSON response: {e}"))?;
        let mut out = String::new();
        if let Some(arr) = val["content"].as_array() {
            for block in arr {
                if let Some(t) = block["text"].as_str() {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(t);
                }
            }
        }
        if out.is_empty() {
            return Err(format!("Unexpected Anthropic response: {val}"));
        }
        on_delta(&out);
        return Ok(out);
    }

    let reader = BufReader::new(resp.into_reader());
    let mut full = String::new();
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        if let Ok(val) = serde_json::from_str::<Value>(data.trim()) {
            if val["type"].as_str() == Some("content_block_delta") {
                if let Some(chunk) = val["delta"]["text"].as_str() {
                    if !chunk.is_empty() {
                        full.push_str(chunk);
                        on_delta(chunk);
                    }
                }
            }
        }
    }
    Ok(full)
}

fn call_opencode_cli(
    system_prompt: &str,
    history: &[(String, String)],
    workspace_root: Option<&Path>,
) -> Result<String, String> {
    let last_user = history
        .iter()
        .rev()
        .find(|(r, _)| r == "user")
        .map(|(_, c)| c.as_str())
        .unwrap_or("");
    let prompt = format!("{system_prompt}\nUser request:\n{last_user}");

    let mut cmd = Command::new("opencode");
    cmd.arg("run").arg(prompt);
    if let Some(root) = workspace_root {
        cmd.current_dir(root);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Could not launch `opencode` CLI (ensure it is on PATH): {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("opencode exited with {}: {stderr}", output.status))
    }
}

fn format_ureq_err(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let short: String = body.chars().take(300).collect();
            format!("HTTP {code}: {short}")
        }
        ureq::Error::Transport(t) => format!("Network error: {t}"),
    }
}

/// Import provider definitions from OpenCode's `~/.config/opencode/opencode.json`.
pub fn import_opencode_profiles() -> Vec<AiProfile> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let path = home.join(".config").join("opencode").join("opencode.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_opencode_providers(&raw)
}

pub fn parse_opencode_providers(raw: &str) -> Vec<AiProfile> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(providers) = val.get("provider").and_then(|v| v.as_object()) else {
        return out;
    };
    for (id, cfg) in providers {
        let opts = cfg.get("options");
        let base_url = opts
            .and_then(|o| o.get("baseURL").or_else(|| o.get("baseUrl")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let api_key = opts
            .and_then(|o| o.get("apiKey"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let npm = cfg.get("npm").and_then(|v| v.as_str()).unwrap_or("");
        let kind = if npm.contains("anthropic") || id.to_lowercase().contains("anthropic") {
            AiProviderKind::AnthropicCompatible
        } else if id.to_lowercase().contains("deepseek") {
            AiProviderKind::DeepSeek
        } else if id.to_lowercase().contains("openrouter") {
            AiProviderKind::OpenRouter
        } else {
            AiProviderKind::OpenAiCompatible
        };
        let model = cfg
            .get("models")
            .and_then(|m| m.as_object())
            .and_then(|m| m.keys().next())
            .cloned()
            .unwrap_or_else(|| "default".to_owned());

        out.push(AiProfile {
            name: format!("OpenCode: {id}"),
            kind,
            base_url,
            model,
            api_key,
        });
    }
    out
}

fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let cleaned = rel.trim().trim_start_matches(['/', '\\']);
    let candidate = Path::new(cleaned);
    if candidate.is_absolute()
        || candidate
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    Some(root.join(candidate))
}

fn extract_tag_attr(text: &str, tag: &str, attr: &str) -> Vec<String> {
    let pattern = format!(r#"(?i)<{tag}\s+[^>]*{attr}="([^"]+)"[^>]*/?>"#);
    let Ok(re) = regex::Regex::new(&pattern) else {
        return Vec::new();
    };
    re.captures_iter(text)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_owned()))
        .collect()
}

fn contains_self_closing_or_open_tag(text: &str, tag: &str) -> bool {
    let pattern = format!(r#"(?i)<\s*{tag}\b[^>]*/?>"#);
    regex::Regex::new(&pattern)
        .map(|re| re.is_match(text))
        .unwrap_or(false)
}

fn extract_two_attrs(text: &str, tag: &str, a1: &str, a2: &str) -> Vec<(String, String)> {
    let pattern = format!(r#"(?i)<{tag}\s+[^>]*{a1}="([^"]+)"[^>]*{a2}="([^"]+)"[^>]*/?>"#);
    let Ok(re) = regex::Regex::new(&pattern) else {
        return Vec::new();
    };
    re.captures_iter(text)
        .filter_map(|c| Some((c.get(1)?.as_str().to_owned(), c.get(2)?.as_str().to_owned())))
        .collect()
}

pub fn extract_file_patches(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(re) =
        regex::Regex::new(r#"(?is)<patch_file\s+(?:path|file)="([^"]+)"\s*>(.*?)</patch_file>"#)
    {
        for c in re.captures_iter(text) {
            if let (Some(p), Some(b)) = (c.get(1), c.get(2)) {
                out.push((
                    p.as_str().trim().to_owned(),
                    b.as_str().replace("\r\n", "\n"),
                ));
            }
        }
    }
    out
}

/// Apply one or more `<<<<<<< SEARCH ... ======= ... >>>>>>> REPLACE` blocks to `base`.
pub fn apply_search_replace_blocks(base: &str, patch_body: &str) -> Result<(String, usize), String> {
    let Ok(re) = regex::Regex::new(
        r"(?s)<<<<<<<[ \t]*SEARCH[ \t]*\n(.*?)\n=======[ \t]*\n(.*?)\n>>>>>>>[ \t]*REPLACE",
    ) else {
        return Err("Internal regex error".to_owned());
    };
    let mut current = base.to_owned();
    let mut applied = 0usize;
    for (idx, cap) in re.captures_iter(patch_body).enumerate() {
        let search = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let replace = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        if let Some(pos) = current.find(search) {
            current.replace_range(pos..pos + search.len(), replace);
            applied += 1;
        } else {
            // Fallback: try trimmed line-by-line match ignoring leading/trailing whitespace differences
            if let Some(updated) = replace_lines_fuzzy(&current, search, replace) {
                current = updated;
                applied += 1;
            } else {
                let first_line = search.lines().next().unwrap_or("").trim();
                return Err(format!(
                    "Hunk #{} SEARCH block did not match base file (starting near `{}`).",
                    idx + 1,
                    first_line.chars().take(60).collect::<String>()
                ));
            }
        }
    }
    if applied == 0 {
        return Err("No valid `<<<<<<< SEARCH ... ======= ... >>>>>>> REPLACE` blocks found.".to_owned());
    }
    Ok((current, applied))
}

fn replace_lines_fuzzy(base: &str, search: &str, replace: &str) -> Option<String> {
    let base_lines: Vec<&str> = base.lines().collect();
    let search_lines: Vec<&str> = search.lines().collect();
    if search_lines.is_empty() || search_lines.len() > base_lines.len() {
        return None;
    }
    for start in 0..=(base_lines.len() - search_lines.len()) {
        let matches = (0..search_lines.len())
            .all(|k| base_lines[start + k].trim() == search_lines[k].trim());
        if matches {
            let mut out: Vec<String> = Vec::with_capacity(base_lines.len() + 8);
            for l in &base_lines[..start] {
                out.push((*l).to_owned());
            }
            for l in replace.lines() {
                out.push(l.to_owned());
            }
            for l in &base_lines[start + search_lines.len()..] {
                out.push((*l).to_owned());
            }
            let mut joined = out.join("\n");
            if base.ends_with('\n') && !joined.ends_with('\n') {
                joined.push('\n');
            }
            return Some(joined);
        }
    }
    None
}

/// Extract focused diff hunks (`+`/`-` lines plus `context` surrounding lines) so inline
/// diff previews always display the exact modified regions rather than the top of the file.
/// `None` represents an omitted gap (`⋯`) between separate hunks.
pub fn focused_diff_hunks(
    diff: &[DiffLine],
    context: usize,
    max_rows: usize,
) -> Vec<Option<&DiffLine>> {
    if diff.is_empty() {
        return Vec::new();
    }
    let mut include = vec![false; diff.len()];
    for (i, d) in diff.iter().enumerate() {
        if d.kind != DiffKind::Context {
            let lo = i.saturating_sub(context);
            let hi = (i + context + 1).min(diff.len());
            for flag in &mut include[lo..hi] {
                *flag = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut prev_included = true;
    for (i, d) in diff.iter().enumerate() {
        if include[i] {
            if !prev_included && !out.is_empty() {
                out.push(None);
            }
            out.push(Some(d));
            prev_included = true;
            if out.len() >= max_rows {
                break;
            }
        } else {
            prev_included = false;
        }
    }
    out
}

/// Strip accidental outer markdown fences (` ```php ... ``` `) that some LLMs wrap
/// around `<file_edit>` or `<parameter=content>` bodies so raw backticks never corrupt files!
fn strip_wrapping_code_fence(body: &str) -> String {
    let trimmed = body.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        if let Some(nl_pos) = after_open.find('\n') {
            let lang_tag = after_open[..nl_pos].trim();
            if lang_tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '+') {
                let inner = &after_open[nl_pos + 1..];
                if let Some(stripped_end) = inner.trim_end().strip_suffix("```") {
                    let mut clean = stripped_end.trim_end_matches('\r').to_owned();
                    if !clean.ends_with('\n') {
                        clean.push('\n');
                    }
                    return clean;
                }
            }
        }
    }
    body.to_owned()
}

pub fn extract_file_edits(text: &str) -> Vec<(String, String)> {
    let mut edits = Vec::new();
    // 1. Standard `<file_edit path="...">...</file_edit>` (also accepts `file="..."`)
    if let Ok(re) =
        regex::Regex::new(r#"(?is)<file_edit\s+(?:path|file)="([^"]+)"\s*>(.*?)</file_edit>"#)
    {
        for c in re.captures_iter(text) {
            if let (Some(p), Some(b)) = (c.get(1), c.get(2)) {
                let mut body = b.as_str().to_owned();
                if body.starts_with("\r\n") {
                    body.drain(..2);
                } else if body.starts_with('\n') {
                    body.remove(0);
                }
                let clean_body = strip_wrapping_code_fence(&body.replace("\r\n", "\n"));
                edits.push((p.as_str().trim().to_owned(), clean_body));
            }
        }
    }
    // 2. XML parameter-style tool calls used by some OpenRouter/Qwen/Claude models:
    //    <parameter=path>foo</parameter> ... <parameter=content>...</parameter>
    if edits.is_empty() {
        if let Ok(re) = regex::Regex::new(
            r#"(?is)<parameter(?:=|\s+name=")(?:path|file)"?>\s*([^\n<]+?)\s*</parameter>[\s\S]*?<parameter(?:=|\s+name=")(?:content|code|new_content)"?>\r?\n?(.*?)</parameter>"#,
        ) {
            for c in re.captures_iter(text) {
                if let (Some(p), Some(b)) = (c.get(1), c.get(2)) {
                    let clean_body =
                        strip_wrapping_code_fence(&b.as_str().replace("\r\n", "\n"));
                    edits.push((p.as_str().trim().to_owned(), clean_body));
                }
            }
        }
    }
    edits
}

/// Strip raw XML tool tags — complete, partial/unclosed, AND stray `<parameter>` /
/// `<function>` / `<invoke>` / `<tool_call>` wrappers — while strictly preserving
/// valid markdown code fences (` ```php ... ``` `) so code blocks never break!
pub fn strip_tool_tags_for_display(text: &str) -> String {
    let mut s = text.to_owned();
    // 0. Remove code fences that ONLY wrapped XML tool tags (e.g. ```xml <read_file .../> ```)
    if let Ok(re) = regex::Regex::new(
        r#"(?is)```(?:xml|html|tool_code)?\s*<(?:read_file|search_files|delete_file|run_command|read_cache|read_memory|save_memory|list_snapshots|read_snapshot|file_edit|patch_file|function|invoke|tool_call)\b[\s\S]*?```"#,
    ) {
        s = re.replace_all(&s, "").into_owned();
    }
    // 1. Complete <file_edit> / <patch_file> blocks
    if let Ok(re) = regex::Regex::new(
        r#"(?is)`?<(?:file_edit|patch_file)\b[^>]*>.*?</(?:file_edit|patch_file)>`?"#,
    ) {
        s = re.replace_all(&s, "").into_owned();
    }
    // 2. Unclosed / mid-stream <file_edit or <patch_file to end of buffer
    if let Ok(re) = regex::Regex::new(r#"(?is)`?<(?:file_edit|patch_file)\b[\s\S]*$"#) {
        s = re.replace_all(&s, "").into_owned();
    }
    // 3. Complete parameter/function/invoke/tool_call blocks
    if let Ok(re) = regex::Regex::new(
        r#"(?is)<(?:function|invoke|tool_call|parameter)\b[^>]*>.*?</(?:function|invoke|tool_call|parameter)>"#,
    ) {
        s = re.replace_all(&s, "").into_owned();
    }
    // 4. Stray opening or closing XML tool tags (`</parameter>`, `<read_cache />`, `<read_snapshot ...>`, etc.)
    if let Ok(re) = regex::Regex::new(
        r#"(?i)`?</?\s*(?:read_file|search_files|delete_file|run_command|read_cache|read_memory|save_memory|list_snapshots|read_snapshot|patch_file|parameter|function|invoke|tool_call|antml:[a-z_]+)\b[^>]*/?\s*>`?"#,
    ) {
        s = re.replace_all(&s, "").into_owned();
    }
    // 5. Mid-stream unclosed tool tag at the tail
    if let Ok(re) = regex::Regex::new(
        r#"(?i)`?<\s*(?:read_file|search_files|delete_file|run_command|read_cache|read_memory|save_memory|list_snapshots|read_snapshot|file_edit|patch_file|parameter|function|invoke|tool_call)\b[^\n]*$"#,
    ) {
        s = re.replace_all(&s, "").into_owned();
    }
    // Collapse excess blank lines WITHOUT deleting closing ``` fences!
    let mut cleaned = String::with_capacity(s.len());
    let mut blanks = 0usize;
    for line in s.lines() {
        let t = line.trim();
        if t == "`" {
            continue;
        }
        if t.is_empty() {
            blanks += 1;
            if blanks <= 1 {
                cleaned.push('\n');
            }
        } else {
            blanks = 0;
            cleaned.push_str(line);
            cleaned.push('\n');
        }
    }
    cleaned.trim().to_owned()
}

fn build_proposals(
    root: Option<&Path>,
    edits: &[(String, String)],
    guard: &GuardConfig,
) -> Vec<FileProposal> {
    let mut out = Vec::new();
    for (rel, new_content) in edits {
        let abs_path = match root.and_then(|r| safe_join(r, rel)) {
            Some(p) => p,
            None => PathBuf::from(rel),
        };
        let (orig_opt, old_content, is_new_file) = match std::fs::read_to_string(&abs_path) {
            Ok(s) => {
                let norm = s.replace("\r\n", "\n");
                (Some(s), norm, false)
            }
            Err(_) => (None, String::new(), true),
        };
        let safety = vault::validate_file_edit(
            root,
            rel,
            orig_opt.as_deref(),
            new_content,
            guard,
        );
        let (diff, added, removed) = compute_diff(&old_content, new_content);
        out.push(FileProposal {
            kind: ProposalKind::EditFile,
            rel_path: rel.clone(),
            abs_path,
            original_content: orig_opt,
            new_content: new_content.clone(),
            command_output: None,
            diff,
            added,
            removed,
            is_new_file,
            status: ProposalStatus::Pending,
            safety,
        });
    }
    out
}

/// Execute an approved workspace command in a hidden PowerShell window and return `(success, output)`.
pub fn run_workspace_command(root: Option<&Path>, command: &str) -> (bool, String) {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-Command", command]);
    if let Some(dir) = root {
        if dir.is_dir() {
            cmd.current_dir(dir);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    match cmd.output() {
        Ok(out) => {
            let ok = out.status.success();
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let combined = if stderr.trim().is_empty() {
                stdout.trim().to_owned()
            } else if stdout.trim().is_empty() {
                stderr.trim().to_owned()
            } else {
                format!("{}\n{}", stdout.trim(), stderr.trim())
            };
            let clipped: String = combined.chars().take(1200).collect();
            let text = if clipped.is_empty() {
                format!("Exited with {}", out.status)
            } else {
                clipped
            };
            (ok, text)
        }
        Err(e) => (false, format!("Failed to run command: {e}")),
    }
}

/// Industry-standard Myers line diff via `similar` with exact old/new line numbers
/// and compact context hunks (3 lines around each change).
pub fn compute_diff(old: &str, new: &str) -> (Vec<DiffLine>, usize, usize) {
    use similar::{ChangeTag, TextDiff};

    let old_norm = if old.is_empty() || old.ends_with('\n') {
        old.to_owned()
    } else {
        format!("{old}\n")
    };
    let new_norm = if new.is_empty() || new.ends_with('\n') {
        new.to_owned()
    } else {
        format!("{new}\n")
    };

    let text_diff = TextDiff::from_lines(&old_norm, &new_norm);
    let mut all = Vec::new();
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut old_ln = 1usize;
    let mut new_ln = 1usize;

    for change in text_diff.iter_all_changes() {
        let line_text = change
            .value()
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .to_owned();
        match change.tag() {
            ChangeTag::Equal => {
                all.push(DiffLine {
                    kind: DiffKind::Context,
                    old_line: Some(old_ln),
                    new_line: Some(new_ln),
                    text: line_text,
                });
                old_ln += 1;
                new_ln += 1;
            }
            ChangeTag::Delete => {
                all.push(DiffLine {
                    kind: DiffKind::Removed,
                    old_line: Some(old_ln),
                    new_line: None,
                    text: line_text,
                });
                removed += 1;
                old_ln += 1;
            }
            ChangeTag::Insert => {
                all.push(DiffLine {
                    kind: DiffKind::Added,
                    old_line: None,
                    new_line: Some(new_ln),
                    text: line_text,
                });
                added += 1;
                new_ln += 1;
            }
        }
    }

    // Keep only lines within 3 lines of an Added/Removed change for clean IDE diff view
    let n = all.len();
    let mut keep = vec![false; n];
    for i in 0..n {
        if all[i].kind != DiffKind::Context {
            let start = i.saturating_sub(3);
            let end = (i + 4).min(n);
            for k in &mut keep[start..end] {
                *k = true;
            }
        }
    }
    let mut compact = Vec::new();
    let mut last_kept = false;
    for (i, item) in all.into_iter().enumerate() {
        if keep[i] {
            compact.push(item);
            last_kept = true;
        } else if last_kept {
            compact.push(DiffLine {
                kind: DiffKind::Context,
                old_line: None,
                new_line: None,
                text: "···".to_owned(),
            });
            last_kept = false;
        }
    }

    (compact, added, removed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageSegment {
    Heading(String),
    Paragraph(String),
    CodeBlock { lang: String, code: String },
}

/// Parse an AI reply into structured headings, text paragraphs, and fenced code blocks
/// for crisp rich rendering inside the AI panel.
pub fn parse_message_segments(text: &str) -> Vec<MessageSegment> {
    let mut out = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();
    let mut text_buf = String::new();

    let flush_text = |buf: &mut String, out: &mut Vec<MessageSegment>| {
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            out.push(MessageSegment::Paragraph(trimmed.to_owned()));
        }
        buf.clear();
    };

    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_code {
                out.push(MessageSegment::CodeBlock {
                    lang: code_lang.trim().to_owned(),
                    code: code_buf.trim_end_matches('\n').to_owned(),
                });
                code_lang.clear();
                code_buf.clear();
                in_code = false;
            } else {
                flush_text(&mut text_buf, &mut out);
                code_lang = rest.trim().to_owned();
                in_code = true;
            }
        } else if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
        } else if trimmed.starts_with("### ") || trimmed.starts_with("## ") || trimmed.starts_with("# ") {
            flush_text(&mut text_buf, &mut out);
            let title = trimmed.trim_start_matches('#').trim();
            if !title.is_empty() {
                out.push(MessageSegment::Heading(title.to_owned()));
            }
        } else {
            text_buf.push_str(line);
            text_buf.push('\n');
        }
    }

    if in_code && !code_buf.is_empty() {
        out.push(MessageSegment::CodeBlock {
            lang: code_lang.trim().to_owned(),
            code: code_buf.trim_end_matches('\n').to_owned(),
        });
    } else {
        flush_text(&mut text_buf, &mut out);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_markdown_code_blocks_and_headings() {
        let md = "## Fix\nApply this:\n```php\n<?php echo 1;\n```\nتم الإصلاح بنجاح.";
        let cleaned = strip_tool_tags_for_display(md);
        let segs = parse_message_segments(&cleaned);
        assert_eq!(segs.len(), 4);
        assert_eq!(segs[0], MessageSegment::Heading("Fix".to_owned()));
        assert_eq!(
            segs[2],
            MessageSegment::CodeBlock {
                lang: "php".to_owned(),
                code: "<?php echo 1;".to_owned()
            }
        );
        assert_eq!(segs[3], MessageSegment::Paragraph("تم الإصلاح بنجاح.".to_owned()));
    }

    #[test]
    fn extracts_file_edit_blocks() {
        let reply = "Here is the fix:\n<file_edit path=\"src/lib.rs\">\nfn a() {}\n</file_edit>";
        let edits = extract_file_edits(reply);
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].0, "src/lib.rs");
        assert_eq!(edits[0].1, "fn a() {}\n");

        let param_reply = "Fix:\n</parameter>\n<parameter=path>api/router.php</parameter><parameter=content><?php echo 1;</parameter>";
        let p_edits = extract_file_edits(param_reply);
        assert_eq!(p_edits.len(), 1);
        assert_eq!(p_edits[0].0, "api/router.php");
        let clean = strip_tool_tags_for_display(param_reply);
        assert!(!clean.contains("</parameter>"));
    }

    #[test]
    fn computes_line_diff() {
        let (diff, added, removed) = compute_diff("a\nb\nc", "a\nx\nc\nd");
        assert_eq!(added, 2);
        assert_eq!(removed, 1);
        assert!(diff.iter().any(|l| l.kind == DiffKind::Added && l.text == "x"));
        assert!(diff.iter().any(|l| l.kind == DiffKind::Removed && l.text == "b"));
    }

    #[test]
    fn parses_opencode_providers() {
        let json = r#"{
            "provider": {
                "deepseek": {
                    "options": { "baseURL": "https://api.deepseek.com/v1", "apiKey": "sk-test" },
                    "models": { "deepseek-chat": {} }
                }
            }
        }"#;
        let list = parse_opencode_providers(json);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, AiProviderKind::DeepSeek);
        assert_eq!(list[0].model, "deepseek-chat");
    }

    #[test]
    fn applies_surgical_search_replace_patch() {
        let base = "fn alpha() {\n    let a = 1;\n}\n\nfn beta() {\n    let b = 2;\n}\n";
        let patch = "<<<<<<< SEARCH\nfn beta() {\n    let b = 2;\n}\n=======\nfn beta() {\n    let b = 42;\n}\n>>>>>>> REPLACE";
        let (out, count) = apply_search_replace_blocks(base, patch).unwrap();
        assert_eq!(count, 1);
        assert!(out.contains("let a = 1;"));
        assert!(out.contains("let b = 42;"));
    }
}
