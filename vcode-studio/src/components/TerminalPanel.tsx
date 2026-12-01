import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ChevronDown,
  ChevronUp,
  Play,
  Plus,
  Sparkles,
  Trash2,
  X,
  Terminal as TerminalIcon,
} from "lucide-react";
import { TerminalOutput } from "../types";
import { parseAnsi, stripAnsi } from "../utils/ansi";

interface TermLine {
  id: number;
  kind: "prompt" | "stdout" | "stderr" | "info";
  prefix?: string;
  text: string;
}

interface TermSession {
  id: number;
  shell: "pwsh" | "cmd";
  cwd: string;
  lines: TermLine[];
  history: string[];
  historyIdx: number | null;
  running: boolean;
}

interface Props {
  workspaceRoot: string | null;
  activeFilePath: string | null;
  height: number;
  onHeightChange: (h: number) => void;
  onClose: () => void;
  onAskAi: (output: string) => void;
  externalCommand: { id: number; cmd: string } | null;
}

export const TerminalPanel: React.FC<Props> = React.memo(({
  workspaceRoot,
  activeFilePath,
  height,
  onHeightChange,
  onClose,
  onAskAi,
  externalCommand,
}) => {
  const defaultCwd = workspaceRoot || "C:\\";
  const lineSeq = useRef(1);
  const [maximized, setMaximized] = useState(false);
  const [sessions, setSessions] = useState<TermSession[]>(() => [
    {
      id: 1,
      shell: "pwsh",
      cwd: defaultCwd,
      lines: [
        {
          id: 0,
          kind: "info",
          text: `PowerShell  •  ${defaultCwd}`,
        },
      ],
      history: [],
      historyIdx: null,
      running: false,
    },
  ]);
  const [activeId, setActiveId] = useState(1);
  const [input, setInput] = useState("");
  const scrollRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const dragging = useRef(false);

  const active = sessions.find((s) => s.id === activeId) || sessions[0];

  useEffect(() => {
    if (workspaceRoot) {
      setSessions((prev) =>
        prev.map((s) =>
          s.cwd === "C:\\" && s.lines.length <= 1 ? { ...s, cwd: workspaceRoot } : s
        )
      );
    }
  }, [workspaceRoot]);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [active.lines, active.running]);

  useEffect(() => {
    if (externalCommand && externalCommand.cmd.trim()) {
      void executeCommand(externalCommand.cmd);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [externalCommand?.id]);

  const promptPrefix = (s: TermSession) => {
    const short =
      s.cwd.length > 44 ? `...\\${s.cwd.split(/[\\/]/).filter(Boolean).pop() || s.cwd}` : s.cwd;
    return s.shell === "pwsh" ? `PS ${short}> ` : `${short}> `;
  };

  const executeCommand = async (rawCmd: string) => {
    const targetId = active.id;
    const cmd = rawCmd.trim();
    const prefix = promptPrefix(active);

    if (cmd.toLowerCase() === "cls" || cmd.toLowerCase() === "clear") {
      setSessions((prev) =>
        prev.map((s) => (s.id === targetId ? { ...s, lines: [] } : s))
      );
      return;
    }

    setSessions((prev) =>
      prev.map((s) =>
        s.id === targetId
          ? {
              ...s,
              running: cmd.length > 0,
              history:
                cmd.length > 0 && s.history[s.history.length - 1] !== cmd
                  ? [...s.history.slice(-150), cmd]
                  : s.history,
              historyIdx: null,
              lines: [
                ...s.lines.slice(-1200),
                { id: lineSeq.current++, kind: "prompt", prefix, text: cmd },
              ],
            }
          : s
      )
    );

    if (!cmd) return;

    try {
      const res = await invoke<TerminalOutput>("run_terminal_cmd", {
        shell: active.shell,
        cwd: active.cwd,
        command: cmd,
      });
      const newLines: TermLine[] = [];
      if (res.stdout) {
        for (const line of res.stdout.replace(/\r\n/g, "\n").split("\n")) {
          if (line.length > 0) {
            newLines.push({ id: lineSeq.current++, kind: "stdout", text: line });
          }
        }
      }
      if (res.stderr) {
        for (const line of res.stderr.replace(/\r\n/g, "\n").split("\n")) {
          if (line.length > 0) {
            newLines.push({ id: lineSeq.current++, kind: "stderr", text: line });
          }
        }
      }
      if (res.exit_code !== 0) {
        newLines.push({
          id: lineSeq.current++,
          kind: "stderr",
          text: `[exit code ${res.exit_code}]`,
        });
      }
      setSessions((prev) =>
        prev.map((s) =>
          s.id === targetId
            ? {
                ...s,
                cwd: res.new_cwd || s.cwd,
                running: false,
                lines: [...s.lines, ...newLines],
              }
            : s
        )
      );
    } catch (err) {
      setSessions((prev) =>
        prev.map((s) =>
          s.id === targetId
            ? {
                ...s,
                running: false,
                lines: [
                  ...s.lines,
                  { id: lineSeq.current++, kind: "stderr", text: String(err) },
                ],
              }
            : s
        )
      );
    } finally {
      setTimeout(() => inputRef.current?.focus(), 10);
    }
  };

  const handleRunActiveFile = async () => {
    if (!activeFilePath) return;
    const cmd = await invoke<string | null>("get_run_command_for_file", {
      path: activeFilePath,
    });
    if (cmd) {
      await executeCommand(cmd);
    }
  };

  const spawnSession = (shell: "pwsh" | "cmd") => {
    const nextId = Math.max(...sessions.map((s) => s.id), 0) + 1;
    const cwd = workspaceRoot || active.cwd;
    setSessions((prev) => [
      ...prev,
      {
        id: nextId,
        shell,
        cwd,
        lines: [
          {
            id: lineSeq.current++,
            kind: "info",
            text: `${shell === "pwsh" ? "PowerShell" : "Command Prompt"}  •  ${cwd}`,
          },
        ],
        history: [],
        historyIdx: null,
        running: false,
      },
    ]);
    setActiveId(nextId);
    setTimeout(() => inputRef.current?.focus(), 20);
  };

  const closeSession = (id: number) => {
    if (sessions.length <= 1) {
      onClose();
      return;
    }
    const next = sessions.filter((s) => s.id !== id);
    setSessions(next);
    if (activeId === id) {
      setActiveId(next[next.length - 1].id);
    }
  };

  const onDragStart = (e: React.MouseEvent) => {
    e.preventDefault();
    dragging.current = true;
    const startY = e.clientY;
    const startH = height;
    const onMove = (ev: MouseEvent) => {
      if (!dragging.current) return;
      const next = Math.max(150, Math.min(540, startH + (startY - ev.clientY)));
      onHeightChange(next);
    };
    const onUp = () => {
      dragging.current = false;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const effectiveHeight = maximized ? Math.min(620, Math.floor(window.innerHeight * 0.68)) : height;

  return (
    <div
      style={{ height: effectiveHeight }}
      className="flex flex-col bg-[#07090F] border-t border-[#1E2636] shrink-0 select-text"
    >
      {/* Smooth Top Resize Handle */}
      {!maximized && (
        <div
          onMouseDown={onDragStart}
          className="h-1 w-full cursor-row-resize hover:bg-[#38BDF8]/60 transition-colors"
        />
      )}

      {/* Sleek VS Code Terminal Header */}
      <div className="h-9 px-3.5 bg-[#0C1018] border-b border-[#1E2636] flex items-center justify-between select-none">
        <div className="flex items-center gap-3">
          <span className="text-[11px] font-semibold tracking-wider text-[#F3F6FC] border-b-2 border-[#38BDF8] py-2">
            TERMINAL
          </span>
          <span className="flex items-center gap-1.5 text-xs text-slate-400 font-mono">
            <span
              className={`w-2 h-2 rounded-full ${
                active.running ? "bg-amber-400 animate-pulse" : "bg-emerald-400"
              }`}
            />
            {active.shell}
          </span>
        </div>

        <div className="flex items-center gap-1">
          <button
            onClick={() => spawnSession("pwsh")}
            title="New PowerShell"
            className="px-2 py-1 text-xs text-slate-300 hover:text-white hover:bg-white/10 rounded flex items-center gap-1 transition"
          >
            <Plus className="w-3.5 h-3.5" /> pwsh
          </button>
          <button
            onClick={() => spawnSession("cmd")}
            title="New Command Prompt"
            className="px-2 py-1 text-xs text-slate-400 hover:text-white hover:bg-white/10 rounded transition"
          >
            + cmd
          </button>
          <div className="w-px h-4 bg-[#1E2636] mx-1" />
          <button
            onClick={handleRunActiveFile}
            disabled={!activeFilePath}
            title="Run Active File"
            className="px-2 py-1 text-xs font-medium text-emerald-400 hover:bg-emerald-500/15 disabled:opacity-40 rounded flex items-center gap-1 transition"
          >
            <Play className="w-3.5 h-3.5" /> Run
          </button>
          <button
            onClick={() => {
              const summary = active.lines
                .slice(-45)
                .map((l) => stripAnsi(l.prefix ? `${l.prefix}${l.text}` : l.text))
                .join("\n");
              if (summary.trim()) onAskAi(summary);
            }}
            title="Send Terminal Output to AI"
            className="px-2 py-1 text-xs font-medium text-indigo-300 hover:bg-indigo-500/15 rounded flex items-center gap-1 transition"
          >
            <Sparkles className="w-3.5 h-3.5" /> Fix AI
          </button>
          <button
            onClick={() =>
              setSessions((prev) =>
                prev.map((s) => (s.id === active.id ? { ...s, lines: [] } : s))
              )
            }
            title="Clear Terminal (Ctrl+L)"
            className="p-1.5 text-slate-400 hover:text-white hover:bg-white/10 rounded transition"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => setMaximized((m) => !m)}
            title={maximized ? "Restore Panel Size" : "Maximize Panel Size"}
            className="p-1.5 text-slate-400 hover:text-white hover:bg-white/10 rounded transition"
          >
            {maximized ? <ChevronDown className="w-4 h-4" /> : <ChevronUp className="w-4 h-4" />}
          </button>
          <button
            onClick={onClose}
            title="Hide Terminal (Ctrl+`)"
            className="p-1.5 text-slate-400 hover:text-white hover:bg-white/10 rounded transition"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Console Body + Right Session List */}
      <div className="flex-1 flex min-h-0">
        <div
          ref={scrollRef}
          onClick={() => inputRef.current?.focus()}
          className="flex-1 overflow-y-auto px-4 py-3 font-mono text-[13px] leading-[1.55] cursor-text"
        >
          {active.lines.map((line) => (
            <div key={line.id} className="whitespace-pre-wrap break-words">
              {line.kind === "prompt" ? (
                <>
                  <span className="text-[#38BDF8] font-semibold">{line.prefix}</span>
                  <span className="text-[#F8FAFC]">{line.text}</span>
                </>
              ) : line.kind === "info" ? (
                <span className="text-slate-500">{line.text}</span>
              ) : (
                parseAnsi(line.text).map((span, idx) => (
                  <span
                    key={idx}
                    style={{
                      color:
                        span.color ||
                        (line.kind === "stderr" ? "#F87171" : "#E2E8F0"),
                      fontWeight: span.bold ? 600 : 400,
                    }}
                  >
                    {span.text}
                  </span>
                ))
              )}
            </div>
          ))}

          {/* Authentic Inline Prompt */}
          {active.running ? (
            <div className="flex items-center gap-2 text-amber-400/90 mt-1 text-xs">
              <span className="w-2 h-2 rounded-full bg-amber-400 animate-ping" />
              Running command...
            </div>
          ) : (
            <div className="flex items-center mt-0.5">
              <span className="text-[#38BDF8] font-semibold shrink-0 whitespace-pre">
                {promptPrefix(active)}
              </span>
              <input
                ref={inputRef}
                value={input}
                onChange={(e) => setInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    const cmd = input;
                    setInput("");
                    void executeCommand(cmd);
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    if (active.history.length === 0) return;
                    const nextIdx =
                      active.historyIdx === null
                        ? active.history.length - 1
                        : Math.max(0, active.historyIdx - 1);
                    setSessions((prev) =>
                      prev.map((s) =>
                        s.id === active.id ? { ...s, historyIdx: nextIdx } : s
                      )
                    );
                    setInput(active.history[nextIdx]);
                  } else if (e.key === "ArrowDown") {
                    e.preventDefault();
                    if (active.historyIdx === null) return;
                    if (active.historyIdx + 1 < active.history.length) {
                      const nextIdx = active.historyIdx + 1;
                      setSessions((prev) =>
                        prev.map((s) =>
                          s.id === active.id ? { ...s, historyIdx: nextIdx } : s
                        )
                      );
                      setInput(active.history[nextIdx]);
                    } else {
                      setSessions((prev) =>
                        prev.map((s) =>
                          s.id === active.id ? { ...s, historyIdx: null } : s
                        )
                      );
                      setInput("");
                    }
                  } else if (e.ctrlKey && e.key.toLowerCase() === "l") {
                    e.preventDefault();
                    setSessions((prev) =>
                      prev.map((s) => (s.id === active.id ? { ...s, lines: [] } : s))
                    );
                  }
                }}
                spellCheck={false}
                autoFocus
                className="flex-1 bg-transparent border-none outline-none text-[#F8FAFC] caret-[#38BDF8] font-mono text-[13px]"
              />
            </div>
          )}
        </div>

        {/* VS Code-style Multi-Session Right List */}
        {sessions.length > 1 && (
          <div className="w-36 bg-[#0C1018] border-l border-[#1E2636] p-1.5 space-y-1 select-none">
            {sessions.map((s) => (
              <div
                key={s.id}
                onClick={() => setActiveId(s.id)}
                className={`group flex items-center justify-between px-2 py-1.5 rounded text-xs cursor-pointer transition ${
                  s.id === active.id
                    ? "bg-[#38BDF8]/15 text-white border border-[#38BDF8]/40"
                    : "text-slate-400 hover:bg-white/5 hover:text-slate-200"
                }`}
              >
                <span className="flex items-center gap-1.5 font-mono truncate">
                  <TerminalIcon className="w-3.5 h-3.5 text-[#38BDF8]" />
                  {s.shell} {s.id > 1 ? s.id : ""}
                </span>
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    closeSession(s.id);
                  }}
                  className="opacity-0 group-hover:opacity-100 hover:text-rose-400"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
});
