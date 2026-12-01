import React, { useState } from "react";
import {
  Cpu,
  Download,
  Eye,
  EyeOff,
  Keyboard,
  Palette,
  RefreshCw,
  Sliders,
  Terminal as TerminalIcon,
  X,
} from "lucide-react";
import { StudioSettings, UpdateCheckDto } from "../types";

type Category = "appearance" | "editor" | "ai" | "terminal" | "updates" | "shortcuts";

const THEME_CARDS = [
  {
    id: "quantum-obsidian",
    name: "Quantum Obsidian",
    desc: "Deep obsidian with electric cyan",
    bg: "#090C12",
    panel: "#0E121B",
    accent: "#38BDF8",
  },
  {
    id: "neural-midnight",
    name: "Neural Midnight",
    desc: "Indigo dark with violet neural glow",
    bg: "#0D0B16",
    panel: "#131022",
    accent: "#A78BFA",
  },
  {
    id: "vscode-dark",
    name: "VS Code Dark+",
    desc: "Classic Microsoft dark palette",
    bg: "#1E1E1E",
    panel: "#181818",
    accent: "#0078D4",
  },
  {
    id: "clean-light",
    name: "Clean Light",
    desc: "Crisp daylight studio theme",
    bg: "#FFFFFF",
    panel: "#F3F4F6",
    accent: "#0284C7",
  },
];

const PROVIDER_PRESETS = [
  {
    name: "OpenRouter",
    url: "https://openrouter.ai/api/v1/chat/completions",
    model: "openrouter/free",
  },
  {
    name: "OpenAI",
    url: "https://api.openai.com/v1/chat/completions",
    model: "gpt-4o-mini",
  },
  {
    name: "DeepSeek",
    url: "https://api.deepseek.com/v1/chat/completions",
    model: "deepseek-chat",
  },
  {
    name: "Ollama Local",
    url: "http://127.0.0.1:11434/v1/chat/completions",
    model: "qwen2.5-coder:7b",
  },
];

const FREE_MODELS = [
  "openrouter/free",
  "qwen/qwen3-coder:free",
  "deepseek/deepseek-r1:free",
  "meta-llama/llama-3.3-70b-instruct:free",
  "google/gemma-3-27b-it:free",
];

interface Props {
  settings: StudioSettings;
  initialCategory?: Category;
  updateInfo: UpdateCheckDto | null;
  checkingUpdate: boolean;
  updateProgress: number | null;
  updateError: string | null;
  onCheckUpdates: () => void;
  onInstallUpdate: (url: string) => void;
  onChange: (next: StudioSettings) => void;
  onSave: (next: StudioSettings) => void;
  onClose: () => void;
}

const Toggle: React.FC<{
  label: string;
  desc: string;
  checked: boolean;
  onToggle: (v: boolean) => void;
}> = ({ label, desc, checked, onToggle }) => (
  <div className="flex items-center justify-between py-2.5 border-b border-[#1E2636]/70 last:border-none">
    <div>
      <div className="text-[13.5px] font-medium text-white">{label}</div>
      <div className="text-xs text-slate-400 mt-0.5">{desc}</div>
    </div>
    <button
      onClick={() => onToggle(!checked)}
      className={`w-10 h-5.5 rounded-full transition-colors p-0.5 flex items-center ${
        checked ? "bg-[#38BDF8] justify-end" : "bg-[#243047] justify-start"
      }`}
    >
      <span className="w-4.5 h-4.5 rounded-full bg-white shadow" />
    </button>
  </div>
);

export const SettingsModal: React.FC<Props> = ({
  settings,
  initialCategory = "appearance",
  updateInfo,
  checkingUpdate,
  updateProgress,
  updateError,
  onCheckUpdates,
  onInstallUpdate,
  onChange,
  onSave,
  onClose,
}) => {
  const [cat, setCat] = useState<Category>(initialCategory);
  const [showKey, setShowKey] = useState(false);
  const [draft, setDraft] = useState<StudioSettings>(settings);

  const updateDraft = (next: StudioSettings, livePreview = false) => {
    setDraft(next);
    if (livePreview) {
      onChange(next);
    }
  };

  const nav: { id: Category; label: string; icon: React.FC<{ className?: string }> }[] = [
    { id: "appearance", label: "Appearance", icon: Palette },
    { id: "editor", label: "Editor", icon: Sliders },
    { id: "ai", label: "AI & Providers", icon: Cpu },
    { id: "terminal", label: "Terminal", icon: TerminalIcon },
    { id: "updates", label: "Updates", icon: Download },
    { id: "shortcuts", label: "Shortcuts", icon: Keyboard },
  ];

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 bg-black/65 backdrop-blur-xs flex items-center justify-center z-50"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-[720px] max-w-[92vw] h-[510px] max-h-[86vh] rounded-2xl bg-[#0E121B] border border-[#24324B] shadow-2xl flex flex-col overflow-hidden"
      >
        {/* Header */}
        <div className="h-13 px-5 bg-[#0B0F17] border-b border-[#1E2636] flex items-center justify-between shrink-0">
          <div>
            <h2 className="text-[15px] font-semibold text-white">vcode Studio Settings</h2>
            <p className="text-[11px] text-slate-400">
              Changes apply live to Monaco Editor, Terminal, and AI Agent
            </p>
          </div>
          <button
            onClick={onClose}
            className="p-1.5 text-slate-400 hover:text-white hover:bg-white/10 rounded-lg transition"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 flex min-h-0">
          {/* Left Category Sidebar */}
          <div className="w-48 bg-[#0B0F17] border-r border-[#1E2636] p-2.5 space-y-1 shrink-0">
            {nav.map((item) => {
              const Icon = item.icon;
              const active = cat === item.id;
              return (
                <button
                  key={item.id}
                  onClick={() => setCat(item.id)}
                  className={`w-full px-3 py-2 rounded-lg text-[13px] font-medium flex items-center gap-2.5 transition ${
                    active
                      ? "bg-[#38BDF8]/18 text-[#38BDF8] border border-[#38BDF8]/35"
                      : "text-slate-300 hover:bg-white/5 hover:text-white border border-transparent"
                  }`}
                >
                  <Icon className="w-4 h-4" />
                  {item.label}
                </button>
              );
            })}
          </div>

          {/* Right Category Content */}
          <div className="flex-1 overflow-y-auto p-6 space-y-5">
            {cat === "appearance" && (
              <>
                <div>
                  <h3 className="text-sm font-semibold text-white mb-3">Color Theme</h3>
                  <div className="grid grid-cols-2 gap-3">
                    {THEME_CARDS.map((t) => {
                      const active = draft.theme === t.id;
                      return (
                        <button
                          key={t.id}
                          onClick={() => updateDraft({ ...draft, theme: t.id }, true)}
                          className={`p-3 rounded-xl text-left border transition ${
                            active
                              ? "border-[#38BDF8] bg-[#38BDF8]/10"
                              : "border-[#1E2636] bg-[#121725] hover:border-slate-600"
                          }`}
                        >
                          <div className="flex items-center gap-2 mb-2">
                            <span
                              className="w-4 h-4 rounded-full border border-white/20"
                              style={{ background: t.bg }}
                            />
                            <span
                              className="w-4 h-4 rounded-full border border-white/20"
                              style={{ background: t.panel }}
                            />
                            <span
                              className="w-4 h-4 rounded-full"
                              style={{ background: t.accent }}
                            />
                          </div>
                          <div className="text-[13px] font-semibold text-white">{t.name}</div>
                          <div className="text-[11px] text-slate-400 mt-0.5">{t.desc}</div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-4 pt-2">
                  <div>
                    <label className="block text-xs font-medium text-slate-300 mb-1.5">
                      Code Font Family
                    </label>
                    <select
                      value={draft.font_family}
                      onChange={(e) => updateDraft({ ...draft, font_family: e.target.value }, true)}
                      className="w-full px-3 py-2 rounded-lg bg-[#141A27] border border-[#243047] text-xs text-white outline-none focus:border-[#38BDF8]"
                    >
                      <option value="Consolas, 'Cascadia Mono', monospace">
                        Consolas (VS Code Default)
                      </option>
                      <option value="'Cascadia Mono', Consolas, monospace">Cascadia Mono</option>
                      <option value="'Cascadia Code', Consolas, monospace">Cascadia Code</option>
                      <option value="'Courier New', monospace">Courier New</option>
                    </select>
                  </div>
                  <div>
                    <label className="block text-xs font-medium text-slate-300 mb-1.5">
                      Editor Font Size ({draft.font_size}px)
                    </label>
                    <input
                      type="range"
                      min={11}
                      max={24}
                      value={draft.font_size}
                      onChange={(e) =>
                        updateDraft({ ...draft, font_size: Number(e.target.value) }, true)
                      }
                      className="w-full accent-[#38BDF8] mt-2"
                    />
                  </div>
                </div>
              </>
            )}

            {cat === "editor" && (
              <div className="space-y-1">
                <Toggle
                  label="Word Wrap"
                  desc="Wrap long lines inside Monaco Editor instead of horizontal scrolling"
                  checked={draft.word_wrap}
                  onToggle={(v) => updateDraft({ ...draft, word_wrap: v }, true)}
                />
                <Toggle
                  label="Code Minimap"
                  desc="Display miniature code overview map on the right edge of the editor"
                  checked={draft.minimap}
                  onToggle={(v) => updateDraft({ ...draft, minimap: v }, true)}
                />
                <Toggle
                  label="Line Numbers"
                  desc="Show line number gutter alongside code"
                  checked={draft.line_numbers}
                  onToggle={(v) => updateDraft({ ...draft, line_numbers: v }, true)}
                />
                <Toggle
                  label="Auto Save"
                  desc="Automatically save modified files when switching tabs"
                  checked={draft.auto_save}
                  onToggle={(v) => updateDraft({ ...draft, auto_save: v }, true)}
                />
                <div className="pt-3 flex items-center justify-between">
                  <div>
                    <div className="text-[13.5px] font-medium text-white">Tab Width</div>
                    <div className="text-xs text-slate-400">Spaces per indentation level</div>
                  </div>
                  <div className="flex gap-1.5">
                    {[2, 4, 8].map((n) => (
                      <button
                        key={n}
                        onClick={() => updateDraft({ ...draft, tab_size: n }, true)}
                        className={`px-3 py-1 rounded-md text-xs font-mono font-semibold transition ${
                          draft.tab_size === n
                            ? "bg-[#38BDF8] text-[#071019]"
                            : "bg-[#141A27] text-slate-300 hover:bg-[#1E293B]"
                        }`}
                      >
                        {n}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {cat === "ai" && (
              <div className="space-y-4">
                <div>
                  <label className="block text-xs font-medium text-slate-400 mb-2">
                    Quick Provider Presets
                  </label>
                  <div className="flex flex-wrap gap-2">
                    {PROVIDER_PRESETS.map((p) => (
                      <button
                        key={p.name}
                        onClick={() =>
                          updateDraft({
                            ...draft,
                            provider: p.name,
                            api_url: p.url,
                            model: p.model,
                          })
                        }
                        className={`px-3 py-1.5 rounded-lg text-xs font-medium border transition ${
                          draft.provider === p.name
                            ? "bg-[#38BDF8]/18 text-[#38BDF8] border-[#38BDF8]/45"
                            : "bg-[#141A27] text-slate-300 border-[#243047] hover:text-white"
                        }`}
                      >
                        {p.name}
                      </button>
                    ))}
                  </div>
                </div>

                <div>
                  <label className="block text-xs font-medium text-slate-400 mb-2">
                    Real-Time Streaming Transport Layer
                  </label>
                  <div className="grid grid-cols-4 gap-2">
                    {[
                      { id: "auto", label: "Auto" },
                      { id: "sse", label: "SSE Stream" },
                      { id: "websocket", label: "WebSocket" },
                      { id: "socketio", label: "Socket.IO v4" },
                    ].map((tr) => (
                      <button
                        key={tr.id}
                        onClick={() => updateDraft({ ...draft, transport_mode: tr.id })}
                        className={`px-2.5 py-1.5 rounded-lg text-xs font-medium border transition ${
                          (draft.transport_mode || "auto") === tr.id
                            ? "bg-[#38BDF8]/18 text-[#38BDF8] border-[#38BDF8]/45"
                            : "bg-[#141A27] text-slate-300 border-[#243047] hover:text-white"
                        }`}
                      >
                        {tr.label}
                      </button>
                    ))}
                  </div>
                  {(draft.transport_mode === "socketio" ||
                    draft.api_url.toLowerCase().includes("socket.io")) && (
                    <div className="mt-2">
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Socket.IO Emit Event Name
                      </label>
                      <input
                        value={draft.socketio_event || "ai:chat"}
                        onChange={(e) =>
                          updateDraft({ ...draft, socketio_event: e.target.value })
                        }
                        className="w-full px-3 py-1.5 rounded-lg bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-white font-mono text-xs"
                      />
                    </div>
                  )}
                </div>

                <div>
                  <label className="block text-xs text-slate-400 mb-1">API Endpoint URL</label>
                  <input
                    value={draft.api_url}
                    onChange={(e) => updateDraft({ ...draft, api_url: e.target.value })}
                    className="w-full px-3 py-2 rounded-lg bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-white font-mono text-xs"
                  />
                </div>

                <div>
                  <label className="block text-xs text-slate-400 mb-1">API Key</label>
                  <div className="relative">
                    <input
                      type={showKey ? "text" : "password"}
                      value={draft.api_key}
                      onChange={(e) => updateDraft({ ...draft, api_key: e.target.value })}
                      placeholder="sk-or-v1-..."
                      className="w-full pl-3 pr-10 py-2 rounded-lg bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-white font-mono text-xs"
                    />
                    <button
                      onClick={() => setShowKey((s) => !s)}
                      className="absolute right-2.5 top-2 text-slate-400 hover:text-white"
                    >
                      {showKey ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
                    </button>
                  </div>
                </div>

                <div>
                  <label className="block text-xs text-slate-400 mb-1">Model Identifier</label>
                  <input
                    value={draft.model}
                    onChange={(e) => updateDraft({ ...draft, model: e.target.value })}
                    className="w-full px-3 py-2 rounded-lg bg-[#141A27] border border-[#243047] focus:border-[#38BDF8] outline-none text-white font-mono text-xs"
                  />
                  <div className="flex flex-wrap gap-1.5 mt-2">
                    {FREE_MODELS.map((m) => (
                      <button
                        key={m}
                        onClick={() => updateDraft({ ...draft, model: m })}
                        className={`px-2 py-1 rounded text-[11px] font-mono transition ${
                          draft.model === m
                            ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/40"
                            : "bg-[#141A27] text-slate-400 hover:text-white border border-[#1E2636]"
                        }`}
                      >
                        {m}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {cat === "terminal" && (
              <div className="space-y-4">
                <div>
                  <div className="text-[13.5px] font-medium text-white mb-1">Default Shell</div>
                  <div className="text-xs text-slate-400 mb-3">
                    Choose which shell opens when launching new terminal tabs
                  </div>
                  <div className="grid grid-cols-2 gap-3">
                    {[
                      { id: "pwsh", name: "PowerShell", desc: "UTF-8 + ANSI Colors + Modern cmdlets" },
                      { id: "cmd", name: "Command Prompt (CMD)", desc: "Classic Windows batch shell" },
                    ].map((sh) => (
                      <button
                        key={sh.id}
                        onClick={() => updateDraft({ ...draft, default_shell: sh.id })}
                        className={`p-3 rounded-xl text-left border transition ${
                          draft.default_shell === sh.id
                            ? "border-[#38BDF8] bg-[#38BDF8]/10"
                            : "border-[#1E2636] bg-[#121725] hover:border-slate-600"
                        }`}
                      >
                        <div className="text-[13px] font-semibold text-white">{sh.name}</div>
                        <div className="text-[11px] text-slate-400 mt-0.5">{sh.desc}</div>
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {cat === "updates" && (
              <div className="space-y-4">
                <div className="p-4 rounded-xl bg-[#121725] border border-[#1E2636] flex items-center justify-between gap-3">
                  <div>
                    <div className="text-sm font-semibold text-white">
                      vcode Studio Remote Updater
                    </div>
                    <div className="text-xs text-slate-400 mt-0.5 font-mono">
                      Repository: github.com/aljupcom/vcode • Installed: v
                      {updateInfo?.current_version || "1.0.0"}
                    </div>
                  </div>
                  <button
                    onClick={onCheckUpdates}
                    disabled={checkingUpdate}
                    className="px-3.5 py-2 rounded-lg bg-[#38BDF8] hover:bg-[#7DD3FC] disabled:opacity-40 text-[#071019] text-xs font-semibold flex items-center gap-1.5 transition"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
                    {checkingUpdate ? "Checking..." : "Check for Updates"}
                  </button>
                </div>

                {updateError && (
                  <div className="p-3 rounded-lg bg-rose-500/10 border border-rose-500/30 text-xs text-rose-300">
                    {updateError}
                  </div>
                )}

                {updateInfo && (
                  <div className="p-4 rounded-xl bg-[#111725] border border-[#24324B] space-y-3">
                    <div className="flex items-center justify-between">
                      <span
                        className={`text-sm font-semibold ${
                          updateInfo.update_available ? "text-emerald-400" : "text-[#38BDF8]"
                        }`}
                      >
                        {updateInfo.update_available
                          ? `New update v${updateInfo.latest_version}${updateInfo.latest_commit ? ` (${updateInfo.latest_commit})` : ""} available!`
                          : `You are up to date (v${updateInfo.current_version}${updateInfo.current_commit ? ` · ${updateInfo.current_commit}` : ""})`}
                      </span>
                      {updateInfo.published_at && (
                        <span className="text-[11px] font-mono text-slate-500">
                          {updateInfo.published_at.slice(0, 10)}
                        </span>
                      )}
                    </div>
                    {updateInfo.release_notes && (
                      <div className="p-3 rounded-lg bg-[#090C12] border border-[#1E2636] text-xs text-slate-300 whitespace-pre-wrap max-h-40 overflow-y-auto">
                        {updateInfo.release_notes}
                      </div>
                    )}
                    {updateProgress !== null && (
                      <div className="space-y-1">
                        <div className="flex justify-between text-xs text-[#38BDF8] font-mono">
                          <span>Downloading update...</span>
                          <span>{updateProgress}%</span>
                        </div>
                        <div className="w-full h-2 rounded-full bg-[#1E2636] overflow-hidden">
                          <div
                            className="h-full bg-[#38BDF8] transition-all"
                            style={{ width: `${updateProgress}%` }}
                          />
                        </div>
                      </div>
                    )}
                    {updateInfo.update_available && updateInfo.download_url && (
                      <button
                        onClick={() => onInstallUpdate(updateInfo.download_url)}
                        disabled={updateProgress !== null}
                        className="px-4 py-2 rounded-lg bg-emerald-500 hover:bg-emerald-400 disabled:opacity-40 text-[#07110D] text-xs font-semibold flex items-center gap-1.5 transition"
                      >
                        <Download className="w-3.5 h-3.5" />
                        Download & Install v{updateInfo.latest_version}
                      </button>
                    )}
                  </div>
                )}
              </div>
            )}

            {cat === "shortcuts" && (
              <div className="space-y-2">
                {[
                  ["Quick Open / Command Palette", "Ctrl + P"],
                  ["Save Active File", "Ctrl + S"],
                  ["Toggle Integrated Terminal", "Ctrl + `"],
                  ["Toggle Explorer Sidebar", "Ctrl + B"],
                  ["Toggle AI Agent Panel", "Ctrl + Shift + A"],
                  ["Open Settings", "Ctrl + ,"],
                  ["Clear Terminal Screen", "Ctrl + L"],
                  ["Send AI Message", "Ctrl + Enter"],
                ].map(([label, keys]) => (
                  <div
                    key={label}
                    className="flex items-center justify-between py-2 border-b border-[#1E2636]/60 text-xs"
                  >
                    <span className="text-slate-200">{label}</span>
                    <kbd className="px-2 py-1 rounded bg-[#141A27] border border-[#243047] font-mono text-[#38BDF8]">
                      {keys}
                    </kbd>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="h-14 px-5 bg-[#0B0F17] border-t border-[#1E2636] flex items-center justify-end gap-2 shrink-0">
          <button
            onClick={onClose}
            className="px-4 py-1.5 text-xs font-medium rounded-lg bg-white/10 hover:bg-white/15 text-slate-200 transition"
          >
            Close
          </button>
          <button
            onClick={() => onSave(draft)}
            className="px-5 py-1.5 text-xs font-semibold rounded-lg bg-[#38BDF8] hover:bg-[#7DD3FC] text-[#071019] transition"
          >
            Save Settings
          </button>
        </div>
      </div>
    </div>
  );
};
