//! Professional Integrated Terminal engine for vcode.
//!
//! Features:
//! - Authentic ANSI SGR escape-code parser (16-color, bright, 256-color, TrueColor, bold/underline)
//! - Clean stripping of non-SGR CSI/OSC sequences (zero raw `[0m` / `[31m` artifacts)
//! - Real-time streaming stdout & stderr with `FORCE_COLOR=1` & `CARGO_TERM_COLOR=always`
//! - Persistent working directory (`cd`, `pwd`, `cls`/`clear`) & Tab file/folder autocomplete
//! - Command history (`Up`/`Down`), process termination (`Ctrl+C`), and 1-click active-file runner

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
};

use eframe::egui::Color32;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    PowerShell,
    Cmd,
}

impl ShellKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::PowerShell => "pwsh",
            Self::Cmd => "cmd",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PowerShell => "PowerShell",
            Self::Cmd => "Command Prompt",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnsiSpan {
    pub text: String,
    pub fg: Option<Color32>,
    pub bold: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Prompt,
    Stdout,
    Stderr,
    SystemOk,
    SystemErr,
}

#[derive(Debug, Clone)]
pub struct TerminalLine {
    pub kind: LineKind,
    pub raw_text: String,
    pub spans: Vec<AnsiSpan>,
}

impl TerminalLine {
    pub fn from_ansi(kind: LineKind, raw: String) -> Self {
        let spans = parse_ansi_spans(&raw);
        let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
        Self {
            kind,
            raw_text: plain,
            spans,
        }
    }

    pub fn prompt(prefix: &str, cmd: &str) -> Self {
        Self {
            kind: LineKind::Prompt,
            raw_text: format!("{prefix}{cmd}"),
            spans: vec![
                AnsiSpan {
                    text: prefix.to_owned(),
                    fg: Some(Color32::from_rgb(0x38, 0xBD, 0xF8)),
                    bold: true,
                    underline: false,
                },
                AnsiSpan {
                    text: cmd.to_owned(),
                    fg: Some(Color32::from_rgb(0xF3, 0xF6, 0xFC)),
                    bold: false,
                    underline: false,
                },
            ],
        }
    }
}

pub enum TermEvent {
    Line(LineKind, String),
    Done(i32),
}

pub struct TerminalTab {
    pub title: String,
    pub shell: ShellKind,
    pub cwd: PathBuf,
    pub lines: Vec<TerminalLine>,
    pub input: String,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    pub running: bool,
    pub focus_input: bool,
    rx: Option<Receiver<TermEvent>>,
    cancel: Arc<AtomicBool>,
    child_pid: Arc<std::sync::Mutex<Option<u32>>>,
}

impl TerminalTab {
    pub fn new(id: usize, shell: ShellKind, cwd: PathBuf) -> Self {
        let mut lines = Vec::new();
        lines.push(TerminalLine::from_ansi(
            LineKind::SystemOk,
            format!(
                "{}  •  {}",
                shell.display_name(),
                cwd.display()
            ),
        ));
        Self {
            title: if id == 1 {
                shell.label().to_owned()
            } else {
                format!("{} {}", shell.label(), id)
            },
            shell,
            cwd,
            lines,
            input: String::new(),
            history: Vec::new(),
            history_idx: None,
            running: false,
            focus_input: true,
            rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            child_pid: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    pub fn prompt_prefix(&self) -> String {
        let dir = self.cwd.display().to_string();
        let short = if dir.len() > 42 {
            let tail = self
                .cwd
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&dir);
            format!("...\\{tail}")
        } else {
            dir
        };
        match self.shell {
            ShellKind::PowerShell => format!("PS {short}> "),
            ShellKind::Cmd => format!("{short}> "),
        }
    }

    pub fn push_line(&mut self, kind: LineKind, text: impl Into<String>) {
        self.lines.push(TerminalLine::from_ansi(kind, text.into()));
        if self.lines.len() > 3000 {
            let drain = self.lines.len() - 2400;
            self.lines.drain(0..drain);
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn recent_output_summary(&self, max_lines: usize) -> String {
        let start = self.lines.len().saturating_sub(max_lines);
        self.lines[start..]
            .iter()
            .map(|l| l.raw_text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn history_up(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_idx {
            None => self.history.len().saturating_sub(1),
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_idx = Some(next);
        self.input = self.history[next].clone();
    }

    pub fn history_down(&mut self) {
        let Some(cur) = self.history_idx else {
            return;
        };
        if cur + 1 < self.history.len() {
            let next = cur + 1;
            self.history_idx = Some(next);
            self.input = self.history[next].clone();
        } else {
            self.history_idx = None;
            self.input.clear();
        }
    }

    /// Tab auto-completion for file & folder names in `self.cwd`.
    pub fn autocomplete(&mut self) {
        let raw = self.input.clone();
        let (prefix_all, token) = match raw.rfind(|c: char| c.is_whitespace()) {
            Some(pos) => (&raw[..=pos], &raw[pos + 1..]),
            None => ("", raw.as_str()),
        };
        if token.is_empty() {
            return;
        }
        let clean_tok = token.trim_matches('"');
        let (dir_part, name_prefix) = match clean_tok.rfind(['\\', '/']) {
            Some(pos) => (&clean_tok[..=pos], &clean_tok[pos + 1..]),
            None => ("", clean_tok),
        };
        let search_dir = if dir_part.is_empty() {
            self.cwd.clone()
        } else {
            let p = PathBuf::from(dir_part);
            if p.is_absolute() {
                p
            } else {
                self.cwd.join(p)
            }
        };
        let Ok(entries) = std::fs::read_dir(&search_dir) else {
            return;
        };
        let needle = name_prefix.to_ascii_lowercase();
        let mut matches: Vec<(String, bool)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                if name.to_ascii_lowercase().starts_with(&needle) {
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    Some((name, is_dir))
                } else {
                    None
                }
            })
            .collect();
        matches.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        if let Some((best, is_dir)) = matches.first() {
            let mut completed = format!("{dir_part}{best}");
            if *is_dir {
                completed.push('\\');
            }
            if completed.contains(' ') {
                completed = format!("\"{completed}\"");
            }
            self.input = format!("{prefix_all}{completed}");
        }
    }

    pub fn kill_running(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child_pid.lock() {
            if let Some(pid) = guard.take() {
                #[cfg(windows)]
                {
                    let mut cmd = Command::new("taskkill");
                    cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
                        .creation_flags(CREATE_NO_WINDOW);
                    let _ = cmd.status();
                }
                #[cfg(not(windows))]
                {
                    let _ = Command::new("kill")
                        .args(["-9", &pid.to_string()])
                        .status();
                }
            }
        }
        self.running = false;
        self.rx = None;
        self.push_line(LineKind::SystemErr, "^C");
    }

    pub fn run_command(&mut self, raw_cmd: &str, ctx: &eframe::egui::Context) {
        let trimmed = raw_cmd.trim();
        if trimmed.is_empty() {
            let prefix = self.prompt_prefix();
            self.lines.push(TerminalLine::prompt(&prefix, ""));
            return;
        }
        if self.running {
            self.kill_running();
        }

        if self.history.last().map(|s| s.as_str()) != Some(trimmed) {
            self.history.push(trimmed.to_owned());
            if self.history.len() > 250 {
                self.history.remove(0);
            }
        }
        self.history_idx = None;

        let prefix = self.prompt_prefix();
        self.lines.push(TerminalLine::prompt(&prefix, trimmed));

        // Built-in instant shell commands
        let lower = trimmed.to_ascii_lowercase();
        if lower == "cls" || lower == "clear" {
            self.clear();
            return;
        }
        if lower == "pwd" {
            let p = self.cwd.display().to_string();
            self.push_line(LineKind::Stdout, p);
            return;
        }
        if let Some(rest) = trimmed
            .strip_prefix("cd ")
            .or_else(|| trimmed.strip_prefix("CD "))
        {
            let target = rest.trim().trim_matches('"').trim_matches('\'');
            let candidate = if target == ".." {
                self.cwd
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| self.cwd.clone())
            } else if target == "~" {
                dirs::home_dir().unwrap_or_else(|| self.cwd.clone())
            } else {
                let p = PathBuf::from(target);
                if p.is_absolute() {
                    p
                } else {
                    self.cwd.join(p)
                }
            };
            if candidate.is_dir() {
                self.cwd = std::fs::canonicalize(&candidate).unwrap_or(candidate);
                let s = self.cwd.display().to_string();
                if let Some(clean) = s.strip_prefix(r"\\?\") {
                    self.cwd = PathBuf::from(clean);
                }
            } else {
                self.push_line(
                    LineKind::Stderr,
                    format!("cd: cannot find path '{}'", candidate.display()),
                );
            }
            return;
        }

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.running = true;
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let pid_slot = self.child_pid.clone();
        let cwd = self.cwd.clone();
        let shell = self.shell;
        let cmd_owned = trimmed.to_owned();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let mut cmd = match shell {
                ShellKind::PowerShell => {
                    let wrapped = format!(
                        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; {cmd_owned}"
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
                }
                ShellKind::Cmd => {
                    let mut c = Command::new("cmd");
                    c.args(["/C", &cmd_owned]);
                    c
                }
            };
            cmd.current_dir(&cwd)
                .env("TERM", "xterm-256color")
                .env("FORCE_COLOR", "1")
                .env("CLICOLOR_FORCE", "1")
                .env("CARGO_TERM_COLOR", "always")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            match cmd.spawn() {
                Ok(mut child) => {
                    if let Ok(mut guard) = pid_slot.lock() {
                        *guard = Some(child.id());
                    }

                    let stdout = child.stdout.take();
                    let stderr = child.stderr.take();

                    let tx_out = tx.clone();
                    let ctx_out = ctx.clone();
                    let cancel_out = cancel.clone();
                    let t_out = std::thread::spawn(move || {
                        if let Some(out) = stdout {
                            let reader = BufReader::new(out);
                            for line in reader.lines().map_while(Result::ok) {
                                if cancel_out.load(Ordering::Relaxed) {
                                    break;
                                }
                                let _ = tx_out.send(TermEvent::Line(LineKind::Stdout, line));
                                ctx_out.request_repaint();
                            }
                        }
                    });

                    let tx_err = tx.clone();
                    let ctx_err = ctx.clone();
                    let cancel_err = cancel.clone();
                    let t_err = std::thread::spawn(move || {
                        if let Some(err) = stderr {
                            let reader = BufReader::new(err);
                            for line in reader.lines().map_while(Result::ok) {
                                if cancel_err.load(Ordering::Relaxed) {
                                    break;
                                }
                                let _ = tx_err.send(TermEvent::Line(LineKind::Stderr, line));
                                ctx_err.request_repaint();
                            }
                        }
                    });

                    let status = child.wait();
                    let _ = t_out.join();
                    let _ = t_err.join();
                    if let Ok(mut guard) = pid_slot.lock() {
                        *guard = None;
                    }
                    let code = status.map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
                    let _ = tx.send(TermEvent::Done(code));
                    ctx.request_repaint();
                }
                Err(err) => {
                    let _ = tx.send(TermEvent::Line(
                        LineKind::Stderr,
                        format!("Failed to launch shell: {err}"),
                    ));
                    let _ = tx.send(TermEvent::Done(-1));
                    ctx.request_repaint();
                }
            }
        });
    }

    pub fn poll(&mut self) {
        let mut finished = false;
        let mut exit_code = 0;
        let mut incoming = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    TermEvent::Line(k, s) => incoming.push((k, s)),
                    TermEvent::Done(code) => {
                        finished = true;
                        exit_code = code;
                    }
                }
            }
        }
        for (k, s) in incoming {
            self.push_line(k, s);
        }
        if finished {
            self.running = false;
            self.rx = None;
            if exit_code != 0 {
                self.push_line(LineKind::SystemErr, format!("[exit code {exit_code}]"));
            }
        }
    }
}

/// Parse ANSI SGR escape sequences (`\x1b[...m`) into styled spans and cleanly strip
/// non-SGR CSI/OSC sequences so terminal output looks crisp and colorful like Windows Terminal.
pub fn parse_ansi_spans(input: &str) -> Vec<AnsiSpan> {
    let mut spans: Vec<AnsiSpan> = Vec::new();
    let mut fg: Option<Color32> = None;
    let mut bold = false;
    let mut underline = false;
    let mut buf = String::new();

    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1B && i + 1 < bytes.len() {
            if bytes[i + 1] == b'[' {
                // CSI sequence: `\x1b[ ... final_byte`
                if !buf.is_empty() {
                    spans.push(AnsiSpan {
                        text: std::mem::take(&mut buf),
                        fg,
                        bold,
                        underline,
                    });
                }
                i += 2;
                let param_start = i;
                while i < bytes.len() && !(0x40..=0x7E).contains(&bytes[i]) {
                    i += 1;
                }
                if i < bytes.len() {
                    let final_byte = bytes[i];
                    let params = &input[param_start..i];
                    i += 1;
                    if final_byte == b'm' {
                        apply_sgr(params, &mut fg, &mut bold, &mut underline);
                    }
                }
                continue;
            } else if bytes[i + 1] == b']' {
                // OSC sequence: `\x1b] ... (\x07 or \x1b\\)`
                i += 2;
                while i < bytes.len() {
                    if bytes[i] == 0x07 {
                        i += 1;
                        break;
                    }
                    if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
        }
        // Decode next UTF-8 char
        if let Some(ch) = input[i..].chars().next() {
            if ch != '\r' {
                buf.push(ch);
            }
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    if !buf.is_empty() || spans.is_empty() {
        spans.push(AnsiSpan {
            text: buf,
            fg,
            bold,
            underline,
        });
    }
    spans
}

fn apply_sgr(params: &str, fg: &mut Option<Color32>, bold: &mut bool, underline: &mut bool) {
    if params.is_empty() {
        *fg = None;
        *bold = false;
        *underline = false;
        return;
    }
    let nums: Vec<u16> = params
        .split(';')
        .map(|s| s.parse::<u16>().unwrap_or(0))
        .collect();
    let mut idx = 0;
    while idx < nums.len() {
        match nums[idx] {
            0 => {
                *fg = None;
                *bold = false;
                *underline = false;
            }
            1 => *bold = true,
            4 => *underline = true,
            22 => *bold = false,
            24 => *underline = false,
            39 => *fg = None,
            30 => *fg = Some(Color32::from_rgb(0x47, 0x55, 0x69)),
            31 => *fg = Some(Color32::from_rgb(0xF8, 0x71, 0x71)),
            32 => *fg = Some(Color32::from_rgb(0x34, 0xD3, 0x99)),
            33 => *fg = Some(Color32::from_rgb(0xFB, 0xBF, 0x24)),
            34 => *fg = Some(Color32::from_rgb(0x60, 0xA5, 0xFA)),
            35 => *fg = Some(Color32::from_rgb(0xC0, 0x84, 0xFC)),
            36 => *fg = Some(Color32::from_rgb(0x38, 0xBD, 0xF8)),
            37 => *fg = Some(Color32::from_rgb(0xE2, 0xE8, 0xF0)),
            90 => *fg = Some(Color32::from_rgb(0x64, 0x74, 0x8B)),
            91 => *fg = Some(Color32::from_rgb(0xFC, 0xA5, 0xA5)),
            92 => *fg = Some(Color32::from_rgb(0x6E, 0xE7, 0xB7)),
            93 => *fg = Some(Color32::from_rgb(0xFD, 0xE6, 0x8A)),
            94 => *fg = Some(Color32::from_rgb(0x93, 0xC5, 0xFD)),
            95 => *fg = Some(Color32::from_rgb(0xD8, 0xB4, 0xFE)),
            96 => *fg = Some(Color32::from_rgb(0x7D, 0xD3, 0xFC)),
            97 => *fg = Some(Color32::from_rgb(0xF8, 0xFA, 0xFC)),
            38 if idx + 2 < nums.len() && nums[idx + 1] == 5 => {
                *fg = Some(ansi_256_color(nums[idx + 2] as u8));
                idx += 2;
            }
            38 if idx + 4 < nums.len() && nums[idx + 1] == 2 => {
                *fg = Some(Color32::from_rgb(
                    nums[idx + 2] as u8,
                    nums[idx + 3] as u8,
                    nums[idx + 4] as u8,
                ));
                idx += 4;
            }
            _ => {}
        }
        idx += 1;
    }
}

fn ansi_256_color(code: u8) -> Color32 {
    match code {
        0 => Color32::from_rgb(0x47, 0x55, 0x69),
        1 => Color32::from_rgb(0xF8, 0x71, 0x71),
        2 => Color32::from_rgb(0x34, 0xD3, 0x99),
        3 => Color32::from_rgb(0xFB, 0xBF, 0x24),
        4 => Color32::from_rgb(0x60, 0xA5, 0xFA),
        5 => Color32::from_rgb(0xC0, 0x84, 0xFC),
        6 => Color32::from_rgb(0x38, 0xBD, 0xF8),
        7 => Color32::from_rgb(0xE2, 0xE8, 0xF0),
        8..=15 => Color32::from_rgb(0xF1, 0xF5, 0xF9),
        16..=231 => {
            let n = code - 16;
            let r = (n / 36) * 51;
            let g = ((n % 36) / 6) * 51;
            let b = (n % 6) * 51;
            Color32::from_rgb(r, g, b)
        }
        232..=255 => {
            let v = 8 + (code - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

/// Build a smart 1-click run command for the currently active source file.
pub fn run_command_for_file(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let quoted = format!("\"{}\"", path.display());
    match ext.as_str() {
        "py" => Some(format!("python {quoted}")),
        "js" | "mjs" | "cjs" => Some(format!("node {quoted}")),
        "ts" => Some(format!("npx ts-node {quoted}")),
        "php" => Some(format!("php {quoted}")),
        "rs" => Some("cargo run".to_owned()),
        "go" => Some(format!("go run {quoted}")),
        "ps1" => Some(format!("powershell -ExecutionPolicy Bypass -File {quoted}")),
        "bat" | "cmd" => Some(quoted),
        "sh" => Some(format!("bash {quoted}")),
        "rb" => Some(format!("ruby {quoted}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_run_commands_for_common_languages() {
        assert_eq!(
            run_command_for_file(Path::new("app.py")).as_deref(),
            Some("python \"app.py\"")
        );
        assert_eq!(
            run_command_for_file(Path::new("main.rs")).as_deref(),
            Some("cargo run")
        );
        assert_eq!(
            run_command_for_file(Path::new("index.js")).as_deref(),
            Some("node \"index.js\"")
        );
    }

    #[test]
    fn parses_ansi_sgr_colors_cleanly() {
        let spans = parse_ansi_spans("\x1b[1;32mCompiling\x1b[0m vcode");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].text, "Compiling");
        assert!(spans[0].bold);
        assert!(spans[0].fg.is_some());
        assert_eq!(spans[1].text, " vcode");
        assert!(spans[1].fg.is_none());
    }
}
