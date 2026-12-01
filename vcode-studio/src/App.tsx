import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Editor, { DiffEditor, OnMount } from "@monaco-editor/react";
import type * as monacoType from "monaco-editor";
import {
  ArrowUp,
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  FileCode2,
  FilePlus,
  Folder,
  FolderOpen,
  FolderPlus,
  ListTree,
  Minus,
  Play,
  RefreshCw,
  RotateCcw,
  Save,
  Search,
  Settings,
  ShieldCheck,
  Sparkles,
  Square,
  Terminal as TerminalIcon,
  Trash2,
  X,
} from "lucide-react";
import { APP_VERSION } from "./version";
import {
  AiProposal,
  ChatAttachment,
  ChatMessage,
  DirEntryDto,
  EditorTab,
  ProjectMemory,
  SearchHit,
  SnapshotMeta,
  StreamMetrics,
  StudioSettings,
  SymbolDto,
  UpdateCheckDto,
  WorkspaceCacheDto,
  WorkspaceFileDto,
} from "./types";
import { detectLanguage } from "./utils/ansi";
import { QuantumLogo } from "./components/QuantumLogo";
import { TerminalPanel } from "./components/TerminalPanel";
import { AiPanel } from "./components/AiPanel";
import { SettingsModal } from "./components/SettingsModal";
import { CommandPalette, PaletteCommand } from "./components/CommandPalette";

type SidebarTab = "explorer" | "search" | "outline" | "vault";

const DEFAULT_SETTINGS: StudioSettings = {
  provider: "OpenRouter",
  api_url: "https://openrouter.ai/api/v1/chat/completions",
  api_key: "",
  model: "openrouter/free",
  transport_mode: "auto",
  socketio_event: "ai:chat",
  last_folder: null,
  font_size: 14,
  font_family: "Consolas, 'Cascadia Mono', monospace",
  theme: "quantum-obsidian",
  word_wrap: false,
  minimap: false,
  line_numbers: true,
  tab_size: 2,
  auto_save: false,
  default_shell: "pwsh",
};

interface TreeNodeProps {
  entry: DirEntryDto;
  depth: number;
  expanded: Record<string, boolean>;
  childrenMap: Record<string, DirEntryDto[]>;
  activePath: string | null;
  filter: string;
  onToggleDir: (path: string) => void;
  onOpenFile: (path: string) => void;
  onDelete: (path: string) => void;
}

const TreeNode: React.FC<TreeNodeProps> = React.memo(({
  entry,
  depth,
  expanded,
  childrenMap,
  activePath,
  filter,
  onToggleDir,
  onOpenFile,
  onDelete,
}) => {
  const isOpen = !!expanded[entry.path];
  const isActive = activePath === entry.path;
  const kids = childrenMap[entry.path] || [];

  if (
    filter &&
    !entry.is_dir &&
    !entry.name.toLowerCase().includes(filter.toLowerCase())
  ) {
    return null;
  }

  return (
    <div>
      <div
        onClick={() => (entry.is_dir ? onToggleDir(entry.path) : onOpenFile(entry.path))}
        style={{ paddingLeft: `${8 + depth * 14}px` }}
        className={`group flex items-center justify-between pr-2 h-[26px] rounded-md cursor-pointer text-[13px] transition-colors ${
          isActive
            ? "bg-[#38BDF8]/18 text-white font-medium border-l-2 border-[#38BDF8]"
            : "text-slate-300 hover:bg-white/[0.06] hover:text-white"
        }`}
      >
        <div className="flex items-center gap-1.5 min-w-0">
          {entry.is_dir ? (
            isOpen ? (
              <ChevronDown className="w-3.5 h-3.5 text-slate-400 shrink-0" />
            ) : (
              <ChevronRight className="w-3.5 h-3.5 text-slate-400 shrink-0" />
            )
          ) : (
            <span className="w-3.5 shrink-0" />
          )}
          {entry.is_dir ? (
            isOpen ? (
              <FolderOpen className="w-4 h-4 text-[#E2B76B] shrink-0" />
            ) : (
              <Folder className="w-4 h-4 text-[#C89B54] shrink-0" />
            )
          ) : (
            <FileCode2 className="w-4 h-4 text-[#38BDF8]/85 shrink-0" />
          )}
          <span className="truncate">{entry.name}</span>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          {entry.is_dir && entry.child_count > 0 && (
            <span className="text-[11px] text-slate-500 font-mono">
              {entry.child_count}
            </span>
          )}
          <button
            onClick={(e) => {
              e.stopPropagation();
              onDelete(entry.path);
            }}
            title="Delete (auto-backs up in Vault)"
            className="opacity-0 group-hover:opacity-100 p-0.5 text-slate-500 hover:text-rose-400 transition"
          >
            <Trash2 className="w-3 h-3" />
          </button>
        </div>
      </div>

      {entry.is_dir && isOpen && (
        <div>
          {kids.map((child) => (
            <TreeNode
              key={child.path}
              entry={child}
              depth={depth + 1}
              expanded={expanded}
              childrenMap={childrenMap}
              activePath={activePath}
              filter={filter}
              onToggleDir={onToggleDir}
              onOpenFile={onOpenFile}
              onDelete={onDelete}
            />
          ))}
        </div>
      )}
    </div>
  );
});

export default function App() {
  const [settings, setSettings] = useState<StudioSettings>(DEFAULT_SETTINGS);
  const [workspaceRoot, setWorkspaceRoot] = useState<string | null>(null);
  const [rootEntries, setRootEntries] = useState<DirEntryDto[]>([]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [childrenMap, setChildrenMap] = useState<Record<string, DirEntryDto[]>>({});
  const [explorerFilter, setExplorerFilter] = useState("");
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [sidebarTab, setSidebarTab] = useState<SidebarTab>("explorer");
  const [sidebarWidth, setSidebarWidth] = useState(225);

  const [tabs, setTabs] = useState<EditorTab[]>([]);
  const [activeTabPath, setActiveTabPath] = useState<string | null>(null);
  const [diffProposal, setDiffProposal] = useState<AiProposal | null>(null);

  const [showTerminal, setShowTerminal] = useState(false);
  const [terminalHeight, setTerminalHeight] = useState(200);
  const [termCommand, setTermCommand] = useState<{ id: number; cmd: string } | null>(null);

  const [showAi, setShowAi] = useState(true);
  const [aiWidth, setAiWidth] = useState(340);
  const [aiLocked, setAiLocked] = useState(false);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [attachments, setAttachments] = useState<ChatAttachment[]>([]);
  const [aiBusy, setAiBusy] = useState(false);
  const [streamingText, setStreamingText] = useState("");
  const [streamStatus, setStreamStatus] = useState("");
  const [streamMetrics, setStreamMetrics] = useState<StreamMetrics | null>(null);

  const [searchQuery, setSearchQuery] = useState("");
  const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
  const [snapshots, setSnapshots] = useState<SnapshotMeta[]>([]);
  const [vaultTab, setVaultTab] = useState<"snapshots" | "memory" | "cache">("snapshots");
  const [memory, setMemory] = useState<ProjectMemory>({ rules: [], notes: [] });
  const [newRule, setNewRule] = useState("");
  const [cacheInfo, setCacheInfo] = useState<WorkspaceCacheDto>({
    file_count: 0,
    symbol_count: 0,
    updated_at: 0,
    files: [],
  });
  const [indexingCache, setIndexingCache] = useState(false);
  const [symbols, setSymbols] = useState<SymbolDto[]>([]);
  const [allFiles, setAllFiles] = useState<WorkspaceFileDto[]>([]);
  const [paletteOpen, setPaletteOpen] = useState<string | null>(null);

  const [showSettings, setShowSettings] = useState(false);
  const [settingsInitCat, setSettingsInitCat] = useState<
    "appearance" | "editor" | "ai" | "terminal" | "updates" | "shortcuts"
  >("appearance");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckDto | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<number | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [openMenu, setOpenMenu] = useState<"file" | "view" | "terminal" | "help" | null>(null);
  const [isMaximized, setIsMaximized] = useState(false);
  const [newItemMode, setNewItemMode] = useState<"file" | "folder" | null>(null);
  const [newItemName, setNewItemName] = useState("");
  const [statusMsg, setStatusMsg] = useState("Ready");

  const editorRef = useRef<monacoType.editor.IStandaloneCodeEditor | null>(null);
  const monacoRef = useRef<typeof monacoType | null>(null);
  const activeTab = tabs.find((t) => t.path === activeTabPath) || null;
  const activeTabRef = useRef<EditorTab | null>(null);
  activeTabRef.current = activeTab;
  const workspaceRef = useRef<string | null>(null);
  workspaceRef.current = workspaceRoot;

  const toast = (msg: string) => {
    setStatusMsg(msg);
  };

  const loadWorkspace = useCallback(async (folder: string) => {
    try {
      const list = await invoke<DirEntryDto[]>("list_dir", {
        path: folder,
        showHidden: false,
      });
      setWorkspaceRoot(folder);
      setRootEntries(list);
      setExpanded({});
      setChildrenMap({});
      const snaps = await invoke<SnapshotMeta[]>("list_snapshots", {
        workspaceRoot: folder,
      });
      setSnapshots(snaps);
      const mem = await invoke<ProjectMemory>("load_memory", { workspaceRoot: folder });
      setMemory(mem);
      const cached = await invoke<WorkspaceCacheDto>("load_workspace_cache", {
        workspaceRoot: folder,
      });
      setCacheInfo(cached);
      if (cached.file_count === 0) {
        invoke<WorkspaceCacheDto>("rebuild_workspace_cache", { workspaceRoot: folder })
          .then(setCacheInfo)
          .catch(() => {});
      }
      toast(`Opened ${folder}`);
    } catch (e) {
      toast(`Failed to open folder: ${e}`);
    }
  }, []);

  useEffect(() => {
    invoke<StudioSettings>("load_settings")
      .then((s) => {
        setSettings(s);
        if (s.last_folder) {
          void loadWorkspace(s.last_folder);
        }
      })
      .catch(() => {});
  }, [loadWorkspace]);

  const openFile = useCallback(async (path: string, jumpLine?: number) => {
    setDiffProposal(null);
    const existing = tabs.find((t) => t.path === path);
    if (existing) {
      setActiveTabPath(path);
      if (jumpLine && editorRef.current) {
        setTimeout(() => {
          editorRef.current?.revealLineInCenter(jumpLine);
          editorRef.current?.setPosition({ lineNumber: jumpLine, column: 1 });
          editorRef.current?.focus();
        }, 40);
      }
      return;
    }
    try {
      const content = await invoke<string>("read_text_file", { path });
      const name = path.split(/[\\/]/).pop() || path;
      const newTab: EditorTab = {
        path,
        name,
        content,
        savedContent: content,
        language: detectLanguage(name),
        cursorLine: jumpLine || 1,
        cursorCol: 1,
      };
      setTabs((prev) => [...prev, newTab]);
      setActiveTabPath(path);
      if (jumpLine) {
        setTimeout(() => {
          editorRef.current?.revealLineInCenter(jumpLine);
          editorRef.current?.setPosition({ lineNumber: jumpLine, column: 1 });
          editorRef.current?.focus();
        }, 80);
      }
    } catch (e) {
      toast(`Could not read file: ${e}`);
    }
  }, [tabs]);

  const saveActiveTab = useCallback(async () => {
    const tab = activeTabRef.current;
    if (!tab) return;
    try {
      await invoke("write_text_file", { path: tab.path, content: tab.content });
      setTabs((prev) =>
        prev.map((t) =>
          t.path === tab.path ? { ...t, savedContent: tab.content } : t
        )
      );
      toast(`Saved ${tab.name}`);
    } catch (e) {
      toast(`Save failed: ${e}`);
    }
  }, []);

  const handleCheckUpdates = useCallback(async (silent = false) => {
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const info = await invoke<UpdateCheckDto>("check_for_updates");
      setUpdateInfo(info);
      if (info.update_available) {
        toast(`Update v${info.latest_version} ready`);
      } else if (!silent) {
        toast(`Up to date (v${info.current_version})`);
      }
    } catch (e) {
      if (!silent) setUpdateError(String(e));
    } finally {
      setCheckingUpdate(false);
    }
  }, []);

  const handleInstallUpdate = useCallback(async (downloadUrl: string) => {
    setUpdateError(null);
    setUpdateProgress(5);
    try {
      await invoke("download_and_install_update", { downloadUrl });
    } catch (e) {
      setUpdateError(String(e));
      setUpdateProgress(null);
    }
  }, []);

  useEffect(() => {
    let unlistenUpd: (() => void) | null = null;
    listen<number>("update-progress", (ev) => {
      setUpdateProgress(ev.payload);
    }).then((fn) => {
      unlistenUpd = fn;
    });
    // Immediate non-blocking remote update check on startup
    void handleCheckUpdates(true);
    return () => {
      unlistenUpd?.();
    };
  }, [handleCheckUpdates]);

  // Real-Time SSE / WebSocket / Socket.IO Streaming Event Listeners
  useEffect(() => {
    let unlistenDelta: (() => void) | null = null;
    let unlistenStatus: (() => void) | null = null;
    let unlistenMetrics: (() => void) | null = null;
    listen<string>("ai-stream-delta", (ev) => {
      setStreamingText((prev) => prev + ev.payload);
    }).then((fn) => {
      unlistenDelta = fn;
    });
    listen<string>("ai-stream-status", (ev) => {
      setStreamStatus(ev.payload);
    }).then((fn) => {
      unlistenStatus = fn;
    });
    listen<StreamMetrics>("ai-stream-metrics", (ev) => {
      setStreamMetrics(ev.payload);
    }).then((fn) => {
      unlistenMetrics = fn;
    });
    return () => {
      unlistenDelta?.();
      unlistenStatus?.();
      unlistenMetrics?.();
    };
  }, []);

  // Live Outline Symbols extraction when active file changes
  useEffect(() => {
    if (!activeTab) {
      setSymbols([]);
      return;
    }
    const timer = setTimeout(() => {
      invoke<SymbolDto[]>("extract_symbols", { content: activeTab.content })
        .then(setSymbols)
        .catch(() => {});
    }, 180);
    return () => clearTimeout(timer);
  }, [activeTab?.path, activeTab?.content]);

  // Live Monaco Theme Switching
  useEffect(() => {
    if (!monacoRef.current) return;
    const target =
      settings.theme === "clean-light"
        ? "vs"
        : settings.theme === "vscode-dark"
        ? "vs-dark"
        : settings.theme;
    monacoRef.current.editor.setTheme(target);
  }, [settings.theme]);

  const openCommandPalette = useCallback(
    async (initialQuery: string) => {
      setPaletteOpen(initialQuery);
      if (workspaceRef.current) {
        try {
          const list = await invoke<WorkspaceFileDto[]>("list_all_files", {
            root: workspaceRef.current,
          });
          setAllFiles(list);
        } catch {
          // ignore
        }
      }
    },
    []
  );

  // Lock down WebView2 browser defaults so vcode Studio behaves 100% like a native Desktop IDE
  useEffect(() => {
    const appWin = getCurrentWindow();
    appWin.isMaximized().then(setIsMaximized).catch(() => {});

    const blockBrowserContextMenu = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      // Allow Monaco Editor's own code context menu and standard text inputs (copy/paste)
      if (target?.closest(".monaco-editor") || target?.tagName === "TEXTAREA" || target?.tagName === "INPUT") {
        return;
      }
      e.preventDefault();
    };
    const closeMenus = () => setOpenMenu(null);
    window.addEventListener("contextmenu", blockBrowserContextMenu);
    window.addEventListener("click", closeMenus);
    return () => {
      window.removeEventListener("contextmenu", blockBrowserContextMenu);
      window.removeEventListener("click", closeMenus);
    };
  }, []);

  // Global keyboard shortcuts (also blocks browser F5 / Ctrl+R / Ctrl+U / Alt+Arrow navigation)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const key = e.key.toLowerCase();
      if (
        e.key === "F5" ||
        e.key === "F7" ||
        ((e.ctrlKey || e.metaKey) && (key === "r" || key === "u" || key === "j")) ||
        (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight"))
      ) {
        e.preventDefault();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && key === "s") {
        e.preventDefault();
        void saveActiveTab();
      } else if ((e.ctrlKey || e.metaKey) && key === "p") {
        e.preventDefault();
        void openCommandPalette(e.shiftKey ? ">" : "");
      } else if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        setShowSettings(true);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "`") {
        e.preventDefault();
        setShowTerminal((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && key === "b") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && e.shiftKey && key === "a") {
        e.preventDefault();
        setShowAi((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [saveActiveTab, openCommandPalette]);

  const handleOpenFolder = async () => {
    const folder = await invoke<string | null>("pick_folder");
    if (folder) {
      await loadWorkspace(folder);
      const updated = { ...settings, last_folder: folder };
      setSettings(updated);
      void invoke("save_settings", { settings: updated });
    }
  };

  const handleGoUp = async () => {
    if (!workspaceRoot) return;
    const parent = await invoke<string | null>("get_parent_dir", { path: workspaceRoot });
    if (parent) {
      await loadWorkspace(parent);
    }
  };

  const handleToggleDir = async (dirPath: string) => {
    const currentlyOpen = !!expanded[dirPath];
    setExpanded((prev) => ({ ...prev, [dirPath]: !currentlyOpen }));
    if (!currentlyOpen && !childrenMap[dirPath]) {
      try {
        const list = await invoke<DirEntryDto[]>("list_dir", {
          path: dirPath,
          showHidden: false,
        });
        setChildrenMap((prev) => ({ ...prev, [dirPath]: list }));
      } catch (e) {
        toast(`Could not list folder: ${e}`);
      }
    }
  };

  const handleCreateItem = async () => {
    if (!workspaceRoot || !newItemMode || !newItemName.trim()) return;
    try {
      const created = await invoke<string>("create_item", {
        dir: workspaceRoot,
        name: newItemName.trim(),
        isDir: newItemMode === "folder",
      });
      setNewItemMode(null);
      setNewItemName("");
      await loadWorkspace(workspaceRoot);
      if (newItemMode === "file") {
        await openFile(created);
      }
    } catch (e) {
      toast(`Create failed: ${e}`);
    }
  };

  const handleDelete = async (path: string) => {
    try {
      await invoke("delete_item", { path, workspaceRoot });
      setTabs((prev) => prev.filter((t) => t.path !== path));
      if (activeTabPath === path) setActiveTabPath(null);
      if (workspaceRoot) await loadWorkspace(workspaceRoot);
      toast("Deleted item (Vault snapshot saved)");
    } catch (e) {
      toast(`Delete failed: ${e}`);
    }
  };

  const handleSearch = async () => {
    if (!workspaceRoot || !searchQuery.trim()) return;
    try {
      const hits = await invoke<SearchHit[]>("search_workspace", {
        root: workspaceRoot,
        query: searchQuery,
        caseSensitive: false,
      });
      setSearchHits(hits);
    } catch (e) {
      toast(`Search failed: ${e}`);
    }
  };

  const handleRestoreSnapshot = async (snap: SnapshotMeta) => {
    if (!workspaceRoot) return;
    try {
      const restoredPath = await invoke<string>("restore_snapshot", {
        snapshotId: snap.id,
        workspaceRoot,
      });
      const content = await invoke<string>("read_text_file", { path: restoredPath });
      setTabs((prev) =>
        prev.map((t) =>
          t.path === restoredPath ? { ...t, content, savedContent: content } : t
        )
      );
      toast(`Restored ${snap.rel_path} from Safe Vault`);
    } catch (e) {
      toast(`Restore failed: ${e}`);
    }
  };

  const attachSelectionFromEditor = useCallback(
    (editor: monacoType.editor.IStandaloneCodeEditor) => {
      const tab = activeTabRef.current;
      const model = editor.getModel();
      const sel = editor.getSelection();
      if (!tab || !model || !sel || sel.isEmpty()) return;
      const code = model.getValueInRange(sel);
      if (!code.trim()) return;
      const root = workspaceRef.current;
      const rel =
        root && tab.path.startsWith(root)
          ? tab.path.slice(root.length).replace(/^[\\/]/, "")
          : tab.name;
      const att: ChatAttachment = {
        id: `${tab.path}:${sel.startLineNumber}-${sel.endLineNumber}`,
        file_name: tab.name,
        rel_path: rel,
        full_path: tab.path,
        start_line: sel.startLineNumber,
        end_line: sel.endLineNumber,
        code,
      };
      setAttachments((prev) => [...prev.filter((a) => a.id !== att.id), att]);
      setShowAi(true);
      toast(`Attached ${tab.name} (L${att.start_line}-L${att.end_line}) to AI Chat`);
    },
    []
  );

  const handleEditorMount: OnMount = (editor, monaco) => {
    editorRef.current = editor;
    monacoRef.current = monaco;

    monaco.editor.defineTheme("quantum-obsidian", {
      base: "vs-dark",
      inherit: true,
      rules: [
        { token: "comment", foreground: "64748B", fontStyle: "italic" },
        { token: "keyword", foreground: "C084FC" },
        { token: "string", foreground: "34D399" },
        { token: "number", foreground: "FBBF24" },
        { token: "type", foreground: "38BDF8" },
      ],
      colors: {
        "editor.background": "#090C12",
        "editor.foreground": "#E2E8F0",
        "editor.lineHighlightBackground": "#111725",
        "editor.selectionBackground": "#1D4ED844",
        "editorLineNumber.foreground": "#475569",
        "editorLineNumber.activeForeground": "#38BDF8",
        "editorCursor.foreground": "#38BDF8",
      },
    });
    monaco.editor.defineTheme("neural-midnight", {
      base: "vs-dark",
      inherit: true,
      rules: [
        { token: "comment", foreground: "7C729C", fontStyle: "italic" },
        { token: "keyword", foreground: "A78BFA" },
        { token: "string", foreground: "34D399" },
        { token: "number", foreground: "FBBF24" },
        { token: "type", foreground: "60A5FA" },
      ],
      colors: {
        "editor.background": "#0D0B16",
        "editor.foreground": "#E6E1F5",
        "editor.lineHighlightBackground": "#161226",
        "editor.selectionBackground": "#6D28D944",
        "editorLineNumber.foreground": "#5B5478",
        "editorLineNumber.activeForeground": "#A78BFA",
        "editorCursor.foreground": "#A78BFA",
      },
    });
    const initTheme =
      settings.theme === "clean-light"
        ? "vs"
        : settings.theme === "vscode-dark"
        ? "vs-dark"
        : settings.theme;
    monaco.editor.setTheme(initTheme);

    editor.onDidChangeCursorPosition((ev) => {
      const cur = activeTabRef.current;
      if (!cur) return;
      setTabs((prev) =>
        prev.map((t) =>
          t.path === cur.path
            ? { ...t, cursorLine: ev.position.lineNumber, cursorCol: ev.position.column }
            : t
        )
      );
    });

    // Right-click action: Add Selection to AI Chat as File:Line Tag Chip!
    editor.addAction({
      id: "vcode-add-selection-to-ai",
      label: "✦ Add Selection to AI Chat",
      contextMenuGroupId: "navigation",
      contextMenuOrder: 1,
      run: (ed) => attachSelectionFromEditor(ed as monacoType.editor.IStandaloneCodeEditor),
    });

    editor.addAction({
      id: "vcode-run-selection-in-terminal",
      label: "▶ Run Selection in Terminal",
      contextMenuGroupId: "navigation",
      contextMenuOrder: 2,
      run: (ed) => {
        const model = ed.getModel();
        const sel = ed.getSelection();
        if (!model || !sel || sel.isEmpty()) return;
        const snippet = model.getValueInRange(sel).trim();
        if (snippet) {
          setShowTerminal(true);
          setTermCommand({ id: Date.now(), cmd: snippet });
        }
      },
    });
  };

  const handleAttachActiveFile = () => {
    if (!activeTab) return;
    const totalLines = activeTab.content.split("\n").length;
    const rel =
      workspaceRoot && activeTab.path.startsWith(workspaceRoot)
        ? activeTab.path.slice(workspaceRoot.length).replace(/^[\\/]/, "")
        : activeTab.name;
    const att: ChatAttachment = {
      id: `${activeTab.path}:1-${totalLines}`,
      file_name: activeTab.name,
      rel_path: rel,
      full_path: activeTab.path,
      start_line: 1,
      end_line: totalLines,
      code: activeTab.content.slice(0, 12000),
    };
    setAttachments((prev) => [...prev.filter((a) => a.id !== att.id), att]);
  };

  const handleSendAi = async (promptText: string) => {
    const usedAttachments = [...attachments];
    const effectivePrompt = promptText || "Explain and review the attached code.";
    setAttachments([]);

    const userMsg: ChatMessage = {
      id: `u-${Date.now()}`,
      role: "user",
      content: effectivePrompt,
      attachments: usedAttachments,
    };
    setMessages((prev) => [...prev, userMsg]);
    setStreamingText("");
    setStreamStatus("Connecting...");
    setAiBusy(true);

    try {
      const resp = await invoke<{ reply: string; proposals: AiProposal[] }>("send_ai_chat", {
        req: {
          prompt: effectivePrompt,
          history: messages.map((m) => ({ role: m.role, content: m.content })),
          attachments: usedAttachments.map((a) => ({
            file_name: a.file_name,
            rel_path: a.rel_path,
            start_line: a.start_line,
            end_line: a.end_line,
            code: a.code,
          })),
          workspace_root: workspaceRoot,
          active_file: activeTab?.name || null,
          active_content: activeTab?.content || null,
          settings,
        },
      });
      setMessages((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: "assistant",
          content: resp.reply || "Proposed changes ready below.",
          proposals: resp.proposals.map((p) => ({ ...p, status: "pending" })),
        },
      ]);
    } catch (err) {
      setMessages((prev) => [
        ...prev,
        {
          id: `e-${Date.now()}`,
          role: "assistant",
          content: `Error: ${err}`,
        },
      ]);
    } finally {
      setAiBusy(false);
      setStreamingText("");
      setStreamStatus("");
    }
  };

  const handleStopAi = () => {
    void invoke("cancel_ai_stream");
    setStreamStatus("Stopping...");
  };

  const handleApproveProposal = async (msgId: string, propIdx: number) => {
    const msg = messages.find((m) => m.id === msgId);
    const prop = msg?.proposals?.[propIdx];
    if (!prop) return;
    try {
      let snapId: string | undefined;
      if (workspaceRoot) {
        const snap = await invoke<SnapshotMeta | null>("create_snapshot", {
          workspaceRoot,
          filePath: prop.full_path,
          reason: `Before AI edit (${prop.path})`,
        }).catch(() => null);
        if (snap) {
          snapId = snap.id;
          const snaps = await invoke<SnapshotMeta[]>("list_snapshots", { workspaceRoot });
          setSnapshots(snaps);
        }
      }
      await invoke("write_text_file", { path: prop.full_path, content: prop.proposed });
      setTabs((prev) =>
        prev.map((t) =>
          t.path === prop.full_path
            ? { ...t, content: prop.proposed, savedContent: prop.proposed }
            : t
        )
      );
      setMessages((prev) =>
        prev.map((m) =>
          m.id === msgId && m.proposals
            ? {
                ...m,
                proposals: m.proposals.map((p, i) =>
                  i === propIdx ? { ...p, status: "applied", snapshotId: snapId } : p
                ),
              }
            : m
        )
      );

      // Refresh Explorer or auto-open newly created project folder inside Documents!
      if (workspaceRoot) {
        await loadWorkspace(workspaceRoot);
      } else {
        const defaultDocs = await invoke<string>("get_default_projects_dir").catch(() => "");
        const relTop = prop.path.replace(/\\/g, "/").split("/").filter(Boolean)[0];
        if (defaultDocs && relTop && prop.path.includes("/")) {
          const projectDir = `${defaultDocs}\\${relTop}`;
          await loadWorkspace(projectDir);
          const updated = { ...settings, last_folder: projectDir };
          setSettings(updated);
          void invoke("save_settings", { settings: updated });
        }
      }
      toast(`Created / Updated ${prop.path}`);
    } catch (e) {
      toast(`Apply failed: ${e}`);
    }
  };

  const handleUndoProposal = async (msgId: string, propIdx: number) => {
    const msg = messages.find((m) => m.id === msgId);
    const prop = msg?.proposals?.[propIdx];
    if (!prop) return;
    try {
      if (prop.snapshotId && workspaceRoot) {
        await invoke("restore_snapshot", {
          snapshotId: prop.snapshotId,
          workspaceRoot,
        });
      } else {
        await invoke("write_text_file", { path: prop.full_path, content: prop.original });
      }
      const restored = await invoke<string>("read_text_file", { path: prop.full_path }).catch(
        () => prop.original
      );
      setTabs((prev) =>
        prev.map((t) =>
          t.path === prop.full_path
            ? { ...t, content: restored, savedContent: restored }
            : t
        )
      );
      setMessages((prev) =>
        prev.map((m) =>
          m.id === msgId && m.proposals
            ? {
                ...m,
                proposals: m.proposals.map((p, i) =>
                  i === propIdx ? { ...p, status: "pending" } : p
                ),
              }
            : m
        )
      );
      toast(`Reverted ${prop.path} cleanly`);
    } catch (e) {
      toast(`Undo failed: ${e}`);
    }
  };

  const handleApproveAllProposals = async (msgId: string) => {
    const msg = messages.find((m) => m.id === msgId);
    if (!msg?.proposals) return;
    for (let i = 0; i < msg.proposals.length; i++) {
      if (msg.proposals[i].status === "pending") {
        await handleApproveProposal(msgId, i);
      }
    }
  };

  const handleRollbackToMessage = async (msgId: string) => {
    const idx = messages.findIndex((m) => m.id === msgId);
    if (idx < 0) return;
    // Revert any applied proposals from `idx` onward in reverse order
    for (let i = messages.length - 1; i >= idx; i--) {
      const props = messages[i].proposals || [];
      for (let p = props.length - 1; p >= 0; p--) {
        if (props[p].status === "applied") {
          await handleUndoProposal(messages[i].id, p);
        }
      }
    }
    setMessages((prev) => prev.slice(0, idx));
    toast("Rolled back conversation & reverted applied edits");
  };

  const handleRejectProposal = (msgId: string, propIdx: number) => {
    setMessages((prev) =>
      prev.map((m) =>
        m.id === msgId && m.proposals
          ? {
              ...m,
              proposals: m.proposals.map((p, i) =>
                i === propIdx ? { ...p, status: "rejected" } : p
              ),
            }
          : m
      )
    );
  };

  const workspaceName = workspaceRoot
    ? workspaceRoot.split(/[\\/]/).filter(Boolean).pop() || workspaceRoot
    : "No Folder";

  const paletteCommands: PaletteCommand[] = [
    { id: "open-folder", label: "File: Open Folder...", run: () => void handleOpenFolder() },
    { id: "save-file", label: "File: Save Active File", shortcut: "Ctrl+S", run: () => void saveActiveTab() },
    { id: "toggle-term", label: "View: Toggle Integrated Terminal", shortcut: "Ctrl+`", run: () => setShowTerminal((v) => !v) },
    { id: "toggle-ai", label: "View: Toggle AI Agent Panel", shortcut: "Ctrl+Shift+A", run: () => setShowAi((v) => !v) },
    { id: "toggle-sidebar", label: "View: Toggle Explorer Sidebar", shortcut: "Ctrl+B", run: () => setSidebarOpen((v) => !v) },
    {
      id: "toggle-wrap",
      label: `Editor: Toggle Word Wrap (${settings.word_wrap ? "On" : "Off"})`,
      run: () => {
        const next = { ...settings, word_wrap: !settings.word_wrap };
        setSettings(next);
        void invoke("save_settings", { settings: next });
      },
    },
    {
      id: "toggle-minimap",
      label: `Editor: Toggle Minimap (${settings.minimap ? "On" : "Off"})`,
      run: () => {
        const next = { ...settings, minimap: !settings.minimap };
        setSettings(next);
        void invoke("save_settings", { settings: next });
      },
    },
    { id: "open-settings", label: "Preferences: Open Settings", shortcut: "Ctrl+,", run: () => setShowSettings(true) },
  ];

  const breadcrumbs = activeTab
    ? (workspaceRoot && activeTab.path.startsWith(workspaceRoot)
        ? activeTab.path.slice(workspaceRoot.length).replace(/^[\\/]/, "")
        : activeTab.name
      ).split(/[\\/]/)
    : [];

  const appWindow = getCurrentWindow();

  return (
    <div className="h-screen w-screen flex flex-col bg-[#090C12] text-[#E2E8F0] overflow-hidden border border-[#1E2636]">
      {/* 1. Native Frameless Desktop Titlebar (VS Code / Cursor style) */}
      <header
        data-tauri-drag-region
        onDoubleClick={async () => {
          await appWindow.toggleMaximize();
          setIsMaximized(await appWindow.isMaximized());
        }}
        className="h-9 pl-2.5 pr-0 bg-[#0B0F17] border-b border-[#1E2636] flex items-center justify-between gap-2 shrink-0 select-none"
      >
        {/* Left: App Icon + Native Desktop Menu Bar */}
        <div className="flex items-center gap-1 shrink-0 relative">
          <div data-tauri-drag-region className="flex items-center gap-2 mr-1.5">
            <QuantumLogo size={20} />
            <span className="text-[12.5px] font-semibold tracking-tight text-white">
              vcode <span className="text-[#38BDF8] font-medium">Studio</span>
            </span>
          </div>

          {(
            [
              ["file", "File"],
              ["view", "View"],
              ["terminal", "Terminal"],
              ["help", "Help"],
            ] as const
          ).map(([id, label]) => (
            <div key={id} className="relative" onClick={(e) => e.stopPropagation()}>
              <button
                onClick={() => setOpenMenu(openMenu === id ? null : id)}
                className={`px-2 py-1 text-[12.5px] rounded transition ${
                  openMenu === id
                    ? "bg-white/12 text-white"
                    : "text-slate-300 hover:text-white hover:bg-white/8"
                }`}
              >
                {label}
              </button>

              {openMenu === id && (
                <div className="absolute left-0 top-full mt-1 w-56 rounded-xl bg-[#0E121B] border border-[#24324B] shadow-2xl py-1.5 z-50 text-[12.5px]">
                  {id === "file" && (
                    <>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setSidebarOpen(true);
                          setSidebarTab("explorer");
                          setNewItemMode("file");
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>New File...</span>
                      </button>
                      <button
                        onClick={async () => {
                          setOpenMenu(null);
                          const f = await invoke<string | null>("pick_file");
                          if (f) void openFile(f);
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Open File...</span>
                      </button>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          void handleOpenFolder();
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Open Folder...</span>
                      </button>
                      <div className="my-1 border-t border-[#1E2636]" />
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          void saveActiveTab();
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Save</span>
                        <span className="text-slate-500 font-mono text-[11px]">Ctrl+S</span>
                      </button>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setShowSettings(true);
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Preferences & Settings</span>
                        <span className="text-slate-500 font-mono text-[11px]">Ctrl+,</span>
                      </button>
                      <div className="my-1 border-t border-[#1E2636]" />
                      <button
                        onClick={() => void appWindow.close()}
                        className="w-full px-3 py-1.5 text-left text-rose-300 hover:bg-rose-500/20 flex justify-between"
                      >
                        <span>Exit</span>
                        <span className="text-slate-500 font-mono text-[11px]">Alt+F4</span>
                      </button>
                    </>
                  )}
                  {id === "view" && (
                    <>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          void openCommandPalette(">");
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Command Palette...</span>
                        <span className="text-slate-500 font-mono text-[11px]">Ctrl+Shift+P</span>
                      </button>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setSidebarOpen((v) => !v);
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Toggle Explorer</span>
                        <span className="text-slate-500 font-mono text-[11px]">Ctrl+B</span>
                      </button>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setShowAi((v) => !v);
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Toggle AI Agent</span>
                        <span className="text-slate-500 font-mono text-[11px]">Ctrl+Shift+A</span>
                      </button>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          const next = { ...settings, word_wrap: !settings.word_wrap };
                          setSettings(next);
                          void invoke("save_settings", { settings: next });
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Word Wrap</span>
                        <span className="text-[#38BDF8] font-mono text-[11px]">
                          {settings.word_wrap ? "ON" : "OFF"}
                        </span>
                      </button>
                    </>
                  )}
                  {id === "terminal" && (
                    <>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setShowTerminal((v) => !v);
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white flex justify-between"
                      >
                        <span>Toggle Terminal</span>
                        <span className="text-slate-500 font-mono text-[11px]">Ctrl+`</span>
                      </button>
                      <button
                        onClick={async () => {
                          setOpenMenu(null);
                          if (!activeTab) return;
                          const cmd = await invoke<string | null>("get_run_command_for_file", {
                            path: activeTab.path,
                          });
                          if (cmd) {
                            setShowTerminal(true);
                            setTermCommand({ id: Date.now(), cmd });
                          }
                        }}
                        className="w-full px-3 py-1.5 text-left text-emerald-300 hover:bg-emerald-500/15 flex justify-between"
                      >
                        <span>Run Active File</span>
                      </button>
                    </>
                  )}
                  {id === "help" && (
                    <>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setSettingsInitCat("updates");
                          setShowSettings(true);
                          void handleCheckUpdates(false);
                        }}
                        className="w-full px-3 py-1.5 text-left text-[#38BDF8] hover:bg-[#38BDF8]/18 font-medium"
                      >
                        Check Updates
                      </button>
                      <button
                        onClick={() => {
                          setOpenMenu(null);
                          setSettingsInitCat("shortcuts");
                          setShowSettings(true);
                        }}
                        className="w-full px-3 py-1.5 text-left text-slate-200 hover:bg-[#38BDF8]/18 hover:text-white"
                      >
                        Keyboard Shortcuts
                      </button>
                      <div className="px-3 py-1.5 text-[11px] text-slate-400 border-t border-[#1E2636] mt-1">
                        vcode Studio v{updateInfo?.current_version || APP_VERSION} • github.com/aljupcom/vcode
                      </div>
                    </>
                  )}
                </div>
              )}
            </div>
          ))}
        </div>

        {/* Center: Draggable Command Palette Search Bar */}
        <div data-tauri-drag-region className="flex-1 flex justify-center px-2">
          <button
            onClick={() => void openCommandPalette("")}
            className="w-full max-w-md h-6.5 px-3 rounded-md bg-[#121725] hover:bg-[#171E30] border border-[#243047] hover:border-[#38BDF8]/50 flex items-center justify-between text-[11.5px] text-slate-400 transition"
          >
            <span className="flex items-center gap-2 truncate">
              <Search className="w-3 h-3 text-[#38BDF8]" />
              <span className="truncate">{workspaceName} — Search files or commands...</span>
            </span>
            <kbd className="px-1.5 py-0.2 text-[10px] font-mono bg-[#0B0F17] border border-[#243047] rounded text-slate-400 shrink-0 ml-2">
              Ctrl+P
            </kbd>
          </button>
        </div>

        {/* Right: Quick IDE Toggles + Native Windows 11 Window Controls */}
        <div className="flex items-center h-full shrink-0">
          <div className="flex items-center gap-1 mr-2">
            {updateInfo?.update_available && (
              <button
                onClick={() => {
                  setSettingsInitCat("updates");
                  setShowSettings(true);
                }}
                title={`Update to v${updateInfo.latest_version}`}
                className="h-5 px-2 rounded bg-emerald-500/20 border border-emerald-400/50 text-emerald-300 text-[10.5px] leading-none font-semibold hover:bg-emerald-500/30 transition flex items-center gap-1 whitespace-nowrap shrink-0 mr-1"
              >
                <Download className="w-2.5 h-2.5 shrink-0" />
                <span>Update v{updateInfo.latest_version}</span>
              </button>
            )}
            <button
              onClick={async () => {
                if (!activeTab) return;
                const cmd = await invoke<string | null>("get_run_command_for_file", {
                  path: activeTab.path,
                });
                if (cmd) {
                  setShowTerminal(true);
                  setTermCommand({ id: Date.now(), cmd });
                } else {
                  toast("No auto-runner configured for this file type");
                }
              }}
              disabled={!activeTab}
              title="Run Active File"
              className="p-1.5 text-emerald-400 hover:bg-emerald-500/15 disabled:opacity-30 rounded transition"
            >
              <Play className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => setShowTerminal((v) => !v)}
              title="Toggle Terminal (Ctrl+`)"
              className={`p-1.5 rounded transition ${
                showTerminal
                  ? "bg-[#38BDF8]/18 text-[#38BDF8]"
                  : "text-slate-400 hover:text-white hover:bg-white/10"
              }`}
            >
              <TerminalIcon className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => setShowAi((v) => !v)}
              title="Toggle AI Agent (Ctrl+Shift+A)"
              className={`p-1.5 rounded transition ${
                showAi
                  ? "bg-indigo-500/20 text-[#38BDF8]"
                  : "text-slate-400 hover:text-white hover:bg-white/10"
              }`}
            >
              <Sparkles className="w-3.5 h-3.5" />
            </button>
          </div>

          {/* Native Windows Minimize / Maximize / Close Buttons */}
          <button
            onClick={() => void appWindow.minimize()}
            title="Minimize"
            className="w-11 h-full flex items-center justify-center text-slate-300 hover:bg-white/10 hover:text-white transition"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={async () => {
              await appWindow.toggleMaximize();
              setIsMaximized(await appWindow.isMaximized());
            }}
            title={isMaximized ? "Restore" : "Maximize"}
            className="w-11 h-full flex items-center justify-center text-slate-300 hover:bg-white/10 hover:text-white transition"
          >
            {isMaximized ? <Copy className="w-3 h-3" /> : <Square className="w-3 h-3" />}
          </button>
          <button
            onClick={() => void appWindow.close()}
            title="Close"
            className="w-11 h-full flex items-center justify-center text-slate-300 hover:bg-[#E81123] hover:text-white transition"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </header>

      {/* 2. Main IDE Workspace */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        {/* Activity Bar */}
        <aside className="w-12 bg-[#0B0F17] border-r border-[#1E2636] flex flex-col items-center justify-between py-2.5 shrink-0">
          <div className="flex flex-col items-center gap-2">
            {(
              [
                { id: "explorer", icon: FolderOpen, tip: "Explorer (Ctrl+B)" },
                { id: "search", icon: Search, tip: "Search Workspace" },
                { id: "outline", icon: ListTree, tip: "Code Outline & Symbols" },
                { id: "vault", icon: ShieldCheck, tip: "Safe Vault & Snapshots" },
              ] as const
            ).map((item) => {
              const Icon = item.icon;
              const active = sidebarOpen && sidebarTab === item.id;
              return (
                <button
                  key={item.id}
                  title={item.tip}
                  onClick={() => {
                    if (active) setSidebarOpen(false);
                    else {
                      setSidebarOpen(true);
                      setSidebarTab(item.id);
                    }
                  }}
                  className={`w-9 h-9 rounded-lg flex items-center justify-center transition ${
                    active
                      ? "bg-[#38BDF8]/18 text-[#38BDF8] border border-[#38BDF8]/40"
                      : "text-slate-400 hover:text-white hover:bg-white/10"
                  }`}
                >
                  <Icon className="w-[19px] h-[19px]" />
                </button>
              );
            })}
            <button
              title="Integrated Terminal (Ctrl+`)"
              onClick={() => setShowTerminal((v) => !v)}
              className={`w-9 h-9 rounded-lg flex items-center justify-center transition ${
                showTerminal
                  ? "bg-[#38BDF8]/18 text-[#38BDF8] border border-[#38BDF8]/40"
                  : "text-slate-400 hover:text-white hover:bg-white/10"
              }`}
            >
              <TerminalIcon className="w-[19px] h-[19px]" />
            </button>
          </div>

          <button
            title="Settings"
            onClick={() => setShowSettings(true)}
            className="w-9 h-9 rounded-lg flex items-center justify-center text-slate-400 hover:text-white hover:bg-white/10 transition"
          >
            <Settings className="w-[19px] h-[19px]" />
          </button>
        </aside>

        {/* Left Sidebar */}
        {sidebarOpen && (
          <aside
            style={{ width: sidebarWidth }}
            className="relative bg-[#0E121B] border-r border-[#1E2636] flex flex-col shrink-0 overflow-hidden"
          >
            {sidebarTab === "explorer" && (
              <>
                <div className="h-10 px-3 border-b border-[#1E2636] flex items-center justify-between">
                  <span className="text-[11px] font-semibold tracking-wider uppercase text-slate-300 truncate">
                    {workspaceName}
                  </span>
                  <div className="flex items-center gap-0.5">
                    <button
                      onClick={handleGoUp}
                      title="Go to Parent Folder"
                      className="p-1 text-slate-400 hover:text-white hover:bg-white/10 rounded"
                    >
                      <ArrowUp className="w-3.5 h-3.5" />
                    </button>
                    <button
                      onClick={() => setNewItemMode("file")}
                      title="New File"
                      className="p-1 text-slate-400 hover:text-white hover:bg-white/10 rounded"
                    >
                      <FilePlus className="w-3.5 h-3.5" />
                    </button>
                    <button
                      onClick={() => setNewItemMode("folder")}
                      title="New Folder"
                      className="p-1 text-slate-400 hover:text-white hover:bg-white/10 rounded"
                    >
                      <FolderPlus className="w-3.5 h-3.5" />
                    </button>
                    <button
                      onClick={() => workspaceRoot && loadWorkspace(workspaceRoot)}
                      title="Refresh Explorer"
                      className="p-1 text-slate-400 hover:text-white hover:bg-white/10 rounded"
                    >
                      <RefreshCw className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                {workspaceRoot ? (
                  <>
                    <div className="p-2 border-b border-[#1E2636]/70">
                      <input
                        value={explorerFilter}
                        onChange={(e) => setExplorerFilter(e.target.value)}
                        placeholder="Filter files..."
                        className="w-full px-2.5 py-1.5 text-xs rounded-md bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-slate-100 placeholder-slate-500"
                      />
                      {newItemMode && (
                        <div className="mt-2 flex items-center gap-1">
                          <input
                            autoFocus
                            value={newItemName}
                            onChange={(e) => setNewItemName(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") void handleCreateItem();
                              if (e.key === "Escape") setNewItemMode(null);
                            }}
                            placeholder={
                              newItemMode === "file" ? "filename.ts" : "folder-name"
                            }
                            className="flex-1 px-2 py-1 text-xs rounded bg-[#090C12] border border-[#38BDF8] outline-none text-white"
                          />
                          <button
                            onClick={handleCreateItem}
                            className="px-2 py-1 text-xs bg-[#38BDF8] text-[#071019] font-semibold rounded"
                          >
                            OK
                          </button>
                        </div>
                      )}
                    </div>

                    <div className="flex-1 overflow-y-auto p-1.5 space-y-0.5">
                      {rootEntries.map((entry) => (
                        <TreeNode
                          key={entry.path}
                          entry={entry}
                          depth={0}
                          expanded={expanded}
                          childrenMap={childrenMap}
                          activePath={activeTabPath}
                          filter={explorerFilter}
                          onToggleDir={handleToggleDir}
                          onOpenFile={(p) => void openFile(p)}
                          onDelete={(p) => void handleDelete(p)}
                        />
                      ))}
                    </div>
                  </>
                ) : (
                  <div className="p-4 text-center space-y-3 mt-8">
                    <p className="text-xs text-slate-400">No workspace folder opened yet.</p>
                    <button
                      onClick={handleOpenFolder}
                      className="w-full py-2 text-xs font-semibold rounded-lg bg-[#38BDF8] hover:bg-[#7DD3FC] text-[#071019] transition"
                    >
                      Open Folder
                    </button>
                  </div>
                )}
              </>
            )}

            {sidebarTab === "search" && (
              <div className="flex-1 flex flex-col min-h-0">
                <div className="p-3 border-b border-[#1E2636] space-y-2">
                  <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-300">
                    Search Workspace
                  </div>
                  <div className="flex gap-1.5">
                    <input
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      onKeyDown={(e) => e.key === "Enter" && void handleSearch()}
                      placeholder="Search text..."
                      className="flex-1 px-2.5 py-1.5 text-xs rounded-md bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-white"
                    />
                    <button
                      onClick={handleSearch}
                      className="px-2.5 py-1.5 text-xs font-semibold rounded-md bg-[#38BDF8] text-[#071019]"
                    >
                      Go
                    </button>
                  </div>
                </div>
                <div className="flex-1 overflow-y-auto p-2 space-y-1">
                  {searchHits.map((hit, idx) => (
                    <button
                      key={idx}
                      onClick={() => void openFile(hit.file_path, hit.line)}
                      className="w-full text-left p-2 rounded-lg hover:bg-white/5 border border-transparent hover:border-[#243047] transition"
                    >
                      <div className="flex items-center justify-between text-xs">
                        <span className="font-medium text-slate-200 truncate">
                          {hit.rel_path}
                        </span>
                        <span className="font-mono text-[11px] text-[#38BDF8]">
                          L{hit.line}
                        </span>
                      </div>
                      <div className="text-[11px] font-mono text-slate-400 truncate mt-0.5">
                        {hit.preview}
                      </div>
                    </button>
                  ))}
                </div>
              </div>
            )}

            {sidebarTab === "outline" && (
              <div className="flex-1 flex flex-col min-h-0">
                <div className="p-3 border-b border-[#1E2636] flex items-center justify-between">
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-[#38BDF8]">
                    Outline ({symbols.length})
                  </span>
                </div>
                <div className="flex-1 overflow-y-auto p-2 space-y-1">
                  {!activeTab ? (
                    <p className="text-xs text-slate-500 p-3 text-center">
                      Open a file to inspect its functions, classes, and headings.
                    </p>
                  ) : symbols.length === 0 ? (
                    <p className="text-xs text-slate-500 p-3 text-center">
                      No symbols detected in {activeTab.name}.
                    </p>
                  ) : (
                    symbols.map((sym, idx) => (
                      <button
                        key={idx}
                        onClick={() => {
                          editorRef.current?.revealLineInCenter(sym.line);
                          editorRef.current?.setPosition({ lineNumber: sym.line, column: 1 });
                          editorRef.current?.focus();
                        }}
                        className="w-full px-2.5 py-1.5 rounded-md hover:bg-white/5 flex items-center justify-between text-xs transition"
                      >
                        <span className="flex items-center gap-2 min-w-0">
                          <span
                            className={`text-[10px] font-mono px-1 rounded ${
                              sym.kind === "fn"
                                ? "bg-indigo-500/20 text-indigo-300"
                                : sym.kind === "type"
                                ? "bg-cyan-500/20 text-cyan-300"
                                : "bg-amber-500/20 text-amber-300"
                            }`}
                          >
                            {sym.kind}
                          </span>
                          <span className="text-slate-200 truncate">{sym.name}</span>
                        </span>
                        <span className="font-mono text-[11px] text-slate-500 ml-2">
                          L{sym.line}
                        </span>
                      </button>
                    ))
                  )}
                </div>
              </div>
            )}

            {sidebarTab === "vault" && (
              <div className="flex-1 flex flex-col min-h-0">
                <div className="p-2.5 border-b border-[#1E2636] space-y-2">
                  <div className="text-[11px] font-semibold uppercase tracking-wider text-emerald-400">
                    Safe Vault & Memory
                  </div>
                  <div className="grid grid-cols-3 gap-1">
                    {(
                      [
                        ["snapshots", `Snaps (${snapshots.length})`],
                        ["memory", `Mem (${memory.rules.length})`],
                        ["cache", `Cache (${cacheInfo.file_count})`],
                      ] as const
                    ).map(([id, lbl]) => (
                      <button
                        key={id}
                        onClick={() => setVaultTab(id)}
                        className={`py-1 rounded text-[11px] font-medium transition ${
                          vaultTab === id
                            ? "bg-[#38BDF8]/18 text-[#38BDF8] border border-[#38BDF8]/40"
                            : "bg-[#121725] text-slate-400 hover:text-white border border-transparent"
                        }`}
                      >
                        {lbl}
                      </button>
                    ))}
                  </div>
                </div>

                {vaultTab === "snapshots" && (
                  <div className="flex-1 overflow-y-auto p-2 space-y-2">
                    {snapshots.length === 0 ? (
                      <p className="text-xs text-slate-500 p-3 text-center">
                        Snapshots are saved automatically before every AI edit or file delete.
                      </p>
                    ) : (
                      snapshots.map((snap) => (
                        <div
                          key={snap.id}
                          className="p-2.5 rounded-lg bg-[#121725] border border-[#1E2636] space-y-1.5"
                        >
                          <div className="text-xs font-medium text-white truncate">
                            {snap.rel_path}
                          </div>
                          <div className="text-[11px] text-slate-400">{snap.reason}</div>
                          <button
                            onClick={() => void handleRestoreSnapshot(snap)}
                            className="px-2.5 py-1 text-xs font-medium bg-[#38BDF8]/15 hover:bg-[#38BDF8]/25 text-[#38BDF8] rounded flex items-center gap-1 transition"
                          >
                            <RotateCcw className="w-3 h-3" /> Restore
                          </button>
                        </div>
                      ))
                    )}
                  </div>
                )}

                {vaultTab === "memory" && (
                  <div className="flex-1 overflow-y-auto p-2.5 space-y-3">
                    <div className="space-y-1.5">
                      <div className="text-[11px] text-slate-400">
                        Strict AI Project Rules (injected into every chat):
                      </div>
                      <div className="flex gap-1">
                        <input
                          value={newRule}
                          onChange={(e) => setNewRule(e.target.value)}
                          onKeyDown={async (e) => {
                            if (e.key === "Enter" && newRule.trim() && workspaceRoot) {
                              const next = {
                                ...memory,
                                rules: [...memory.rules, newRule.trim()],
                              };
                              setMemory(next);
                              setNewRule("");
                              await invoke("save_memory", { workspaceRoot, memory: next });
                            }
                          }}
                          placeholder="e.g. Always reply in Arabic..."
                          className="flex-1 px-2 py-1 text-xs rounded bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-white"
                        />
                        <button
                          onClick={async () => {
                            if (!newRule.trim() || !workspaceRoot) return;
                            const next = {
                              ...memory,
                              rules: [...memory.rules, newRule.trim()],
                            };
                            setMemory(next);
                            setNewRule("");
                            await invoke("save_memory", { workspaceRoot, memory: next });
                          }}
                          className="px-2.5 py-1 text-xs font-semibold rounded bg-[#38BDF8] text-[#071019]"
                        >
                          Add
                        </button>
                      </div>
                    </div>
                    <div className="space-y-1.5">
                      {memory.rules.map((r, i) => (
                        <div
                          key={i}
                          className="p-2 rounded-lg bg-[#121725] border border-[#1E2636] flex items-start justify-between gap-2 text-xs text-slate-200"
                        >
                          <span className="break-words">{r}</span>
                          <button
                            onClick={async () => {
                              if (!workspaceRoot) return;
                              const next = {
                                ...memory,
                                rules: memory.rules.filter((_, idx) => idx !== i),
                              };
                              setMemory(next);
                              await invoke("save_memory", { workspaceRoot, memory: next });
                            }}
                            className="text-slate-500 hover:text-rose-400 shrink-0"
                          >
                            <X className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {vaultTab === "cache" && (
                  <div className="flex-1 overflow-y-auto p-2.5 space-y-2.5">
                    <div className="p-3 rounded-lg bg-[#121725] border border-[#1E2636] space-y-2">
                      <div className="flex justify-between text-xs">
                        <span className="text-slate-400">Indexed Files</span>
                        <span className="font-mono text-[#38BDF8] font-semibold">
                          {cacheInfo.file_count}
                        </span>
                      </div>
                      <div className="flex justify-between text-xs">
                        <span className="text-slate-400">Extracted Symbols</span>
                        <span className="font-mono text-emerald-400 font-semibold">
                          {cacheInfo.symbol_count}
                        </span>
                      </div>
                      <button
                        disabled={!workspaceRoot || indexingCache}
                        onClick={async () => {
                          if (!workspaceRoot) return;
                          setIndexingCache(true);
                          try {
                            const c = await invoke<WorkspaceCacheDto>("rebuild_workspace_cache", {
                              workspaceRoot,
                            });
                            setCacheInfo(c);
                            toast(`Indexed ${c.file_count} files & ${c.symbol_count} symbols`);
                          } finally {
                            setIndexingCache(false);
                          }
                        }}
                        className="w-full py-1.5 text-xs font-semibold rounded-md bg-[#38BDF8] hover:bg-[#7DD3FC] disabled:opacity-40 text-[#071019] transition"
                      >
                        {indexingCache ? "Indexing..." : "Re-index Workspace Cache"}
                      </button>
                    </div>
                    <div className="space-y-1">
                      {cacheInfo.files.slice(0, 40).map((f, i) => (
                        <div
                          key={i}
                          className="px-2 py-1 rounded bg-[#0B0F17] border border-[#1E2636]/60 text-[11px]"
                        >
                          <div className="flex justify-between text-slate-200 font-mono">
                            <span className="truncate">{f.rel_path}</span>
                            <span className="text-slate-500 ml-2">{f.lines}L</span>
                          </div>
                          {f.symbols.length > 0 && (
                            <div className="text-[10px] text-slate-400 truncate mt-0.5">
                              {f.symbols.join(", ")}
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Right Sidebar Resize Handle */}
            <div
              onMouseDown={(e) => {
                e.preventDefault();
                const startX = e.clientX;
                const startW = sidebarWidth;
                const onMove = (ev: MouseEvent) => {
                  setSidebarWidth(Math.max(190, Math.min(440, startW + (ev.clientX - startX))));
                };
                const onUp = () => {
                  window.removeEventListener("mousemove", onMove);
                  window.removeEventListener("mouseup", onUp);
                };
                window.addEventListener("mousemove", onMove);
                window.addEventListener("mouseup", onUp);
              }}
              className="absolute right-0 top-0 bottom-0 w-1 cursor-col-resize hover:bg-[#38BDF8]/60 transition-colors"
            />
          </aside>
        )}

        {/* Center Editor + Bottom Terminal */}
        <main className="flex-1 flex flex-col min-w-0 min-h-0">
          {/* Open Tabs Bar */}
          {tabs.length > 0 && (
            <div className="h-9 bg-[#0B0F17] border-b border-[#1E2636] flex items-center overflow-x-auto shrink-0">
              {tabs.map((tab) => {
                const isAct = tab.path === activeTabPath && !diffProposal;
                const dirty = tab.content !== tab.savedContent;
                return (
                  <div
                    key={tab.path}
                    onClick={() => {
                      setDiffProposal(null);
                      setActiveTabPath(tab.path);
                    }}
                    className={`group h-full px-3 flex items-center gap-2 border-r border-[#1E2636] cursor-pointer text-[13px] shrink-0 transition ${
                      isAct
                        ? "bg-[#090C12] text-white border-t-2 border-t-[#38BDF8]"
                        : "text-slate-400 hover:bg-white/[0.04] hover:text-slate-200"
                    }`}
                  >
                    <FileCode2 className="w-3.5 h-3.5 text-[#38BDF8]" />
                    <span>{tab.name}</span>
                    {dirty && <span className="w-2 h-2 rounded-full bg-amber-400" />}
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        const next = tabs.filter((t) => t.path !== tab.path);
                        setTabs(next);
                        if (activeTabPath === tab.path) {
                          setActiveTabPath(next.length ? next[next.length - 1].path : null);
                        }
                      }}
                      className="opacity-60 group-hover:opacity-100 hover:text-rose-400 ml-1"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {/* Interactive Breadcrumbs Bar */}
          {activeTab && !diffProposal && (
            <div className="h-7 px-3 bg-[#090C12] border-b border-[#1E2636]/70 flex items-center gap-1.5 text-xs text-slate-400 shrink-0">
              <span className="text-[#38BDF8] font-medium">{workspaceName}</span>
              {breadcrumbs.map((seg, i) => (
                <React.Fragment key={i}>
                  <ChevronRight className="w-3 h-3 text-slate-600" />
                  <span className={i === breadcrumbs.length - 1 ? "text-slate-100 font-medium" : ""}>
                    {seg}
                  </span>
                </React.Fragment>
              ))}
            </div>
          )}

          {/* Editor / Diff / Welcome Canvas */}
          <div className="flex-1 min-h-0 relative">
            {diffProposal ? (
              <div className="h-full flex flex-col bg-[#090C12]">
                <div className="h-9 px-3 bg-[#0E121B] border-b border-[#1E2636] flex items-center justify-between text-xs gap-2">
                  <div className="flex items-center gap-2 min-w-0" title={diffProposal.full_path}>
                    <FileCode2 className="w-3.5 h-3.5 text-[#38BDF8] shrink-0" />
                    <span className="font-semibold text-white truncate">
                      {diffProposal.path.replace(/\\/g, "/")}
                    </span>
                    <span className="font-mono text-emerald-400 shrink-0">
                      +{diffProposal.added}
                    </span>
                    <span className="font-mono text-rose-400 shrink-0">
                      -{diffProposal.removed}
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      onClick={() => void openFile(diffProposal.full_path)}
                      className="px-2.5 py-1 rounded bg-[#182135] hover:bg-[#22304C] text-slate-200 transition"
                    >
                      Open File
                    </button>
                    <button
                      onClick={() => setDiffProposal(null)}
                      className="px-2.5 py-1 rounded bg-white/10 hover:bg-white/20 text-white transition"
                    >
                      Close Diff
                    </button>
                  </div>
                </div>
                <div className="flex-1 min-h-0">
                  <DiffEditor
                    original={diffProposal.original}
                    modified={diffProposal.proposed}
                    language={detectLanguage(diffProposal.path)}
                    theme={
                      settings.theme === "clean-light"
                        ? "vs"
                        : settings.theme === "vscode-dark"
                        ? "vs-dark"
                        : settings.theme
                    }
                    options={{
                      readOnly: true,
                      fontSize: settings.font_size,
                      fontFamily: settings.font_family,
                      renderSideBySide: diffProposal.original.length > 0,
                      automaticLayout: true,
                    }}
                  />
                </div>
              </div>
            ) : activeTab ? (
              <Editor
                path={activeTab.path}
                value={activeTab.content}
                language={activeTab.language}
                theme="quantum-obsidian"
                onMount={handleEditorMount}
                onChange={(val) => {
                  const nextVal = val ?? "";
                  setTabs((prev) =>
                    prev.map((t) =>
                      t.path === activeTab.path ? { ...t, content: nextVal } : t
                    )
                  );
                }}
                options={{
                  fontSize: settings.font_size,
                  fontFamily: settings.font_family,
                  fontLigatures: false,
                  wordWrap: settings.word_wrap ? "on" : "off",
                  minimap: { enabled: settings.minimap },
                  lineNumbers: settings.line_numbers ? "on" : "off",
                  tabSize: settings.tab_size,
                  smoothScrolling: false,
                  cursorBlinking: "blink",
                  cursorSmoothCaretAnimation: "off",
                  bracketPairColorization: { enabled: true },
                  renderLineHighlight: "line",
                  automaticLayout: true,
                  padding: { top: 8 },
                }}
              />
            ) : (
              <div className="h-full flex flex-col items-center justify-center p-8 text-center">
                <QuantumLogo size={72} />
                <h1 className="mt-5 text-3xl font-bold tracking-tight text-white">
                  vcode <span className="text-[#38BDF8]">Studio</span>
                </h1>
                <p className="mt-2 text-sm text-slate-400 max-w-md">
                  Superintelligence Native Rust + React IDE powered by Monaco Editor, ClearType
                  rendering, Safe Vault snapshots, and an Integrated Terminal.
                </p>
                <div className="mt-8 grid grid-cols-2 gap-3 w-full max-w-md">
                  <button
                    onClick={handleOpenFolder}
                    className="p-4 rounded-xl bg-[#0E121B] hover:bg-[#141B2B] border border-[#1E2636] hover:border-[#38BDF8]/60 text-left transition"
                  >
                    <div className="text-sm font-semibold text-white">Open Folder</div>
                    <div className="text-xs text-slate-400 mt-1">Browse any project</div>
                  </button>
                  <button
                    onClick={() => setShowAi(true)}
                    className="p-4 rounded-xl bg-[#0E121B] hover:bg-[#141B2B] border border-[#1E2636] hover:border-indigo-400/60 text-left transition"
                  >
                    <div className="text-sm font-semibold text-white">AI Agent</div>
                    <div className="text-xs text-slate-400 mt-1">Code diffs & file tags</div>
                  </button>
                  <button
                    onClick={() => setShowTerminal(true)}
                    className="p-4 rounded-xl bg-[#0E121B] hover:bg-[#141B2B] border border-[#1E2636] hover:border-emerald-400/60 text-left transition"
                  >
                    <div className="text-sm font-semibold text-white">Integrated Terminal</div>
                    <div className="text-xs text-slate-400 mt-1">PowerShell & CMD (Ctrl+`)</div>
                  </button>
                  <button
                    onClick={() => setShowSettings(true)}
                    className="p-4 rounded-xl bg-[#0E121B] hover:bg-[#141B2B] border border-[#1E2636] hover:border-amber-400/60 text-left transition"
                  >
                    <div className="text-sm font-semibold text-white">AI & Editor Settings</div>
                    <div className="text-xs text-slate-400 mt-1">Models, API keys & fonts</div>
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* Integrated Terminal Panel */}
          {showTerminal && (
            <TerminalPanel
              workspaceRoot={workspaceRoot}
              activeFilePath={activeTab?.path || null}
              height={terminalHeight}
              onHeightChange={setTerminalHeight}
              onClose={() => setShowTerminal(false)}
              onAskAi={(out) => {
                setShowAi(true);
                void handleSendAi(`Diagnose and fix any errors in this terminal output:\n\`\`\`\n${out}\n\`\`\``);
              }}
              externalCommand={termCommand}
            />
          )}
        </main>

        {/* Right AI Agent Panel */}
        {showAi && (
          <AiPanel
            width={aiWidth}
            locked={aiLocked}
            onWidthChange={setAiWidth}
            onToggleLock={() => setAiLocked((v) => !v)}
            onClose={() => setShowAi(false)}
            messages={messages}
            attachments={attachments}
            onRemoveAttachment={(id) =>
              setAttachments((prev) => prev.filter((a) => a.id !== id))
            }
            onAttachActiveFile={handleAttachActiveFile}
            onJumpToAttachment={(att) => void openFile(att.full_path, att.start_line)}
            busy={aiBusy}
            streamingText={streamingText}
            streamStatus={streamStatus}
            streamMetrics={streamMetrics}
            settings={settings}
            onSend={(p) => void handleSendAi(p)}
            onStop={handleStopAi}
            onClearChat={() => setMessages([])}
            onApproveProposal={(mid, idx) => void handleApproveProposal(mid, idx)}
            onRejectProposal={handleRejectProposal}
            onUndoProposal={(mid, idx) => void handleUndoProposal(mid, idx)}
            onApproveAllProposals={(mid) => void handleApproveAllProposals(mid)}
            onRollbackToMessage={(mid) => void handleRollbackToMessage(mid)}
            onInspectDiff={(prop) => setDiffProposal(prop)}
            onOpenSettings={() => setShowSettings(true)}
          />
        )}
      </div>

      {/* 3. Rich Professional IDE Status Bar */}
      <footer className="h-7 px-3 bg-[#0B0F17] border-t border-[#1E2636] flex items-center justify-between text-[11.5px] text-slate-400 shrink-0 select-none">
        <div className="flex items-center gap-3 min-w-0">
          <button
            onClick={handleOpenFolder}
            title="Switch Workspace Folder"
            className="text-[#38BDF8] font-semibold hover:underline shrink-0"
          >
            {workspaceName}
          </button>
          <button
            onClick={() => {
              setSidebarOpen(true);
              setSidebarTab("vault");
            }}
            title="Open Safe Vault & Snapshots"
            className="text-emerald-400 hover:text-emerald-300 font-mono shrink-0"
          >
            VAULT {snapshots.length}
          </button>
          <button
            onClick={() => setShowTerminal((v) => !v)}
            title="Toggle Integrated Terminal (Ctrl+`)"
            className={`font-mono shrink-0 ${showTerminal ? "text-[#38BDF8]" : "text-slate-400 hover:text-white"}`}
          >
            TERM
          </button>
          <span className="truncate text-slate-500">{statusMsg}</span>
        </div>

        <div className="flex items-center gap-3.5 font-mono text-[11px] shrink-0">
          {diffProposal ? (
            <>
              <span className="text-[#38BDF8]">
                DIFF: {diffProposal.path.split(/[\\/]/).pop()}
              </span>
              <span className="text-slate-300">
                {diffProposal.proposed.split("\n").length} lines
              </span>
              <span className="uppercase text-slate-300">
                {detectLanguage(diffProposal.path)}
              </span>
            </>
          ) : activeTab ? (
            <>
              <span className="text-slate-200 font-sans font-medium">
                {activeTab.name}
              </span>
              <span>
                Ln {activeTab.cursorLine}, Col {activeTab.cursorCol}
              </span>
              <span>{activeTab.content.split("\n").length} lines</span>
              <button
                onClick={() => {
                  const nextSize = settings.tab_size === 2 ? 4 : settings.tab_size === 4 ? 8 : 2;
                  const next = { ...settings, tab_size: nextSize };
                  setSettings(next);
                  void invoke("save_settings", { settings: next });
                }}
                title="Click to cycle indentation (2 / 4 / 8)"
                className="hover:text-white transition"
              >
                Spaces: {settings.tab_size}
              </button>
              <span>{activeTab.content.includes("\r\n") ? "CRLF" : "LF"}</span>
              <span className="uppercase text-[#38BDF8] font-semibold">
                {activeTab.language}
              </span>
            </>
          ) : (
            <span className="text-slate-500">No file open</span>
          )}
          <span>UTF-8</span>
          <button
            onClick={() => setShowSettings(true)}
            title="AI Model & Settings (Ctrl+,)"
            className="text-emerald-400 hover:text-emerald-300 transition"
          >
            ● {settings.model.split("/").pop()}
          </button>
        </div>
      </footer>

      {/* Professional Multi-Category Settings Modal */}
      {showSettings && (
        <SettingsModal
          settings={settings}
          initialCategory={settingsInitCat}
          updateInfo={updateInfo}
          checkingUpdate={checkingUpdate}
          updateProgress={updateProgress}
          updateError={updateError}
          onCheckUpdates={() => void handleCheckUpdates(false)}
          onInstallUpdate={(url) => void handleInstallUpdate(url)}
          onChange={setSettings}
          onSave={async (next) => {
            setSettings(next);
            await invoke("save_settings", { settings: next });
            setShowSettings(false);
            toast("Settings saved");
          }}
          onClose={() => {
            setSettingsInitCat("appearance");
            setShowSettings(false);
          }}
        />
      )}

      {/* Command Palette & Quick Open (Ctrl+P) */}
      {paletteOpen !== null && (
        <CommandPalette
          files={allFiles}
          commands={paletteCommands}
          initialQuery={paletteOpen}
          onOpenFile={(full) => void openFile(full)}
          onClose={() => setPaletteOpen(null)}
        />
      )}
    </div>
  );
}
