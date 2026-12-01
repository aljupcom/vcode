//! The vcode application: UI layout, menus, shortcuts and action handling.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
    widgets::text_edit::TextEditState,
    Align, Align2, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily,
    FontId, Frame, Id, Key, KeyboardShortcut, Layout, Margin, Modifiers, RichText,
    ScrollArea, Shape, Stroke, TextEdit, Ui, Vec2, ViewportCommand,
};

use crate::ai::{
    self, AgentStep, AiEvent, AiPermissionMode, AiProfile, AiProviderKind, AiRequest, ChatMessage,
    ChatSession, DiffKind, MessageSegment, ProposalKind, ProposalStatus,
};
use crate::arabic;
use crate::config::Settings;
use crate::editor::{self, Tab};
use crate::explorer::{self, Explorer};
use crate::find::{self, FindState, WorkspaceMatch};
use crate::highlight::{FindMarks, Highlighter};
use crate::icons::{self, ActivityIcon, SmallIcon};
use crate::theme::{Theme, THEMES};
use crate::vault::{self, ProjectMemory, SafetyLevel, VaultSnapshot, WorkspaceCache};

const STATUS_SECONDS: f32 = 6.0;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Explorer,
    Search,
    Outline,
    Vault,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VaultSubTab {
    Snapshots,
    Memory,
    Cache,
}

#[derive(Clone, PartialEq, Eq)]
enum ExplorerInlineMode {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Editor,
    Ai,
    Guard,
    Memory,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CloseMode {
    One,
    All,
    Quit,
}

#[derive(Clone, Copy)]
struct Confirm {
    index: usize,
    mode: CloseMode,
}

#[derive(Clone)]
struct AiContextChip {
    file_name: String,
    rel_path: String,
    full_path: Option<PathBuf>,
    start_line: usize,
    end_line: usize,
    code: String,
}

impl AiContextChip {
    fn line_badge(&self) -> String {
        if self.start_line == self.end_line {
            format!("L{}", self.start_line)
        } else {
            format!("L{}-L{}", self.start_line, self.end_line)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextTransform {
    Uppercase,
    Lowercase,
    TitleCase,
    SortLines,
    DeduplicateLines,
    FormatJson,
}

#[derive(Clone)]
enum Action {
    NewFile,
    OpenFile,
    OpenFolder,
    OpenPath(PathBuf),
    OpenPathAtLine(PathBuf, usize),
    OpenRecent(PathBuf),
    Save,
    SaveAs,
    SaveAll,
    CloseTab(usize),
    CloseOtherTabs(usize),
    CloseTabsToRight(usize),
    CloseSavedTabs,
    CopyTabPath(usize, bool),
    RevealInExplorer(PathBuf),
    CloseCurrent,
    CloseAll,
    Reload,
    Quit,
    Find,
    Replace,
    FindNext,
    FindPrev,
    CloseFind,
    ReplaceCurrent,
    ReplaceAll,
    GoToLine,
    OpenPalette(bool),
    OpenSearchPanel,
    OpenSettings,
    ToggleAiPanel,
    AddSelectionToAi,
    OpenInlineAi,
    ExplainSelectionWithAi,
    FixSelectionWithAi,
    RunSelectionInTerminal,
    TransformSelection(TextTransform),
    ToggleTerminal,
    NewTerminal(crate::terminal::ShellKind),
    RunActiveFileInTerminal,
    ToggleWrap,
    ToggleExplorer,
    ToggleLineEnding,
    CycleTabWidth,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    SetTheme(&'static str),
    ToggleHidden,
    RefreshExplorer,
    CollapseExplorer,
    ToggleComment,
    DuplicateLine,
    DeleteLine,
    MoveLineUp,
    MoveLineDown,
    Copy,
    Cut,
    Paste,
    SelectAll,
    NextTab,
    PrevTab,
    About,
    Shortcuts,
    ClearRecent,
}

pub struct VcodeApp {
    settings: Settings,
    theme: &'static Theme,
    applied_theme: Option<&'static str>,
    highlighter: Highlighter,
    tabs: Vec<Tab>,
    active: usize,
    next_tab_id: u64,
    untitled_count: usize,
    explorer: Explorer,
    sidebar_tab: SidebarTab,
    ws_search_query: String,
    ws_search_case: bool,
    ws_search_results: Vec<WorkspaceMatch>,
    focus_ws_search: bool,
    find: FindState,
    actions: Vec<Action>,
    status: Option<(String, Instant)>,
    confirm: Option<Confirm>,
    show_about: bool,
    show_shortcuts: bool,
    show_settings: bool,
    show_palette: bool,
    palette_query: String,
    focus_palette: bool,
    palette_files: Vec<(String, PathBuf)>,
    show_go_to: bool,
    go_to_text: String,
    focus_go_to: bool,
    first_frame: bool,
    ai_sessions: Vec<ChatSession>,
    active_ai_session: usize,
    next_session_id: u64,
    show_ai_sessions: bool,
    ai_input: String,
    ai_attachments: Vec<AiContextChip>,
    focus_ai_input: bool,
    ai_streaming_buf: String,
    ai_live_steps: Vec<AgentStep>,
    ai_status: Option<String>,
    ai_rx: Option<Receiver<AiEvent>>,
    ai_cancel: Arc<AtomicBool>,
    ai_config_open: bool,
    openrouter_free_models: Vec<String>,
    or_models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    show_inline_ai: bool,
    inline_ai_query: String,
    inline_ai_context: String,
    focus_inline_ai: bool,
    explorer_filter_buf: String,
    explorer_inline_mode: Option<ExplorerInlineMode>,
    explorer_inline_input: String,
    explorer_inline_focus: bool,
    outline_filter: String,
    /// When set to `(msg_idx, prop_idx)`, renders a full-width IDE Diff Viewer in the editor panel.
    active_diff_view: Option<(usize, usize)>,
    settings_tab: SettingsTab,
    vault_sub_tab: VaultSubTab,
    vault_snapshots: Vec<VaultSnapshot>,
    project_memory: ProjectMemory,
    workspace_cache: WorkspaceCache,
    new_memory_rule: String,
    new_memory_title: String,
    new_memory_content: String,
    terminals: Vec<crate::terminal::TerminalTab>,
    active_terminal: usize,
    next_terminal_id: usize,
    terminal_maximized: bool,
}

impl VcodeApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        initial_files: Vec<PathBuf>,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        let theme = Theme::by_key(&settings.theme);
        theme.apply(&cc.egui_ctx);

        let mut app = Self {
            theme,
            applied_theme: None,
            highlighter: Highlighter::new(),
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            untitled_count: 0,
            explorer: Explorer::default(),
            sidebar_tab: SidebarTab::Explorer,
            ws_search_query: String::new(),
            ws_search_case: false,
            ws_search_results: Vec::new(),
            focus_ws_search: false,
            find: FindState::default(),
            actions: Vec::new(),
            status: None,
            confirm: None,
            show_about: false,
            show_shortcuts: false,
            show_settings: false,
            show_palette: false,
            palette_query: String::new(),
            focus_palette: false,
            palette_files: Vec::new(),
            show_go_to: false,
            go_to_text: String::new(),
            focus_go_to: false,
            first_frame: true,
            ai_sessions: vec![ChatSession::new(1)],
            active_ai_session: 0,
            next_session_id: 2,
            show_ai_sessions: false,
            ai_input: String::new(),
            ai_attachments: Vec::new(),
            focus_ai_input: false,
            ai_streaming_buf: String::new(),
            ai_live_steps: Vec::new(),
            ai_status: None,
            ai_rx: None,
            ai_cancel: Arc::new(AtomicBool::new(false)),
            ai_config_open: false,
            openrouter_free_models: ai::default_openrouter_free_models(),
            or_models_rx: None,
            show_inline_ai: false,
            inline_ai_query: String::new(),
            inline_ai_context: String::new(),
            focus_inline_ai: false,
            explorer_filter_buf: String::new(),
            explorer_inline_mode: None,
            explorer_inline_input: String::new(),
            explorer_inline_focus: false,
            outline_filter: String::new(),
            active_diff_view: None,
            settings_tab: SettingsTab::General,
            vault_sub_tab: VaultSubTab::Snapshots,
            vault_snapshots: Vec::new(),
            project_memory: ProjectMemory::default(),
            workspace_cache: WorkspaceCache::default(),
            new_memory_rule: String::new(),
            new_memory_title: String::new(),
            new_memory_content: String::new(),
            terminals: Vec::new(),
            active_terminal: 0,
            next_terminal_id: 1,
            terminal_maximized: false,
            settings,
        };

        if app.settings.reopen_last_session {
            let files = app.settings.session_files.clone();
            for file in files {
                let path = PathBuf::from(file);
                if path.is_file() {
                    app.open_path(path);
                }
            }
        }
        if let Some(folder) = app.settings.last_folder.clone() {
            let path = PathBuf::from(folder);
            if path.is_dir() {
                app.explorer.open(path, app.settings.show_hidden);
            }
        }
        app.reload_vault_state();
        for path in initial_files {
            if path.is_file() {
                app.open_path(path);
            } else if path.is_dir() {
                app.settings.last_folder = Some(path.to_string_lossy().to_string());
                app.explorer.open(path, app.settings.show_hidden);
            }
        }
        if !app.tabs.is_empty() {
            let max = app.tabs.len().saturating_sub(1);
            app.active = app.settings.session_active.min(max);
            if let Some(tab) = app.tabs.get_mut(app.active) {
                tab.pending_focus = true;
            }
        }
        app
    }

    // ------------------------------------------------------------------
    // Frame loop
    // ------------------------------------------------------------------

    fn apply_theme_if_needed(&mut self, ctx: &egui::Context) {
        if self.applied_theme != Some(self.theme.key) {
            self.theme.apply(ctx);
            self.applied_theme = Some(self.theme.key);
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.confirm.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            return;
        }
        if let Some(index) = self.tabs.iter().position(|tab| tab.is_dirty()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm = Some(Confirm {
                index,
                mode: CloseMode::Quit,
            });
        } else {
            self.persist();
        }
    }

    fn handle_dropped(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        for file in files {
            let Some(path) = file.path else { continue };
            if path.is_dir() {
                self.settings.last_folder = Some(path.to_string_lossy().to_string());
                self.settings.show_explorer = true;
                self.explorer.open(path, self.settings.show_hidden);
            } else {
                self.open_path(path);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.confirm.is_some()
            || self.show_about
            || self.show_shortcuts
            || self.show_go_to
            || self.show_palette
            || self.show_settings
            || self.show_inline_ai
        {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.show_about = false;
                self.show_shortcuts = false;
                self.show_go_to = false;
                self.show_palette = false;
                self.show_settings = false;
                self.show_inline_ai = false;
            }
            return;
        }

        let mut actions = Vec::new();
        let cmd = Modifiers::COMMAND;
        let shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let alt = Modifiers::ALT;

        ctx.input_mut(|i| {
            let mut hit = |modifiers: Modifiers, key: Key| {
                i.consume_shortcut(&KeyboardShortcut::new(modifiers, key))
            };

            if hit(shift, Key::P) {
                actions.push(Action::OpenPalette(true));
            }
            if hit(cmd, Key::P) {
                actions.push(Action::OpenPalette(false));
            }
            if hit(shift, Key::F) {
                actions.push(Action::OpenSearchPanel);
            }
            if hit(shift, Key::A) {
                actions.push(Action::ToggleAiPanel);
            }
            if hit(cmd, Key::I) {
                actions.push(Action::OpenInlineAi);
            }
            if hit(cmd, Key::Comma) {
                actions.push(Action::OpenSettings);
            }
            if hit(cmd, Key::N) {
                actions.push(Action::NewFile);
            }
            if hit(shift, Key::O) {
                actions.push(Action::OpenFolder);
            }
            if hit(cmd, Key::O) {
                actions.push(Action::OpenFile);
            }
            if hit(shift, Key::S) {
                actions.push(Action::SaveAs);
            }
            if hit(cmd | Modifiers::ALT, Key::S) {
                actions.push(Action::SaveAll);
            }
            if hit(cmd, Key::S) {
                actions.push(Action::Save);
            }
            if hit(cmd, Key::W) {
                actions.push(Action::CloseCurrent);
            }
            if hit(cmd, Key::F) {
                actions.push(Action::Find);
            }
            if hit(cmd, Key::H) {
                actions.push(Action::Replace);
            }
            if hit(cmd, Key::G) {
                actions.push(Action::GoToLine);
            }
            if hit(cmd, Key::Backtick) {
                actions.push(Action::ToggleTerminal);
            }
            if hit(cmd, Key::B) {
                actions.push(Action::ToggleExplorer);
            }
            if hit(alt, Key::Z) {
                actions.push(Action::ToggleWrap);
            }
            if hit(cmd, Key::Slash) {
                actions.push(Action::ToggleComment);
            }
            if hit(cmd, Key::D) {
                actions.push(Action::DuplicateLine);
            }
            if hit(shift, Key::K) {
                actions.push(Action::DeleteLine);
            }
            if hit(alt, Key::ArrowUp) {
                actions.push(Action::MoveLineUp);
            }
            if hit(alt, Key::ArrowDown) {
                actions.push(Action::MoveLineDown);
            }
            if hit(cmd, Key::Plus) || hit(cmd, Key::Equals) {
                actions.push(Action::ZoomIn);
            }
            if hit(cmd, Key::Minus) {
                actions.push(Action::ZoomOut);
            }
            if hit(cmd, Key::Num0) {
                actions.push(Action::ZoomReset);
            }
            if hit(shift, Key::Tab) {
                actions.push(Action::PrevTab);
            }
            if hit(cmd, Key::Tab) {
                actions.push(Action::NextTab);
            }
            if hit(Modifiers::SHIFT, Key::F3) {
                actions.push(Action::FindPrev);
            }
            if hit(Modifiers::NONE, Key::F3) {
                actions.push(Action::FindNext);
            }
            if hit(Modifiers::NONE, Key::Escape) && self.find.open {
                actions.push(Action::CloseFind);
            }
        });

        self.actions.extend(actions);
    }

    /// On the very first frame, make sure the window fits on the monitor and
    /// is not positioned partly off-screen. `monitor_size` is the full monitor
    /// (including the taskbar), so reserve space at the bottom for it.
    fn fit_window(&mut self, ctx: &egui::Context) {
        if !self.first_frame {
            return;
        }
        let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) else {
            return;
        };
        self.first_frame = false;

        let (inner_rect, outer_rect) = ctx.input(|i| {
            let viewport = i.viewport();
            (viewport.inner_rect, viewport.outer_rect)
        });

        // Estimated size of the native title bar and borders.
        let decoration = match (inner_rect, outer_rect) {
            (Some(inner), Some(outer)) => (outer.size() - inner.size()).max(egui::Vec2::ZERO),
            _ => egui::vec2(16.0, 40.0),
        };

        let side = 48.0;
        let top = 32.0;
        // Leave room for the Windows taskbar and its auto-hide hot zone.
        let bottom = 88.0;
        let available = egui::Rect::from_min_max(
            egui::pos2(side, top),
            egui::pos2(monitor.x - side, monitor.y - bottom),
        );
        let max_inner = (available.size() - decoration).max(egui::vec2(720.0, 480.0));

        let current = inner_rect
            .map(|rect| rect.size())
            .or_else(|| {
                self.settings
                    .window_size
                    .map(|[width, height]| egui::vec2(width, height))
            })
            .unwrap_or(max_inner);
        let target = egui::vec2(current.x.min(max_inner.x), current.y.min(max_inner.y));

        if (target - current).length() > 1.0 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(target));
        }

        let Some(outer) = outer_rect else {
            return;
        };
        let outer_size = target + decoration;
        let fits = outer_size.x <= available.width() && outer_size.y <= available.height();
        if !fits {
            return;
        }

        let centered = egui::pos2(
            available.center().x - outer_size.x * 0.5,
            available.center().y - outer_size.y * 0.5,
        );
        let inside = outer.min.x >= available.min.x - 1.0
            && outer.min.y >= available.min.y - 1.0
            && outer.max.x <= available.max.x + 1.0
            && outer.max.y <= available.max.y + 1.0;
        if !inside {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(
                centered.x.max(0.0),
                centered.y.max(0.0),
            )));
        }
    }

    fn update_window_size(&mut self, ctx: &egui::Context) {
        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
            let size = rect.size();
            if size.x > 200.0 && size.y > 200.0 {
                self.settings.window_size = Some([size.x, size.y]);
            }
        }
    }

    fn expire_status(&mut self, ctx: &egui::Context) {
        if let Some((_, at)) = &self.status {
            if at.elapsed().as_secs_f32() > STATUS_SECONDS {
                self.status = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }

    fn status_msg(&mut self, message: impl Into<String>) {
        self.status = Some((message.into(), Instant::now()));
    }

    fn persist(&mut self) {
        self.settings.session_files = self
            .tabs
            .iter()
            .filter_map(|tab| tab.path.as_ref())
            .map(|path| path.to_string_lossy().to_string())
            .collect();
        self.settings.session_active = self.active;
        self.settings.save();
    }

    // ------------------------------------------------------------------
    // Panels
    // ------------------------------------------------------------------

    fn menu_bar(&mut self, ctx: &egui::Context) {
        let theme = self.theme;
        egui::TopBottomPanel::top("vcode-menu")
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .inner_margin(Margin {
                        left: 8,
                        right: 8,
                        top: 3,
                        bottom: 3,
                    }),
            )
            .show(ctx, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    // Superintelligence Neural Brand Emblem
                    if icons::paint_brand_logo(ui, 18.0)
                        .on_hover_text(format!("vcode {APP_VERSION} — Superintelligence Code IDE"))
                        .clicked()
                    {
                        self.actions.push(Action::OpenPalette(true));
                    }
                    ui.add_space(4.0);
                    ui.menu_button("File", |ui| {
                        if menu_item(ui, "New File", "Ctrl+N") {
                            self.actions.push(Action::NewFile);
                            ui.close();
                        }
                        if menu_item(ui, "Open File...", "Ctrl+O") {
                            self.actions.push(Action::OpenFile);
                            ui.close();
                        }
                        if menu_item(ui, "Open Folder...", "Ctrl+Shift+O") {
                            self.actions.push(Action::OpenFolder);
                            ui.close();
                        }
                        ui.menu_button("Open Recent", |ui| {
                            if self.settings.recent.is_empty() {
                                ui.label(RichText::new("No recent files").color(theme.dim));
                            } else {
                                let recent = self.settings.recent.clone();
                                for path in recent {
                                    let name = Path::new(&path)
                                        .file_name()
                                        .and_then(|name| name.to_str())
                                        .unwrap_or(&path)
                                        .to_owned();
                                    if ui.button(name).on_hover_text(&path).clicked() {
                                        self.actions.push(Action::OpenRecent(PathBuf::from(path)));
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.button("Clear Recent").clicked() {
                                    self.actions.push(Action::ClearRecent);
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        if menu_item(ui, "Save", "Ctrl+S") {
                            self.actions.push(Action::Save);
                            ui.close();
                        }
                        if menu_item(ui, "Save As...", "Ctrl+Shift+S") {
                            self.actions.push(Action::SaveAs);
                            ui.close();
                        }
                        if menu_item(ui, "Save All", "Ctrl+Alt+S") {
                            self.actions.push(Action::SaveAll);
                            ui.close();
                        }
                        if menu_item(ui, "Reload from Disk", "") {
                            self.actions.push(Action::Reload);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "Close Tab", "Ctrl+W") {
                            self.actions.push(Action::CloseCurrent);
                            ui.close();
                        }
                        if menu_item(ui, "Close All Tabs", "") {
                            self.actions.push(Action::CloseAll);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "Exit", "Alt+F4") {
                            self.actions.push(Action::Quit);
                            ui.close();
                        }
                    });

                    ui.menu_button("Edit", |ui| {
                        if menu_item(ui, "Cut", "Ctrl+X") {
                            self.actions.push(Action::Cut);
                            ui.close();
                        }
                        if menu_item(ui, "Copy", "Ctrl+C") {
                            self.actions.push(Action::Copy);
                            ui.close();
                        }
                        if menu_item(ui, "Paste", "Ctrl+V") {
                            self.actions.push(Action::Paste);
                            ui.close();
                        }
                        if menu_item(ui, "Select All", "Ctrl+A") {
                            self.actions.push(Action::SelectAll);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "Duplicate Line", "Ctrl+D") {
                            self.actions.push(Action::DuplicateLine);
                            ui.close();
                        }
                        if menu_item(ui, "Delete Line", "Ctrl+Shift+K") {
                            self.actions.push(Action::DeleteLine);
                            ui.close();
                        }
                        if menu_item(ui, "Move Line Up", "Alt+Up") {
                            self.actions.push(Action::MoveLineUp);
                            ui.close();
                        }
                        if menu_item(ui, "Move Line Down", "Alt+Down") {
                            self.actions.push(Action::MoveLineDown);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "Toggle Comment", "Ctrl+/") {
                            self.actions.push(Action::ToggleComment);
                            ui.close();
                        }
                        if menu_item(ui, "Go to Line...", "Ctrl+G") {
                            self.actions.push(Action::GoToLine);
                            ui.close();
                        }
                    });

                    ui.menu_button("View", |ui| {
                        if menu_item(ui, "Command Palette...", "Ctrl+Shift+P") {
                            self.actions.push(Action::OpenPalette(true));
                            ui.close();
                        }
                        if menu_item(ui, "Quick Open File...", "Ctrl+P") {
                            self.actions.push(Action::OpenPalette(false));
                            ui.close();
                        }
                        if menu_item(ui, "Search in Files...", "Ctrl+Shift+F") {
                            self.actions.push(Action::OpenSearchPanel);
                            ui.close();
                        }
                        if menu_item(ui, "Settings...", "Ctrl+,") {
                            self.actions.push(Action::OpenSettings);
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut self.settings.show_explorer, "Explorer")
                            .changed()
                        {
                            self.settings.save();
                        }
                        if ui.checkbox(&mut self.settings.wrap, "Word Wrap").changed() {
                            self.settings.save();
                        }
                        if ui
                            .add(
                                Button::new("Show Hidden Files")
                                    .selected(self.settings.show_hidden),
                            )
                            .clicked()
                        {
                            self.actions.push(Action::ToggleHidden);
                            ui.close();
                        }
                        ui.menu_button("Language", |ui| {
                            let names = self.highlighter.syntax_names().to_vec();
                            let current = self
                                .tabs
                                .get(self.active)
                                .map(|tab| tab.syntax.clone());
                            ScrollArea::vertical()
                                .max_height(360.0)
                                .id_salt("vcode-languages")
                                .show(ui, |ui| {
                                    for name in &names {
                                        let selected =
                                            current.as_deref() == Some(name.as_str());
                                        if ui
                                            .add(Button::new(name).selected(selected))
                                            .clicked()
                                        {
                                            if let Some(tab) =
                                                self.tabs.get_mut(self.active)
                                            {
                                                tab.syntax = name.clone();
                                                tab.cache.invalidate();
                                            }
                                            ui.close();
                                        }
                                    }
                                });
                        });
                        ui.separator();
                        if menu_item(ui, "Zoom In", "Ctrl++") {
                            self.actions.push(Action::ZoomIn);
                            ui.close();
                        }
                        if menu_item(ui, "Zoom Out", "Ctrl+-") {
                            self.actions.push(Action::ZoomOut);
                            ui.close();
                        }
                        if menu_item(ui, "Reset Zoom", "Ctrl+0") {
                            self.actions.push(Action::ZoomReset);
                            ui.close();
                        }
                        ui.separator();
                        ui.menu_button("Theme", |ui| {
                            for candidate in THEMES {
                                let selected = candidate.key == theme.key;
                                if ui
                                    .add(Button::new(candidate.name).selected(selected))
                                    .clicked()
                                {
                                    self.actions.push(Action::SetTheme(candidate.key));
                                    ui.close();
                                }
                            }
                        });
                    });

                    ui.menu_button("Find", |ui| {
                        if menu_item(ui, "Find...", "Ctrl+F") {
                            self.actions.push(Action::Find);
                            ui.close();
                        }
                        if menu_item(ui, "Replace...", "Ctrl+H") {
                            self.actions.push(Action::Replace);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "Find Next", "F3") {
                            self.actions.push(Action::FindNext);
                            ui.close();
                        }
                        if menu_item(ui, "Find Previous", "Shift+F3") {
                            self.actions.push(Action::FindPrev);
                            ui.close();
                        }
                    });

                    ui.menu_button("Terminal", |ui| {
                        if menu_item(ui, "Toggle Terminal", "Ctrl+`") {
                            self.actions.push(Action::ToggleTerminal);
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "New PowerShell Terminal", "") {
                            self.actions
                                .push(Action::NewTerminal(crate::terminal::ShellKind::PowerShell));
                            ui.close();
                        }
                        if menu_item(ui, "New CMD Terminal", "") {
                            self.actions
                                .push(Action::NewTerminal(crate::terminal::ShellKind::Cmd));
                            ui.close();
                        }
                        ui.separator();
                        if menu_item(ui, "Run Active File", "") {
                            self.actions.push(Action::RunActiveFileInTerminal);
                            ui.close();
                        }
                    });

                    ui.menu_button("Help", |ui| {
                        if menu_item(ui, "Keyboard Shortcuts", "") {
                            self.actions.push(Action::Shortcuts);
                            ui.close();
                        }
                        if menu_item(ui, "About vcode", "") {
                            self.actions.push(Action::About);
                            ui.close();
                        }
                    });

                    ui.add_space(16.0);
                    let pill = Button::new(
                        RichText::new("  Search files or commands... (Ctrl+P)  ")
                            .small()
                            .color(theme.dim),
                    )
                    .fill(theme.input_bg)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add(pill).clicked() {
                        self.actions.push(Action::OpenPalette(false));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ai_badge = Button::new(
                            RichText::new(format!("vcode AI • v{APP_VERSION}"))
                                .small()
                                .strong()
                                .color(if self.settings.show_ai_panel {
                                    Color32::from_rgb(0x38, 0xBD, 0xF8)
                                } else {
                                    theme.dim
                                }),
                        )
                        .fill(if self.settings.show_ai_panel {
                            Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 28)
                        } else {
                            theme.input_bg
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if self.settings.show_ai_panel {
                                Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 120)
                            } else {
                                theme.border
                            },
                        ))
                        .corner_radius(CornerRadius::same(10));
                        if ui
                            .add(ai_badge)
                            .on_hover_text("Toggle AI Agent Panel (Ctrl+Shift+A)")
                            .clicked()
                        {
                            self.actions.push(Action::ToggleAiPanel);
                        }
                    });
                });
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left() - 8.0, rect.bottom() + 3.0),
                        egui::pos2(rect.right() + 8.0, rect.bottom() + 3.0),
                    ],
                    Stroke::new(1.0_f32, theme.border),
                );
            });
    }

    fn activity_bar(&mut self, ctx: &egui::Context) {
        let theme = self.theme;
        egui::SidePanel::left("vcode-activity")
            .resizable(false)
            .exact_width(46.0)
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .inner_margin(Margin {
                        left: 4,
                        right: 4,
                        top: 8,
                        bottom: 8,
                    }),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let explorer_active =
                        self.settings.show_explorer && self.sidebar_tab == SidebarTab::Explorer;
                    if activity_button(
                        ui,
                        ActivityIcon::Explorer,
                        "Explorer (Ctrl+B)",
                        explorer_active,
                        theme,
                    ) {
                        if explorer_active {
                            self.settings.show_explorer = false;
                            self.settings.save();
                        } else {
                            self.settings.show_explorer = true;
                            self.sidebar_tab = SidebarTab::Explorer;
                            self.settings.save();
                        }
                    }
                    ui.add_space(6.0);
                    let search_active =
                        self.settings.show_explorer && self.sidebar_tab == SidebarTab::Search;
                    if activity_button(
                        ui,
                        ActivityIcon::Search,
                        "Search in Files (Ctrl+Shift+F)",
                        search_active,
                        theme,
                    ) {
                        if search_active {
                            self.settings.show_explorer = false;
                            self.settings.save();
                        } else {
                            self.settings.show_explorer = true;
                            self.sidebar_tab = SidebarTab::Search;
                            self.focus_ws_search = true;
                            self.settings.save();
                        }
                    }
                    ui.add_space(6.0);
                    let outline_active =
                        self.settings.show_explorer && self.sidebar_tab == SidebarTab::Outline;
                    if activity_button(
                        ui,
                        ActivityIcon::Outline,
                        "Code Outline & Quick Navigation",
                        outline_active,
                        theme,
                    ) {
                        if outline_active {
                            self.settings.show_explorer = false;
                            self.settings.save();
                        } else {
                            self.settings.show_explorer = true;
                            self.sidebar_tab = SidebarTab::Outline;
                            self.settings.save();
                        }
                    }
                    ui.add_space(6.0);
                    let vault_active =
                        self.settings.show_explorer && self.sidebar_tab == SidebarTab::Vault;
                    if activity_button(
                        ui,
                        ActivityIcon::Vault,
                        "Safe Vault, Snapshots, Memory & Cache",
                        vault_active,
                        theme,
                    ) {
                        if vault_active {
                            self.settings.show_explorer = false;
                            self.settings.save();
                        } else {
                            self.settings.show_explorer = true;
                            self.sidebar_tab = SidebarTab::Vault;
                            self.reload_vault_state();
                            self.settings.save();
                        }
                    }
                    ui.add_space(6.0);
                    if activity_button(
                        ui,
                        ActivityIcon::Ai,
                        "AI Agent Panel (Ctrl+Shift+A)",
                        self.settings.show_ai_panel,
                        theme,
                    ) {
                        self.actions.push(Action::ToggleAiPanel);
                    }
                    ui.add_space(6.0);
                    if activity_button(
                        ui,
                        ActivityIcon::Command,
                        "Integrated Terminal (Ctrl+`)",
                        self.settings.show_terminal,
                        theme,
                    ) {
                        self.actions.push(Action::ToggleTerminal);
                    }
                });

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    if activity_button(
                        ui,
                        ActivityIcon::Settings,
                        "Settings (Ctrl+,)",
                        self.show_settings,
                        theme,
                    ) {
                        self.actions.push(Action::OpenSettings);
                    }
                });
            });
    }

    fn tab_bar(&mut self, ctx: &egui::Context) {
        if self.tabs.is_empty() {
            return;
        }
        let theme = self.theme;
        egui::TopBottomPanel::top("vcode-tabs")
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border)),
            )
            .show(ctx, |ui| {
                ScrollArea::horizontal()
                    .id_salt("vcode-tabs-scroll")
                    .scroll_bar_visibility(
                        egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let mut close: Option<usize> = None;
                            for index in 0..self.tabs.len() {
                                let selected = index == self.active;
                                let dirty = self.tabs[index].is_dirty();
                                let name = self.tabs[index].display_name().to_owned();
                                let label = if dirty {
                                    format!("{name} \u{2022}")
                                } else {
                                    name
                                };
                                let fill = if selected { theme.bg } else { theme.panel };
                                let text_color = if selected {
                                    theme.active_text
                                } else {
                                    theme.dim
                                };

                                let frame = Frame::NONE
                                    .fill(fill)
                                    .corner_radius(CornerRadius::ZERO)
                                    .inner_margin(Margin {
                                        left: 12,
                                        right: 6,
                                        top: 6,
                                        bottom: 6,
                                    })
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.horizontal(|ui| {
                                            let icon_path = self.tabs[index]
                                                .path
                                                .as_deref()
                                                .unwrap_or_else(|| Path::new(&self.tabs[index].title));
                                            icons::paint_tree_icon(ui, icon_path, false, false, theme.dim);
                                            let tab_response = ui.add(
                                                Button::new(RichText::new(&label).color(text_color))
                                                    .frame(false),
                                            );
                                            if tab_response.clicked() {
                                                self.active = index;
                                            }
                                            if tab_response.middle_clicked() {
                                                close = Some(index);
                                            }
                                            let tab_path = self.tabs[index].path.clone();
                                            let tab_count = self.tabs.len();
                                            tab_response.context_menu(|ui| {
                                                if ui.button("Close").clicked() {
                                                    self.actions.push(Action::CloseTab(index));
                                                    ui.close();
                                                }
                                                if tab_count > 1 && ui.button("Close Others").clicked() {
                                                    self.actions.push(Action::CloseOtherTabs(index));
                                                    ui.close();
                                                }
                                                if index + 1 < tab_count
                                                    && ui.button("Close to the Right").clicked()
                                                {
                                                    self.actions.push(Action::CloseTabsToRight(index));
                                                    ui.close();
                                                }
                                                if ui.button("Close Saved").clicked() {
                                                    self.actions.push(Action::CloseSavedTabs);
                                                    ui.close();
                                                }
                                                if ui.button("Close All").clicked() {
                                                    self.actions.push(Action::CloseAll);
                                                    ui.close();
                                                }
                                                if let Some(p) = &tab_path {
                                                    ui.separator();
                                                    if ui.button("Copy Path").clicked() {
                                                        self.actions.push(Action::CopyTabPath(index, false));
                                                        ui.close();
                                                    }
                                                    if ui.button("Copy Relative Path").clicked() {
                                                        self.actions.push(Action::CopyTabPath(index, true));
                                                        ui.close();
                                                    }
                                                    if ui.button("Reveal in File Explorer").clicked() {
                                                        self.actions.push(Action::RevealInExplorer(p.clone()));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                            let close_response = ui.add(
                                                Button::new(
                                                    RichText::new("\u{00d7}").color(theme.dim),
                                                )
                                                .frame(false),
                                            );
                                            if close_response.clicked() {
                                                close = Some(index);
                                            }
                                        });
                                    });

                                let rect = frame.response.rect;
                                if selected {
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_max(
                                            rect.left_top(),
                                            egui::pos2(rect.right(), rect.top() + 2.0),
                                        ),
                                        CornerRadius::ZERO,
                                        theme.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [rect.right_top(), rect.right_bottom()],
                                    Stroke::new(1.0_f32, theme.border),
                                );
                            }
                            ui.add_space(6.0);
                            if ui
                                .add(Button::new("+").frame(false))
                                .on_hover_text("New File (Ctrl+N)")
                                .clicked()
                            {
                                self.actions.push(Action::NewFile);
                            }
                            if let Some(index) = close {
                                self.actions.push(Action::CloseTab(index));
                            }
                        });
                    });
            });

        if let Some(tab) = self.tabs.get(self.active) {
            let tab_path_opt = tab.path.clone();
            let tab_title = tab.title.clone();
            let root_opt = self.explorer.root.clone();
            let show_hidden = self.settings.show_hidden;
            let mut open_sibling: Option<PathBuf> = None;
            let mut switch_root: Option<PathBuf> = None;
            let mut reveal_current = false;

            egui::TopBottomPanel::top("vcode-breadcrumbs")
                .frame(
                    Frame::NONE
                        .fill(theme.bg)
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(Margin {
                            left: 10,
                            right: 10,
                            top: 3,
                            bottom: 3,
                        }),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        match (&tab_path_opt, &root_opt) {
                            (Some(path), Some(root)) if path.starts_with(root) => {
                                // Root folder dropdown
                                let root_lbl = self.explorer.root_name();
                                ui.menu_button(
                                    RichText::new(root_lbl).small().strong().color(theme.accent),
                                    |ui| {
                                        if let Some(parent) = root.parent() {
                                            if ui.button("↑ Open Parent Folder").clicked() {
                                                switch_root = Some(parent.to_path_buf());
                                                ui.close();
                                            }
                                            ui.separator();
                                        }
                                        for (name, p, is_dir) in
                                            Explorer::list_dir_entries(root, show_hidden)
                                                .into_iter()
                                                .take(35)
                                        {
                                            let lbl = if is_dir {
                                                format!("[Dir] {name}")
                                            } else {
                                                name
                                            };
                                            if ui.button(lbl).clicked() {
                                                if is_dir {
                                                    switch_root = Some(p);
                                                } else {
                                                    open_sibling = Some(p);
                                                }
                                                ui.close();
                                            }
                                        }
                                    },
                                );

                                if let Ok(rel) = path.strip_prefix(root) {
                                    let comps: Vec<String> = rel
                                        .components()
                                        .map(|c| c.as_os_str().to_string_lossy().to_string())
                                        .collect();
                                    let mut cur_dir = root.clone();
                                    for (idx, seg) in comps.iter().enumerate() {
                                        ui.label(RichText::new("›").small().color(theme.dim));
                                        let is_last = idx + 1 == comps.len();
                                        if is_last {
                                            icons::paint_tree_icon(
                                                ui,
                                                path,
                                                false,
                                                false,
                                                theme.dim,
                                            );
                                            ui.label(
                                                RichText::new(seg)
                                                    .small()
                                                    .strong()
                                                    .color(theme.active_text),
                                            );
                                        } else {
                                            cur_dir = cur_dir.join(seg);
                                            let dir_for_menu = cur_dir.clone();
                                            ui.menu_button(
                                                RichText::new(seg).small().color(theme.text),
                                                |ui| {
                                                    if ui
                                                        .button("Set Folder as Workspace Root")
                                                        .clicked()
                                                    {
                                                        switch_root = Some(dir_for_menu.clone());
                                                        ui.close();
                                                    }
                                                    ui.separator();
                                                    for (name, p, is_dir) in
                                                        Explorer::list_dir_entries(
                                                            &dir_for_menu,
                                                            show_hidden,
                                                        )
                                                        .into_iter()
                                                        .take(35)
                                                    {
                                                        let lbl = if is_dir {
                                                            format!("[Dir] {name}")
                                                        } else {
                                                            name
                                                        };
                                                        if ui.button(lbl).clicked() {
                                                            if is_dir {
                                                                switch_root = Some(p);
                                                            } else {
                                                                open_sibling = Some(p);
                                                            }
                                                            ui.close();
                                                        }
                                                    }
                                                },
                                            );
                                        }
                                    }
                                }
                            }
                            (Some(path), _) => {
                                icons::paint_tree_icon(ui, path, false, false, theme.dim);
                                ui.label(
                                    RichText::new(path.display().to_string())
                                        .small()
                                        .color(theme.dim),
                                );
                            }
                            (None, _) => {
                                ui.label(RichText::new(&tab_title).small().color(theme.dim));
                            }
                        }

                        if tab_path_opt.is_some() && root_opt.is_some() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icons::small_icon_button(
                                    ui,
                                    SmallIcon::Locate,
                                    "Reveal Active File in Explorer Tree",
                                    theme.dim,
                                ) {
                                    reveal_current = true;
                                }
                            });
                        }
                    });
                });

            if let Some(p) = open_sibling {
                self.actions.push(Action::OpenPath(p));
            }
            if let Some(new_root) = switch_root {
                self.explorer.open(new_root.clone(), self.settings.show_hidden);
                self.settings.last_folder = Some(new_root.display().to_string());
                self.settings.show_explorer = true;
                self.sidebar_tab = SidebarTab::Explorer;
                self.reload_vault_state();
                self.settings.save();
            }
            if reveal_current {
                if let Some(p) = tab_path_opt {
                    self.settings.show_explorer = true;
                    self.sidebar_tab = SidebarTab::Explorer;
                    self.explorer.reveal_path(&p);
                }
            }
        }
    }

    fn find_bar(&mut self, ctx: &egui::Context) {
        if !self.find.open {
            return;
        }
        let theme = self.theme;
        let query_id = Id::new("vcode-find-query");
        let replace_id = Id::new("vcode-find-replace");

        egui::TopBottomPanel::top("vcode-find")
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .inner_margin(Margin {
                        left: 10,
                        right: 10,
                        top: 6,
                        bottom: 6,
                    }),
            )
            .show(ctx, |ui| {
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                let shift = ui.input(|i| i.modifiers.shift);
                let query_focused = ui.memory(|m| m.has_focus(query_id));

                ui.horizontal(|ui| {
                    let response = ui.add(
                        TextEdit::singleline(&mut self.find.query)
                            .id(query_id)
                            .hint_text("Find")
                            .desired_width(220.0),
                    );
                    if self.find.focus_query {
                        response.request_focus();
                        self.find.focus_query = false;
                    }
                    if query_focused && enter {
                        response.request_focus();
                        if shift {
                            self.actions.push(Action::FindPrev);
                        } else {
                            self.actions.push(Action::FindNext);
                        }
                    }

                    if ui
                        .add(Button::new("Aa").selected(self.find.case_sensitive))
                        .on_hover_text("Match case")
                        .clicked()
                    {
                        self.find.case_sensitive = !self.find.case_sensitive;
                        self.find.last_key = 0;
                    }
                    if ui
                        .add(Button::new("Word").selected(self.find.whole_word))
                        .on_hover_text("Whole word")
                        .clicked()
                    {
                        self.find.whole_word = !self.find.whole_word;
                        self.find.last_key = 0;
                    }
                    if ui.button("Prev").clicked() {
                        self.actions.push(Action::FindPrev);
                    }
                    if ui.button("Next").clicked() {
                        self.actions.push(Action::FindNext);
                    }
                    ui.label(RichText::new(self.find.status()).small().color(theme.dim));
                    if ui
                        .add(Button::new("Replace").selected(self.find.replace_open))
                        .clicked()
                    {
                        self.find.replace_open = !self.find.replace_open;
                        if self.find.replace_open {
                            self.find.focus_replace = true;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new(RichText::new("x").color(theme.dim)).frame(false))
                            .on_hover_text("Close (Esc)")
                            .clicked()
                        {
                            self.actions.push(Action::CloseFind);
                        }
                    });
                });

                if self.find.replace_open {
                    let replace_focused = ui.memory(|m| m.has_focus(replace_id));
                    ui.horizontal(|ui| {
                        let response = ui.add(
                            TextEdit::singleline(&mut self.find.replacement)
                                .id(replace_id)
                                .hint_text("Replace with")
                                .desired_width(220.0),
                        );
                        if self.find.focus_replace {
                            response.request_focus();
                            self.find.focus_replace = false;
                        }
                        if replace_focused && enter {
                            response.request_focus();
                            self.actions.push(Action::ReplaceCurrent);
                        }
                        if ui.button("Replace").clicked() {
                            self.actions.push(Action::ReplaceCurrent);
                        }
                        if ui.button("Replace All").clicked() {
                            self.actions.push(Action::ReplaceAll);
                        }
                    });
                }
            });
    }

    fn explorer_panel(&mut self, ctx: &egui::Context) {
        let theme = self.theme;
        let panel = egui::SidePanel::left("vcode-explorer")
            .resizable(true)
            .default_width(self.settings.explorer_width)
            .width_range(180.0..=520.0)
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .inner_margin(Margin {
                        left: 10,
                        right: 6,
                        top: 8,
                        bottom: 6,
                    }),
            )
            .show(ctx, |ui| {
                let panel_w = ui.available_width().clamp(160.0, 500.0);
                ui.set_max_width(panel_w);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

                if self.sidebar_tab == SidebarTab::Search {
                    self.workspace_search_ui(ui, panel_w);
                    return;
                }
                if self.sidebar_tab == SidebarTab::Outline {
                    self.outline_panel_ui(ui, panel_w);
                    return;
                }
                if self.sidebar_tab == SidebarTab::Vault {
                    self.vault_panel_ui(ui, panel_w);
                    return;
                }

                // --- EXPLORER HEADER & QUICK NAVIGATION TOOLBAR ---
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("EXPLORER")
                            .small()
                            .strong()
                            .color(theme.dim),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if self.explorer.root.is_some() {
                            if icons::small_icon_button(ui, SmallIcon::Close, "Close Folder", theme.dim) {
                                self.explorer.close();
                                self.explorer_filter_buf.clear();
                                self.settings.last_folder = None;
                                self.settings.save();
                            }
                            if icons::small_icon_button(ui, SmallIcon::CollapseAll, "Collapse All Folders", theme.dim) {
                                self.actions.push(Action::CollapseExplorer);
                            }
                            if icons::small_icon_button(ui, SmallIcon::Refresh, "Refresh Tree", theme.dim) {
                                self.actions.push(Action::RefreshExplorer);
                            }
                            if icons::small_icon_button(ui, SmallIcon::Locate, "Reveal Active File in Tree", theme.dim) {
                                if let Some(p) = self.tabs.get(self.active).and_then(|t| t.path.clone()) {
                                    self.explorer.reveal_path(&p);
                                }
                            }
                            if icons::small_icon_button(ui, SmallIcon::NewFolder, "New Folder", theme.dim) {
                                if let Some(dir) = self.explorer.active_target_dir() {
                                    self.explorer_inline_mode = Some(ExplorerInlineMode::NewFolder(dir));
                                    self.explorer_inline_input.clear();
                                    self.explorer_inline_focus = true;
                                }
                            }
                            if icons::small_icon_button(ui, SmallIcon::NewFile, "New File", theme.dim) {
                                if let Some(dir) = self.explorer.active_target_dir() {
                                    self.explorer_inline_mode = Some(ExplorerInlineMode::NewFile(dir));
                                    self.explorer_inline_input.clear();
                                    self.explorer_inline_focus = true;
                                }
                            }
                            if icons::small_icon_button(ui, SmallIcon::UpDir, "Go Up to Parent Folder", theme.dim) {
                                if let Some(new_root) = self.explorer.go_up() {
                                    self.settings.last_folder = Some(new_root.display().to_string());
                                    self.reload_vault_state();
                                    self.settings.save();
                                }
                            }
                        }
                        if icons::small_icon_button(ui, SmallIcon::OpenFolder, "Open Folder... (Ctrl+Shift+O)", theme.dim) {
                            self.actions.push(Action::OpenFolder);
                        }
                    });
                });
                ui.separator();

                // Section 1: Collapsible OPEN EDITORS
                if !self.tabs.is_empty() {
                    let mut switch_tab: Option<usize> = None;
                    let mut close_tab: Option<usize> = None;
                    egui::CollapsingHeader::new(
                        RichText::new(format!("OPEN EDITORS ({})", self.tabs.len()))
                            .small()
                            .strong()
                            .color(theme.active_text),
                    )
                    .id_salt("vcode-open-editors-sec")
                    .default_open(false)
                    .show(ui, |ui| {
                        for idx in 0..self.tabs.len() {
                            let is_act = idx == self.active;
                            let dirty = self.tabs[idx].is_dirty();
                            let name = self.tabs[idx].display_name().to_owned();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if ui
                                    .add(
                                        Button::new(RichText::new("×").small().color(theme.dim))
                                            .frame(false),
                                    )
                                    .clicked()
                                {
                                    close_tab = Some(idx);
                                }
                                let icon_p = self.tabs[idx]
                                    .path
                                    .as_deref()
                                    .unwrap_or_else(|| Path::new(&self.tabs[idx].title));
                                icons::paint_tree_icon(ui, icon_p, false, false, theme.dim);
                                let lbl = if dirty {
                                    format!("{name} •")
                                } else {
                                    name
                                };
                                if ui
                                    .add(
                                        egui::Button::selectable(
                                            is_act,
                                            RichText::new(lbl).small().color(if is_act {
                                                theme.active_text
                                            } else {
                                                theme.text
                                            }),
                                        )
                                        .truncate(),
                                    )
                                    .clicked()
                                {
                                    switch_tab = Some(idx);
                                }
                            });
                        }
                    });
                    if let Some(i) = switch_tab {
                        self.active = i;
                        self.active_diff_view = None;
                    }
                    if let Some(i) = close_tab {
                        self.actions.push(Action::CloseTab(i));
                    }
                }

                if self.explorer.root.is_none() {
                    ui.add_space(10.0);
                    ui.label(RichText::new("No folder opened.").small().color(theme.dim));
                    ui.add_space(6.0);
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Open Folder...").strong().color(Color32::WHITE),
                            )
                            .fill(theme.accent),
                        )
                        .clicked()
                    {
                        self.actions.push(Action::OpenFolder);
                    }
                    if !self.settings.recent.is_empty() {
                        ui.add_space(12.0);
                        ui.label(RichText::new("RECENT FILES").small().strong().color(theme.dim));
                        let recents = self.settings.recent.clone();
                        for r in recents.iter().take(8) {
                            let p = PathBuf::from(r);
                            let fname = p
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(r);
                            if ui
                                .add(
                                    egui::Button::selectable(
                                        false,
                                        RichText::new(fname).small().color(theme.accent),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(r)
                                .clicked()
                            {
                                self.actions.push(Action::OpenRecent(p));
                            }
                        }
                    }
                    return;
                }

                // Workspace Root Badge + Live Filter Input
                ui.horizontal(|ui| {
                    icons::paint_tree_icon(
                        ui,
                        self.explorer.root.as_deref().unwrap_or_else(|| Path::new("")),
                        true,
                        true,
                        theme.accent,
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.explorer.root_name().to_uppercase())
                                .small()
                                .strong()
                                .color(theme.active_text),
                        )
                        .truncate(),
                    );
                });

                ui.horizontal(|ui| {
                    let fw = (panel_w - if self.explorer_filter_buf.is_empty() { 8.0 } else { 32.0 })
                        .clamp(80.0, 460.0);
                    if ui
                        .add(
                            TextEdit::singleline(&mut self.explorer_filter_buf)
                                .hint_text("Filter files & folders...")
                                .desired_width(fw),
                        )
                        .changed()
                    {
                        self.explorer.set_filter(self.explorer_filter_buf.clone());
                    }
                    if !self.explorer_filter_buf.is_empty() && ui.small_button("×").clicked() {
                        self.explorer_filter_buf.clear();
                        self.explorer.set_filter(String::new());
                    }
                });

                // Inline New File / New Folder / Rename Box
                if let Some(mode) = self.explorer_inline_mode.clone() {
                    let prompt_lbl = match &mode {
                        ExplorerInlineMode::NewFile(d) => format!(
                            "New file in {}:",
                            d.file_name().and_then(|n| n.to_str()).unwrap_or("folder")
                        ),
                        ExplorerInlineMode::NewFolder(d) => format!(
                            "New folder in {}:",
                            d.file_name().and_then(|n| n.to_str()).unwrap_or("folder")
                        ),
                        ExplorerInlineMode::Rename(p) => format!(
                            "Rename {}:",
                            p.file_name().and_then(|n| n.to_str()).unwrap_or("item")
                        ),
                    };
                    Frame::NONE
                        .fill(theme.bg)
                        .stroke(Stroke::new(1.0_f32, theme.accent))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.label(RichText::new(prompt_lbl).small().color(theme.accent));
                            let resp = ui.add(
                                TextEdit::singleline(&mut self.explorer_inline_input)
                                    .desired_width((panel_w - 22.0).max(90.0)),
                            );
                            if self.explorer_inline_focus {
                                resp.request_focus();
                                self.explorer_inline_focus = false;
                            }
                            let enter = ui.input(|i| i.key_pressed(Key::Enter));
                            let esc = ui.input(|i| i.key_pressed(Key::Escape));
                            ui.horizontal(|ui| {
                                if ui.small_button("Confirm").clicked() || enter {
                                    self.commit_explorer_inline_op(mode);
                                }
                                if ui.small_button("Cancel").clicked() || esc {
                                    self.explorer_inline_mode = None;
                                    self.explorer_inline_input.clear();
                                }
                            });
                        });
                }

                ui.add_space(2.0);
                let active_tab_path = self
                    .tabs
                    .get(self.active)
                    .and_then(|t| t.path.clone());
                let mut click: Option<(PathBuf, bool)> = None;
                let mut new_root_dir: Option<PathBuf> = None;
                let mut delete_path: Option<(PathBuf, bool)> = None;
                let mut ask_ai_file: Option<PathBuf> = None;

                ScrollArea::vertical()
                    .id_salt("vcode-explorer-scroll")
                    .max_width(panel_w)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(panel_w);
                        ui.spacing_mut().item_spacing.y = 1.5;
                        let rows = std::mem::take(&mut self.explorer.rows);
                        let row_w = ui.available_width().max(120.0);
                        let name_font = FontId::proportional(13.0);
                        let count_font = FontId::proportional(11.0);
                        for row in &rows {
                            let expanded = self.explorer.expanded.contains(&row.path);
                            let is_active_file =
                                active_tab_path.as_deref() == Some(row.path.as_path());
                            let selected = is_active_file
                                || self.explorer.selected.as_deref() == Some(row.path.as_path());

                            // Single unified full-width clickable row so clicking the chevron `>`,
                            // folder icon, filename, or trailing row space always works reliably!
                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                Vec2::new(row_w, 22.0),
                                egui::Sense::click(),
                            );
                            let row_resp =
                                row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);

                            if ui.is_rect_visible(row_rect) {
                                let p = ui.painter();
                                if is_active_file {
                                    p.rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        Color32::from_rgba_unmultiplied(
                                            theme.accent.r(),
                                            theme.accent.g(),
                                            theme.accent.b(),
                                            46,
                                        ),
                                    );
                                    p.rect_filled(
                                        egui::Rect::from_min_size(
                                            egui::pos2(row_rect.left(), row_rect.top() + 3.0),
                                            Vec2::new(2.5, row_rect.height() - 6.0),
                                        ),
                                        CornerRadius::same(1),
                                        theme.accent,
                                    );
                                } else if selected {
                                    p.rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        Color32::from_rgba_unmultiplied(128, 128, 128, 36),
                                    );
                                } else if row_resp.hovered() {
                                    p.rect_filled(
                                        row_rect,
                                        CornerRadius::same(4),
                                        Color32::from_rgba_unmultiplied(128, 128, 128, 22),
                                    );
                                }

                                // Crisp VS Code vertical indent guide lines
                                let indent_step = 14.0;
                                let indent_w = row.depth as f32 * indent_step;
                                for d in 0..row.depth {
                                    let gx = row_rect.left() + 9.0 + d as f32 * indent_step;
                                    p.line_segment(
                                        [
                                            egui::pos2(gx, row_rect.top()),
                                            egui::pos2(gx, row_rect.bottom()),
                                        ],
                                        Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(128, 128, 128, 45),
                                        ),
                                    );
                                }

                                let mut x = row_rect.left() + 4.0 + indent_w;
                                let cy = row_rect.center().y;

                                // Chevron (`>` / `v`)
                                let chev_rect = egui::Rect::from_center_size(
                                    egui::pos2(x + 6.0, cy),
                                    Vec2::new(12.0, 14.0),
                                );
                                let chev_color = if row_resp.hovered() || expanded {
                                    theme.active_text
                                } else {
                                    theme.dim
                                };
                                icons::paint_chevron_at(
                                    p,
                                    chev_rect,
                                    row.is_dir,
                                    expanded,
                                    chev_color,
                                );
                                x += 14.0;

                                // Folder / File icon
                                let icon_rect = egui::Rect::from_center_size(
                                    egui::pos2(x + 7.5, cy),
                                    Vec2::new(15.0, 14.0),
                                );
                                icons::paint_tree_icon_at(
                                    p,
                                    icon_rect,
                                    &row.path,
                                    row.is_dir,
                                    expanded,
                                    theme.dim,
                                );
                                x += 19.0;

                                // Right-aligned folder child count badge
                                let mut text_right = row_rect.right() - 6.0;
                                if row.is_dir && row.child_count > 0 {
                                    let cnt_str = format!("{}", row.child_count);
                                    let cnt_galley = p.layout_no_wrap(
                                        cnt_str,
                                        count_font.clone(),
                                        theme.dim,
                                    );
                                    let cnt_w = cnt_galley.size().x;
                                    let cnt_pos = egui::pos2(
                                        row_rect.right() - cnt_w - 6.0,
                                        cy - cnt_galley.size().y * 0.5,
                                    );
                                    p.galley(cnt_pos, cnt_galley, theme.dim);
                                    text_right = cnt_pos.x - 6.0;
                                }

                                // Clipped filename / folder name
                                if text_right > x + 8.0 {
                                    let color = if is_active_file {
                                        theme.active_text
                                    } else if row.is_dir {
                                        theme.text
                                    } else {
                                        theme.dim
                                    };
                                    let text_clip = egui::Rect::from_min_max(
                                        egui::pos2(x, row_rect.top()),
                                        egui::pos2(text_right, row_rect.bottom()),
                                    );
                                    let name_galley =
                                        p.layout_no_wrap(row.name.clone(), name_font.clone(), color);
                                    let name_pos =
                                        egui::pos2(x, cy - name_galley.size().y * 0.5);
                                    p.with_clip_rect(text_clip)
                                        .galley(name_pos, name_galley, color);
                                }
                            }

                            if row_resp.clicked() {
                                click = Some((row.path.clone(), row.is_dir));
                            }

                            let r_path = row.path.clone();
                            let r_dir = row.is_dir;
                            let r_name = row.name.clone();
                            row_resp.context_menu(|ui| {
                                if r_dir {
                                    if ui.button("New File Here...").clicked() {
                                        self.explorer_inline_mode =
                                            Some(ExplorerInlineMode::NewFile(r_path.clone()));
                                        self.explorer_inline_input.clear();
                                        self.explorer_inline_focus = true;
                                        ui.close();
                                    }
                                    if ui.button("New Folder Here...").clicked() {
                                        self.explorer_inline_mode =
                                            Some(ExplorerInlineMode::NewFolder(r_path.clone()));
                                        self.explorer_inline_input.clear();
                                        self.explorer_inline_focus = true;
                                        ui.close();
                                    }
                                    if ui.button("Open Folder as Workspace Root").clicked() {
                                        new_root_dir = Some(r_path.clone());
                                        ui.close();
                                    }
                                    ui.separator();
                                } else {
                                    if ui.button("Open File").clicked() {
                                        click = Some((r_path.clone(), false));
                                        ui.close();
                                    }
                                    if ui.button("Ask AI About This File").clicked() {
                                        ask_ai_file = Some(r_path.clone());
                                        ui.close();
                                    }
                                    ui.separator();
                                }
                                if ui.button("Rename...").clicked() {
                                    self.explorer_inline_mode =
                                        Some(ExplorerInlineMode::Rename(r_path.clone()));
                                    self.explorer_inline_input = r_name.clone();
                                    self.explorer_inline_focus = true;
                                    ui.close();
                                }
                                if ui.button("Copy Path").clicked() {
                                    ui.ctx().copy_text(r_path.display().to_string());
                                    ui.close();
                                }
                                if ui.button("Reveal in File Explorer").clicked() {
                                    self.actions.push(Action::RevealInExplorer(r_path.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui
                                    .button(
                                        RichText::new("Delete")
                                            .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                                    )
                                    .clicked()
                                {
                                    delete_path = Some((r_path.clone(), r_dir));
                                    ui.close();
                                }
                            });
                            row_resp.on_hover_text(row.path.display().to_string());
                        }
                        self.explorer.rows = rows;
                    });

                if let Some((path, is_dir)) = click {
                    self.explorer.selected = Some(path.clone());
                    if is_dir {
                        self.explorer.toggle(&path);
                    } else {
                        self.active_diff_view = None;
                        self.actions.push(Action::OpenPath(path));
                    }
                }
                if let Some(dir) = new_root_dir {
                    self.explorer.open(dir.clone(), self.settings.show_hidden);
                    self.explorer_filter_buf.clear();
                    self.settings.last_folder = Some(dir.display().to_string());
                    self.reload_vault_state();
                    self.settings.save();
                }
                if let Some((target, is_dir)) = delete_path {
                    self.delete_explorer_item(&target, is_dir);
                }
                if let Some(f_path) = ask_ai_file {
                    self.open_path(f_path.clone());
                    self.settings.show_ai_panel = true;
                    self.ai_input = format!("Analyze `{}` and explain its key logic.", f_path.display());
                }
            });

        self.settings.explorer_width = panel.response.rect.width().clamp(180.0, 520.0);
    }

    fn workspace_search_ui(&mut self, ui: &mut Ui, panel_w: f32) {
        let theme = self.theme;
        ui.set_max_width(panel_w);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

        ui.label(RichText::new("SEARCH").small().strong().color(theme.text));
        ui.separator();

        if self.explorer.root.is_none() {
            ui.add_space(12.0);
            ui.label(RichText::new("Open a folder to search across files.").color(theme.dim));
            ui.add_space(6.0);
            if ui.button("Open Folder...").clicked() {
                self.actions.push(Action::OpenFolder);
            }
            return;
        }

        let mut trigger_search = false;
        ui.horizontal(|ui| {
            let input_w = (panel_w - 44.0).clamp(80.0, 440.0);
            let resp = ui.add(
                TextEdit::singleline(&mut self.ws_search_query)
                    .hint_text("Search in workspace...")
                    .desired_width(input_w),
            );
            if self.focus_ws_search {
                resp.request_focus();
                self.focus_ws_search = false;
            }
            if resp.changed() || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                trigger_search = true;
            }
            if ui
                .add(Button::new("Aa").small().selected(self.ws_search_case))
                .on_hover_text("Match case")
                .clicked()
            {
                self.ws_search_case = !self.ws_search_case;
                trigger_search = true;
            }
        });

        if trigger_search {
            if let Some(root) = self.explorer.root.as_deref() {
                self.ws_search_results = find::search_workspace(
                    root,
                    &self.ws_search_query,
                    self.ws_search_case,
                    self.settings.show_hidden,
                    200,
                );
            }
        }

        ui.add_space(4.0);
        if !self.ws_search_query.is_empty() {
            ui.label(
                RichText::new(format!("{} result(s)", self.ws_search_results.len()))
                    .small()
                    .color(theme.dim),
            );
        }
        ui.add_space(4.0);

        let mut jump: Option<(PathBuf, usize)> = None;
        ScrollArea::vertical()
            .id_salt("vcode-ws-search-scroll")
            .max_width(panel_w)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(panel_w);
                for item in &self.ws_search_results {
                    let header = format!("{}:{}", item.rel_path, item.line);
                    if ui
                        .add(
                            egui::Button::selectable(
                                false,
                                RichText::new(&header).small().color(theme.accent),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&item.preview)
                        .clicked()
                    {
                        jump = Some((item.path.clone(), item.line));
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&item.preview)
                                .small()
                                .monospace()
                                .color(theme.dim),
                        )
                        .truncate(),
                    );
                    ui.add_space(3.0);
                }
            });

        if let Some((path, line)) = jump {
            self.actions.push(Action::OpenPathAtLine(path, line));
        }
    }

    fn commit_explorer_inline_op(&mut self, mode: ExplorerInlineMode) {
        let name = self.explorer_inline_input.trim().to_owned();
        self.explorer_inline_mode = None;
        self.explorer_inline_input.clear();
        if name.is_empty() || name.contains("..") {
            return;
        }
        match mode {
            ExplorerInlineMode::NewFile(dir) => {
                let target = dir.join(&name);
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if !target.exists() {
                    if let Err(e) = std::fs::write(&target, "") {
                        self.status_msg(format!("Could not create file: {e}"));
                        return;
                    }
                }
                self.explorer.expanded.insert(dir);
                self.explorer.refresh();
                self.open_path(target);
            }
            ExplorerInlineMode::NewFolder(dir) => {
                let target = dir.join(&name);
                match std::fs::create_dir_all(&target) {
                    Ok(()) => {
                        self.explorer.expanded.insert(dir);
                        self.explorer.expanded.insert(target.clone());
                        self.explorer.selected = Some(target);
                        self.explorer.refresh();
                    }
                    Err(e) => self.status_msg(format!("Could not create folder: {e}")),
                }
            }
            ExplorerInlineMode::Rename(old_path) => {
                let Some(parent) = old_path.parent() else {
                    return;
                };
                let new_path = parent.join(&name);
                if new_path == old_path {
                    return;
                }
                match std::fs::rename(&old_path, &new_path) {
                    Ok(()) => {
                        for tab in &mut self.tabs {
                            if tab.path.as_deref() == Some(old_path.as_path()) {
                                tab.path = Some(new_path.clone());
                                tab.title = name.clone();
                            }
                        }
                        self.explorer.selected = Some(new_path);
                        self.explorer.refresh();
                        self.status_msg(format!("Renamed to {name}"));
                    }
                    Err(e) => self.status_msg(format!("Rename failed: {e}")),
                }
            }
        }
    }

    fn delete_explorer_item(&mut self, target: &Path, is_dir: bool) {
        if !is_dir && self.settings.guard.auto_snapshot {
            let rel = self
                .explorer
                .root
                .as_deref()
                .and_then(|r| target.strip_prefix(r).ok())
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| target.display().to_string());
            let _ = vault::create_snapshot(
                self.explorer.root.as_deref(),
                target,
                &rel,
                "Backup before Explorer delete",
                self.settings.guard.max_snapshots,
            );
            self.vault_snapshots = vault::list_snapshots(self.explorer.root.as_deref());
        }
        let res = if is_dir {
            std::fs::remove_dir_all(target)
        } else {
            std::fs::remove_file(target)
        };
        match res {
            Ok(()) => {
                self.tabs
                    .retain(|t| t.path.as_deref() != Some(target) && !t.path.as_deref().map(|p| p.starts_with(target)).unwrap_or(false));
                self.active = self.active.min(self.tabs.len().saturating_sub(1));
                self.explorer.refresh();
                self.status_msg(format!("Deleted {}", target.display()));
            }
            Err(e) => self.status_msg(format!("Delete failed: {e}")),
        }
    }

    fn outline_panel_ui(&mut self, ui: &mut Ui, panel_w: f32) {
        let theme = self.theme;
        ui.set_max_width(panel_w);
        ui.label(
            RichText::new("OUTLINE & SYMBOLS")
                .small()
                .strong()
                .color(theme.text),
        );
        ui.separator();

        ui.add(
            TextEdit::singleline(&mut self.outline_filter)
                .hint_text("Filter symbols in active file...")
                .desired_width((panel_w - 10.0).clamp(80.0, 460.0)),
        );
        ui.add_space(4.0);

        let mut jump_line: Option<usize> = None;
        let q = self.outline_filter.trim().to_lowercase();

        if let Some(tab) = self.tabs.get(self.active) {
            let mut items: Vec<(usize, &'static str, String)> = Vec::new();
            for (idx, raw) in tab.text.lines().enumerate() {
                let t = raw.trim();
                let kind_opt = if t.starts_with("pub fn ")
                    || t.starts_with("fn ")
                    || t.starts_with("async fn ")
                    || t.starts_with("pub async fn ")
                    || t.starts_with("function ")
                    || t.starts_with("async function ")
                    || t.starts_with("export function ")
                    || t.starts_with("public function ")
                    || t.starts_with("private function ")
                    || t.starts_with("protected function ")
                    || t.starts_with("def ")
                    || t.starts_with("async def ")
                    || t.starts_with("func ")
                {
                    Some("fn")
                } else if t.starts_with("pub struct ")
                    || t.starts_with("struct ")
                    || t.starts_with("class ")
                    || t.starts_with("export class ")
                    || t.starts_with("interface ")
                    || t.starts_with("pub enum ")
                    || t.starts_with("enum ")
                    || t.starts_with("pub trait ")
                    || t.starts_with("trait ")
                {
                    Some("type")
                } else if t.starts_with("# ") || t.starts_with("## ") || t.starts_with("### ") {
                    Some("sec")
                } else {
                    None
                };

                if let Some(kind) = kind_opt {
                    let preview: String = t
                        .trim_end_matches('{')
                        .trim()
                        .chars()
                        .take(56)
                        .collect();
                    if q.is_empty() || preview.to_lowercase().contains(&q) {
                        items.push((idx + 1, kind, preview));
                    }
                }
            }

            ScrollArea::vertical()
                .id_salt("vcode-outline-scroll")
                .max_width(panel_w)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if items.is_empty() {
                        ui.label(
                            RichText::new("No functions, classes, or headings found in active file.")
                                .small()
                                .color(theme.dim),
                        );
                    }
                    for (ln, kind, label) in items {
                        let badge_col = match kind {
                            "fn" => Color32::from_rgb(0xDC, 0xDC, 0xAA),
                            "type" => Color32::from_rgb(0x4E, 0xC9, 0xB0),
                            _ => theme.accent,
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("L{ln:<4}"))
                                    .small()
                                    .monospace()
                                    .color(theme.dim),
                            );
                            ui.label(
                                RichText::new(kind)
                                    .small()
                                    .strong()
                                    .monospace()
                                    .color(badge_col),
                            );
                            if ui
                                .add(
                                    egui::Button::selectable(
                                        false,
                                        RichText::new(label).small().monospace().color(theme.text),
                                    )
                                    .truncate(),
                                )
                                .clicked()
                            {
                                jump_line = Some(ln);
                            }
                        });
                    }
                });
        } else {
            ui.label(
                RichText::new("Open a code file to view its Outline symbols.")
                    .small()
                    .color(theme.dim),
            );
        }

        if let Some(ln) = jump_line {
            self.active_diff_view = None;
            self.jump_to_line(ln);
        }
    }

    fn poll_ai_events(&mut self) {
        let mut finished = false;
        let mut auto_apply_msg: Option<(usize, usize)> = None;
        if let Some(rx) = &self.ai_rx {
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    AiEvent::Status(s) => self.ai_status = Some(s),
                    AiEvent::Step(step) => self.ai_live_steps.push(step),
                    AiEvent::ClearStream => self.ai_streaming_buf.clear(),
                    AiEvent::Delta(chunk) => {
                        self.ai_streaming_buf.push_str(&chunk);
                    }
                    AiEvent::Done {
                        text,
                        steps,
                        proposals,
                    } => {
                        let final_text = if text.is_empty() && !self.ai_streaming_buf.is_empty() {
                            ai::strip_tool_tags_for_display(&std::mem::take(
                                &mut self.ai_streaming_buf,
                            ))
                        } else {
                            self.ai_streaming_buf.clear();
                            text
                        };
                        self.ai_live_steps.clear();
                        if let Some(session) = self.ai_sessions.get_mut(self.active_ai_session) {
                            let prop_count = proposals.len();
                            session.messages.push(ChatMessage {
                                role: "assistant".to_owned(),
                                text: final_text,
                                steps,
                                proposals,
                            });
                            if self.settings.ai_permission == AiPermissionMode::FullAuto && prop_count > 0 {
                                auto_apply_msg = Some((session.messages.len() - 1, prop_count));
                            }
                        }
                        self.ai_status = None;
                        finished = true;
                    }
                    AiEvent::Error(err) => {
                        self.ai_streaming_buf.clear();
                        self.ai_live_steps.clear();
                        if let Some(session) = self.ai_sessions.get_mut(self.active_ai_session) {
                            session.messages.push(ChatMessage {
                                role: "system".to_owned(),
                                text: format!("Error: {err}"),
                                steps: Vec::new(),
                                proposals: Vec::new(),
                            });
                        }
                        self.ai_status = None;
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.ai_rx = None;
        }
        if let Some((m_idx, count)) = auto_apply_msg {
            let mut blocked_count = 0usize;
            for p_idx in 0..count {
                let is_blocked = self
                    .ai_sessions
                    .get(self.active_ai_session)
                    .and_then(|s| s.messages.get(m_idx))
                    .and_then(|msg| msg.proposals.get(p_idx))
                    .map(|p| p.safety.is_blocked())
                    .unwrap_or(false);
                if is_blocked {
                    blocked_count += 1;
                    continue;
                }
                self.apply_ai_proposal(m_idx, p_idx);
            }
            if blocked_count > 0 {
                self.status_msg(format!(
                    "Safety Guard blocked {blocked_count} risky/hallucinated edit(s) — review Diff before applying"
                ));
            }
        }

        // Poll OpenRouter free models refresh
        let mut clear_or = false;
        if let Some(rx) = &self.or_models_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(models) => {
                        let count = models.len();
                        self.openrouter_free_models = models;
                        self.status_msg(format!("Loaded {count} free OpenRouter models"));
                    }
                    Err(err) => {
                        self.status_msg(format!("Could not fetch free models: {err}"));
                    }
                }
                clear_or = true;
            }
        }
        if clear_or {
            self.or_models_rx = None;
        }
    }

    fn reload_vault_state(&mut self) {
        let ws = self.explorer.root.as_deref();
        self.vault_snapshots = vault::list_snapshots(ws);
        self.project_memory = ProjectMemory::load(ws);
        self.workspace_cache = WorkspaceCache::load(ws);
    }

    fn refresh_workspace_cache(&mut self) {
        let files = self.explorer.collect_files(self.settings.cache_max_files);
        self.workspace_cache
            .refresh_from_files(&files, self.settings.cache_max_files);
        self.workspace_cache.save(self.explorer.root.as_deref());
        self.status_msg(format!(
            "Cache updated: {} files, {} symbols",
            self.workspace_cache.files.len(),
            self.workspace_cache.total_symbols()
        ));
    }

    fn create_active_file_checkpoint(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.status_msg("Open a file first to create a checkpoint");
            return;
        };
        let Some(abs_path) = tab.path.clone() else {
            self.status_msg("Save the file first before creating a checkpoint");
            return;
        };
        let rel = self
            .explorer
            .root
            .as_deref()
            .and_then(|r| abs_path.strip_prefix(r).ok())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| tab.display_name().to_owned());
        match vault::create_snapshot(
            self.explorer.root.as_deref(),
            &abs_path,
            &rel,
            "Manual checkpoint",
            self.settings.guard.max_snapshots,
        ) {
            Ok(snap) => {
                self.vault_snapshots = vault::list_snapshots(self.explorer.root.as_deref());
                self.status_msg(format!("Saved checkpoint #{} for {}", snap.id, snap.rel_path));
            }
            Err(err) => self.status_msg(format!("Checkpoint failed: {err}")),
        }
    }

    fn restore_vault_snapshot(&mut self, snap_id: u64) {
        match vault::restore_snapshot(self.explorer.root.as_deref(), snap_id) {
            Ok((abs_path, Some(text))) => {
                let norm = text.replace("\r\n", "\n");
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.path.as_deref() == Some(abs_path.as_path()))
                {
                    tab.text = norm;
                    tab.note_edit();
                    tab.mark_saved();
                    tab.cache.invalidate();
                } else {
                    self.open_path(abs_path.clone());
                }
                self.explorer.refresh();
                self.status_msg(format!("Restored snapshot #{snap_id}"));
            }
            Ok((abs_path, None)) => {
                self.tabs.retain(|t| t.path.as_deref() != Some(abs_path.as_path()));
                self.active = self.active.min(self.tabs.len().saturating_sub(1));
                self.explorer.refresh();
                self.status_msg(format!("Restored snapshot #{snap_id} (removed created file)"));
            }
            Err(err) => self.status_msg(format!("Restore failed: {err}")),
        }
    }

    fn vault_panel_ui(&mut self, ui: &mut Ui, panel_w: f32) {
        let theme = self.theme;
        ui.set_max_width(panel_w);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

        ui.horizontal(|ui| {
            ui.label(RichText::new("SAFE VAULT").small().strong().color(theme.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("+ Checkpoint")
                    .on_hover_text("Save instant snapshot of active file")
                    .clicked()
                {
                    self.create_active_file_checkpoint();
                }
            });
        });

        let guard_label = if self.settings.guard.enabled {
            "Guard: ACTIVE"
        } else {
            "Guard: OFF"
        };
        let guard_col = if self.settings.guard.enabled {
            Color32::from_rgb(0x3F, 0xB9, 0x50)
        } else {
            Color32::from_rgb(0xF8, 0x51, 0x49)
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(guard_label).small().strong().color(guard_col));
            ui.label(
                RichText::new(format!(
                    "| {} snaps | {} mem",
                    self.vault_snapshots.len(),
                    self.project_memory.rules.len() + self.project_memory.notes.len()
                ))
                .small()
                .color(theme.dim),
            );
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.vault_sub_tab, VaultSubTab::Snapshots, "Snapshots");
            ui.selectable_value(&mut self.vault_sub_tab, VaultSubTab::Memory, "Memory");
            ui.selectable_value(&mut self.vault_sub_tab, VaultSubTab::Cache, "Cache");
        });
        ui.add_space(4.0);

        match self.vault_sub_tab {
            VaultSubTab::Snapshots => {
                let mut restore_id: Option<u64> = None;
                let mut delete_id: Option<u64> = None;
                if self.vault_snapshots.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("No snapshots yet. AI edits auto-backup here, or click '+ Checkpoint'.")
                            .small()
                            .color(theme.dim),
                    );
                } else {
                    ScrollArea::vertical()
                        .id_salt("vcode-vault-snaps")
                        .max_width(panel_w)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for snap in &self.vault_snapshots {
                                Frame::NONE
                                    .fill(theme.bg)
                                    .stroke(Stroke::new(1.0_f32, theme.border))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::same(6))
                                    .show(ui, |ui| {
                                        ui.set_width((panel_w - 14.0).max(120.0));
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("#{}", snap.id))
                                                    .small()
                                                    .strong()
                                                    .color(theme.accent),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&snap.rel_path)
                                                        .small()
                                                        .monospace()
                                                        .color(theme.text),
                                                )
                                                .truncate(),
                                            );
                                        });
                                        ui.label(
                                            RichText::new(format!(
                                                "{} • {}L • {}",
                                                snap.label,
                                                snap.line_count,
                                                vault::format_relative_age(snap.timestamp_secs)
                                            ))
                                            .small()
                                            .color(theme.dim),
                                        );
                                        ui.horizontal(|ui| {
                                            if ui.small_button("Restore").clicked() {
                                                restore_id = Some(snap.id);
                                            }
                                            if ui.small_button("Delete").clicked() {
                                                delete_id = Some(snap.id);
                                            }
                                        });
                                    });
                                ui.add_space(4.0);
                            }
                        });
                }
                if let Some(id) = restore_id {
                    self.restore_vault_snapshot(id);
                }
                if let Some(id) = delete_id {
                    vault::delete_snapshot(self.explorer.root.as_deref(), id);
                    self.vault_snapshots = vault::list_snapshots(self.explorer.root.as_deref());
                }
            }
            VaultSubTab::Memory => {
                ui.label(RichText::new("Strict AI Rules (Anti-Hallucination)").small().strong().color(theme.active_text));
                ui.horizontal(|ui| {
                    let w = (panel_w - 58.0).max(80.0);
                    ui.add(
                        TextEdit::singleline(&mut self.new_memory_rule)
                            .hint_text("Add rule for AI...")
                            .desired_width(w),
                    );
                    if ui.small_button("Add").clicked() && !self.new_memory_rule.trim().is_empty() {
                        let rule = std::mem::take(&mut self.new_memory_rule);
                        self.project_memory.add_rule(rule);
                        self.project_memory.save(self.explorer.root.as_deref());
                    }
                });
                ui.add_space(4.0);
                let mut remove_rule: Option<usize> = None;
                let mut remove_note: Option<u64> = None;
                ScrollArea::vertical()
                    .id_salt("vcode-vault-memory")
                    .max_width(panel_w)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, r) in self.project_memory.rules.iter().enumerate() {
                            Frame::NONE
                                .fill(theme.bg)
                                .stroke(Stroke::new(1.0_f32, theme.border))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::same(5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(RichText::new(r).small().color(theme.text))
                                                .wrap(),
                                        );
                                        if ui.small_button("×").clicked() {
                                            remove_rule = Some(i);
                                        }
                                    });
                                });
                            ui.add_space(3.0);
                        }

                        ui.separator();
                        ui.label(RichText::new("Project Memory Notes").small().strong().color(theme.active_text));
                        ui.add(
                            TextEdit::singleline(&mut self.new_memory_title)
                                .hint_text("Note title (e.g. Stack / DB)")
                                .desired_width((panel_w - 14.0).max(100.0)),
                        );
                        ui.add(
                            TextEdit::multiline(&mut self.new_memory_content)
                                .desired_rows(2)
                                .hint_text("Verified project fact...")
                                .desired_width((panel_w - 14.0).max(100.0)),
                        );
                        if ui.small_button("+ Save Memory Note").clicked() {
                            let t = std::mem::take(&mut self.new_memory_title);
                            let c = std::mem::take(&mut self.new_memory_content);
                            self.project_memory.add_note(t, c);
                            self.project_memory.save(self.explorer.root.as_deref());
                        }
                        ui.add_space(4.0);
                        for n in &self.project_memory.notes {
                            Frame::NONE
                                .fill(theme.bg)
                                .stroke(Stroke::new(1.0_f32, theme.border))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::same(5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&n.title).small().strong().color(theme.accent));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.small_button("×").clicked() {
                                                remove_note = Some(n.id);
                                            }
                                        });
                                    });
                                    ui.add(
                                        egui::Label::new(RichText::new(&n.content).small().color(theme.dim))
                                            .wrap(),
                                    );
                                });
                            ui.add_space(3.0);
                        }
                    });
                if let Some(i) = remove_rule {
                    if i < self.project_memory.rules.len() {
                        self.project_memory.rules.remove(i);
                        self.project_memory.save(self.explorer.root.as_deref());
                    }
                }
                if let Some(id) = remove_note {
                    self.project_memory.notes.retain(|n| n.id != id);
                    self.project_memory.save(self.explorer.root.as_deref());
                }
            }
            VaultSubTab::Cache => {
                ui.label(
                    RichText::new(format!(
                        "Cached files: {} • Extracted symbols: {}",
                        self.workspace_cache.files.len(),
                        self.workspace_cache.total_symbols()
                    ))
                    .small()
                    .color(theme.text),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.small_button("Refresh Cache").clicked() {
                        self.refresh_workspace_cache();
                    }
                    if ui.small_button("Clear Cache").clicked() {
                        self.workspace_cache.clear(self.explorer.root.as_deref());
                        self.status_msg("Workspace cache cleared");
                    }
                });
                ui.separator();
                let mut keys: Vec<String> = self.workspace_cache.files.keys().cloned().collect();
                keys.sort();
                ScrollArea::vertical()
                    .id_salt("vcode-vault-cache")
                    .max_width(panel_w)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for k in keys.iter().take(120) {
                            if let Some(cf) = self.workspace_cache.files.get(k) {
                                ui.label(
                                    RichText::new(format!(
                                        "{} ({}L, {} syms)",
                                        cf.rel_path,
                                        cf.line_count,
                                        cf.symbols.len()
                                    ))
                                    .small()
                                    .monospace()
                                    .color(theme.dim),
                                );
                            }
                        }
                    });
            }
        }
    }

    fn send_ai_prompt(&mut self, ctx: &egui::Context, prompt: String) {
        let trimmed = prompt.trim().to_owned();
        if trimmed.is_empty() || self.ai_rx.is_some() {
            return;
        }
        if self.ai_sessions.is_empty() {
            self.ai_sessions.push(ChatSession::new(self.next_session_id));
            self.next_session_id += 1;
            self.active_ai_session = 0;
        }
        let session = &mut self.ai_sessions[self.active_ai_session];
        if session.messages.is_empty() {
            let short: String = trimmed.chars().take(28).collect();
            session.title = if trimmed.chars().count() > 28 {
                format!("{short}...")
            } else {
                short
            };
        }
        session.messages.push(ChatMessage {
            role: "user".to_owned(),
            text: trimmed,
            steps: Vec::new(),
            proposals: Vec::new(),
        });

        let profile = self
            .settings
            .ai_profiles
            .get(self.settings.active_ai_profile)
            .cloned()
            .unwrap_or_default();

        let history: Vec<(String, String)> = session
            .messages
            .iter()
            .filter(|m| m.role == "user" || m.role == "assistant")
            .map(|m| (m.role.clone(), m.text.clone()))
            .collect();

        let collected_files = self.explorer.collect_files(self.settings.cache_max_files);
        if self.settings.cache_enabled && !collected_files.is_empty() {
            self.workspace_cache
                .refresh_from_files(&collected_files, self.settings.cache_max_files);
            self.workspace_cache.save(self.explorer.root.as_deref());
        }
        let workspace_files: Vec<String> = collected_files
            .into_iter()
            .take(120)
            .map(|(rel, _)| rel)
            .collect();

        let active_file = self.tabs.get(self.active).map(|tab| {
            let name = tab
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| tab.title.clone());
            (name, tab.syntax.clone(), tab.text.clone())
        });

        let memory_context = if self.settings.memory_enabled {
            self.project_memory.format_for_prompt()
        } else {
            String::new()
        };
        let cache_symbols = if self.settings.cache_enabled {
            self.workspace_cache.format_for_prompt(4_500)
        } else {
            String::new()
        };

        let req = AiRequest {
            profile,
            permission: self.settings.ai_permission,
            temperature: self.settings.ai_temperature,
            max_rounds: self.settings.ai_max_rounds,
            auto_verify_fix: self.settings.ai_auto_verify_fix,
            guard: self.settings.guard.clone(),
            memory_context,
            cache_symbols,
            history,
            workspace_root: self.explorer.root.clone(),
            workspace_files,
            active_file,
        };
        self.ai_streaming_buf.clear();
        self.ai_live_steps.clear();
        self.ai_cancel = Arc::new(AtomicBool::new(false));
        self.ai_status = Some("Connecting...".to_owned());
        self.ai_rx = Some(ai::spawn_agent_turn(
            req,
            self.ai_cancel.clone(),
            ctx.clone(),
        ));
    }

    fn apply_ai_proposal(&mut self, msg_idx: usize, prop_idx: usize) {
        let Some(session) = self.ai_sessions.get_mut(self.active_ai_session) else {
            return;
        };
        let Some(msg) = session.messages.get_mut(msg_idx) else {
            return;
        };
        let Some(prop) = msg.proposals.get_mut(prop_idx) else {
            return;
        };
        let kind = prop.kind;
        let abs_path = prop.abs_path.clone();
        let new_content = prop.new_content.clone();
        let rel_path = prop.rel_path.clone();

        match kind {
            ProposalKind::EditFile => {
                if self.settings.guard.auto_snapshot {
                    let _ = vault::create_snapshot(
                        self.explorer.root.as_deref(),
                        &abs_path,
                        &rel_path,
                        "Auto-backup before AI edit",
                        self.settings.guard.max_snapshots,
                    );
                }
                if let Some(parent) = abs_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(err) = std::fs::write(&abs_path, &new_content) {
                    self.status_msg(format!("Failed to write {rel_path}: {err}"));
                    return;
                }
                prop.status = ProposalStatus::Applied;
                if let Some(tab_idx) = self
                    .tabs
                    .iter()
                    .position(|t| t.path.as_deref() == Some(abs_path.as_path()))
                {
                    let tab = &mut self.tabs[tab_idx];
                    tab.text = new_content;
                    tab.note_edit();
                    tab.mark_saved();
                    tab.cache.invalidate();
                    self.active = tab_idx;
                } else {
                    self.open_path(abs_path);
                }
                self.explorer.refresh();
                self.vault_snapshots = vault::list_snapshots(self.explorer.root.as_deref());
                self.status_msg(format!("Applied AI edit to {rel_path} (Vault snapshot saved)"));
            }
            ProposalKind::DeleteFile => {
                if self.settings.guard.auto_snapshot {
                    let _ = vault::create_snapshot(
                        self.explorer.root.as_deref(),
                        &abs_path,
                        &rel_path,
                        "Auto-backup before AI delete",
                        self.settings.guard.max_snapshots,
                    );
                }
                if abs_path.exists() {
                    if let Err(err) = std::fs::remove_file(&abs_path) {
                        self.status_msg(format!("Failed to delete {rel_path}: {err}"));
                        return;
                    }
                }
                prop.status = ProposalStatus::Applied;
                self.tabs.retain(|t| t.path.as_deref() != Some(abs_path.as_path()));
                self.active = self.active.min(self.tabs.len().saturating_sub(1));
                self.explorer.refresh();
                self.vault_snapshots = vault::list_snapshots(self.explorer.root.as_deref());
                self.status_msg(format!("Deleted {rel_path} (Vault snapshot saved)"));
            }
            ProposalKind::RunCommand => {
                let (ok, output) = ai::run_workspace_command(self.explorer.root.as_deref(), &new_content);
                prop.command_output = Some(output);
                prop.status = if ok {
                    ProposalStatus::Applied
                } else {
                    ProposalStatus::Failed
                };
                self.explorer.refresh();
                self.status_msg(if ok {
                    format!("Executed: {rel_path}")
                } else {
                    format!("Command failed: {rel_path}")
                });
            }
        }
    }

    fn revert_ai_proposal(&mut self, msg_idx: usize, prop_idx: usize) {
        let Some(session) = self.ai_sessions.get_mut(self.active_ai_session) else {
            return;
        };
        let Some(msg) = session.messages.get_mut(msg_idx) else {
            return;
        };
        let Some(prop) = msg.proposals.get_mut(prop_idx) else {
            return;
        };
        if prop.status != ProposalStatus::Applied {
            return;
        }
        let abs_path = prop.abs_path.clone();
        let rel_path = prop.rel_path.clone();
        let orig = prop.original_content.clone();

        match prop.kind {
            ProposalKind::EditFile | ProposalKind::DeleteFile => {
                if let Some(content) = orig {
                    if let Some(parent) = abs_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&abs_path, &content);
                    if let Some(tab) = self
                        .tabs
                        .iter_mut()
                        .find(|t| t.path.as_deref() == Some(abs_path.as_path()))
                    {
                        tab.text = content.replace("\r\n", "\n");
                        tab.note_edit();
                        tab.mark_saved();
                        tab.cache.invalidate();
                    }
                } else if abs_path.exists() {
                    let _ = std::fs::remove_file(&abs_path);
                    self.tabs.retain(|t| t.path.as_deref() != Some(abs_path.as_path()));
                    self.active = self.active.min(self.tabs.len().saturating_sub(1));
                }
                prop.status = ProposalStatus::Reverted;
                self.explorer.refresh();
                self.status_msg(format!("Reverted changes to {rel_path}"));
            }
            ProposalKind::RunCommand => {}
        }
    }

    fn rollback_to_message(&mut self, msg_idx: usize) {
        let Some(session) = self.ai_sessions.get(self.active_ai_session) else {
            return;
        };
        let total = session.messages.len();
        if msg_idx >= total {
            return;
        }
        // Revert every applied proposal from the end back down to msg_idx
        for m in (msg_idx..total).rev() {
            let p_len = self
                .ai_sessions
                .get(self.active_ai_session)
                .and_then(|s| s.messages.get(m))
                .map(|msg| msg.proposals.len())
                .unwrap_or(0);
            for p in (0..p_len).rev() {
                self.revert_ai_proposal(m, p);
            }
        }
        if let Some(session) = self.ai_sessions.get_mut(self.active_ai_session) {
            if let Some(user_msg) = session.messages.get(msg_idx) {
                if user_msg.role == "user" {
                    self.ai_input = user_msg.text.clone();
                }
            }
            session.messages.truncate(msg_idx);
        }
        self.status_msg("Rolled back conversation and reverted file changes");
    }

    fn ai_panel(&mut self, ctx: &egui::Context) {
        let theme = self.theme;
        let mut send_prompt: Option<String> = None;
        let mut apply_target: Option<(usize, usize)> = None;
        let mut reject_target: Option<(usize, usize)> = None;
        let mut revert_target: Option<(usize, usize)> = None;
        let mut approve_all_msg: Option<usize> = None;
        let mut reject_all_msg: Option<usize> = None;
        let mut revert_all_msg: Option<usize> = None;
        let mut rollback_target: Option<usize> = None;
        let mut open_diff_target: Option<(usize, usize)> = None;

        let max_ai_w = (ctx.screen_rect().width() * 0.45).clamp(300.0, 560.0);
        let cur_ai_w = self.settings.ai_panel_width.clamp(280.0, max_ai_w);
        self.settings.ai_panel_width = cur_ai_w;

        // Strictly locked exact_width + resizable(false) guarantees child content
        // (long code blocks, diffs, Arabic/English messages, dropdowns) can NEVER
        // randomly auto-expand the Chat panel! Manual resizing is handled explicitly
        // via the left-edge splitter handle below.
        let panel = egui::SidePanel::right("vcode-ai-panel")
            .resizable(false)
            .exact_width(cur_ai_w)
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .inner_margin(Margin::same(10)),
            )
            .show(ctx, |ui| {
                let panel_w = (cur_ai_w - 20.0).max(240.0);
                ui.set_min_width(panel_w);
                ui.set_max_width(panel_w);
                ui.set_clip_rect(ui.max_rect());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

                ui.horizontal(|ui| {
                    // VS Code-style "Chat" tab header
                    Frame::NONE
                        .fill(theme.bg)
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .corner_radius(CornerRadius {
                            nw: 5,
                            ne: 5,
                            sw: 0,
                            se: 0,
                        })
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Chat").strong().color(theme.active_text));
                        });

                    // Permission Mode Toggle (`Ask Approval` vs `Full Auto`)
                    let is_auto = self.settings.ai_permission == AiPermissionMode::FullAuto;
                    let perm_label = self.settings.ai_permission.label();
                    let perm_btn = Button::new(
                        RichText::new(perm_label).small().color(if is_auto {
                            Color32::WHITE
                        } else {
                            theme.dim
                        }),
                    )
                    .fill(if is_auto {
                        Color32::from_rgb(0x2E, 0xA0, 0x43)
                    } else {
                        theme.bg
                    })
                    .corner_radius(CornerRadius::same(4));
                    if ui
                        .add(perm_btn)
                        .on_hover_text("Toggle Agent Permissions: Ask Approval vs Full Auto")
                        .clicked()
                    {
                        self.settings.ai_permission = if is_auto {
                            AiPermissionMode::Ask
                        } else {
                            AiPermissionMode::FullAuto
                        };
                        self.settings.save();
                        self.status_msg(format!(
                            "AI Permission: {}",
                            self.settings.ai_permission.label()
                        ));
                    }

                    // Pin / Lock Chat Width Toggle
                    let locked = self.settings.ai_panel_locked;
                    let pin_btn = Button::new(
                        RichText::new(if locked { "Pinned" } else { "Pin" })
                            .small()
                            .color(if locked { Color32::WHITE } else { theme.dim }),
                    )
                    .fill(if locked { theme.accent } else { theme.bg })
                    .corner_radius(CornerRadius::same(4));
                    if ui
                        .add(pin_btn)
                        .on_hover_text(if locked {
                            "Chat panel width is locked (click to allow manual drag resize)"
                        } else {
                            "Lock chat panel width so it cannot be resized"
                        })
                        .clicked()
                    {
                        self.settings.ai_panel_locked = !locked;
                        self.settings.save();
                        self.status_msg(if self.settings.ai_panel_locked {
                            "Chat panel width locked"
                        } else {
                            "Chat panel width unlocked (drag left border to resize)"
                        });
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::small_icon_button(
                            ui,
                            SmallIcon::Close,
                            "Close Chat Panel (Ctrl+Shift+A)",
                            theme.dim,
                        ) {
                            self.settings.show_ai_panel = false;
                            self.settings.save();
                        }
                        if icons::small_icon_button(
                            ui,
                            SmallIcon::Sliders,
                            "Configure AI Providers",
                            if self.ai_config_open {
                                theme.accent
                            } else {
                                theme.dim
                            },
                        ) {
                            self.ai_config_open = !self.ai_config_open;
                        }
                        if icons::small_icon_button(
                            ui,
                            SmallIcon::Sessions,
                            "Chat Sessions",
                            if self.show_ai_sessions {
                                theme.accent
                            } else {
                                theme.dim
                            },
                        ) {
                            self.show_ai_sessions = !self.show_ai_sessions;
                        }
                        if icons::small_icon_button(ui, SmallIcon::Plus, "New Chat Session", theme.dim) {
                            self.ai_sessions.push(ChatSession::new(self.next_session_id));
                            self.next_session_id += 1;
                            self.active_ai_session = self.ai_sessions.len() - 1;
                            self.show_ai_sessions = false;
                        }
                    });
                });
                ui.separator();

                // VS Code-style Sessions drawer (toggleable)
                if self.show_ai_sessions {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Sessions").small().strong().color(theme.active_text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("+ New").clicked() {
                                self.ai_sessions.push(ChatSession::new(self.next_session_id));
                                self.next_session_id += 1;
                                self.active_ai_session = self.ai_sessions.len() - 1;
                                self.show_ai_sessions = false;
                            }
                        });
                    });
                    let mut remove_session: Option<usize> = None;
                    let mut switch_to: Option<usize> = None;
                    Frame::NONE
                        .fill(theme.bg)
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_max_width(panel_w - 16.0);
                            for (idx, sess) in self.ai_sessions.iter().enumerate() {
                                let selected = idx == self.active_ai_session;
                                ui.horizontal(|ui| {
                                    let title = arabic::shape_for_display(&sess.title);
                                    let resp = ui.add(
                                        egui::Button::selectable(
                                            selected,
                                            RichText::new(title).small().color(if selected {
                                                theme.active_text
                                            } else {
                                                theme.text
                                            }),
                                        )
                                        .truncate(),
                                    );
                                    if resp.clicked() {
                                        switch_to = Some(idx);
                                    }
                                    if self.ai_sessions.len() > 1 {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if icons::small_icon_button(ui, SmallIcon::Close, "Delete session", theme.dim) {
                                                remove_session = Some(idx);
                                            }
                                        });
                                    }
                                });
                            }
                        });
                    if let Some(idx) = switch_to {
                        self.active_ai_session = idx;
                        self.show_ai_sessions = false;
                    }
                    if let Some(idx) = remove_session {
                        if self.ai_sessions.len() > 1 {
                            self.ai_sessions.remove(idx);
                            self.active_ai_session = self.active_ai_session.min(self.ai_sessions.len() - 1);
                        }
                    }
                    ui.separator();
                }

                // Collapsible Provider Configuration (strictly type-specific fields + Save button)
                if self.ai_config_open {
                    ui.add_space(6.0);
                    let mut save_clicked = false;
                    let mut add_custom: Option<AiProviderKind> = None;
                    let mut remove_active = false;
                    let mut import_oc = false;
                    let field_w = (panel_w - 92.0).clamp(120.0, 440.0);

                    Frame::NONE
                        .fill(theme.bg)
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_max_width(panel_w - 20.0);
                            if let Some(profile) = self
                                .settings
                                .ai_profiles
                                .get_mut(self.settings.active_ai_profile)
                            {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [58.0, 22.0],
                                        egui::Label::new(RichText::new("Type").small().color(theme.dim)),
                                    );
                                    egui::ComboBox::from_id_salt("vcode-ai-kind")
                                        .selected_text(profile.kind.label())
                                        .width(field_w)
                                        .show_ui(ui, |ui| {
                                            for &k in AiProviderKind::ALL {
                                                if ui
                                                    .selectable_label(profile.kind == k, k.label())
                                                    .clicked()
                                                {
                                                    profile.kind = k;
                                                    match k {
                                                        AiProviderKind::DeepSeek => {
                                                            profile.base_url = "https://api.deepseek.com/v1".to_owned();
                                                            if profile.model.is_empty() {
                                                                profile.model = "deepseek-chat".to_owned();
                                                            }
                                                        }
                                                        AiProviderKind::OpenRouter => {
                                                            profile.base_url = "https://openrouter.ai/api/v1".to_owned();
                                                            if profile.model.is_empty() {
                                                                profile.model = "deepseek/deepseek-chat".to_owned();
                                                            }
                                                        }
                                                        AiProviderKind::AnthropicCompatible => {
                                                            if profile.base_url.is_empty() {
                                                                profile.base_url = "https://api.anthropic.com/v1".to_owned();
                                                            }
                                                        }
                                                        AiProviderKind::OpenAiCompatible => {
                                                            if profile.base_url.is_empty() {
                                                                profile.base_url = "https://api.openai.com/v1".to_owned();
                                                            }
                                                        }
                                                        AiProviderKind::SocketIo => {
                                                            if profile.base_url.is_empty() || profile.base_url.starts_with("http") {
                                                                profile.base_url = "socketio://localhost:3000".to_owned();
                                                            }
                                                        }
                                                        AiProviderKind::WebSocket => {
                                                            if profile.base_url.is_empty() || profile.base_url.starts_with("http") {
                                                                profile.base_url = "ws://localhost:8080".to_owned();
                                                            }
                                                        }
                                                        AiProviderKind::OpenCodeCli => {}
                                                    }
                                                }
                                            }
                                        });
                                });

                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [58.0, 22.0],
                                        egui::Label::new(RichText::new("Name").small().color(theme.dim)),
                                    );
                                    ui.add(TextEdit::singleline(&mut profile.name).desired_width(field_w));
                                });

                                match profile.kind {
                                    AiProviderKind::DeepSeek => {
                                        profile.base_url = "https://api.deepseek.com/v1".to_owned();
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("Model").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.model)
                                                    .hint_text("deepseek-chat")
                                                    .desired_width(field_w),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_space(64.0);
                                            for m in ["deepseek-chat", "deepseek-reasoner"] {
                                                if ui.small_button(m).clicked() {
                                                    profile.model = m.to_owned();
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("API Key").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.api_key)
                                                    .password(true)
                                                    .hint_text("sk-...")
                                                    .desired_width(field_w),
                                            );
                                        });
                                    }
                                    AiProviderKind::OpenRouter => {
                                        profile.base_url = "https://openrouter.ai/api/v1".to_owned();
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("Model").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.model)
                                                    .hint_text("deepseek/deepseek-chat")
                                                    .desired_width(field_w),
                                            );
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add_space(64.0);
                                            for m in [
                                                "deepseek/deepseek-chat",
                                                "anthropic/claude-sonnet-4",
                                                "openai/gpt-4o-mini",
                                            ] {
                                                if ui.small_button(m).clicked() {
                                                    profile.model = m.to_owned();
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("API Key").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.api_key)
                                                    .password(true)
                                                    .hint_text("sk-or-...")
                                                    .desired_width(field_w),
                                            );
                                        });
                                    }
                                    AiProviderKind::OpenAiCompatible
                                    | AiProviderKind::AnthropicCompatible
                                    | AiProviderKind::SocketIo
                                    | AiProviderKind::WebSocket => {
                                        let url_hint = match profile.kind {
                                            AiProviderKind::AnthropicCompatible => "https://api.anthropic.com/v1",
                                            AiProviderKind::SocketIo => "socketio://localhost:3000",
                                            AiProviderKind::WebSocket => "ws://localhost:8080",
                                            _ => "https://api.openai.com/v1 or http://localhost:11434/v1",
                                        };
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("Base URL").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.base_url)
                                                    .hint_text(url_hint)
                                                    .desired_width(field_w),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("Model").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.model)
                                                    .hint_text("model-id")
                                                    .desired_width(field_w),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [58.0, 22.0],
                                                egui::Label::new(RichText::new("API Key").small().color(theme.dim)),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut profile.api_key)
                                                    .password(true)
                                                    .hint_text("sk-... (optional for local)")
                                                    .desired_width(field_w),
                                            );
                                        });
                                    }
                                    AiProviderKind::OpenCodeCli => {
                                        ui.label(
                                            RichText::new("Runs local `opencode` CLI directly on your workspace.")
                                                .small()
                                                .color(theme.dim),
                                        );
                                    }
                                }
                            }

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Save").small().strong().color(Color32::WHITE),
                                        )
                                        .fill(theme.accent),
                                    )
                                    .clicked()
                                {
                                    save_clicked = true;
                                }
                                if ui.small_button("+ OpenAI").clicked() {
                                    add_custom = Some(AiProviderKind::OpenAiCompatible);
                                }
                                if ui.small_button("+ Anthropic").clicked() {
                                    add_custom = Some(AiProviderKind::AnthropicCompatible);
                                }
                                if ui.small_button("Import OpenCode").clicked() {
                                    import_oc = true;
                                }
                                if self.settings.ai_profiles.len() > 1
                                    && ui
                                        .add(Button::new(
                                            RichText::new("Delete")
                                                .small()
                                                .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                                        ))
                                        .clicked()
                                {
                                    remove_active = true;
                                }
                            });
                        });

                    if let Some(kind) = add_custom {
                        let p = match kind {
                            AiProviderKind::AnthropicCompatible => AiProfile {
                                name: "Custom Anthropic".to_owned(),
                                kind,
                                base_url: "https://api.anthropic.com/v1".to_owned(),
                                model: "claude-sonnet-4-20250514".to_owned(),
                                api_key: String::new(),
                            },
                            _ => AiProfile {
                                name: "Custom OpenAI".to_owned(),
                                kind: AiProviderKind::OpenAiCompatible,
                                base_url: "http://localhost:11434/v1".to_owned(),
                                model: "qwen2.5-coder".to_owned(),
                                api_key: String::new(),
                            },
                        };
                        self.settings.ai_profiles.push(p);
                        self.settings.active_ai_profile = self.settings.ai_profiles.len() - 1;
                        self.settings.save();
                    }
                    if import_oc {
                        let imported = ai::import_opencode_profiles();
                        if imported.is_empty() {
                            self.status_msg("No provider entries found in ~/.config/opencode/opencode.json");
                        } else {
                            let count = imported.len();
                            self.settings.ai_profiles.extend(imported);
                            self.settings.active_ai_profile = self.settings.ai_profiles.len() - 1;
                            self.settings.save();
                            self.status_msg(format!("Imported {count} OpenCode provider(s)"));
                        }
                    }
                    if remove_active && self.settings.ai_profiles.len() > 1 {
                        self.settings.ai_profiles.remove(self.settings.active_ai_profile);
                        self.settings.active_ai_profile = self
                            .settings
                            .active_ai_profile
                            .min(self.settings.ai_profiles.len() - 1);
                        self.settings.save();
                        self.status_msg("Deleted AI profile");
                    }
                    if save_clicked {
                        self.settings.save();
                        self.status_msg("Saved AI profile");
                        self.ai_config_open = false;
                    }
                }

                // Quick workspace actions (VS Code Chat-style)
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let busy = self.ai_rx.is_some();
                    if ui
                        .add_enabled(!busy, Button::new(RichText::new("Analyze Project").small()))
                        .clicked()
                    {
                        send_prompt = Some(
                            "Analyze this project structure, architecture, and key files. Read important files if needed and give a concise summary.".to_owned(),
                        );
                    }
                    if ui
                        .add_enabled(!busy, Button::new(RichText::new("Explain File").small()))
                        .clicked()
                    {
                        send_prompt = Some(
                            "Explain the currently open file clearly and highlight any potential bugs or improvements.".to_owned(),
                        );
                    }
                    if ui
                        .add_enabled(!busy, Button::new(RichText::new("Fix & Diff").small()))
                        .clicked()
                    {
                        send_prompt = Some(
                            "Review the currently open file for bugs or quality improvements and propose exact changes using <file_edit>.".to_owned(),
                        );
                    }
                });
                ui.separator();

                // Chat transcript + live streaming bubble + Diff cards
                let input_area_h = 112.0;
                let scroll_h = (ui.available_height() - input_area_h).max(120.0);
                let active_msgs = self
                    .ai_sessions
                    .get(self.active_ai_session)
                    .map(|s| s.messages.as_slice())
                    .unwrap_or(&[]);

                ScrollArea::vertical()
                    .id_salt("vcode-ai-chat-scroll")
                    .max_width(panel_w)
                    .max_height(scroll_h)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(panel_w);
                        if active_msgs.is_empty() && self.ai_streaming_buf.is_empty() {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("Ask vcode AI to analyze your project, read files, or propose edits with live diffs.")
                                    .small()
                                    .color(theme.dim),
                            );
                        }
                        for (m_idx, msg) in active_msgs.iter().enumerate() {
                            let (badge, badge_color) = match msg.role.as_str() {
                                "user" => ("You", theme.accent),
                                "assistant" => ("Agent", Color32::from_rgb(0x2E, 0xA0, 0x43)),
                                _ => ("System", Color32::from_rgb(0xF8, 0x51, 0x49)),
                            };
                            let bubble_w = (panel_w - 28.0).max(160.0);
                            Frame::NONE
                                .fill(if msg.role == "user" {
                                    theme.current_line
                                } else {
                                    theme.bg
                                })
                                .stroke(Stroke::new(1.0_f32, theme.border))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(bubble_w);
                                    ui.set_max_width(bubble_w);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(badge).small().strong().color(badge_color));
                                        if msg.role == "user" && self.ai_rx.is_none() {
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new("Rollback")
                                                                .small()
                                                                .color(theme.dim),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text("Revert changes and rewind to this message")
                                                    .clicked()
                                                {
                                                    rollback_target = Some(m_idx);
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(4.0);
                                    // Detailed IDE-style Agent Steps timeline (open by default so user sees every step!)
                                    if !msg.steps.is_empty() {
                                        egui::CollapsingHeader::new(
                                            RichText::new(format!(
                                                "Execution Timeline — {} step(s)",
                                                msg.steps.len()
                                            ))
                                            .small()
                                            .strong()
                                            .color(theme.accent),
                                        )
                                        .id_salt(("ai-steps", m_idx))
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            for st in &msg.steps {
                                                render_agent_step_row(ui, st, theme);
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                    for (s_idx, seg) in ai::parse_message_segments(&msg.text).into_iter().enumerate() {
                                        match seg {
                                            MessageSegment::Heading(h) => {
                                                ui.add_space(3.0);
                                                render_bidi_text(ui, &h, theme.active_text, true);
                                            }
                                            MessageSegment::Paragraph(p) => {
                                                render_bidi_text(ui, &p, theme.text, false);
                                            }
                                            MessageSegment::CodeBlock { lang, code } => {
                                                ui.add_space(4.0);
                                                let code_bg = if theme.dark {
                                                    Color32::from_rgb(0x14, 0x14, 0x14)
                                                } else {
                                                    theme.panel
                                                };
                                                Frame::NONE
                                                    .fill(code_bg)
                                                    .stroke(Stroke::new(1.0_f32, theme.border))
                                                    .corner_radius(CornerRadius::same(5))
                                                    .inner_margin(Margin::same(8))
                                                    .show(ui, |ui| {
                                                        ui.set_max_width((bubble_w - 16.0).max(120.0));
                                                        ui.horizontal(|ui| {
                                                            let tag = if lang.is_empty() { "code" } else { &lang };
                                                            ui.label(
                                                                RichText::new(tag)
                                                                    .small()
                                                                    .monospace()
                                                                    .color(theme.dim),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(Align::Center),
                                                                |ui| {
                                                                    if ui.small_button("Copy").clicked() {
                                                                        ui.ctx().copy_text(code.clone());
                                                                    }
                                                                },
                                                            );
                                                        });
                                                        ui.separator();
                                                        ScrollArea::horizontal()
                                                            .id_salt(("ai-code", m_idx, s_idx))
                                                            .max_width((bubble_w - 20.0).max(120.0))
                                                            .show(ui, |ui| {
                                                                let display_code =
                                                                    arabic::shape_code_preserving_ltr(&code);
                                                                ui.label(
                                                                    RichText::new(display_code)
                                                                        .small()
                                                                        .monospace()
                                                                        .color(theme.text),
                                                                );
                                                            });
                                                    });
                                                ui.add_space(4.0);
                                            }
                                        }
                                    }

                                    // Batch Changes Bar: Approve All / Reject All / Undo All
                                    if !msg.proposals.is_empty() {
                                        let pending_count = msg
                                            .proposals
                                            .iter()
                                            .filter(|p| p.status == ProposalStatus::Pending)
                                            .count();
                                        let applied_count = msg
                                            .proposals
                                            .iter()
                                            .filter(|p| {
                                                p.status == ProposalStatus::Applied
                                                    && p.kind != ProposalKind::RunCommand
                                            })
                                            .count();
                                        let total_add: usize =
                                            msg.proposals.iter().map(|p| p.added).sum();
                                        let total_rem: usize =
                                            msg.proposals.iter().map(|p| p.removed).sum();

                                        ui.add_space(6.0);
                                        Frame::NONE
                                            .fill(theme.current_line)
                                            .stroke(Stroke::new(1.0_f32, theme.accent))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(Margin::symmetric(8, 6))
                                            .show(ui, |ui| {
                                                ui.set_max_width((bubble_w - 16.0).max(120.0));
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} Action(s)  +{total_add} -{total_rem}",
                                                            msg.proposals.len()
                                                        ))
                                                        .small()
                                                        .strong()
                                                        .color(theme.active_text),
                                                    );
                                                    if pending_count > 0 {
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new(format!(
                                                                        "Approve All ({pending_count})"
                                                                    ))
                                                                    .small()
                                                                    .strong()
                                                                    .color(Color32::WHITE),
                                                                )
                                                                .fill(Color32::from_rgb(0x2E, 0xA0, 0x43)),
                                                            )
                                                            .on_hover_text(
                                                                "Apply all safe pending proposals (auto-saved to Vault)",
                                                            )
                                                            .clicked()
                                                        {
                                                            approve_all_msg = Some(m_idx);
                                                        }
                                                        if ui.small_button("Reject All").clicked() {
                                                            reject_all_msg = Some(m_idx);
                                                        }
                                                    }
                                                    if applied_count > 0
                                                        && ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new(format!(
                                                                        "Undo All ({applied_count})"
                                                                    ))
                                                                    .small()
                                                                    .strong()
                                                                    .color(Color32::WHITE),
                                                                )
                                                                .fill(Color32::from_rgb(0xC4, 0x2B, 0x1C)),
                                                            )
                                                            .on_hover_text(
                                                                "Revert all modified files in this message back to their pre-edit state",
                                                            )
                                                            .clicked()
                                                    {
                                                        revert_all_msg = Some(m_idx);
                                                    }
                                                });
                                            });
                                    }

                                    // Render VS Code-style Diff / Delete / Command cards
                                    for (p_idx, prop) in msg.proposals.iter().enumerate() {
                                        ui.add_space(6.0);
                                        let card_border = match prop.kind {
                                            ProposalKind::DeleteFile => Color32::from_rgb(0xF8, 0x51, 0x49),
                                            ProposalKind::RunCommand => theme.accent,
                                            ProposalKind::EditFile => theme.border,
                                        };
                                        Frame::NONE
                                            .fill(theme.panel)
                                            .stroke(Stroke::new(1.0_f32, card_border))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(Margin::same(8))
                                            .show(ui, |ui| {
                                                ui.set_max_width((bubble_w - 16.0).max(120.0));
                                                ui.horizontal_wrapped(|ui| {
                                                    let kind_badge = match prop.kind {
                                                        ProposalKind::EditFile if prop.is_new_file => ("NEW", theme.accent),
                                                        ProposalKind::EditFile => ("EDIT", Color32::from_rgb(0xE2, 0xC0, 0x8D)),
                                                        ProposalKind::DeleteFile => ("DELETE", Color32::from_rgb(0xF8, 0x51, 0x49)),
                                                        ProposalKind::RunCommand => ("CMD", theme.accent),
                                                    };
                                                    ui.label(
                                                        RichText::new(kind_badge.0)
                                                            .small()
                                                            .strong()
                                                            .color(kind_badge.1),
                                                    );
                                                    if ui
                                                        .add(
                                                            Button::new(
                                                                RichText::new(&prop.rel_path)
                                                                    .small()
                                                                    .monospace()
                                                                    .color(Color32::from_rgb(0xE2, 0xC0, 0x8D)),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .on_hover_text("Click to open full Diff View in editor")
                                                        .clicked()
                                                    {
                                                        open_diff_target = Some((m_idx, p_idx));
                                                    }
                                                    if prop.kind == ProposalKind::EditFile {
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new(format!(
                                                                        "+{} -{}",
                                                                        prop.added, prop.removed
                                                                    ))
                                                                    .small()
                                                                    .strong()
                                                                    .color(Color32::from_rgb(0x3F, 0xB9, 0x50)),
                                                                )
                                                                .frame(false),
                                                            )
                                                            .on_hover_text("Click to inspect full Diff in editor")
                                                            .clicked()
                                                        {
                                                            open_diff_target = Some((m_idx, p_idx));
                                                        }
                                                        let (guard_txt, guard_col) = match prop.safety.level {
                                                            SafetyLevel::Safe => (
                                                                "SAFE",
                                                                Color32::from_rgb(0x3F, 0xB9, 0x50),
                                                            ),
                                                            SafetyLevel::Warning => (
                                                                "WARN",
                                                                Color32::from_rgb(0xF5, 0xB8, 0x2E),
                                                            ),
                                                            SafetyLevel::Blocked => (
                                                                "BLOCKED",
                                                                Color32::from_rgb(0xF8, 0x51, 0x49),
                                                            ),
                                                        };
                                                        ui.label(
                                                            RichText::new(guard_txt)
                                                                .small()
                                                                .strong()
                                                                .color(guard_col),
                                                        );
                                                    }
                                                });

                                                if !prop.safety.reasons.is_empty() {
                                                    let warn_col = if prop.safety.is_blocked() {
                                                        Color32::from_rgb(0xF8, 0x51, 0x49)
                                                    } else {
                                                        Color32::from_rgb(0xF5, 0xB8, 0x2E)
                                                    };
                                                    Frame::NONE
                                                        .fill(Color32::from_rgb(0x2B, 0x1D, 0x1E))
                                                        .stroke(Stroke::new(1.0_f32, warn_col))
                                                        .corner_radius(CornerRadius::same(4))
                                                        .inner_margin(Margin::same(6))
                                                        .show(ui, |ui| {
                                                            for r in &prop.safety.reasons {
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(format!("! {r}"))
                                                                            .small()
                                                                            .color(warn_col),
                                                                    )
                                                                    .wrap(),
                                                                );
                                                            }
                                                        });
                                                }

                                                if !prop.diff.is_empty() {
                                                    ui.add_space(4.0);
                                                    let hunks = ai::focused_diff_hunks(&prop.diff, 2, 80);
                                                    ScrollArea::both()
                                                        .id_salt(("ai-diff", m_idx, p_idx))
                                                        .max_width((bubble_w - 22.0).max(120.0))
                                                        .max_height(180.0)
                                                        .show(ui, |ui| {
                                                            for entry in hunks {
                                                                let Some(line) = entry else {
                                                                    ui.label(
                                                                        RichText::new("   ⋯")
                                                                            .small()
                                                                            .monospace()
                                                                            .color(theme.dim),
                                                                    );
                                                                    continue;
                                                                };
                                                                let (prefix, fg, row_bg) = match line.kind {
                                                                    DiffKind::Added => (
                                                                        "+",
                                                                        Color32::from_rgb(0x3F, 0xB9, 0x50),
                                                                        Color32::from_rgb(0x1B, 0x3A, 0x24),
                                                                    ),
                                                                    DiffKind::Removed => (
                                                                        "-",
                                                                        Color32::from_rgb(0xF8, 0x51, 0x49),
                                                                        Color32::from_rgb(0x3D, 0x1B, 0x1E),
                                                                    ),
                                                                    DiffKind::Context => {
                                                                        (" ", theme.dim, Color32::TRANSPARENT)
                                                                    }
                                                                };
                                                                let old_s = line
                                                                    .old_line
                                                                    .map(|n| format!("{n:>3}"))
                                                                    .unwrap_or_else(|| "   ".to_owned());
                                                                let new_s = line
                                                                    .new_line
                                                                    .map(|n| format!("{n:>3}"))
                                                                    .unwrap_or_else(|| "   ".to_owned());
                                                                Frame::NONE
                                                                    .fill(row_bg)
                                                                    .inner_margin(Margin::symmetric(4, 1))
                                                                    .show(ui, |ui| {
                                                                        ui.horizontal(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 5.0;
                                                                            ui.label(
                                                                                RichText::new(format!("{old_s} {new_s}"))
                                                                                    .small()
                                                                                    .monospace()
                                                                                    .color(theme.dim),
                                                                            );
                                                                            let shaped_ln =
                                                                                arabic::shape_code_preserving_ltr(&line.text);
                                                                            ui.label(
                                                                                RichText::new(format!(
                                                                                    "{prefix} {shaped_ln}"
                                                                                ))
                                                                                .small()
                                                                                .monospace()
                                                                                .color(fg),
                                                                            );
                                                                        });
                                                                    });
                                                            }
                                                        });
                                                }

                                                if let Some(out) = &prop.command_output {
                                                    ui.add_space(4.0);
                                                    Frame::NONE
                                                        .fill(Color32::from_rgb(0x14, 0x14, 0x14))
                                                        .inner_margin(Margin::same(6))
                                                        .show(ui, |ui| {
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(out)
                                                                        .small()
                                                                        .monospace()
                                                                        .color(theme.text),
                                                                )
                                                                .wrap(),
                                                            );
                                                        });
                                                }

                                                ui.add_space(6.0);
                                                ui.horizontal(|ui| match prop.status {
                                                    ProposalStatus::Pending => {
                                                        let approve_label = match prop.kind {
                                                            ProposalKind::EditFile if prop.safety.is_blocked() => {
                                                                "Force Apply (Override)"
                                                            }
                                                            ProposalKind::EditFile => "Approve & Apply",
                                                            ProposalKind::DeleteFile => "Approve Delete",
                                                            ProposalKind::RunCommand => "Run (Approve)",
                                                        };
                                                        let btn_fill = if prop.kind == ProposalKind::DeleteFile
                                                            || prop.safety.is_blocked()
                                                        {
                                                            Color32::from_rgb(0xC4, 0x2B, 0x1C)
                                                        } else {
                                                            theme.accent
                                                        };
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new(approve_label)
                                                                        .small()
                                                                        .strong()
                                                                        .color(Color32::WHITE),
                                                                )
                                                                .fill(btn_fill),
                                                            )
                                                            .clicked()
                                                        {
                                                            apply_target = Some((m_idx, p_idx));
                                                        }
                                                        if ui.small_button("Reject").clicked() {
                                                            reject_target = Some((m_idx, p_idx));
                                                        }
                                                        if prop.kind == ProposalKind::EditFile
                                                            && ui.small_button("Full Diff").clicked()
                                                        {
                                                            open_diff_target = Some((m_idx, p_idx));
                                                        }
                                                    }
                                                    ProposalStatus::Applied => {
                                                        ui.label(
                                                            RichText::new("✓ Applied")
                                                                .small()
                                                                .strong()
                                                                .color(Color32::from_rgb(0x3F, 0xB9, 0x50)),
                                                        );
                                                        if prop.kind != ProposalKind::RunCommand
                                                            && ui.small_button("↶ Undo").clicked()
                                                        {
                                                            revert_target = Some((m_idx, p_idx));
                                                        }
                                                        if prop.kind == ProposalKind::EditFile
                                                            && ui.small_button("Full Diff").clicked()
                                                        {
                                                            open_diff_target = Some((m_idx, p_idx));
                                                        }
                                                    }
                                                    ProposalStatus::Failed => {
                                                        ui.label(
                                                            RichText::new("✕ Failed")
                                                                .small()
                                                                .strong()
                                                                .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                                                        );
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new("Auto-Fix (Use Vault & Patch)")
                                                                        .small()
                                                                        .color(Color32::WHITE),
                                                                )
                                                                .fill(theme.accent),
                                                            )
                                                            .clicked()
                                                        {
                                                            let err_out = prop
                                                                .command_output
                                                                .as_deref()
                                                                .unwrap_or("Operation failed");
                                                            send_prompt = Some(format!(
                                                                "The command `{}` failed with this error:\n```\n{}\n```\nUse `<list_snapshots />`, `<read_cache />`, or `<read_file>` to inspect the base code and apply a clean surgical `<patch_file>` fix.",
                                                                prop.rel_path, err_out
                                                            ));
                                                        }
                                                        if ui.small_button("↶ Rollback Turn").clicked() {
                                                            revert_all_msg = Some(m_idx);
                                                        }
                                                    }
                                                    ProposalStatus::Rejected => {
                                                        ui.label(
                                                            RichText::new("Rejected")
                                                                .small()
                                                                .color(theme.dim),
                                                        );
                                                    }
                                                    ProposalStatus::Reverted => {
                                                        ui.label(
                                                            RichText::new("Reverted")
                                                                .small()
                                                                .color(Color32::from_rgb(0xE2, 0xC0, 0x8D)),
                                                        );
                                                    }
                                                });
                                            });
                                    }
                                });
                            ui.add_space(6.0);
                        }

                        // Live streaming assistant response bubble (structured steps + clean prose)
                        if !self.ai_streaming_buf.is_empty()
                            || !self.ai_live_steps.is_empty()
                            || self.ai_status.is_some()
                        {
                            let bubble_w = (panel_w - 28.0).max(160.0);
                            Frame::NONE
                                .fill(theme.bg)
                                .stroke(Stroke::new(1.0_f32, theme.accent))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(bubble_w);
                                    ui.set_max_width(bubble_w);
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        let status_text = self
                                            .ai_status
                                            .as_deref()
                                            .unwrap_or("جاري العمل...");
                                        ui.label(
                                            RichText::new(arabic::shape_for_display(status_text))
                                                .small()
                                                .strong()
                                                .color(theme.accent),
                                        );
                                    });
                                    if !self.ai_live_steps.is_empty() {
                                        ui.add_space(4.0);
                                        Frame::NONE
                                            .fill(theme.panel)
                                            .stroke(Stroke::new(1.0_f32, theme.border))
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(Margin::same(6))
                                            .show(ui, |ui| {
                                                for st in self.ai_live_steps.iter().rev().take(8).rev() {
                                                    render_agent_step_row(ui, st, theme);
                                                }
                                            });
                                    }
                                    let clean_stream =
                                        ai::strip_tool_tags_for_display(&self.ai_streaming_buf);
                                    if !clean_stream.is_empty() {
                                        ui.add_space(4.0);
                                        for (s_idx, seg) in
                                            ai::parse_message_segments(&clean_stream)
                                                .into_iter()
                                                .enumerate()
                                        {
                                            match seg {
                                                MessageSegment::Heading(h) => {
                                                    render_bidi_text(
                                                        ui,
                                                        &h,
                                                        theme.active_text,
                                                        true,
                                                    );
                                                }
                                                MessageSegment::Paragraph(p) => {
                                                    render_bidi_text(ui, &p, theme.text, false);
                                                }
                                                MessageSegment::CodeBlock { lang, code } => {
                                                    let code_bg = if theme.dark {
                                                        Color32::from_rgb(0x14, 0x14, 0x14)
                                                    } else {
                                                        theme.panel
                                                    };
                                                    Frame::NONE
                                                        .fill(code_bg)
                                                        .stroke(Stroke::new(1.0_f32, theme.border))
                                                        .corner_radius(CornerRadius::same(5))
                                                        .inner_margin(Margin::same(8))
                                                        .show(ui, |ui| {
                                                            ui.set_max_width(
                                                                (bubble_w - 16.0).max(120.0),
                                                            );
                                                            let tag = if lang.is_empty() {
                                                                "code"
                                                            } else {
                                                                &lang
                                                            };
                                                            ui.label(
                                                                RichText::new(tag)
                                                                    .small()
                                                                    .monospace()
                                                                    .color(theme.dim),
                                                            );
                                                            ui.separator();
                                                            ScrollArea::horizontal()
                                                                .id_salt(("ai-stream-code", s_idx))
                                                                .max_width(
                                                                    (bubble_w - 20.0).max(120.0),
                                                                )
                                                                .show(ui, |ui| {
                                                                    let display_code =
                                                                        arabic::shape_code_preserving_ltr(&code);
                                                                    ui.label(
                                                                        RichText::new(display_code)
                                                                            .small()
                                                                            .monospace()
                                                                            .color(theme.text),
                                                                    );
                                                                });
                                                        });
                                                }
                                            }
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                        }
                    });

                ui.add_space(6.0);
                // VS Code / Cursor-style Composer Box with File:Line Tag Chips & Model Picker
                let busy = self.ai_rx.is_some();
                let mut fetch_or_free = false;
                let mut remove_chip_idx: Option<usize> = None;
                let mut jump_chip: Option<(Option<PathBuf>, usize)> = None;
                let mut attach_active_file = false;
                let composer_border = if busy { theme.accent } else { theme.border };

                Frame::NONE
                    .fill(theme.bg)
                    .stroke(Stroke::new(1.0_f32, composer_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_max_width(panel_w - 16.0);

                        // Attached File + Line-Range Tag Chips (`service-worker.js  L2-L4  ×`)
                        if !self.ai_attachments.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                                for (idx, chip) in self.ai_attachments.iter().enumerate() {
                                    let badge = chip.line_badge();
                                    let preview = if chip.code.chars().count() > 260 {
                                        format!(
                                            "{}\n({})\n\n{}...",
                                            chip.rel_path,
                                            badge,
                                            chip.code.chars().take(260).collect::<String>()
                                        )
                                    } else {
                                        format!("{}\n({})\n\n{}", chip.rel_path, badge, chip.code)
                                    };
                                    Frame::NONE
                                        .fill(theme.panel)
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(
                                                theme.accent.r(),
                                                theme.accent.g(),
                                                theme.accent.b(),
                                                120,
                                            ),
                                        ))
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::symmetric(6, 3))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                let icon_path = chip
                                                    .full_path
                                                    .as_deref()
                                                    .unwrap_or_else(|| Path::new(&chip.file_name));
                                                icons::paint_tree_icon(
                                                    ui, icon_path, false, false, theme.dim,
                                                );
                                                let tag_resp = ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(&chip.file_name)
                                                                .small()
                                                                .strong()
                                                                .color(theme.active_text),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text(&preview);
                                                if tag_resp.clicked() {
                                                    jump_chip =
                                                        Some((chip.full_path.clone(), chip.start_line));
                                                }
                                                ui.label(
                                                    RichText::new(&badge)
                                                        .small()
                                                        .monospace()
                                                        .strong()
                                                        .color(theme.accent),
                                                )
                                                .on_hover_text(&preview);
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new("×")
                                                                .small()
                                                                .color(theme.dim),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text("Remove attachment")
                                                    .clicked()
                                                {
                                                    remove_chip_idx = Some(idx);
                                                }
                                            });
                                        });
                                }
                            });
                            ui.add_space(6.0);
                        }

                        let mut input_layouter =
                            |ui: &Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                                arabic_input_galley(ui, buf.as_str(), wrap_width, theme.text)
                            };
                        let resp = ui.add(
                            TextEdit::multiline(&mut self.ai_input)
                                .frame(false)
                                .desired_rows(2)
                                .desired_width((panel_w - 20.0).max(140.0))
                                .layouter(&mut input_layouter)
                                .hint_text("Chat with vcode AI... (Ctrl+Enter to send)"),
                        );
                        if self.focus_ai_input {
                            resp.request_focus();
                            self.focus_ai_input = false;
                        }
                        let ctrl_enter = resp.has_focus()
                            && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
                        let has_payload =
                            !self.ai_input.trim().is_empty() || !self.ai_attachments.is_empty();
                        if ctrl_enter && !busy && has_payload {
                            send_prompt = Some(std::mem::take(&mut self.ai_input));
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            // `+` Quick context actions menu
                            ui.menu_button("+", |ui| {
                                if ui.button("Attach Active File").clicked() {
                                    attach_active_file = true;
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("Analyze Project").clicked() {
                                    send_prompt = Some(
                                        "Analyze this project structure, architecture, and key files concisely.".to_owned(),
                                    );
                                    ui.close();
                                }
                                if ui.button("Explain Active File").clicked() {
                                    send_prompt = Some(
                                        "Explain the currently open file and highlight any potential bugs.".to_owned(),
                                    );
                                    ui.close();
                                }
                                if ui.button("Review & Propose Diff").clicked() {
                                    send_prompt = Some(
                                        "Review the currently open file and propose exact improvements using <file_edit>.".to_owned(),
                                    );
                                    ui.close();
                                }
                            });

                            // Inline Provider + Model Picker (strictly truncated so panel never stretches)
                            let active_prof = self
                                .settings
                                .ai_profiles
                                .get(self.settings.active_ai_profile)
                                .cloned()
                                .unwrap_or_default();
                            let short_model = active_prof
                                .model
                                .rsplit('/')
                                .next()
                                .unwrap_or(&active_prof.model);
                            let raw_label = if active_prof.kind == AiProviderKind::OpenCodeCli {
                                active_prof.name.clone()
                            } else {
                                format!("{} | {}", active_prof.name, short_model)
                            };
                            let picker_label: String = if raw_label.chars().count() > 22 {
                                format!("{}...", raw_label.chars().take(19).collect::<String>())
                            } else {
                                raw_label
                            };
                            let picker_w = (panel_w - 92.0).clamp(110.0, 260.0);
                            egui::ComboBox::from_id_salt("vcode-composer-model-picker")
                                .selected_text(RichText::new(picker_label).small())
                                .truncate()
                                .width(picker_w)
                                .show_ui(ui, |ui| {
                                    ui.label(RichText::new("Providers").small().strong().color(theme.dim));
                                    for (i, p) in self.settings.ai_profiles.iter().enumerate() {
                                        let label = format!("{} ({})", p.name, p.kind.label());
                                        if ui
                                            .selectable_label(i == self.settings.active_ai_profile, label)
                                            .clicked()
                                        {
                                            self.settings.active_ai_profile = i;
                                            self.settings.save();
                                        }
                                    }

                                    // Show OpenRouter Free Models directly when OpenRouter is selected!
                                    if active_prof.kind == AiProviderKind::OpenRouter {
                                        ui.separator();
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("OpenRouter Free Models")
                                                    .small()
                                                    .strong()
                                                    .color(Color32::from_rgb(0x3F, 0xB9, 0x50)),
                                            );
                                            if ui.small_button("Refresh").clicked() {
                                                fetch_or_free = true;
                                            }
                                        });
                                        let free_list = self.openrouter_free_models.clone();
                                        for m in free_list.iter().take(25) {
                                            let selected = active_prof.model == *m;
                                            if ui.selectable_label(selected, RichText::new(m).small()).clicked() {
                                                if let Some(p) = self
                                                    .settings
                                                    .ai_profiles
                                                    .get_mut(self.settings.active_ai_profile)
                                                {
                                                    p.model = m.clone();
                                                    self.settings.save();
                                                }
                                            }
                                        }
                                    } else if active_prof.kind == AiProviderKind::DeepSeek {
                                        ui.separator();
                                        ui.label(RichText::new("DeepSeek Models").small().strong().color(theme.dim));
                                        for m in ["deepseek-chat", "deepseek-reasoner"] {
                                            if ui
                                                .selectable_label(active_prof.model == m, RichText::new(m).small())
                                                .clicked()
                                            {
                                                if let Some(p) = self
                                                    .settings
                                                    .ai_profiles
                                                    .get_mut(self.settings.active_ai_profile)
                                                {
                                                    p.model = m.to_owned();
                                                    self.settings.save();
                                                }
                                            }
                                        }
                                    }
                                });

                            // Right-aligned Send Arrow `↑` or Stop Square `■`
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if busy {
                                    if icons::small_icon_button(
                                        ui,
                                        SmallIcon::StopSquare,
                                        "Stop generating",
                                        Color32::from_rgb(0xF8, 0x51, 0x49),
                                    ) {
                                        self.ai_cancel.store(true, Ordering::Relaxed);
                                    }
                                } else {
                                    let can_send = !self.ai_input.trim().is_empty()
                                        || !self.ai_attachments.is_empty();
                                    let arrow_color = if can_send { theme.accent } else { theme.dim };
                                    if icons::small_icon_button(
                                        ui,
                                        SmallIcon::SendArrow,
                                        "Send (Ctrl+Enter)",
                                        arrow_color,
                                    ) && can_send
                                    {
                                        send_prompt = Some(std::mem::take(&mut self.ai_input));
                                    }
                                }
                            });
                        });
                    });

                if let Some(idx) = remove_chip_idx {
                    if idx < self.ai_attachments.len() {
                        self.ai_attachments.remove(idx);
                    }
                }
                if let Some((path_opt, line)) = jump_chip {
                    if let Some(p) = path_opt {
                        self.open_path(p);
                    }
                    self.jump_to_line(line);
                }
                if attach_active_file {
                    if let Some(tab) = self.tabs.get(self.active) {
                        let file_name = tab.display_name().to_owned();
                        let full_path = tab.path.clone();
                        let rel_path = full_path
                            .as_deref()
                            .and_then(|p| {
                                self.explorer
                                    .root
                                    .as_deref()
                                    .and_then(|r| p.strip_prefix(r).ok())
                            })
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| file_name.clone());
                        let total = editor::line_count(&tab.text).max(1);
                        let code: String = tab.text.chars().take(12_000).collect();
                        self.ai_attachments.retain(|c| {
                            !(c.file_name == file_name
                                && c.start_line == 1
                                && c.end_line == total)
                        });
                        self.ai_attachments.push(AiContextChip {
                            file_name,
                            rel_path,
                            full_path,
                            start_line: 1,
                            end_line: total,
                            code,
                        });
                        self.focus_ai_input = true;
                    }
                }

                if fetch_or_free && self.or_models_rx.is_none() {
                    self.status_msg("Fetching free models from OpenRouter...");
                    self.or_models_rx = Some(ai::spawn_fetch_openrouter_free_models(ctx.clone()));
                }
            });

        // Explicit manual left-edge resize handle (ONLY changes width when the user drags it!)
        let panel_rect = panel.response.rect;
        if !self.settings.ai_panel_locked {
            let handle_rect = egui::Rect::from_min_max(
                egui::pos2(panel_rect.left() - 3.0, panel_rect.top()),
                egui::pos2(panel_rect.left() + 4.0, panel_rect.bottom()),
            );
            egui::Area::new(egui::Id::new("vcode-ai-resize-handle"))
                .order(egui::Order::Foreground)
                .fixed_pos(handle_rect.min)
                .show(ctx, |ui| {
                    let (_, resp) = ui.allocate_exact_size(
                        handle_rect.size(),
                        egui::Sense::click_and_drag(),
                    );
                    if resp.hovered() || resp.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        ui.painter().line_segment(
                            [
                                egui::pos2(panel_rect.left(), panel_rect.top()),
                                egui::pos2(panel_rect.left(), panel_rect.bottom()),
                            ],
                            Stroke::new(2.0_f32, theme.accent),
                        );
                    }
                    if resp.dragged() {
                        let dx = ui.input(|i| i.pointer.delta().x);
                        if dx.abs() > 0.01 {
                            self.settings.ai_panel_width =
                                (self.settings.ai_panel_width - dx).clamp(280.0, max_ai_w);
                        }
                    }
                    if resp.drag_stopped() {
                        self.settings.save();
                    }
                    if resp.double_clicked() {
                        self.settings.ai_panel_width = 360.0_f32.clamp(280.0, max_ai_w);
                        self.settings.save();
                    }
                });
        }

        if let Some((m, p)) = apply_target {
            self.apply_ai_proposal(m, p);
        }
        if let Some(m) = approve_all_msg {
            let count = self
                .ai_sessions
                .get(self.active_ai_session)
                .and_then(|s| s.messages.get(m))
                .map(|msg| msg.proposals.len())
                .unwrap_or(0);
            let mut skipped_blocked = 0usize;
            for p in 0..count {
                let (is_pending, is_blocked) = self
                    .ai_sessions
                    .get(self.active_ai_session)
                    .and_then(|s| s.messages.get(m))
                    .and_then(|msg| msg.proposals.get(p))
                    .map(|pr| (pr.status == ProposalStatus::Pending, pr.safety.is_blocked()))
                    .unwrap_or((false, false));
                if !is_pending {
                    continue;
                }
                if is_blocked {
                    skipped_blocked += 1;
                    continue;
                }
                self.apply_ai_proposal(m, p);
            }
            if skipped_blocked > 0 {
                self.status_msg(format!(
                    "Approved safe edits; {skipped_blocked} BLOCKED edit(s) require manual Force Apply"
                ));
            }
        }
        if let Some(m) = reject_all_msg {
            if let Some(msg) = self
                .ai_sessions
                .get_mut(self.active_ai_session)
                .and_then(|s| s.messages.get_mut(m))
            {
                for pr in &mut msg.proposals {
                    if pr.status == ProposalStatus::Pending {
                        pr.status = ProposalStatus::Rejected;
                    }
                }
            }
        }
        if let Some(m) = revert_all_msg {
            let count = self
                .ai_sessions
                .get(self.active_ai_session)
                .and_then(|s| s.messages.get(m))
                .map(|msg| msg.proposals.len())
                .unwrap_or(0);
            for p in (0..count).rev() {
                self.revert_ai_proposal(m, p);
            }
            self.status_msg("Reverted all applied changes in that turn");
        }
        if let Some((m, p)) = revert_target {
            self.revert_ai_proposal(m, p);
        }
        if let Some((m, p)) = reject_target {
            if let Some(prop) = self
                .ai_sessions
                .get_mut(self.active_ai_session)
                .and_then(|s| s.messages.get_mut(m))
                .and_then(|msg| msg.proposals.get_mut(p))
            {
                prop.status = ProposalStatus::Rejected;
            }
        }
        if let Some(target) = open_diff_target {
            self.active_diff_view = Some(target);
        }
        if let Some(m) = rollback_target {
            self.active_diff_view = None;
            self.rollback_to_message(m);
        }
        if let Some(mut prompt) = send_prompt {
            let chips = std::mem::take(&mut self.ai_attachments);
            if !chips.is_empty() {
                let mut header = String::new();
                for chip in &chips {
                    let badge = chip.line_badge();
                    header.push_str(&format!(
                        "@`{}` ({})\n```\n{}\n```\n\n",
                        chip.rel_path, badge, chip.code
                    ));
                }
                if prompt.trim().is_empty() {
                    prompt = format!("{header}Explain and review the attached code.");
                } else {
                    prompt = format!("{header}{prompt}");
                }
            }
            if !prompt.trim().is_empty() {
                self.send_ai_prompt(ctx, prompt);
            }
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        if !self.settings.show_status_bar {
            return;
        }
        let theme = self.theme;
        let message = self.status.as_ref().map(|(m, _)| m.clone());
        let workspace_name = self.explorer.root_name();
        let has_folder = self.explorer.root.is_some();
        let git_branch = self
            .explorer
            .root
            .as_deref()
            .and_then(explorer::detect_git_branch);
        let ai_busy = self.ai_rx.is_some();
        let ai_model_short = self
            .settings
            .ai_profiles
            .get(self.settings.active_ai_profile)
            .map(|p| {
                let m = p.model.rsplit('/').next().unwrap_or(&p.model);
                if m.is_empty() {
                    p.name.clone()
                } else {
                    m.chars().take(18).collect()
                }
            })
            .unwrap_or_else(|| "AI".to_owned());
        let path_label = self
            .tabs
            .get(self.active)
            .map(|tab| match &tab.path {
                Some(path) => path.display().to_string(),
                None => tab.title.clone(),
            })
            .unwrap_or_else(|| "Ready".to_owned());

        let active_info = self.tabs.get(self.active).map(|tab| {
            (
                tab.syntax.clone(),
                tab.line_ending.label(),
                tab.cursor_line,
                tab.cursor_col,
                tab.selection_chars,
                tab.lossy,
            )
        });

        egui::TopBottomPanel::bottom("vcode-status")
            .frame(
                Frame::NONE
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .inner_margin(Margin {
                        left: 0,
                        right: 10,
                        top: 0,
                        bottom: 0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let badge_text = if has_folder {
                        format!("  {workspace_name}  ")
                    } else {
                        "  vcode  ".to_owned()
                    };
                    let badge = Button::new(
                        RichText::new(badge_text)
                            .small()
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme.accent)
                    .corner_radius(CornerRadius::ZERO)
                    .frame(true);
                    if ui
                        .add(badge)
                        .on_hover_text("Open Folder (Ctrl+Shift+O)")
                        .clicked()
                    {
                        self.actions.push(Action::OpenFolder);
                    }

                    // Git Branch Indicator (read natively from .git/HEAD)
                    if let Some(branch) = &git_branch {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("git:{branch}"))
                                .small()
                                .strong()
                                .color(theme.accent),
                        );
                    }

                    // Central Vault Snapshot Pill
                    ui.add_space(4.0);
                    let snap_count = self.vault_snapshots.len();
                    let guard_color = if self.settings.guard.enabled {
                        Color32::from_rgb(0x3F, 0xB9, 0x50)
                    } else {
                        theme.dim
                    };
                    if ui
                        .add(
                            Button::new(
                                RichText::new(format!("VAULT {snap_count}"))
                                    .small()
                                    .strong()
                                    .color(guard_color),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Open Safe Vault, Snapshots, Memory & Cache")
                        .clicked()
                    {
                        self.settings.show_explorer = true;
                        self.sidebar_tab = SidebarTab::Vault;
                        self.reload_vault_state();
                    }

                    // Integrated Terminal Toggle Pill
                    ui.add_space(4.0);
                    let term_running = self.terminals.iter().any(|t| t.running);
                    let term_color = if term_running {
                        Color32::from_rgb(0xF5, 0x9E, 0x0B)
                    } else if self.settings.show_terminal {
                        theme.accent
                    } else {
                        theme.dim
                    };
                    if ui
                        .add(
                            Button::new(
                                RichText::new(if term_running { "TERM •" } else { "TERM" })
                                    .small()
                                    .strong()
                                    .color(term_color),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Toggle Integrated Terminal (Ctrl+`)")
                        .clicked()
                    {
                        self.actions.push(Action::ToggleTerminal);
                    }

                    ui.add_space(6.0);
                    let text = message.unwrap_or(path_label);
                    ui.add(egui::Label::new(RichText::new(text).small().color(theme.dim)).truncate());

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // AI Agent Live Status Pill (like VS Code Copilot footer icon)
                        let ai_color = if ai_busy {
                            theme.accent
                        } else {
                            Color32::from_rgb(0x3F, 0xB9, 0x50)
                        };
                        let ai_label = if ai_busy {
                            format!("AI: {ai_model_short}...")
                        } else {
                            format!("● {ai_model_short}")
                        };
                        if ui
                            .add(
                                Button::new(RichText::new(ai_label).small().color(ai_color))
                                    .frame(false),
                            )
                            .on_hover_text("Toggle AI Agent Panel (Ctrl+Shift+A)")
                            .clicked()
                        {
                            self.actions.push(Action::ToggleAiPanel);
                        }

                        ui.label(
                            RichText::new(format!(
                                "{:.0}%",
                                self.settings.font_size / 14.0 * 100.0
                            ))
                            .small()
                            .color(theme.dim),
                        );

                        if let Some((syntax, ending, line, col, selection, lossy)) = &active_info {
                            ui.label(RichText::new(syntax).small().color(theme.dim));

                            let wrap_label = if self.settings.wrap {
                                "Wrap: On"
                            } else {
                                "Wrap: Off"
                            };
                            if ui
                                .add(
                                    Button::new(RichText::new(wrap_label).small().color(theme.dim))
                                        .frame(false),
                                )
                                .on_hover_text("Toggle Word Wrap (Alt+Z)")
                                .clicked()
                            {
                                self.actions.push(Action::ToggleWrap);
                            }

                            if ui
                                .add(
                                    Button::new(RichText::new(*ending).small().color(theme.dim))
                                        .frame(false),
                                )
                                .on_hover_text("Click to switch LF / CRLF")
                                .clicked()
                            {
                                self.actions.push(Action::ToggleLineEnding);
                            }

                            let enc_text = if *lossy {
                                RichText::new("UTF-8 (Lossy)")
                                    .small()
                                    .color(Color32::from_rgb(0xF5, 0xB8, 0x2E))
                            } else {
                                RichText::new("UTF-8").small().color(theme.dim)
                            };
                            ui.label(enc_text);

                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(format!(
                                            "Spaces: {}",
                                            self.settings.tab_width
                                        ))
                                        .small()
                                        .color(theme.dim),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Click to cycle tab width (2 / 4 / 8)")
                                .clicked()
                            {
                                self.actions.push(Action::CycleTabWidth);
                            }

                            let pos_text = if *selection > 0 {
                                format!("Ln {line}, Col {col} ({selection} sel)")
                            } else {
                                format!("Ln {line}, Col {col}")
                            };
                            if ui
                                .add(
                                    Button::new(RichText::new(pos_text).small().color(theme.dim))
                                        .frame(false),
                                )
                                .on_hover_text("Go to Line (Ctrl+G)")
                                .clicked()
                            {
                                self.actions.push(Action::GoToLine);
                            }
                        }
                    });
                });
            });
    }

    fn ensure_terminal_tab(&mut self) {
        if self.terminals.is_empty() {
            self.spawn_terminal_tab(crate::terminal::ShellKind::PowerShell);
        }
        if self.active_terminal >= self.terminals.len() {
            self.active_terminal = 0;
        }
    }

    fn spawn_terminal_tab(&mut self, shell: crate::terminal::ShellKind) {
        let cwd = self
            .explorer
            .root
            .clone()
            .or_else(|| {
                self.tabs
                    .get(self.active)
                    .and_then(|t| t.path.as_deref())
                    .and_then(|p| p.parent())
                    .map(|p| p.to_path_buf())
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let id = self.next_terminal_id;
        self.next_terminal_id += 1;
        self.terminals
            .push(crate::terminal::TerminalTab::new(id, shell, cwd));
        self.active_terminal = self.terminals.len() - 1;
    }

    fn run_in_terminal(&mut self, ctx: &egui::Context, command: &str) {
        self.settings.show_terminal = true;
        self.ensure_terminal_tab();
        if let Some(tab) = self.terminals.get_mut(self.active_terminal) {
            tab.run_command(command, ctx);
        }
        self.settings.save();
    }

    fn terminal_panel(&mut self, ctx: &egui::Context) {
        self.ensure_terminal_tab();
        let theme = self.theme;
        let screen_h = ctx.screen_rect().height();
        let max_h = (screen_h * 0.72).clamp(200.0, 720.0);
        let cur_h = if self.terminal_maximized {
            max_h
        } else {
            self.settings.terminal_height.clamp(140.0, (screen_h * 0.50).clamp(200.0, 520.0))
        };
        if !self.terminal_maximized {
            self.settings.terminal_height = cur_h;
        }

        let term_bg = if theme.dark {
            Color32::from_rgb(0x07, 0x09, 0x0F)
        } else {
            Color32::from_rgb(0x10, 0x14, 0x1E)
        };
        let term_header_bg = if theme.dark {
            Color32::from_rgb(0x0C, 0x10, 0x18)
        } else {
            Color32::from_rgb(0x16, 0x1B, 0x26)
        };
        let term_text = Color32::from_rgb(0xE2, 0xE8, 0xF0);
        let term_dim = Color32::from_rgb(0x64, 0x74, 0x8B);
        let term_cyan = Color32::from_rgb(0x38, 0xBD, 0xF8);

        let mut close_idx: Option<usize> = None;
        let mut run_cmd: Option<String> = None;
        let mut do_clear = false;
        let mut do_kill = false;
        let mut send_to_ai: Option<String> = None;
        let mut do_run_file = false;
        let mut spawn_shell: Option<crate::terminal::ShellKind> = None;
        let mut close_panel = false;
        let mut do_paste = false;
        let mut do_copy_recent = false;

        let panel = egui::TopBottomPanel::bottom("vcode-terminal")
            .resizable(false)
            .exact_height(cur_h)
            .frame(
                Frame::NONE
                    .fill(term_bg)
                    .stroke(Stroke::new(1.0_f32, theme.border))
                    .inner_margin(Margin::ZERO),
            )
            .show(ctx, |ui| {
                // 1. Sleek VS Code-style Terminal Top Strip
                Frame::NONE
                    .fill(term_header_bg)
                    .inner_margin(Margin {
                        left: 14,
                        right: 10,
                        top: 5,
                        bottom: 5,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;

                            // Active "TERMINAL" tab with bottom accent bar
                            let (lbl_rect, _) = ui.allocate_exact_size(
                                Vec2::new(66.0, 20.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                lbl_rect.center(),
                                Align2::CENTER_CENTER,
                                "TERMINAL",
                                FontId::proportional(11.0),
                                Color32::from_rgb(0xF3, 0xF6, 0xFC),
                            );
                            ui.painter().line_segment(
                                [
                                    egui::pos2(lbl_rect.left(), lbl_rect.bottom() + 3.0),
                                    egui::pos2(lbl_rect.right(), lbl_rect.bottom() + 3.0),
                                ],
                                Stroke::new(1.8_f32, term_cyan),
                            );

                            // Active shell & cwd pill
                            if let Some(t) = self.terminals.get(self.active_terminal) {
                                let status_dot = if t.running {
                                    Color32::from_rgb(0xFB, 0xBF, 0x24)
                                } else {
                                    Color32::from_rgb(0x34, 0xD3, 0x99)
                                };
                                let (dot_r, _) = ui.allocate_exact_size(
                                    Vec2::new(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot_r.center(), 3.2, status_dot);
                                ui.label(
                                    RichText::new(t.shell.label())
                                        .monospace()
                                        .small()
                                        .color(term_dim),
                                );
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;

                                if icons::small_icon_button(
                                    ui,
                                    SmallIcon::Close,
                                    "Hide Terminal (Ctrl+`)",
                                    term_dim,
                                ) {
                                    close_panel = true;
                                }

                                // Maximize / Restore toggle (`^` / `v`)
                                let max_lbl = if self.terminal_maximized { "v" } else { "^" };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(max_lbl)
                                                .monospace()
                                                .small()
                                                .color(term_dim),
                                        )
                                        .frame(false)
                                        .min_size(Vec2::new(20.0, 20.0)),
                                    )
                                    .on_hover_text(if self.terminal_maximized {
                                        "Restore Panel Size"
                                    } else {
                                        "Maximize Panel Size"
                                    })
                                    .clicked()
                                {
                                    self.terminal_maximized = !self.terminal_maximized;
                                }

                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Clear").small().color(term_dim),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Clear Terminal (Ctrl+L)")
                                    .clicked()
                                {
                                    do_clear = true;
                                }

                                let is_running = self
                                    .terminals
                                    .get(self.active_terminal)
                                    .map(|t| t.running)
                                    .unwrap_or(false);
                                if is_running {
                                    let stop_btn = Button::new(
                                        RichText::new("Ctrl+C Stop")
                                            .small()
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(0xDC, 0x26, 0x26))
                                    .corner_radius(CornerRadius::same(4));
                                    if ui
                                        .add(stop_btn)
                                        .on_hover_text("Terminate running process (Ctrl+C)")
                                        .clicked()
                                    {
                                        do_kill = true;
                                    }
                                }

                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Fix with AI")
                                                .small()
                                                .color(Color32::from_rgb(0x81, 0x8C, 0xF8)),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Send recent terminal output to AI Agent")
                                    .clicked()
                                {
                                    if let Some(t) = self.terminals.get(self.active_terminal) {
                                        let out = t.recent_output_summary(45);
                                        if !out.trim().is_empty() {
                                            send_to_ai = Some(out);
                                        }
                                    }
                                }

                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Run File")
                                                .small()
                                                .color(Color32::from_rgb(0x34, 0xD3, 0x99)),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Run currently open file")
                                    .clicked()
                                {
                                    do_run_file = true;
                                }

                                // `+` New Terminal Dropdown (PowerShell / CMD)
                                ui.menu_button(
                                    RichText::new("+").strong().color(term_text),
                                    |ui| {
                                        if ui.button("PowerShell (pwsh)").clicked() {
                                            spawn_shell =
                                                Some(crate::terminal::ShellKind::PowerShell);
                                            ui.close();
                                        }
                                        if ui.button("Command Prompt (cmd)").clicked() {
                                            spawn_shell = Some(crate::terminal::ShellKind::Cmd);
                                            ui.close();
                                        }
                                    },
                                );
                            });
                        });
                    });

                // Thin hairline separator under header
                let hdr_sep_y = ui.cursor().top();
                let full_x = ui.max_rect().x_range();
                ui.painter().line_segment(
                    [
                        egui::pos2(full_x.min, hdr_sep_y),
                        egui::pos2(full_x.max, hdr_sep_y),
                    ],
                    Stroke::new(1.0_f32, theme.border),
                );

                // 2. Main Console Body (+ VS Code right-side shell session list when >1 tab)
                let show_session_sidebar = self.terminals.len() > 1;
                let sidebar_w = if show_session_sidebar { 132.0 } else { 0.0 };
                let body_h = ui.available_height().max(40.0);
                let console_w = (ui.available_width() - sidebar_w).max(160.0);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    // Authentic Pitch-Obsidian Inline Console
                    let console_frame = Frame::NONE
                        .fill(term_bg)
                        .inner_margin(Margin {
                            left: 14,
                            right: 10,
                            top: 8,
                            bottom: 8,
                        })
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(
                                (console_w - 24.0).max(120.0),
                                (body_h - 16.0).max(32.0),
                            ));
                            ui.set_max_width((console_w - 24.0).max(120.0));

                            let mono_font = FontId::monospace(13.0);
                            let line_h = 18.0_f32;
                            let input_id = egui::Id::new(("vcode-term-inline-input", self.active_terminal));

                            ScrollArea::vertical()
                                .id_salt(("vcode-term-scroll", self.active_terminal))
                                .max_height((body_h - 16.0).max(32.0))
                                .min_scrolled_height((body_h - 16.0).max(32.0))
                                .stick_to_bottom(true)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;

                                    if let Some(term) = self.terminals.get_mut(self.active_terminal) {
                                        // Render ANSI-colored terminal history lines
                                        for line in &term.lines {
                                            let default_fg = match line.kind {
                                                crate::terminal::LineKind::Prompt => term_cyan,
                                                crate::terminal::LineKind::Stdout => term_text,
                                                crate::terminal::LineKind::Stderr => {
                                                    Color32::from_rgb(0xF8, 0x71, 0x71)
                                                }
                                                crate::terminal::LineKind::SystemOk => term_dim,
                                                crate::terminal::LineKind::SystemErr => {
                                                    Color32::from_rgb(0xF8, 0x51, 0x49)
                                                }
                                            };

                                            let mut job = egui::text::LayoutJob::default();
                                            job.wrap.max_width = (console_w - 36.0).max(120.0);
                                            for span in &line.spans {
                                                let col = span.fg.unwrap_or(default_fg);
                                                let shaped =
                                                    arabic::shape_code_preserving_ltr(&span.text);
                                                let mut fmt = egui::TextFormat {
                                                    font_id: mono_font.clone(),
                                                    line_height: Some(line_h),
                                                    color: if span.bold {
                                                        Color32::from_rgb(
                                                            col.r().saturating_add(22),
                                                            col.g().saturating_add(22),
                                                            col.b().saturating_add(22),
                                                        )
                                                    } else {
                                                        col
                                                    },
                                                    underline: if span.underline {
                                                        Stroke::new(1.0_f32, col)
                                                    } else {
                                                        Stroke::NONE
                                                    },
                                                    ..Default::default()
                                                };
                                                if span.bold {
                                                    fmt.extra_letter_spacing = 0.2;
                                                }
                                                job.append(&shaped, 0.0, fmt);
                                            }
                                            ui.add(egui::Label::new(job).selectable(true));
                                        }

                                        // Inline Live Prompt directly inside the terminal screen!
                                        if term.running {
                                            ui.horizontal(|ui| {
                                                ui.spinner();
                                                ui.label(
                                                    RichText::new("Running... (press Ctrl+C to stop)")
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(term_dim),
                                                );
                                            });
                                            if ui.input(|i| {
                                                i.modifiers.ctrl && i.key_pressed(Key::C)
                                            }) {
                                                do_kill = true;
                                            }
                                        } else {
                                            let prefix = term.prompt_prefix();
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 0.0;
                                                ui.label(
                                                    RichText::new(&prefix)
                                                        .monospace()
                                                        .size(13.0)
                                                        .strong()
                                                        .color(term_cyan),
                                                );
                                                let avail = ui.available_width().max(80.0);
                                                let resp = ui.add(
                                                    TextEdit::singleline(&mut term.input)
                                                        .id(input_id)
                                                        .frame(false)
                                                        .font(mono_font.clone())
                                                        .text_color(Color32::from_rgb(
                                                            0xF8, 0xFA, 0xFC,
                                                        ))
                                                        .background_color(Color32::TRANSPARENT)
                                                        .desired_width(avail)
                                                        .lock_focus(true),
                                                );
                                                if term.focus_input {
                                                    resp.request_focus();
                                                    term.focus_input = false;
                                                }
                                                if resp.has_focus() {
                                                    if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                                                        term.history_up();
                                                    } else if ui
                                                        .input(|i| i.key_pressed(Key::ArrowDown))
                                                    {
                                                        term.history_down();
                                                    } else if ui.input(|i| i.key_pressed(Key::Tab)) {
                                                        term.autocomplete();
                                                    } else if ui.input(|i| {
                                                        i.modifiers.ctrl && i.key_pressed(Key::L)
                                                    }) {
                                                        do_clear = true;
                                                    } else if ui
                                                        .input(|i| i.key_pressed(Key::Enter))
                                                    {
                                                        run_cmd =
                                                            Some(std::mem::take(&mut term.input));
                                                        term.focus_input = true;
                                                    }
                                                }
                                            });
                                        }

                                        // Clickable empty console area below prompt focuses inline input!
                                        let rem_h = ui.available_height().max(24.0);
                                        let (_, empty_resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width().max(80.0), rem_h),
                                            egui::Sense::click(),
                                        );
                                        if empty_resp.clicked() {
                                            term.focus_input = true;
                                        }
                                    }
                                });
                        });

                    // Authentic right-click terminal context menu
                    console_frame.response.context_menu(|ui| {
                        if ui.button("Paste").clicked() {
                            do_paste = true;
                            ui.close();
                        }
                        if ui.button("Copy Recent Output").clicked() {
                            do_copy_recent = true;
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Clear Terminal (Ctrl+L)").clicked() {
                            do_clear = true;
                            ui.close();
                        }
                        if ui.button("Fix Errors with AI").clicked() {
                            if let Some(t) = self.terminals.get(self.active_terminal) {
                                let out = t.recent_output_summary(45);
                                if !out.trim().is_empty() {
                                    send_to_ai = Some(out);
                                }
                            }
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("New PowerShell").clicked() {
                            spawn_shell = Some(crate::terminal::ShellKind::PowerShell);
                            ui.close();
                        }
                        if ui.button("New Command Prompt").clicked() {
                            spawn_shell = Some(crate::terminal::ShellKind::Cmd);
                            ui.close();
                        }
                    });

                    // VS Code-style Right Shell Session Sidebar (shown when multiple shells open)
                    if show_session_sidebar {
                        Frame::NONE
                            .fill(term_header_bg)
                            .stroke(Stroke::new(1.0_f32, theme.border))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new(
                                    sidebar_w - 12.0,
                                    (body_h - 12.0).max(32.0),
                                ));
                                ui.set_max_width(sidebar_w - 12.0);
                                let tab_count = self.terminals.len();
                                for idx in 0..tab_count {
                                    let is_act = idx == self.active_terminal;
                                    let title = self.terminals[idx].title.clone();
                                    let running = self.terminals[idx].running;
                                    ui.horizontal(|ui| {
                                        let lbl = if running {
                                            format!(">_ {title} •")
                                        } else {
                                            format!(">_ {title}")
                                        };
                                        let btn = Button::new(
                                            RichText::new(lbl).monospace().small().color(
                                                if is_act {
                                                    Color32::WHITE
                                                } else {
                                                    term_dim
                                                },
                                            ),
                                        )
                                        .fill(if is_act {
                                            Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 36)
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .frame(is_act);
                                        if ui.add(btn).clicked() {
                                            self.active_terminal = idx;
                                            if let Some(t) = self.terminals.get_mut(idx) {
                                                t.focus_input = true;
                                            }
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add(
                                                    Button::new(
                                                        RichText::new("×").small().color(term_dim),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("Kill Terminal")
                                                .clicked()
                                            {
                                                close_idx = Some(idx);
                                            }
                                        });
                                    });
                                }
                            });
                    }
                });
            });

        // Explicit manual top-edge resize handle for Terminal panel
        if !self.terminal_maximized {
            let panel_rect = panel.response.rect;
            let handle_rect = egui::Rect::from_min_max(
                egui::pos2(panel_rect.left(), panel_rect.top() - 3.0),
                egui::pos2(panel_rect.right(), panel_rect.top() + 4.0),
            );
            egui::Area::new(egui::Id::new("vcode-term-resize-handle"))
                .order(egui::Order::Foreground)
                .fixed_pos(handle_rect.min)
                .show(ctx, |ui| {
                    let (_, resp) =
                        ui.allocate_exact_size(handle_rect.size(), egui::Sense::click_and_drag());
                    if resp.hovered() || resp.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                        ui.painter().line_segment(
                            [
                                egui::pos2(panel_rect.left(), panel_rect.top()),
                                egui::pos2(panel_rect.right(), panel_rect.top()),
                            ],
                            Stroke::new(2.0_f32, theme.accent),
                        );
                    }
                    if resp.dragged() {
                        let dy = ui.input(|i| i.pointer.delta().y);
                        if dy.abs() > 0.01 {
                            self.settings.terminal_height =
                                (self.settings.terminal_height - dy).clamp(140.0, max_h);
                        }
                    }
                    if resp.drag_stopped() {
                        self.settings.save();
                    }
                    if resp.double_clicked() {
                        self.settings.terminal_height = 220.0_f32.clamp(140.0, max_h);
                        self.settings.save();
                    }
                });
        }

        if let Some(cmd) = run_cmd {
            if let Some(term) = self.terminals.get_mut(self.active_terminal) {
                term.run_command(&cmd, ctx);
            }
        }
        if do_paste {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                if let Ok(clip) = cb.get_text() {
                    if let Some(term) = self.terminals.get_mut(self.active_terminal) {
                        term.input.push_str(&clip.replace(['\r', '\n'], " "));
                        term.focus_input = true;
                    }
                }
            }
        }
        if do_copy_recent {
            if let Some(term) = self.terminals.get(self.active_terminal) {
                ctx.copy_text(term.recent_output_summary(100));
                self.status_msg("Copied terminal output");
            }
        }
        if do_clear {
            if let Some(term) = self.terminals.get_mut(self.active_terminal) {
                term.clear();
                term.focus_input = true;
            }
        }
        if do_kill {
            if let Some(term) = self.terminals.get_mut(self.active_terminal) {
                term.kill_running();
                term.focus_input = true;
            }
        }
        if let Some(shell) = spawn_shell {
            self.spawn_terminal_tab(shell);
        }
        if let Some(idx) = close_idx {
            if idx < self.terminals.len() {
                self.terminals[idx].kill_running();
                self.terminals.remove(idx);
                if self.active_terminal >= self.terminals.len() && !self.terminals.is_empty() {
                    self.active_terminal = self.terminals.len() - 1;
                }
            }
        }
        if do_run_file {
            self.actions.push(Action::RunActiveFileInTerminal);
        }
        if let Some(output) = send_to_ai {
            let prompt = format!(
                "Analyze this terminal output and diagnose/fix any errors:\n```\n{output}\n```"
            );
            self.settings.show_ai_panel = true;
            self.settings.save();
            self.send_ai_prompt(ctx, prompt);
        }
        if close_panel {
            self.settings.show_terminal = false;
            self.settings.save();
        }
    }

    fn editor_panel(&mut self, ctx: &egui::Context) {
        let theme = self.theme;
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(theme.bg))
            .show(ctx, |ui| {
                if let Some((m_idx, p_idx)) = self.active_diff_view {
                    self.full_diff_viewer_ui(ui, m_idx, p_idx);
                } else if self.tabs.is_empty() {
                    self.welcome(ui);
                } else {
                    self.editor_ui(ui);
                }
            });
    }

    fn full_diff_viewer_ui(&mut self, ui: &mut Ui, m_idx: usize, p_idx: usize) {
        let theme = self.theme;
        let prop_opt = self
            .ai_sessions
            .get(self.active_ai_session)
            .and_then(|s| s.messages.get(m_idx))
            .and_then(|m| m.proposals.get(p_idx))
            .cloned();

        let Some(prop) = prop_opt else {
            self.active_diff_view = None;
            return;
        };

        let mut close_diff = false;
        let mut do_apply = false;
        let mut do_undo = false;
        let mut do_open_file = false;

        Frame::NONE
            .fill(theme.panel)
            .stroke(Stroke::new(1.0_f32, theme.border))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("DIFF VIEW")
                            .small()
                            .strong()
                            .color(theme.accent),
                    );
                    ui.label(
                        RichText::new(&prop.rel_path)
                            .strong()
                            .monospace()
                            .color(Color32::from_rgb(0xE2, 0xC0, 0x8D)),
                    );
                    ui.label(
                        RichText::new(format!("+{}", prop.added))
                            .strong()
                            .color(Color32::from_rgb(0x3F, 0xB9, 0x50)),
                    );
                    ui.label(
                        RichText::new(format!("-{}", prop.removed))
                            .strong()
                            .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                    );
                    let (g_txt, g_col) = match prop.safety.level {
                        SafetyLevel::Safe => ("GUARD: SAFE", Color32::from_rgb(0x3F, 0xB9, 0x50)),
                        SafetyLevel::Warning => ("GUARD: WARNING", Color32::from_rgb(0xF5, 0xB8, 0x2E)),
                        SafetyLevel::Blocked => ("GUARD: BLOCKED", Color32::from_rgb(0xF8, 0x51, 0x49)),
                    };
                    ui.label(RichText::new(g_txt).small().strong().color(g_col));

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close Diff").clicked() {
                            close_diff = true;
                        }
                        if prop.abs_path.is_file() && ui.button("Open File").clicked() {
                            do_open_file = true;
                        }
                        match prop.status {
                            ProposalStatus::Pending => {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Approve & Apply")
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme.accent),
                                    )
                                    .clicked()
                                {
                                    do_apply = true;
                                }
                            }
                            ProposalStatus::Applied => {
                                if ui.button("Undo Changes").clicked() {
                                    do_undo = true;
                                }
                            }
                            _ => {}
                        }
                    });
                });
            });

        ScrollArea::both()
            .id_salt(("vcode-full-diff", m_idx, p_idx))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let row_w = ui.available_width().max(500.0);
                let font_size = self.settings.font_size;
                for line in &prop.diff {
                    let (prefix, fg, row_bg) = match line.kind {
                        DiffKind::Added => (
                            "+",
                            Color32::from_rgb(0x3F, 0xB9, 0x50),
                            Color32::from_rgb(0x1B, 0x3A, 0x24),
                        ),
                        DiffKind::Removed => (
                            "-",
                            Color32::from_rgb(0xF8, 0x51, 0x49),
                            Color32::from_rgb(0x3D, 0x1B, 0x1E),
                        ),
                        DiffKind::Context => (" ", theme.text, Color32::TRANSPARENT),
                    };
                    let old_s = line
                        .old_line
                        .map(|n| format!("{n:>4}"))
                        .unwrap_or_else(|| "    ".to_owned());
                    let new_s = line
                        .new_line
                        .map(|n| format!("{n:>4}"))
                        .unwrap_or_else(|| "    ".to_owned());

                    Frame::NONE
                        .fill(row_bg)
                        .inner_margin(Margin::symmetric(8, 1))
                        .show(ui, |ui| {
                            ui.set_min_width(row_w);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{old_s} │ {new_s}"))
                                        .font(FontId::monospace(font_size * 0.9))
                                        .color(theme.dim),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!("{prefix} {}", line.text))
                                        .font(FontId::monospace(font_size))
                                        .color(fg),
                                );
                            });
                        });
                }
            });

        if do_apply {
            self.apply_ai_proposal(m_idx, p_idx);
        }
        if do_undo {
            self.revert_ai_proposal(m_idx, p_idx);
        }
        if do_open_file {
            self.active_diff_view = None;
            self.open_path(prop.abs_path);
        }
        if close_diff {
            self.active_diff_view = None;
        }
    }

    fn welcome(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        let avail = ui.available_size();
        ui.vertical_centered(|ui| {
            ui.add_space((avail.y * 0.12).clamp(28.0, 72.0));

            // Superintelligence Quantum `V` Neural Emblem
            icons::paint_brand_logo(ui, 64.0);
            ui.add_space(12.0);
            ui.label(
                RichText::new("vcode")
                    .size(30.0)
                    .strong()
                    .color(theme.active_text),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!(
                    "Superintelligence Native IDE  •  v{APP_VERSION}  •  Safe Vault & Live Diffs"
                ))
                .small()
                .color(theme.dim),
            );
            ui.add_space(26.0);

            // 2x2 Quick Action Cards
            let card_w = 196.0;
            let card_h = 56.0;
            let grid_w = card_w * 2.0 + 12.0;
            ui.allocate_ui_with_layout(
                Vec2::new(grid_w, card_h * 2.0 + 14.0),
                Layout::top_down(Align::Center),
                |ui| {
                    let action_card = |ui: &mut Ui, title: &str, sub: &str, accent: Color32| -> bool {
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(card_w, card_h),
                            egui::Sense::click(),
                        );
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let hovered = resp.hovered();
                        let p = ui.painter();
                        p.rect_filled(
                            rect,
                            CornerRadius::same(8),
                            if hovered { theme.input_bg } else { theme.panel },
                        );
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(8),
                            Stroke::new(
                                1.0_f32,
                                if hovered { accent } else { theme.border },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        // Left neural accent bar
                        p.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(rect.left() + 1.0, rect.top() + 10.0),
                                Vec2::new(3.0, rect.height() - 20.0),
                            ),
                            CornerRadius::same(2),
                            accent,
                        );
                        p.text(
                            egui::pos2(rect.left() + 16.0, rect.top() + 14.0),
                            egui::Align2::LEFT_TOP,
                            title,
                            FontId::proportional(13.5),
                            theme.active_text,
                        );
                        p.text(
                            egui::pos2(rect.left() + 16.0, rect.top() + 34.0),
                            egui::Align2::LEFT_TOP,
                            sub,
                            FontId::proportional(11.0),
                            theme.dim,
                        );
                        resp.clicked()
                    };

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if action_card(
                            ui,
                            "Open Folder",
                            "Browse workspace  •  Ctrl+Shift+O",
                            Color32::from_rgb(0x38, 0xBD, 0xF8),
                        ) {
                            self.actions.push(Action::OpenFolder);
                        }
                        if action_card(
                            ui,
                            "Ask AI Agent",
                            "Analyze & edit code  •  Ctrl+Shift+A",
                            Color32::from_rgb(0x81, 0x8C, 0xF8),
                        ) {
                            self.settings.show_ai_panel = true;
                            self.settings.save();
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if action_card(
                            ui,
                            "New File",
                            "Start fresh buffer  •  Ctrl+N",
                            Color32::from_rgb(0x34, 0xD3, 0x99),
                        ) {
                            self.actions.push(Action::NewFile);
                        }
                        if action_card(
                            ui,
                            "Command Palette",
                            "Quick actions & themes  •  Ctrl+P",
                            Color32::from_rgb(0xF5, 0x9E, 0x0B),
                        ) {
                            self.actions.push(Action::OpenPalette(true));
                        }
                    });
                },
            );

            if !self.settings.recent.is_empty() {
                ui.add_space(26.0);
                ui.label(
                    RichText::new("RECENT FILES")
                        .small()
                        .strong()
                        .color(theme.dim),
                );
                ui.add_space(6.0);
                let recent = self.settings.recent.clone();
                for path in recent.iter().take(6) {
                    let name = Path::new(path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or(path)
                        .to_owned();
                    if ui
                        .add(
                            Button::new(RichText::new(name).color(theme.accent))
                                .frame(false),
                        )
                        .on_hover_text(path)
                        .clicked()
                    {
                        self.actions.push(Action::OpenRecent(PathBuf::from(path)));
                    }
                }
            }
        });
    }

    fn editor_ui(&mut self, ui: &mut Ui) {
        self.take_find_jump();

        let theme = self.theme;
        let font_size = self.settings.font_size;
        let wrap = self.settings.wrap;
        let tab_id = self.tabs[self.active].id;
        let revision = self.tabs[self.active].revision;

        let find_marks = if self.find.open && !self.find.matches.is_empty() {
            Some(FindMarks {
                ranges: &self.find.matches,
                current: self.find.current_range(),
                match_bg: theme.find_match,
                current_bg: theme.find_current,
            })
        } else {
            None
        };
        let find_key = if find_marks.is_some() {
            self.find.key(tab_id, revision)
        } else {
            0
        };

        let highlighter = &self.highlighter;
        let tab = &mut self.tabs[self.active];
        if let Some(action) = draw_editor(
            ui,
            tab,
            highlighter,
            theme,
            font_size,
            wrap,
            find_marks.as_ref(),
            find_key,
        ) {
            self.actions.push(action);
        }
    }

    // ------------------------------------------------------------------
    // Dialogs
    // ------------------------------------------------------------------

    fn dialogs(&mut self, ctx: &egui::Context) {
        self.inline_ai_dialog(ctx);
        self.palette_dialog(ctx);
        self.settings_dialog(ctx);
        self.about_dialog(ctx);
        self.shortcuts_dialog(ctx);
        self.go_to_dialog(ctx);
        self.confirm_dialog(ctx);
    }

    fn inline_ai_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_inline_ai {
            return;
        }
        let theme = self.theme;
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;

        egui::Window::new("Ask AI Directly")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(480.0)
            .min_width(460.0)
            .max_width(500.0)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
            .frame(
                Frame::NONE
                    .fill(theme.bg)
                    .stroke(Stroke::new(1.0_f32, theme.accent))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12)),
            )
            .show(ctx, |ui| {
                if !self.inline_ai_context.is_empty() {
                    let preview: String = self.inline_ai_context.chars().take(160).collect();
                    Frame::NONE
                        .fill(theme.panel)
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Selected Code Context")
                                    .small()
                                    .strong()
                                    .color(theme.accent),
                            );
                            ui.label(RichText::new(preview).small().monospace().color(theme.dim));
                        });
                    ui.add_space(6.0);
                }

                let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                    arabic_input_galley(ui, buf.as_str(), wrap_width, theme.text)
                };
                let resp = ui.add(
                    TextEdit::multiline(&mut self.inline_ai_query)
                        .desired_rows(2)
                        .desired_width(452.0)
                        .layouter(&mut layouter)
                        .hint_text("Ask a question or request a code change... (Ctrl+Enter to send)"),
                );
                if self.focus_inline_ai {
                    resp.request_focus();
                    self.focus_inline_ai = false;
                }
                if resp.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.inline_ai_query.trim().is_empty(),
                            Button::new(RichText::new("  Ask AI  ").strong().color(Color32::WHITE))
                                .fill(theme.accent),
                        )
                        .clicked()
                    {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if submit && !self.inline_ai_query.trim().is_empty() {
            let prompt = if self.inline_ai_context.is_empty() {
                std::mem::take(&mut self.inline_ai_query)
            } else {
                format!(
                    "{}\n\nSelected code:\n```\n{}\n```",
                    std::mem::take(&mut self.inline_ai_query),
                    std::mem::take(&mut self.inline_ai_context)
                )
            };
            self.settings.show_ai_panel = true;
            self.settings.save();
            self.send_ai_prompt(ctx, prompt);
            self.show_inline_ai = false;
        } else if !open || cancel {
            self.show_inline_ai = false;
        }
    }

    fn palette_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_palette {
            return;
        }
        let theme = self.theme;
        let mut open = true;
        let mut chosen_action: Option<Action> = None;

        egui::Window::new("Command Palette")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_width(480.0)
            .min_width(480.0)
            .max_width(480.0)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 44.0))
            .frame(
                Frame::NONE
                    .fill(theme.bg)
                    .stroke(Stroke::new(1.0_f32, theme.accent))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10)),
            )
            .show(ctx, |ui| {
                let resp = ui.add(
                    TextEdit::singleline(&mut self.palette_query)
                        .hint_text("Type a file name, or '>' for commands...")
                        .desired_width(f32::INFINITY),
                );
                if self.focus_palette {
                    resp.request_focus();
                    self.focus_palette = false;
                }
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(6.0);

                let trimmed = self.palette_query.trim();
                let commands_mode = trimmed.starts_with('>');
                let filter = trimmed.trim_start_matches('>').trim().to_lowercase();

                ScrollArea::vertical()
                    .id_salt("vcode-palette-scroll")
                    .max_height(300.0)
                    .show(ui, |ui| {
                        if commands_mode {
                            let commands: &[(&str, &str, fn() -> Action)] = &[
                                ("File: New File", "Ctrl+N", || Action::NewFile),
                                ("File: Open File...", "Ctrl+O", || Action::OpenFile),
                                ("File: Open Folder...", "Ctrl+Shift+O", || Action::OpenFolder),
                                ("File: Save", "Ctrl+S", || Action::Save),
                                ("File: Save As...", "Ctrl+Shift+S", || Action::SaveAs),
                                ("File: Save All", "Ctrl+Alt+S", || Action::SaveAll),
                                ("File: Close Tab", "Ctrl+W", || Action::CloseCurrent),
                                ("View: Toggle Explorer", "Ctrl+B", || Action::ToggleExplorer),
                                ("View: Search in Files", "Ctrl+Shift+F", || Action::OpenSearchPanel),
                                ("View: Toggle Word Wrap", "Alt+Z", || Action::ToggleWrap),
                                ("View: Zoom In", "Ctrl++", || Action::ZoomIn),
                                ("View: Zoom Out", "Ctrl+-", || Action::ZoomOut),
                                ("View: Reset Zoom", "Ctrl+0", || Action::ZoomReset),
                                ("Edit: Find", "Ctrl+F", || Action::Find),
                                ("Edit: Replace", "Ctrl+H", || Action::Replace),
                                ("Edit: Go to Line...", "Ctrl+G", || Action::GoToLine),
                                ("Edit: Toggle Comment", "Ctrl+/", || Action::ToggleComment),
                                ("Edit: Duplicate Line", "Ctrl+D", || Action::DuplicateLine),
                                ("Edit: Delete Line", "Ctrl+Shift+K", || Action::DeleteLine),
                                ("Preferences: Open Settings", "Ctrl+,", || Action::OpenSettings),
                                ("Preferences: Dark Modern Theme", "", || Action::SetTheme("Dark Modern")),
                                ("Preferences: Light Modern Theme", "", || Action::SetTheme("Light Modern")),
                                ("Help: Keyboard Shortcuts", "", || Action::Shortcuts),
                            ];
                            let mut first: Option<fn() -> Action> = None;
                            for (label, shortcut, make_action) in commands {
                                if !filter.is_empty() && !label.to_lowercase().contains(&filter) {
                                    continue;
                                }
                                if first.is_none() {
                                    first = Some(*make_action);
                                }
                                let btn = if shortcut.is_empty() {
                                    Button::new(*label).frame(false)
                                } else {
                                    Button::new(*label).shortcut_text(*shortcut).frame(false)
                                };
                                if ui.add_sized([ui.available_width(), 24.0], btn).clicked() {
                                    chosen_action = Some(make_action());
                                    open = false;
                                }
                            }
                            if enter {
                                if let Some(make_action) = first {
                                    chosen_action = Some(make_action());
                                    open = false;
                                }
                            }
                        } else if self.palette_files.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No folder opened. Type '>' for commands or open a folder first.",
                                )
                                .small()
                                .color(theme.dim),
                            );
                        } else {
                            let mut first: Option<PathBuf> = None;
                            let mut shown = 0usize;
                            for (rel, path) in &self.palette_files {
                                if !filter.is_empty() && !rel.to_lowercase().contains(&filter) {
                                    continue;
                                }
                                if first.is_none() {
                                    first = Some(path.clone());
                                }
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 22.0],
                                        Button::new(rel).frame(false),
                                    )
                                    .clicked()
                                {
                                    chosen_action = Some(Action::OpenPath(path.clone()));
                                    open = false;
                                }
                                shown += 1;
                                if shown >= 60 {
                                    break;
                                }
                            }
                            if enter {
                                if let Some(path) = first {
                                    chosen_action = Some(Action::OpenPath(path));
                                    open = false;
                                }
                            }
                        }
                    });
            });

        if let Some(action) = chosen_action {
            self.actions.push(action);
        }
        if !open {
            self.show_palette = false;
        }
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let theme = self.theme;
        let mut close_window = false;
        let mut changed = false;
        let mut open_vault_now = false;
        let mut reset_defaults = false;

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_settings = false;
            return;
        }

        egui::Window::new("vcode-settings-modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size([760.0, 540.0])
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::NONE
                    .fill(theme.bg)
                    .stroke(Stroke::new(1.0_f32, theme.accent))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::ZERO),
            )
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(760.0, 540.0));
                ui.set_max_size(Vec2::new(760.0, 540.0));

                // 1. Clean Top Header Bar
                Frame::NONE
                    .fill(theme.panel)
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.set_width(728.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Settings & Preferences")
                                    .size(16.0)
                                    .strong()
                                    .color(theme.active_text),
                            );
                            Frame::NONE
                                .fill(theme.accent)
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("v{APP_VERSION}"))
                                            .small()
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icons::small_icon_button(
                                    ui,
                                    SmallIcon::Close,
                                    "Close Settings (Esc)",
                                    theme.dim,
                                ) {
                                    close_window = true;
                                }
                            });
                        });
                    });
                ui.painter().line_segment(
                    [
                        egui::pos2(ui.min_rect().left(), ui.cursor().top()),
                        egui::pos2(ui.min_rect().right(), ui.cursor().top()),
                    ],
                    Stroke::new(1.0_f32, theme.border),
                );

                // 2. Structured 2-Column Body (Fixed 436px height -> zero layout distortion!)
                let body_h = 436.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    // Left Navigation Rail (195px)
                    Frame::NONE
                        .fill(theme.panel)
                        .inner_margin(Margin::symmetric(10, 12))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(175.0, body_h - 24.0));
                            ui.set_max_size(Vec2::new(175.0, body_h - 24.0));
                            ui.vertical(|ui| {
                                let cats = [
                                    (SettingsTab::General, "General & Appearance"),
                                    (SettingsTab::Editor, "Editor & Formatting"),
                                    (SettingsTab::Ai, "AI Agent & Models"),
                                    (SettingsTab::Guard, "Safety Guard & Vault"),
                                    (SettingsTab::Memory, "Memory & Cache"),
                                    (SettingsTab::About, "About vcode"),
                                ];
                                for (tab, label) in cats {
                                    let active = self.settings_tab == tab;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(175.0, 32.0),
                                        egui::Sense::click(),
                                    );
                                    if active {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(5),
                                            theme.current_line,
                                        );
                                        ui.painter().rect_filled(
                                            egui::Rect::from_min_max(
                                                egui::pos2(rect.left(), rect.top() + 5.0),
                                                egui::pos2(rect.left() + 3.0, rect.bottom() - 5.0),
                                            ),
                                            CornerRadius::same(2),
                                            theme.accent,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(5),
                                            theme.current_line,
                                        );
                                    }
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 12.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(13.0),
                                        if active {
                                            theme.active_text
                                        } else {
                                            theme.text
                                        },
                                    );
                                    if resp.clicked() {
                                        self.settings_tab = tab;
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                        });

                    // Vertical Divider
                    let div_top = ui.cursor().top();
                    let div_x = ui.cursor().left();
                    ui.painter().line_segment(
                        [
                            egui::pos2(div_x, div_top),
                            egui::pos2(div_x, div_top + body_h),
                        ],
                        Stroke::new(1.0_f32, theme.border),
                    );

                    // Right Settings Content Pane (565px)
                    ui.allocate_ui_with_layout(
                        Vec2::new(564.0, body_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("vcode-settings-content")
                                .max_height(body_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    Frame::NONE
                                        .inner_margin(Margin::symmetric(18, 14))
                                        .show(ui, |ui| {
                                            let card_w = 516.0;
                                            ui.set_min_width(card_w);
                                            ui.set_max_width(card_w);

                                            match self.settings_tab {
                                                SettingsTab::General => {
                                                    ui.label(
                                                        RichText::new("General & Appearance")
                                                            .size(15.5)
                                                            .strong()
                                                            .color(theme.active_text),
                                                    );
                                                    ui.label(
                                                        RichText::new("Customize color themes, font sizing, and workspace behavior.")
                                                            .small()
                                                            .color(theme.dim),
                                                    );
                                                    ui.add_space(10.0);

                                                    settings_card(ui, theme, card_w, |ui| {
                                                        egui::Grid::new("grid-general")
                                                            .num_columns(2)
                                                            .spacing([20.0, 12.0])
                                                            .min_col_width(240.0)
                                                            .show(ui, |ui| {
                                                                ui.label(RichText::new("Color Theme").strong());
                                                                egui::ComboBox::from_id_salt("vcode-settings-theme")
                                                                    .width(210.0)
                                                                    .selected_text(self.theme.name)
                                                                    .show_ui(ui, |ui| {
                                                                        for candidate in THEMES {
                                                                            if ui
                                                                                .selectable_label(
                                                                                    candidate.key == self.theme.key,
                                                                                    candidate.name,
                                                                                )
                                                                                .clicked()
                                                                            {
                                                                                self.actions.push(Action::SetTheme(candidate.key));
                                                                            }
                                                                        }
                                                                    });
                                                                ui.end_row();

                                                                ui.label(RichText::new("Editor Font Size").strong());
                                                                if ui
                                                                    .add(
                                                                        egui::Slider::new(&mut self.settings.font_size, 10.0..=32.0)
                                                                            .step_by(1.0)
                                                                            .suffix(" px"),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                                ui.end_row();
                                                            });
                                                    });

                                                    ui.add_space(10.0);
                                                    settings_card(ui, theme, card_w, |ui| {
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.show_status_bar, "Show Bottom Status Bar")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.rtl_auto_detect,
                                                                "Auto-Detect Arabic RTL / English LTR Direction in Chat",
                                                            )
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        if ui
                                                            .checkbox(&mut self.settings.show_hidden, "Show Hidden Dotfiles in Explorer")
                                                            .changed()
                                                        {
                                                            self.explorer.set_show_hidden(self.settings.show_hidden);
                                                            changed = true;
                                                        }
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.reopen_last_session,
                                                                "Reopen Previous Tabs & Folder on Startup",
                                                            )
                                                            .changed();
                                                    });
                                                }
                                                SettingsTab::Editor => {
                                                    ui.label(
                                                        RichText::new("Editor & Formatting")
                                                            .size(15.5)
                                                            .strong()
                                                            .color(theme.active_text),
                                                    );
                                                    ui.label(
                                                        RichText::new("Configure indentation, line numbers, wrapping, and save behavior.")
                                                            .small()
                                                            .color(theme.dim),
                                                    );
                                                    ui.add_space(10.0);

                                                    settings_card(ui, theme, card_w, |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(RichText::new("Tab Size:").strong());
                                                            ui.add_space(12.0);
                                                            for width in [2usize, 4, 8] {
                                                                if ui
                                                                    .selectable_label(
                                                                        self.settings.tab_width == width,
                                                                        format!("{width} spaces"),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    self.settings.tab_width = width;
                                                                    changed = true;
                                                                }
                                                            }
                                                        });
                                                        ui.separator();
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.insert_spaces, "Insert Spaces Instead of Tab Characters")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.auto_indent, "Smart Auto-Indent on Enter")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.wrap, "Soft Word Wrap Long Lines (Alt+Z)")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.show_line_numbers, "Display Gutter Line Numbers")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.highlight_current_line, "Highlight Active Cursor Line")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.auto_save, "Auto-Save Modified Files")
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(&mut self.settings.trim_trailing_whitespace, "Trim Trailing Whitespace on Save")
                                                            .changed();
                                                    });
                                                }
                                                SettingsTab::Ai => {
                                                    ui.label(
                                                        RichText::new("AI Agent & Models")
                                                            .size(15.5)
                                                            .strong()
                                                            .color(theme.active_text),
                                                    );
                                                    ui.label(
                                                        RichText::new("Control provider selection, permissions, temperature, and autonomous steps.")
                                                            .small()
                                                            .color(theme.dim),
                                                    );
                                                    ui.add_space(10.0);

                                                    settings_card(ui, theme, card_w, |ui| {
                                                        egui::Grid::new("grid-ai")
                                                            .num_columns(2)
                                                            .spacing([18.0, 12.0])
                                                            .min_col_width(210.0)
                                                            .show(ui, |ui| {
                                                                ui.label(RichText::new("Active AI Profile").strong());
                                                                let cur_name = self
                                                                    .settings
                                                                    .ai_profiles
                                                                    .get(self.settings.active_ai_profile)
                                                                    .map(|p| format!("{} ({})", p.name, p.kind.label()))
                                                                    .unwrap_or_else(|| "None".to_owned());
                                                                egui::ComboBox::from_id_salt("vcode-settings-ai-prof")
                                                                    .width(240.0)
                                                                    .truncate()
                                                                    .selected_text(cur_name)
                                                                    .show_ui(ui, |ui| {
                                                                        for (i, p) in self.settings.ai_profiles.iter().enumerate() {
                                                                            if ui
                                                                                .selectable_label(
                                                                                    i == self.settings.active_ai_profile,
                                                                                    format!("{} ({})", p.name, p.kind.label()),
                                                                                )
                                                                                .clicked()
                                                                            {
                                                                                self.settings.active_ai_profile = i;
                                                                                changed = true;
                                                                            }
                                                                        }
                                                                    });
                                                                ui.end_row();

                                                                ui.label(RichText::new("Execution Permission").strong());
                                                                ui.horizontal(|ui| {
                                                                    if ui
                                                                        .selectable_label(
                                                                            self.settings.ai_permission == AiPermissionMode::Ask,
                                                                            "Ask Approval",
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        self.settings.ai_permission = AiPermissionMode::Ask;
                                                                        changed = true;
                                                                    }
                                                                    if ui
                                                                        .selectable_label(
                                                                            self.settings.ai_permission == AiPermissionMode::FullAuto,
                                                                            "Full Auto (Guarded)",
                                                                        )
                                                                        .clicked()
                                                                    {
                                                                        self.settings.ai_permission = AiPermissionMode::FullAuto;
                                                                        changed = true;
                                                                    }
                                                                });
                                                                ui.end_row();

                                                                ui.label(RichText::new("Model Temperature").strong());
                                                                if ui
                                                                    .add(
                                                                        egui::Slider::new(&mut self.settings.ai_temperature, 0.0..=1.2)
                                                                            .step_by(0.05),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                                ui.end_row();

                                                                ui.label(RichText::new("Max Agent Steps").strong());
                                                                if ui
                                                                    .add(egui::Slider::new(&mut self.settings.ai_max_rounds, 2..=12))
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                                ui.end_row();
                                                            });

                                                        ui.separator();
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.ai_auto_verify_fix,
                                                                "Auto-Verify Commands & Auto-Fix Errors in Full Auto Mode",
                                                            )
                                                            .changed();
                                                        ui.add_space(6.0);
                                                        if ui
                                                            .add(
                                                                Button::new(
                                                                    RichText::new("Configure API Keys & Custom Endpoints")
                                                                        .color(Color32::WHITE),
                                                                )
                                                                .fill(theme.accent),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.settings.show_ai_panel = true;
                                                            self.ai_config_open = true;
                                                            close_window = true;
                                                        }
                                                    });
                                                }
                                                SettingsTab::Guard => {
                                                    ui.label(
                                                        RichText::new("Central Safety Guard & Snapshot Vault")
                                                            .size(15.5)
                                                            .strong()
                                                            .color(theme.active_text),
                                                    );
                                                    ui.label(
                                                        RichText::new("Protect base code against AI hallucinations, truncation, and broken syntax.")
                                                            .small()
                                                            .color(theme.dim),
                                                    );
                                                    ui.add_space(10.0);

                                                    settings_card(ui, theme, card_w, |ui| {
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.guard.enabled,
                                                                "Enable Anti-Hallucination & Code Integrity Guard",
                                                            )
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.guard.block_placeholders,
                                                                "Block Placeholder Comments (`// ... existing code ...`)",
                                                            )
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.guard.check_syntax_balance,
                                                                "Validate JSON Syntax & Delimiter Balance Before Apply",
                                                            )
                                                            .changed();
                                                        ui.add_space(6.0);
                                                        egui::Grid::new("grid-guard")
                                                            .num_columns(2)
                                                            .spacing([18.0, 10.0])
                                                            .min_col_width(220.0)
                                                            .show(ui, |ui| {
                                                                ui.label("Max Shrink Warning Threshold:");
                                                                if ui
                                                                    .add(
                                                                        egui::Slider::new(
                                                                            &mut self.settings.guard.max_shrink_percent,
                                                                            15..=90,
                                                                        )
                                                                        .suffix("%"),
                                                                    )
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                                ui.end_row();

                                                                ui.label("Max Vault Snapshots:");
                                                                if ui
                                                                    .add(egui::Slider::new(
                                                                        &mut self.settings.guard.max_snapshots,
                                                                        5..=200,
                                                                    ))
                                                                    .changed()
                                                                {
                                                                    changed = true;
                                                                }
                                                                ui.end_row();
                                                            });
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.guard.auto_snapshot,
                                                                "Auto-Save Vault Snapshot Before Every AI Edit or Delete",
                                                            )
                                                            .changed();
                                                        ui.add_space(8.0);
                                                        ui.horizontal(|ui| {
                                                            if ui.button("Open Safe Vault Panel").clicked() {
                                                                open_vault_now = true;
                                                                close_window = true;
                                                            }
                                                            if ui.button("Clear Workspace Snapshots").clicked() {
                                                                vault::clear_snapshots(self.explorer.root.as_deref());
                                                                self.vault_snapshots.clear();
                                                                self.status_msg("Cleared workspace Vault snapshots");
                                                            }
                                                        });
                                                    });
                                                }
                                                SettingsTab::Memory => {
                                                    ui.label(
                                                        RichText::new("Project Memory & Symbol Cache")
                                                            .size(15.5)
                                                            .strong()
                                                            .color(theme.active_text),
                                                    );
                                                    ui.label(
                                                        RichText::new("Persistent project rules, notes, and indexed symbols for grounded AI answers.")
                                                            .small()
                                                            .color(theme.dim),
                                                    );
                                                    ui.add_space(10.0);

                                                    settings_card(ui, theme, card_w, |ui| {
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.memory_enabled,
                                                                "Enable Persistent Project Memory & Rules Injection",
                                                            )
                                                            .changed();
                                                        ui.add_space(4.0);
                                                        changed |= ui
                                                            .checkbox(
                                                                &mut self.settings.cache_enabled,
                                                                "Enable Workspace Symbol Cache (Functions, Classes, Structs)",
                                                            )
                                                            .changed();
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            ui.label("Max Indexed Files:");
                                                            if ui
                                                                .add(egui::Slider::new(&mut self.settings.cache_max_files, 20..=1000))
                                                                .changed()
                                                            {
                                                                changed = true;
                                                            }
                                                        });
                                                        ui.separator();
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Indexed Files: {}  •  Symbols: {}  •  Memory Rules: {}  •  Notes: {}",
                                                                self.workspace_cache.files.len(),
                                                                self.workspace_cache.total_symbols(),
                                                                self.project_memory.rules.len(),
                                                                self.project_memory.notes.len()
                                                            ))
                                                            .small()
                                                            .color(theme.accent),
                                                        );
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            if ui.button("Refresh Cache Now").clicked() {
                                                                self.refresh_workspace_cache();
                                                            }
                                                            if ui.button("Clear Cache").clicked() {
                                                                self.workspace_cache.clear(self.explorer.root.as_deref());
                                                                self.status_msg("Workspace cache cleared");
                                                            }
                                                            if ui.button("Edit Memory Rules").clicked() {
                                                                open_vault_now = true;
                                                                self.vault_sub_tab = VaultSubTab::Memory;
                                                                close_window = true;
                                                            }
                                                        });
                                                    });
                                                }
                                                SettingsTab::About => {
                                                    settings_card(ui, theme, card_w, |ui| {
                                                        ui.heading(
                                                            RichText::new(format!("vcode v{APP_VERSION}"))
                                                                .color(theme.accent),
                                                        );
                                                        ui.label("Fast, Native Rust IDE & Protected AI Agent for Windows.");
                                                        ui.separator();
                                                        ui.label(
                                                            RichText::new(
                                                                "• Anti-Hallucination Safety Guard & Surgical SEARCH/REPLACE Patching\n\
                                                                 • Central Snapshot Vault with 1-Click File & Turn Rollback\n\
                                                                 • Per-Workspace Persistent Memory & Symbol Cache\n\
                                                                 • Multi-Section Explorer, Interactive Breadcrumbs & Code Outline\n\
                                                                 • Real-time SSE, WebSocket & Socket.IO AI Transports",
                                                            )
                                                            .small()
                                                            .color(theme.dim),
                                                        );
                                                    });
                                                }
                                            }
                                        });
                                });
                        },
                    );
                });

                // 3. Clean Bottom Footer Bar
                ui.painter().line_segment(
                    [
                        egui::pos2(ui.min_rect().left(), ui.cursor().top()),
                        egui::pos2(ui.min_rect().right(), ui.cursor().top()),
                    ],
                    Stroke::new(1.0_f32, theme.border),
                );
                Frame::NONE
                    .fill(theme.panel)
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.set_width(728.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Reset to Defaults")
                                            .small()
                                            .color(Color32::from_rgb(0xF8, 0x51, 0x49)),
                                    ),
                                )
                                .clicked()
                            {
                                reset_defaults = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("   Done   ")
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme.accent),
                                    )
                                    .clicked()
                                {
                                    close_window = true;
                                }
                            });
                        });
                    });
            });

        if reset_defaults {
            let profiles = self.settings.ai_profiles.clone();
            let active_prof = self.settings.active_ai_profile;
            self.settings = Settings::default();
            self.settings.ai_profiles = profiles;
            self.settings.active_ai_profile = active_prof;
            self.settings.save();
            self.status_msg("Settings reset to defaults (AI profiles preserved)");
        } else if changed {
            self.settings.sanitize();
            self.settings.save();
        }
        if open_vault_now {
            self.settings.show_explorer = true;
            self.sidebar_tab = SidebarTab::Vault;
            self.reload_vault_state();
        }
        if close_window {
            self.show_settings = false;
        }
    }

    fn about_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let theme = self.theme;
        let mut open = true;
        egui::Window::new("About vcode")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.heading("vcode");
                ui.label(format!("Version {APP_VERSION}"));
                ui.add_space(4.0);
                ui.label("A fast, lightweight, native code editor for Windows.");
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Built with Rust, egui and syntect.")
                        .small()
                        .color(theme.dim),
                );
                ui.label(RichText::new("MIT licensed.").small().color(theme.dim));
            });
        if !open {
            self.show_about = false;
        }
    }

    fn shortcuts_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_shortcuts {
            return;
        }
        const SHORTCUTS: &[(&str, &str)] = &[
            ("Ctrl+N", "New file"),
            ("Ctrl+O", "Open file"),
            ("Ctrl+Shift+O", "Open folder"),
            ("Ctrl+S", "Save"),
            ("Ctrl+Shift+S", "Save as"),
            ("Ctrl+Alt+S", "Save all"),
            ("Ctrl+W", "Close tab"),
            ("Ctrl+Tab", "Next tab"),
            ("Ctrl+Shift+Tab", "Previous tab"),
            ("Ctrl+F", "Find"),
            ("Ctrl+H", "Find and replace"),
            ("F3", "Find next"),
            ("Shift+F3", "Find previous"),
            ("Ctrl+G", "Go to line"),
            ("Ctrl+B", "Toggle explorer"),
            ("Alt+Z", "Toggle word wrap"),
            ("Ctrl++", "Zoom in"),
            ("Ctrl+-", "Zoom out"),
            ("Ctrl+0", "Reset zoom"),
            ("Ctrl+/", "Toggle comment"),
            ("Ctrl+D", "Duplicate line"),
            ("Ctrl+Shift+K", "Delete line"),
            ("Alt+Up", "Move line up"),
            ("Alt+Down", "Move line down"),
        ];

        let mut open = true;
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Grid::new("vcode-shortcuts")
                    .num_columns(2)
                    .spacing([24.0, 4.0])
                    .show(ui, |ui| {
                        for (keys, description) in SHORTCUTS {
                            ui.label(RichText::new(*keys).monospace());
                            ui.label(*description);
                            ui.end_row();
                        }
                    });
            });
        if !open {
            self.show_shortcuts = false;
        }
    }

    fn go_to_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_go_to {
            return;
        }
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;
        egui::Window::new("Go to Line")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Line:");
                    let response = ui.add(
                        TextEdit::singleline(&mut self.go_to_text).desired_width(100.0),
                    );
                    if self.focus_go_to {
                        response.request_focus();
                        self.focus_go_to = false;
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        submit = true;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Go").clicked() {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if submit {
            if let Ok(line) = self.go_to_text.trim().parse::<usize>() {
                self.jump_to_line(line);
            }
            self.show_go_to = false;
        } else if !open || cancel {
            self.show_go_to = false;
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.confirm else { return };
        let name = self
            .tabs
            .get(confirm.index)
            .map(|tab| tab.display_name().to_owned())
            .unwrap_or_default();
        let theme = self.theme;
        let mut decision: Option<u8> = None;

        egui::Window::new("Unsaved Changes")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!("\"{name}\" has unsaved changes."));
                ui.label(RichText::new("Save before closing?").color(theme.dim));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        decision = Some(0);
                    }
                    if ui.button("Don't Save").clicked() {
                        decision = Some(1);
                    }
                    if ui.button("Cancel").clicked() {
                        decision = Some(2);
                    }
                });
            });

        match decision {
            Some(0) => {
                if self.save_tab(confirm.index, false) {
                    self.close_after_confirm(ctx, confirm);
                }
            }
            Some(1) => self.close_after_confirm(ctx, confirm),
            Some(2) => self.confirm = None,
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Actions
    // ------------------------------------------------------------------

    fn process_actions(&mut self, ctx: &egui::Context) {
        let actions = std::mem::take(&mut self.actions);
        for action in actions {
            match action {
                Action::NewFile => self.new_tab(),
                Action::OpenFile => self.open_file_dialog(),
                Action::OpenFolder => self.open_folder_dialog(),
                Action::OpenPath(path) | Action::OpenRecent(path) => self.open_path(path),
                Action::OpenPathAtLine(path, line) => {
                    self.open_path(path);
                    self.jump_to_line(line);
                }
                Action::Save => {
                    let index = self.active;
                    self.save_tab(index, false);
                }
                Action::SaveAs => {
                    let index = self.active;
                    self.save_tab(index, true);
                }
                Action::SaveAll => self.save_all(),
                Action::CloseTab(index) => self.request_close(ctx, index, CloseMode::One),
                Action::CloseOtherTabs(keep) => {
                    let keep_id = self.tabs.get(keep).map(|t| t.id);
                    self.tabs.retain(|t| Some(t.id) == keep_id || t.is_dirty());
                    self.active = self
                        .tabs
                        .iter()
                        .position(|t| Some(t.id) == keep_id)
                        .unwrap_or(0);
                    self.persist();
                }
                Action::CloseTabsToRight(index) => {
                    let mut i = self.tabs.len();
                    while i > index + 1 {
                        i -= 1;
                        if !self.tabs[i].is_dirty() {
                            self.tabs.remove(i);
                        }
                    }
                    self.active = self.active.min(self.tabs.len().saturating_sub(1));
                    self.persist();
                }
                Action::CloseSavedTabs => {
                    self.tabs.retain(|t| t.is_dirty());
                    self.active = self.active.min(self.tabs.len().saturating_sub(1));
                    self.persist();
                }
                Action::CopyTabPath(index, relative) => {
                    if let Some(path) = self.tabs.get(index).and_then(|t| t.path.as_deref()) {
                        let text = if relative {
                            self.explorer
                                .root
                                .as_deref()
                                .and_then(|r| path.strip_prefix(r).ok())
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| path.display().to_string())
                        } else {
                            path.display().to_string()
                        };
                        ctx.copy_text(text);
                        self.status_msg("Copied path to clipboard");
                    }
                }
                Action::RevealInExplorer(path) => {
                    let arg = format!("/select,\"{}\"", path.display());
                    let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
                }
                Action::CloseCurrent => {
                    let index = self.active;
                    self.request_close(ctx, index, CloseMode::One);
                }
                Action::CloseAll => {
                    if let Some(index) = self.tabs.iter().position(|tab| tab.is_dirty()) {
                        self.confirm = Some(Confirm {
                            index,
                            mode: CloseMode::All,
                        });
                    } else {
                        self.tabs.clear();
                        self.active = 0;
                    }
                }
                Action::Reload => self.reload_active(),
                Action::Quit => self.request_quit(ctx),
                Action::Find => self.open_find(ctx, false),
                Action::Replace => self.open_find(ctx, true),
                Action::FindNext => self.find_next(),
                Action::FindPrev => self.find_prev(),
                Action::CloseFind => {
                    self.find.open = false;
                    self.find.matches.clear();
                    self.find.jump = None;
                    self.find.last_key = 0;
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        tab.pending_focus = true;
                    }
                }
                Action::ReplaceCurrent => self.replace_current(),
                Action::ReplaceAll => self.replace_all(),
                Action::GoToLine => {
                    self.show_go_to = true;
                    self.focus_go_to = true;
                    self.go_to_text.clear();
                }
                Action::OpenPalette(commands_only) => {
                    self.show_palette = true;
                    self.focus_palette = true;
                    self.palette_query = if commands_only {
                        ">".to_owned()
                    } else {
                        String::new()
                    };
                    self.palette_files = self.explorer.collect_files(500);
                }
                Action::OpenSearchPanel => {
                    self.settings.show_explorer = true;
                    self.sidebar_tab = SidebarTab::Search;
                    self.focus_ws_search = true;
                    self.settings.save();
                }
                Action::OpenSettings => {
                    self.show_settings = true;
                }
                Action::ToggleAiPanel => {
                    self.settings.show_ai_panel = !self.settings.show_ai_panel;
                    self.settings.save();
                }
                Action::AddSelectionToAi => {
                    if let Some((start, end)) = self.cursor_selection(ctx) {
                        if start < end {
                            if let Some(tab) = self.tabs.get(self.active) {
                                let snippet = tab.text[start..end].to_owned();
                                let file_name = tab.display_name().to_owned();
                                let full_path = tab.path.clone();
                                let rel_path = full_path
                                    .as_deref()
                                    .and_then(|p| {
                                        self.explorer
                                            .root
                                            .as_deref()
                                            .and_then(|r| p.strip_prefix(r).ok())
                                    })
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| file_name.clone());
                                let start_line = tab.text[..start]
                                    .bytes()
                                    .filter(|&b| b == b'\n')
                                    .count()
                                    + 1;
                                let end_byte = end.saturating_sub(1).max(start).min(tab.text.len());
                                let end_line = tab.text[..end_byte]
                                    .bytes()
                                    .filter(|&b| b == b'\n')
                                    .count()
                                    + 1;
                                let chip = AiContextChip {
                                    file_name: file_name.clone(),
                                    rel_path,
                                    full_path,
                                    start_line,
                                    end_line,
                                    code: snippet,
                                };
                                let badge = chip.line_badge();
                                self.ai_attachments.retain(|c| {
                                    !(c.file_name == chip.file_name
                                        && c.start_line == chip.start_line
                                        && c.end_line == chip.end_line)
                                });
                                self.ai_attachments.push(chip);
                                self.settings.show_ai_panel = true;
                                self.focus_ai_input = true;
                                self.settings.save();
                                self.status_msg(format!(
                                    "Attached {file_name} ({badge}) to AI Chat"
                                ));
                            }
                        }
                    }
                }
                Action::OpenInlineAi => {
                    let snippet = self
                        .cursor_selection(ctx)
                        .and_then(|(s, e)| {
                            if s < e {
                                self.tabs.get(self.active).map(|t| t.text[s..e].to_owned())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();
                    self.inline_ai_context = snippet;
                    self.inline_ai_query.clear();
                    self.show_inline_ai = true;
                    self.focus_inline_ai = true;
                }
                Action::ExplainSelectionWithAi => {
                    if let Some((start, end)) = self.cursor_selection(ctx) {
                        if start < end {
                            if let Some(tab) = self.tabs.get(self.active) {
                                let snippet = tab.text[start..end].to_owned();
                                let name = tab.display_name().to_owned();
                                let prompt = format!(
                                    "Explain this selected code from `{name}` clearly:\n```\n{snippet}\n```"
                                );
                                self.settings.show_ai_panel = true;
                                self.settings.save();
                                self.send_ai_prompt(ctx, prompt);
                            }
                        }
                    }
                }
                Action::FixSelectionWithAi => {
                    if let Some((start, end)) = self.cursor_selection(ctx) {
                        if start < end {
                            if let Some(tab) = self.tabs.get(self.active) {
                                let snippet = tab.text[start..end].to_owned();
                                let name = tab.display_name().to_owned();
                                let prompt = format!(
                                    "Fix any bugs and cleanly refactor this selected code from `{name}` using a surgical <patch_file>:\n```\n{snippet}\n```"
                                );
                                self.settings.show_ai_panel = true;
                                self.settings.save();
                                self.send_ai_prompt(ctx, prompt);
                            }
                        }
                    }
                }
                Action::RunSelectionInTerminal => {
                    if let Some((start, end)) = self.cursor_selection(ctx) {
                        if start < end {
                            if let Some(tab) = self.tabs.get(self.active) {
                                let snippet = tab.text[start..end].trim().to_owned();
                                if !snippet.is_empty() {
                                    self.run_in_terminal(ctx, &snippet);
                                }
                            }
                        }
                    }
                }
                Action::TransformSelection(kind) => {
                    self.transform_selection(ctx, kind);
                }
                Action::ToggleTerminal => {
                    self.settings.show_terminal = !self.settings.show_terminal;
                    if self.settings.show_terminal {
                        self.ensure_terminal_tab();
                        if let Some(t) = self.terminals.get_mut(self.active_terminal) {
                            t.focus_input = true;
                        }
                    }
                    self.settings.save();
                }
                Action::NewTerminal(shell) => {
                    self.settings.show_terminal = true;
                    self.spawn_terminal_tab(shell);
                    self.settings.save();
                }
                Action::RunActiveFileInTerminal => {
                    let path_opt = self.tabs.get(self.active).and_then(|t| t.path.clone());
                    if let Some(path) = path_opt {
                        if let Some(cmd) = crate::terminal::run_command_for_file(&path) {
                            self.run_in_terminal(ctx, &cmd);
                        } else {
                            self.status_msg(format!(
                                "No auto-runner configured for {}",
                                path.display()
                            ));
                        }
                    } else {
                        self.status_msg("Save the file first before running it in Terminal");
                    }
                }
                Action::ToggleWrap => {
                    self.settings.wrap = !self.settings.wrap;
                    let state = if self.settings.wrap { "on" } else { "off" };
                    self.status_msg(format!("Word wrap {state}"));
                    self.settings.save();
                }
                Action::ToggleExplorer => {
                    self.settings.show_explorer = !self.settings.show_explorer;
                    self.settings.save();
                }
                Action::ToggleLineEnding => {
                    if let Some(tab) = self.tabs.get_mut(self.active) {
                        tab.toggle_line_ending();
                        let label = tab.line_ending.label();
                        self.status_msg(format!("Line ending set to {label}"));
                    }
                }
                Action::CycleTabWidth => {
                    self.settings.tab_width = match self.settings.tab_width {
                        2 => 4,
                        4 => 8,
                        _ => 2,
                    };
                    self.status_msg(format!("Tab width: {} spaces", self.settings.tab_width));
                    self.settings.save();
                }
                Action::ZoomIn => {
                    self.settings.font_size = (self.settings.font_size + 1.0).clamp(8.0, 48.0);
                    self.settings.save();
                }
                Action::ZoomOut => {
                    self.settings.font_size = (self.settings.font_size - 1.0).clamp(8.0, 48.0);
                    self.settings.save();
                }
                Action::ZoomReset => {
                    self.settings.font_size = 14.0;
                    self.settings.save();
                }
                Action::SetTheme(key) => {
                    self.settings.theme = key.to_owned();
                    self.theme = Theme::by_key(key);
                    self.applied_theme = None;
                    self.status_msg(format!("Theme: {}", self.theme.name));
                    self.settings.save();
                }
                Action::ToggleHidden => {
                    self.settings.show_hidden = !self.settings.show_hidden;
                    self.explorer.set_show_hidden(self.settings.show_hidden);
                    self.settings.save();
                }
                Action::RefreshExplorer => {
                    self.explorer.refresh();
                }
                Action::CollapseExplorer => {
                    self.explorer.collapse_all();
                }
                Action::ToggleComment => self.toggle_comment(ctx),
                Action::DuplicateLine => self.duplicate_line(ctx),
                Action::DeleteLine => self.delete_line(ctx),
                Action::MoveLineUp => self.move_line(true),
                Action::MoveLineDown => self.move_line(false),
                Action::Copy => self.copy_selection(ctx),
                Action::Cut => self.cut_selection(ctx),
                Action::Paste => self.paste_clipboard(ctx),
                Action::SelectAll => self.select_all(ctx),
                Action::NextTab => self.switch_tab(1),
                Action::PrevTab => self.switch_tab(-1),
                Action::About => self.show_about = true,
                Action::Shortcuts => self.show_shortcuts = true,
                Action::ClearRecent => {
                    self.settings.clear_recent();
                    self.settings.save();
                }
            }
        }
    }

    fn new_tab(&mut self) {
        self.untitled_count += 1;
        let tab = Tab::new_untitled(
            self.next_tab_id,
            self.untitled_count,
            self.highlighter.plain_text(),
        );
        self.next_tab_id += 1;
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.pending_focus = true;
        }
    }

    fn switch_tab(&mut self, delta: isize) {
        let len = self.tabs.len();
        if len < 2 {
            return;
        }
        let current = self.active as isize;
        let next = (current + delta).rem_euclid(len as isize) as usize;
        self.active = next;
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.pending_focus = true;
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        if let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.path.as_deref() == Some(path.as_path()))
        {
            self.active = index;
            if let Some(tab) = self.tabs.get_mut(index) {
                tab.pending_focus = true;
            }
            return;
        }

        match Tab::load(self.next_tab_id, &path) {
            Ok(mut tab) => {
                tab.syntax = self.highlighter.detect_syntax(Some(&path), &tab.text);
                self.next_tab_id += 1;
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    tab.pending_focus = true;
                }
                self.settings.push_recent(&path);
                self.status_msg(format!("Opened {}", path.display()));
                self.persist();
            }
            Err(error) => self.status_msg(format!("Could not open {}: {error}", path.display())),
        }
    }

    fn open_file_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new();
        if let Some(root) = &self.explorer.root {
            dialog = dialog.set_directory(root);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_path(path);
        }
    }

    fn open_folder_dialog(&mut self) {
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        self.settings.last_folder = Some(folder.to_string_lossy().to_string());
        self.settings.show_explorer = true;
        self.explorer.open(folder, self.settings.show_hidden);
        self.settings.save();
    }

    fn save_tab(&mut self, index: usize, save_as: bool) -> bool {
        let Some(tab) = self.tabs.get(index) else {
            return false;
        };
        let existing = tab.path.clone();
        let name = tab.display_name().to_owned();
        let target = if save_as { None } else { existing };
        let target = match target {
            Some(path) => path,
            None => {
                let mut dialog = rfd::FileDialog::new().set_file_name(&name);
                if let Some(root) = self.explorer.root.as_ref() {
                    dialog = dialog.set_directory(root);
                }
                let Some(path) = dialog.save_file() else {
                    return false;
                };
                path
            }
        };

        let result = self.tabs.get_mut(index).map(|tab| tab.save_to(&target));
        match result {
            Some(Ok(())) => {
                self.settings.push_recent(&target);
                if let Some(tab) = self.tabs.get_mut(index) {
                    tab.syntax = self.highlighter.detect_syntax(tab.path.as_deref(), &tab.text);
                    tab.cache.invalidate();
                }
                self.status_msg(format!("Saved {}", target.display()));
                self.persist();
                true
            }
            Some(Err(error)) => {
                self.status_msg(format!("Could not save: {error}"));
                false
            }
            None => false,
        }
    }

    fn save_all(&mut self) {
        let indices: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.is_dirty())
            .map(|(index, _)| index)
            .collect();
        let mut saved = 0usize;
        for index in indices {
            if self.save_tab(index, false) {
                saved += 1;
            }
        }
        if saved > 0 {
            self.status_msg(format!("Saved {saved} file(s)"));
        }
    }

    fn request_close(&mut self, _ctx: &egui::Context, index: usize, mode: CloseMode) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs[index].is_dirty() {
            self.confirm = Some(Confirm { index, mode });
        } else {
            self.close_now(_ctx, index, mode);
        }
    }

    fn close_after_confirm(&mut self, ctx: &egui::Context, confirm: Confirm) {
        self.confirm = None;
        self.close_now(ctx, confirm.index, confirm.mode);
    }

    fn close_now(&mut self, ctx: &egui::Context, index: usize, mode: CloseMode) {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if index < self.active {
                self.active = self.active.saturating_sub(1);
            }
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len().saturating_sub(1);
        }

        match mode {
            CloseMode::One => {}
            CloseMode::All | CloseMode::Quit => {
                if let Some(next) = self.tabs.iter().position(|tab| tab.is_dirty()) {
                    self.confirm = Some(Confirm { index: next, mode });
                } else if mode == CloseMode::Quit {
                    self.persist();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else {
                    self.tabs.clear();
                    self.active = 0;
                }
            }
        }
        self.persist();
    }

    fn request_quit(&mut self, ctx: &egui::Context) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.is_dirty()) {
            self.confirm = Some(Confirm {
                index,
                mode: CloseMode::Quit,
            });
        } else {
            self.persist();
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn reload_active(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let Some(path) = tab.path.clone() else {
            self.status_msg("This buffer is not saved to a file");
            return;
        };
        let id = tab.id;
        match Tab::load(id, &path) {
            Ok(mut fresh) => {
                fresh.syntax = self.highlighter.detect_syntax(Some(&path), &fresh.text);
                self.tabs[self.active] = fresh;
                self.status_msg(format!("Reloaded {}", path.display()));
            }
            Err(error) => self.status_msg(format!("Could not reload: {error}")),
        }
    }

    // ------------------------------------------------------------------
    // Find / replace
    // ------------------------------------------------------------------

    fn refresh_find(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            self.find.matches.clear();
            self.find.last_key = 0;
            return;
        };
        let key = self.find.key(tab.id, tab.revision);
        if key != self.find.last_key {
            self.find.last_key = key;
            self.find.recompute(&tab.text);
        }
    }

    fn take_find_jump(&mut self) {
        let Some(range) = self.find.jump.take() else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.pending_select = Some(range.clone());
            tab.pending_scroll = Some(range.start);
        }
    }

    fn open_find(&mut self, ctx: &egui::Context, replace: bool) {
        self.find.open = true;
        self.find.replace_open = replace;
        self.find.focus_query = true;
        self.find.last_key = 0;
        self.find.reset_navigation();

        if let Some(tab) = self.tabs.get(self.active) {
            let id = Id::new(("vcode-editor", tab.id));
            if let Some(state) = TextEditState::load(ctx, id) {
                if let Some(range) = state.cursor.char_range() {
                    let sorted = range.as_sorted_char_range();
                    if sorted.start != sorted.end {
                        let start = editor::char_to_byte_index(&tab.text, sorted.start);
                        let end = editor::char_to_byte_index(&tab.text, sorted.end);
                        let selected = &tab.text[start..end];
                        if !selected.contains('\n') && selected.chars().count() <= 200 {
                            self.find.query = selected.to_owned();
                        }
                    }
                }
            }
        }
    }

    fn find_next(&mut self) {
        if self.find.matches.is_empty() {
            if !self.find.query.is_empty() {
                self.status_msg("No results");
            }
            return;
        }
        self.find.next_match();
    }

    fn find_prev(&mut self) {
        if self.find.matches.is_empty() {
            return;
        }
        self.find.previous_match();
    }

    fn replace_current(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if self.find.replace_current(&mut tab.text) {
            tab.note_edit();
            self.find.recompute(&tab.text);
            if let Some(range) = self.find.current_range() {
                tab.pending_select = Some(range.clone());
                tab.pending_scroll = Some(range.start);
            }
        }
    }

    fn replace_all(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let count = self.find.replace_all(&mut tab.text);
        if count > 0 {
            tab.note_edit();
        }
        self.find.recompute(&tab.text);
        self.status_msg(format!("Replaced {count} occurrence(s)"));
    }

    fn jump_to_line(&mut self, line: usize) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let total = editor::line_count(&tab.text);
        let line = line.clamp(1, total);
        let range = editor::line_byte_range(&tab.text, line);
        tab.pending_select = Some(range.start..range.start);
        tab.pending_scroll = Some(range.start);
        tab.pending_focus = true;
    }

    // ------------------------------------------------------------------
    // Text editing helpers
    // ------------------------------------------------------------------

    fn cursor_selection(&self, ctx: &egui::Context) -> Option<(usize, usize)> {
        let tab = self.tabs.get(self.active)?;
        let id = Id::new(("vcode-editor", tab.id));
        if let Some(state) = TextEditState::load(ctx, id) {
            if let Some(range) = state.cursor.char_range() {
                let sorted = range.as_sorted_char_range();
                let start = editor::char_to_byte_index(&tab.text, sorted.start);
                let end = editor::char_to_byte_index(&tab.text, sorted.end);
                if start < end {
                    return Some((start, end));
                }
                if let Some(saved) = &tab.last_selection {
                    if saved.start < saved.end
                        && saved.end <= tab.text.len()
                        && tab.text.is_char_boundary(saved.start)
                        && tab.text.is_char_boundary(saved.end)
                    {
                        return Some((saved.start, saved.end));
                    }
                }
                return Some((start, end));
            }
        }
        if let Some(saved) = &tab.last_selection {
            if saved.start < saved.end
                && saved.end <= tab.text.len()
                && tab.text.is_char_boundary(saved.start)
                && tab.text.is_char_boundary(saved.end)
            {
                return Some((saved.start, saved.end));
            }
        }
        None
    }

    fn transform_selection(&mut self, ctx: &egui::Context, kind: TextTransform) {
        let Some((start, end)) = self.cursor_selection(ctx) else {
            return;
        };
        if start >= end {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let slice = tab.text[start..end].to_owned();
        let transformed = match kind {
            TextTransform::Uppercase => slice.to_uppercase(),
            TextTransform::Lowercase => slice.to_lowercase(),
            TextTransform::TitleCase => slice
                .split_inclusive(|c: char| c.is_whitespace())
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase()),
                        None => String::new(),
                    }
                })
                .collect::<String>(),
            TextTransform::SortLines => {
                let mut lines: Vec<&str> = slice.lines().collect();
                lines.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
                let mut out = lines.join("\n");
                if slice.ends_with('\n') {
                    out.push('\n');
                }
                out
            }
            TextTransform::DeduplicateLines => {
                let mut seen = std::collections::HashSet::new();
                let mut lines = Vec::new();
                for l in slice.lines() {
                    if seen.insert(l) {
                        lines.push(l);
                    }
                }
                let mut out = lines.join("\n");
                if slice.ends_with('\n') {
                    out.push('\n');
                }
                out
            }
            TextTransform::FormatJson => match serde_json::from_str::<serde_json::Value>(&slice) {
                Ok(v) => serde_json::to_string_pretty(&v).unwrap_or(slice),
                Err(e) => {
                    self.status_msg(format!("Invalid JSON selection: {e}"));
                    return;
                }
            },
        };
        let new_end = start + transformed.len();
        tab.text.replace_range(start..end, &transformed);
        tab.note_edit();
        tab.last_selection = Some(start..new_end);
        tab.pending_select = Some(start..new_end);
        tab.pending_focus = true;
        self.status_msg("Transformed selection");
    }

    fn copy_selection(&mut self, ctx: &egui::Context) {
        let Some((start, end)) = self.cursor_selection(ctx) else {
            return;
        };
        if start == end {
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let text = tab.text[start..end].to_owned();
        ctx.copy_text(text);
        self.status_msg("Copied");
    }

    fn cut_selection(&mut self, ctx: &egui::Context) {
        let Some((start, end)) = self.cursor_selection(ctx) else {
            return;
        };
        if start == end {
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let text = tab.text[start..end].to_owned();
        ctx.copy_text(text);
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.text.replace_range(start..end, "");
            tab.note_edit();
            tab.last_selection = None;
            tab.pending_select = Some(start..start);
            tab.pending_focus = true;
        }
        self.status_msg("Cut");
    }

    fn paste_clipboard(&mut self, ctx: &egui::Context) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            self.status_msg("Clipboard is not available");
            return;
        };
        let Ok(raw) = clipboard.get_text() else {
            return;
        };
        let clip = raw.replace("\r\n", "\n").replace('\r', "\n");

        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let (start, end) = match self.cursor_selection(ctx) {
            Some((start, end)) => (start, end),
            None => (tab.text.len(), tab.text.len()),
        };
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.text.replace_range(start..end, &clip);
            tab.note_edit();
            let caret = start + clip.len();
            tab.pending_select = Some(caret..caret);
            tab.pending_focus = true;
        }
    }

    fn select_all(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let id = Id::new(("vcode-editor", tab.id));
        let count = tab.text.chars().count();
        let mut state = TextEditState::load(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(count),
        )));
        state.store(ctx, id);
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.pending_focus = true;
        }
    }

    fn toggle_comment(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let prefix = comment_prefix(&tab.syntax);
        let (start, end) = self
            .cursor_selection(ctx)
            .unwrap_or((tab.text.len(), tab.text.len()));
        let range = editor::expand_to_lines(&tab.text, start..end.max(start));
        let block = &tab.text[range.clone()];
        let mut lines: Vec<String> = block.split('\n').map(|line| line.to_owned()).collect();

        let all_commented = lines
            .iter()
            .filter(|line| !line.trim().is_empty())
            .all(|line| line.trim_start().starts_with(prefix));

        for line in &mut lines {
            if line.trim().is_empty() {
                continue;
            }
            if all_commented {
                if let Some(position) = line.find(prefix) {
                    let mut rest = &line[position + prefix.len()..];
                    if let Some(stripped) = rest.strip_prefix(' ') {
                        rest = stripped;
                    }
                    *line = format!("{}{}", &line[..position], rest);
                }
            } else {
                let indent = line.len() - line.trim_start().len();
                let (head, tail) = line.split_at(indent);
                *line = format!("{head}{prefix} {tail}");
            }
        }

        let new_block = lines.join("\n");
        if new_block == block {
            return;
        }
        let new_end = range.start + new_block.len();
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.text.replace_range(range.clone(), &new_block);
            tab.note_edit();
            tab.pending_select = Some(range.start..new_end);
            tab.pending_focus = true;
        }
    }

    fn duplicate_line(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let line = self
            .cursor_selection(ctx)
            .map(|(start, _)| editor::line_at_byte(&tab.text, start))
            .unwrap_or(tab.cursor_line);
        let starts = editor::line_starts(&tab.text);
        let index = line.saturating_sub(1).min(starts.len() - 1);
        let start = starts[index];
        let end = starts.get(index + 1).copied().unwrap_or(tab.text.len());
        let block = tab.text[start..end].to_owned();

        let (insert_at, insertion, caret) = if end == tab.text.len() && !block.ends_with('\n') {
            (end, format!("\n{block}"), end + 1)
        } else {
            (end, block.clone(), end)
        };

        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.text.insert_str(insert_at, &insertion);
            tab.note_edit();
            tab.pending_select = Some(caret..caret);
            tab.pending_scroll = Some(caret);
            tab.pending_focus = true;
        }
    }

    fn delete_line(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.text.is_empty() {
            return;
        }
        let line = self
            .cursor_selection(ctx)
            .map(|(start, _)| editor::line_at_byte(&tab.text, start))
            .unwrap_or(tab.cursor_line);
        let starts = editor::line_starts(&tab.text);
        let index = line.saturating_sub(1).min(starts.len() - 1);
        let start = starts[index];
        let end = starts.get(index + 1).copied().unwrap_or(tab.text.len());

        let (remove, caret) = if end == tab.text.len() && start > 0 {
            (start - 1..end, start - 1)
        } else {
            (start..end, start)
        };

        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.text.replace_range(remove, "");
            tab.note_edit();
            tab.pending_select = Some(caret..caret);
            tab.pending_scroll = Some(caret);
            tab.pending_focus = true;
        }
    }

    fn move_line(&mut self, up: bool) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let line = tab.cursor_line;
        let total = editor::line_count(&tab.text);
        if (up && line <= 1) || (!up && line >= total) {
            return;
        }
        let starts = editor::line_starts(&tab.text);
        let (first, second) = if up {
            (line - 2, line - 1)
        } else {
            (line - 1, line)
        };
        let start_first = starts[first];
        let start_second = starts[second];
        let end_second = starts
            .get(second + 1)
            .copied()
            .unwrap_or(tab.text.len());
        let block_first = tab.text[start_first..start_second].to_owned();
        let block_second = tab.text[start_second..end_second].to_owned();

        let (second_text, first_text) = if block_second.ends_with('\n') {
            (block_second, block_first)
        } else {
            (
                format!("{block_second}\n"),
                block_first.trim_end_matches('\n').to_owned(),
            )
        };
        let new_block = format!("{second_text}{first_text}");
        let new_text = format!(
            "{}{}{}",
            &tab.text[..start_first],
            new_block,
            &tab.text[end_second..]
        );
        let moved_line = if up { line - 1 } else { line + 1 };

        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.text = new_text;
            tab.note_edit();
            let starts = editor::line_starts(&tab.text);
            let caret = starts
                .get(moved_line.saturating_sub(1))
                .copied()
                .unwrap_or(0);
            tab.pending_select = Some(caret..caret);
            tab.pending_scroll = Some(caret);
            tab.pending_focus = true;
        }
    }
}

impl eframe::App for VcodeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_theme_if_needed(ctx);
        self.fit_window(ctx);
        self.handle_close_request(ctx);
        self.handle_shortcuts(ctx);
        self.handle_dropped(ctx);
        self.refresh_find();

        self.poll_ai_events();
        for term in &mut self.terminals {
            term.poll();
        }
        self.menu_bar(ctx);
        self.status_bar(ctx);
        self.activity_bar(ctx);
        if self.settings.show_explorer {
            self.explorer_panel(ctx);
        }
        if self.settings.show_ai_panel {
            self.ai_panel(ctx);
        }
        if self.settings.show_terminal {
            self.terminal_panel(ctx);
        }
        self.tab_bar(ctx);
        self.find_bar(ctx);
        self.refresh_find();
        self.editor_panel(ctx);
        self.dialogs(ctx);
        self.process_actions(ctx);
        self.update_window_size(ctx);
        self.expire_status(ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = self.theme.bg.to_array();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist();
    }
}

// ----------------------------------------------------------------------
// Editor widget
// ----------------------------------------------------------------------

fn draw_editor(
    ui: &mut Ui,
    tab: &mut Tab,
    highlighter: &Highlighter,
    theme: &'static Theme,
    font_size: f32,
    wrap: bool,
    find_marks: Option<&FindMarks<'_>>,
    find_key: u64,
) -> Option<Action> {
    let text_id = Id::new(("vcode-editor", tab.id));

    if let Some(range) = tab.pending_select.take() {
        let start = editor::byte_to_char_index(&tab.text, range.start);
        let end = editor::byte_to_char_index(&tab.text, range.end);
        let mut state = TextEditState::load(ui.ctx(), text_id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(start), CCursor::new(end))));
        state.store(ui.ctx(), text_id);
        tab.pending_scroll = Some(range.start);
    }
    if tab.pending_focus {
        tab.pending_focus = false;
        ui.memory_mut(|memory| memory.request_focus(text_id));
    }

    let pending_scroll = tab.pending_scroll.take();
    let total_lines = editor::line_count(&tab.text);
    let digits = total_lines.to_string().len().max(2);
    let char_width = ui.fonts(|fonts| fonts.glyph_width(&FontId::monospace(font_size), '0'));
    let gutter_width = (char_width * digits as f32 + 22.0).ceil().min(120.0);
    let active_line = tab.cursor_line;

    let mut tab_last_selection = tab.last_selection.clone();
    let (changed, cursor_index, selection_chars, updated_last_sel, context_action) = {
        let text = &mut tab.text;
        let revision = tab.revision;
        let cache = &mut tab.cache;
        let syntax = tab.syntax.clone();
        let mut layouter =
            |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| -> Arc<egui::Galley> {
                cache.ensure(
                    ui,
                    buffer.as_str(),
                    revision,
                    highlighter,
                    &syntax,
                    theme,
                    font_size,
                    wrap,
                    wrap_width,
                    find_marks,
                    find_key,
                )
            };

        ScrollArea::both()
            .id_salt(("vcode-editor-scroll", tab.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let available = ui.available_width();
                let desired_width = if wrap {
                    (available - gutter_width - 16.0).max(80.0)
                } else {
                    f32::INFINITY
                };

                let background_index = ui.painter().add(Shape::Noop);
                let output = TextEdit::multiline(text)
                    .id(text_id)
                    .frame(false)
                    .desired_width(desired_width)
                    .desired_rows(1)
                    .margin(Margin {
                        left: gutter_width as i8,
                        right: 12,
                        top: 8,
                        bottom: 8,
                    })
                    .font(FontId::monospace(font_size))
                    .text_color(theme.text)
                    .background_color(Color32::TRANSPARENT)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui);

                let clip = ui.clip_rect();
                let galley = output.galley.clone();
                let origin = output.galley_pos;

                if let Some(range) = output.cursor_range {
                    let cursor_rect = galley.pos_from_cursor(range.primary);
                    let top = origin.y + cursor_rect.top();
                    let bottom = origin.y + cursor_rect.bottom();
                    if bottom >= clip.top() && top <= clip.bottom() {
                        let rect = egui::Rect::from_min_max(
                            egui::pos2(clip.left(), top),
                            egui::pos2(clip.right(), bottom),
                        );
                        ui.painter().set(
                            background_index,
                            Shape::rect_filled(rect, CornerRadius::ZERO, theme.current_line),
                        );
                    }
                }

                let gutter_rect = egui::Rect::from_min_max(
                    egui::pos2(clip.left(), clip.top()),
                    egui::pos2(clip.left() + gutter_width, clip.bottom()),
                );
                ui.painter()
                    .rect_filled(gutter_rect, CornerRadius::ZERO, theme.bg);
                ui.painter().line_segment(
                    [
                        egui::pos2(gutter_rect.right(), clip.top()),
                        egui::pos2(gutter_rect.right(), clip.bottom()),
                    ],
                    Stroke::new(1.0_f32, theme.border),
                );

                let number_font = FontId::monospace(font_size);
                let mut line = 1usize;
                let mut is_line_start = true;
                for placed in &galley.rows {
                    if is_line_start {
                        let row_rect = placed.rect().translate(origin.to_vec2());
                        if row_rect.bottom() >= clip.top() && row_rect.top() <= clip.bottom() {
                            let color = if line == active_line {
                                theme.active_text
                            } else {
                                theme.dim
                            };
                            ui.painter().text(
                                egui::pos2(gutter_rect.right() - 8.0, row_rect.top()),
                                Align2::RIGHT_TOP,
                                line.to_string(),
                                number_font.clone(),
                                color,
                            );
                        }
                    }
                    if placed.ends_with_newline {
                        line += 1;
                        is_line_start = true;
                    } else {
                        is_line_start = false;
                    }
                }

                if let Some(byte) = pending_scroll {
                    let char_index = editor::byte_to_char_index(text, byte.min(text.len()));
                    let rect = galley
                        .pos_from_cursor(CCursor::new(char_index))
                        .translate(origin.to_vec2());
                    ui.scroll_to_rect(rect, Some(Align::Center));
                }

                let changed = output.response.changed();
                let cursor = output.cursor_range.map(|range| range.primary.index);
                let live_sel_bytes = output.cursor_range.and_then(|range| {
                    let sorted = range.as_sorted_char_range();
                    if sorted.start < sorted.end {
                        let s = editor::char_to_byte_index(text, sorted.start);
                        let e = editor::char_to_byte_index(text, sorted.end);
                        Some(s..e)
                    } else {
                        None
                    }
                });
                let selection = output
                    .cursor_range
                    .map(|range| range.as_sorted_char_range().len())
                    .unwrap_or(0);

                // Preserve selection across right-click context menu!
                if let Some(ref b_range) = live_sel_bytes {
                    tab_last_selection = Some(b_range.clone());
                } else if output.response.secondary_clicked() {
                    // Right-clicking must NOT clear the active selection: restore it immediately
                    if let Some(ref saved) = tab_last_selection {
                        if saved.start < saved.end && saved.end <= text.len() {
                            let s = editor::byte_to_char_index(text, saved.start);
                            let e = editor::byte_to_char_index(text, saved.end);
                            let mut st =
                                TextEditState::load(ui.ctx(), text_id).unwrap_or_default();
                            st.cursor.set_char_range(Some(CCursorRange::two(
                                CCursor::new(s),
                                CCursor::new(e),
                            )));
                            st.store(ui.ctx(), text_id);
                        }
                    }
                } else if output.response.clicked() || changed {
                    tab_last_selection = None;
                }

                let has_selection = selection > 0
                    || tab_last_selection
                        .as_ref()
                        .map(|r| r.start < r.end && r.end <= text.len())
                        .unwrap_or(false);

                let mut menu_action: Option<Action> = None;
                output.response.context_menu(|ui| {
                    ui.set_min_width(210.0);
                    if has_selection {
                        if ui.button("Add Selection to AI Chat").clicked() {
                            menu_action = Some(Action::AddSelectionToAi);
                            ui.close();
                        }
                        if ui.button("Ask AI Directly... (Ctrl+I)").clicked() {
                            menu_action = Some(Action::OpenInlineAi);
                            ui.close();
                        }
                        if ui.button("Explain Selection with AI").clicked() {
                            menu_action = Some(Action::ExplainSelectionWithAi);
                            ui.close();
                        }
                        if ui.button("Fix / Refactor Selection with AI").clicked() {
                            menu_action = Some(Action::FixSelectionWithAi);
                            ui.close();
                        }
                        if ui.button("Run Selection in Terminal").clicked() {
                            menu_action = Some(Action::RunSelectionInTerminal);
                            ui.close();
                        }
                        ui.separator();
                    } else {
                        if ui.button("Ask AI Directly... (Ctrl+I)").clicked() {
                            menu_action = Some(Action::OpenInlineAi);
                            ui.close();
                        }
                        ui.separator();
                    }
                    if ui.button("Cut (Ctrl+X)").clicked() {
                        menu_action = Some(Action::Cut);
                        ui.close();
                    }
                    if ui.button("Copy (Ctrl+C)").clicked() {
                        menu_action = Some(Action::Copy);
                        ui.close();
                    }
                    if ui.button("Paste (Ctrl+V)").clicked() {
                        menu_action = Some(Action::Paste);
                        ui.close();
                    }
                    if ui.button("Select All (Ctrl+A)").clicked() {
                        menu_action = Some(Action::SelectAll);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Toggle Comment (Ctrl+/)").clicked() {
                        menu_action = Some(Action::ToggleComment);
                        ui.close();
                    }
                    if ui.button("Duplicate Line (Ctrl+D)").clicked() {
                        menu_action = Some(Action::DuplicateLine);
                        ui.close();
                    }
                    if has_selection {
                        ui.menu_button("Transform Selection", |ui| {
                            if ui.button("UPPERCASE").clicked() {
                                menu_action =
                                    Some(Action::TransformSelection(TextTransform::Uppercase));
                                ui.close();
                            }
                            if ui.button("lowercase").clicked() {
                                menu_action =
                                    Some(Action::TransformSelection(TextTransform::Lowercase));
                                ui.close();
                            }
                            if ui.button("Title Case").clicked() {
                                menu_action =
                                    Some(Action::TransformSelection(TextTransform::TitleCase));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Sort Lines (A→Z)").clicked() {
                                menu_action =
                                    Some(Action::TransformSelection(TextTransform::SortLines));
                                ui.close();
                            }
                            if ui.button("Remove Duplicate Lines").clicked() {
                                menu_action = Some(Action::TransformSelection(
                                    TextTransform::DeduplicateLines,
                                ));
                                ui.close();
                            }
                            if ui.button("Format JSON (Pretty)").clicked() {
                                menu_action =
                                    Some(Action::TransformSelection(TextTransform::FormatJson));
                                ui.close();
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("Run Active File in Terminal").clicked() {
                        menu_action = Some(Action::RunActiveFileInTerminal);
                        ui.close();
                    }
                    if ui.button("Go to Line... (Ctrl+G)").clicked() {
                        menu_action = Some(Action::GoToLine);
                        ui.close();
                    }
                });

                (changed, cursor, selection, tab_last_selection, menu_action)
            })
            .inner
    };

    tab.last_selection = updated_last_sel;
    if changed {
        tab.note_edit();
    }
    if let Some(index) = cursor_index {
        tab.update_cursor(index);
    }
    tab.selection_chars = selection_chars;
    context_action
}

/// Render a sleek, color-coded IDE action step row (`THINK`, `READ`, `SEARCH`, `CACHE`, `MEMORY`, `VAULT`, `EDIT`, `CMD`, `FIX`)
/// INCLUDING expandable/visible detail lines so the user sees exact step-by-step progress!
fn render_agent_step_row(ui: &mut Ui, st: &AgentStep, theme: &Theme) {
    let (badge, badge_color) = match st.kind.as_str() {
        "think" => ("THINK", Color32::from_rgb(0x4E, 0xC9, 0xB0)),
        "read" => ("READ", Color32::from_rgb(0x51, 0x9A, 0xBA)),
        "search" => ("SEARCH", Color32::from_rgb(0xC5, 0x86, 0xC0)),
        "cache" => ("CACHE", Color32::from_rgb(0x56, 0x9C, 0xD6)),
        "memory" => ("MEMORY", Color32::from_rgb(0xDC, 0xDC, 0xAA)),
        "vault" => ("VAULT", Color32::from_rgb(0x3F, 0xB9, 0x50)),
        "edit" => ("PATCH", Color32::from_rgb(0xE2, 0xC0, 0x8D)),
        "cmd" => ("CMD", theme.accent),
        "fix" => ("FIX", Color32::from_rgb(0xF8, 0x51, 0x49)),
        _ => ("STEP", Color32::from_rgb(0xE2, 0xC0, 0x8D)),
    };
    ui.horizontal(|ui| {
        let check_color = if st.kind == "fix" {
            Color32::from_rgb(0xF8, 0x51, 0x49)
        } else if st.done {
            Color32::from_rgb(0x3F, 0xB9, 0x50)
        } else {
            theme.accent
        };
        let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
        let ic = icon_r.center();
        if st.kind == "fix" {
            ui.painter()
                .circle_stroke(ic, 5.5, Stroke::new(1.3_f32, check_color));
            ui.painter().line_segment(
                [ic + Vec2::new(0.0, -3.0), ic + Vec2::new(0.0, 1.0)],
                Stroke::new(1.5_f32, check_color),
            );
            ui.painter()
                .circle_filled(ic + Vec2::new(0.0, 3.2), 0.9, check_color);
        } else {
            ui.painter().line_segment(
                [ic + Vec2::new(-3.2, 0.2), ic + Vec2::new(-0.8, 2.6)],
                Stroke::new(1.6_f32, check_color),
            );
            ui.painter().line_segment(
                [ic + Vec2::new(-0.8, 2.6), ic + Vec2::new(3.5, -2.4)],
                Stroke::new(1.6_f32, check_color),
            );
        }
        ui.label(RichText::new(badge).small().strong().monospace().color(badge_color));
        ui.add(
            egui::Label::new(
                RichText::new(arabic::shape_for_display(&st.label))
                    .small()
                    .strong()
                    .color(theme.text),
            )
            .truncate(),
        );
        if !st.detail.is_empty() {
            ui.label(RichText::new(&st.detail).small().color(theme.dim));
        }
    });
    if !st.details.is_empty() {
        Frame::NONE
            .fill(theme.panel)
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin {
                left: 18,
                right: 6,
                top: 2,
                bottom: 3,
            })
            .show(ui, |ui| {
                for d in st.details.iter().take(5) {
                    let txt = if arabic::contains_arabic(d) {
                        arabic::shape_for_display(d)
                    } else {
                        d.clone()
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("› {txt}"))
                                .small()
                                .monospace()
                                .color(theme.dim),
                        )
                        .truncate(),
                    );
                }
            });
    }
}

/// Render text line-by-line strictly wrapped inside its container:
/// Arabic lines align right-to-left (RTL), while pure English/code lines align left-to-right (LTR).
fn render_bidi_text(ui: &mut Ui, text: &str, color: Color32, bold: bool) {
    let size = if bold { 13.8 } else { 12.6 };
    for line in text.lines() {
        if line.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }
        let is_ar = arabic::contains_arabic(line);
        let display = if is_ar {
            arabic::shape_for_display(line)
        } else {
            line.to_owned()
        };
        let mut rt = RichText::new(display).size(size).color(color);
        if bold {
            rt = rt.strong();
        }
        let align = if is_ar { Align::Max } else { Align::Min };
        ui.with_layout(Layout::top_down(align), |ui| {
            ui.add(egui::Label::new(rt).wrap());
        });
    }
}

/// Layouter for `egui::TextEdit` that shapes Arabic 1-to-1 (preserving exact char count)
/// so Arabic text renders connected and right-to-left while typing.
fn arabic_input_galley(
    ui: &Ui,
    text: &str,
    wrap_width: f32,
    color: Color32,
) -> Arc<egui::Galley> {
    let shaped = arabic::shape_for_input_1to1(text);
    let mut job = egui::text::LayoutJob::single_section(
        shaped,
        egui::TextFormat {
            font_id: FontId::proportional(13.5),
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap_width;
    ui.fonts(|f| f.layout_job(job))
}

// ----------------------------------------------------------------------
// Helpers
// ----------------------------------------------------------------------

fn settings_card(ui: &mut Ui, theme: &Theme, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(theme.panel)
        .stroke(Stroke::new(1.0_f32, theme.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(width - 24.0);
            ui.set_max_width(width - 24.0);
            add_contents(ui);
        });
}

fn activity_button(
    ui: &mut Ui,
    icon: ActivityIcon,
    tooltip: &str,
    active: bool,
    theme: &Theme,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 34.0), egui::Sense::click());
    let icon_color = if active || resp.hovered() {
        theme.active_text
    } else {
        theme.dim
    };
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme.current_line);
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left() - 4.0, rect.top() + 3.0),
                egui::pos2(rect.left() - 2.0, rect.bottom() - 3.0),
            ),
            CornerRadius::ZERO,
            theme.accent,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme.current_line);
    }
    icons::paint_activity_icon(ui, rect, icon, icon_color);
    resp.on_hover_text(tooltip).clicked()
}

fn menu_item(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let button = if shortcut.is_empty() {
        Button::new(label)
    } else {
        Button::new(label).shortcut_text(shortcut)
    };
    ui.add(button).clicked()
}

fn comment_prefix(syntax: &str) -> &'static str {
    match syntax {
        "Python"
        | "Ruby"
        | "Shell-Unix-Generic"
        | "Bourne Again Shell (bash)"
        | "YAML"
        | "TOML"
        | "Makefile"
        | "Perl"
        | "R"
        | "PowerShell"
        | "Git Ignore" => "#",
        "SQL" | "Lua" | "Haskell" | "Elm" => "--",
        "Lisp" | "Clojure" | "Scheme" | "Assembly x86 (NASM)" => ";",
        _ => "//",
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Exact VS Code Windows code font stack: static Consolas first (razor-sharp in ab_glyph),
    // then Cascadia Mono / Cascadia Code fallback.
    let mono_candidates = [
        ("consola", "C:\\Windows\\Fonts\\consola.ttf"),
        ("cascadia_mono", "C:\\Windows\\Fonts\\CascadiaMono.ttf"),
        ("cascadia_code", "C:\\Windows\\Fonts\\CascadiaCode.ttf"),
    ];
    let mut mono_loaded = Vec::new();
    for (name, path) in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            mono_loaded.push(name.to_owned());
        }
    }
    for name in mono_loaded.into_iter().rev() {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, name);
    }

    // Exact VS Code Windows UI font stack: static Segoe UI first (crisp optical weight),
    // then Tahoma & Segoe UI Symbol for full Arabic + icon coverage.
    let ui_candidates = [
        ("segoeui", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("tahoma", "C:\\Windows\\Fonts\\tahoma.ttf"),
        ("segui_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
    ];
    let mut ui_loaded = Vec::new();
    for (name, path) in ui_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            ui_loaded.push(name.to_owned());
        }
    }
    for name in ui_loaded.into_iter().rev() {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, name.clone());
        // Add fallback to monospace too for Arabic glyphs, Unicode & symbols
        if name == "segoeui" || name == "tahoma" || name == "segui_sym" {
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push(name);
        }
    }

    ctx.set_fonts(fonts);
    ctx.style_mut(|style| {
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(12.2, FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            FontId::new(19.0, FontFamily::Proportional),
        );
    });
}
