import React, { useEffect, useMemo, useRef, useState } from "react";
import { Command, FileCode2, Search } from "lucide-react";
import { WorkspaceFileDto } from "../types";

export interface PaletteCommand {
  id: string;
  label: string;
  shortcut?: string;
  run: () => void;
}

interface Props {
  files: WorkspaceFileDto[];
  commands: PaletteCommand[];
  initialQuery?: string;
  onOpenFile: (fullPath: string) => void;
  onClose: () => void;
}

export const CommandPalette: React.FC<Props> = ({
  files,
  commands,
  initialQuery = "",
  onOpenFile,
  onClose,
}) => {
  const [query, setQuery] = useState(initialQuery);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const isCommandMode = query.startsWith(">");
  const clean = (isCommandMode ? query.slice(1) : query).trim().toLowerCase();

  const items = useMemo(() => {
    if (isCommandMode) {
      return commands
        .filter((c) => !clean || c.label.toLowerCase().includes(clean))
        .map((c) => ({ kind: "cmd" as const, id: c.id, title: c.label, sub: c.shortcut || "", run: c.run }));
    }
    const matchedFiles = files
      .filter(
        (f) =>
          !clean ||
          f.name.toLowerCase().includes(clean) ||
          f.rel_path.toLowerCase().includes(clean)
      )
      .slice(0, 30)
      .map((f) => ({
        kind: "file" as const,
        id: f.full_path,
        title: f.name,
        sub: f.rel_path,
        run: () => onOpenFile(f.full_path),
      }));

    if (matchedFiles.length > 0 || !clean) {
      return matchedFiles;
    }
    return commands
      .filter((c) => c.label.toLowerCase().includes(clean))
      .map((c) => ({ kind: "cmd" as const, id: c.id, title: c.label, sub: c.shortcut || "", run: c.run }));
  }, [isCommandMode, clean, commands, files, onOpenFile]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query]);

  const execute = (idx: number) => {
    const item = items[idx];
    if (!item) return;
    onClose();
    item.run();
  };

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 bg-black/55 backdrop-blur-[2px] flex items-start justify-center pt-[10vh] z-50"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-[600px] max-w-[92vw] rounded-2xl bg-[#0E121B] border border-[#24324B] shadow-2xl overflow-hidden"
      >
        <div className="px-4 py-3 bg-[#0B0F17] border-b border-[#1E2636] flex items-center gap-2.5">
          {isCommandMode ? (
            <Command className="w-4 h-4 text-[#38BDF8]" />
          ) : (
            <Search className="w-4 h-4 text-[#38BDF8]" />
          )}
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              else if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIdx((i) => Math.min(items.length - 1, i + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIdx((i) => Math.max(0, i - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                execute(selectedIdx);
              }
            }}
            placeholder="Search files by name, or type '>' for commands..."
            className="flex-1 bg-transparent text-sm text-white placeholder-slate-500 outline-none"
          />
          <kbd className="px-1.5 py-0.5 text-[10px] font-mono text-slate-400 bg-[#141A27] border border-[#243047] rounded">
            ESC
          </kbd>
        </div>

        <div className="max-h-[360px] overflow-y-auto p-1.5">
          {items.length === 0 ? (
            <div className="py-8 text-center text-xs text-slate-500">
              No matching files or commands. Type <span className="text-[#38BDF8] font-mono">&gt;</span> for all commands.
            </div>
          ) : (
            items.map((item, idx) => (
              <button
                key={item.id}
                onMouseEnter={() => setSelectedIdx(idx)}
                onClick={() => execute(idx)}
                className={`w-full px-3 py-2 rounded-lg flex items-center justify-between text-left transition ${
                  idx === selectedIdx
                    ? "bg-[#38BDF8]/18 text-white"
                    : "text-slate-300 hover:bg-white/5"
                }`}
              >
                <div className="flex items-center gap-2.5 min-w-0">
                  {item.kind === "file" ? (
                    <FileCode2 className="w-4 h-4 text-[#38BDF8] shrink-0" />
                  ) : (
                    <Command className="w-4 h-4 text-indigo-300 shrink-0" />
                  )}
                  <span className="text-[13px] font-medium truncate">{item.title}</span>
                </div>
                {item.sub && (
                  <span className="text-[11px] font-mono text-slate-400 truncate max-w-[240px] ml-3">
                    {item.sub}
                  </span>
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
