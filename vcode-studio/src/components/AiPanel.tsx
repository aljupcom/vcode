import React, { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  Check,
  FileCode2,
  GitCompare,
  Lock,
  Plus,
  RotateCcw,
  Sparkles,
  Square,
  Trash2,
  Unlock,
  X,
} from "lucide-react";
import { AiProposal, ChatAttachment, ChatMessage, StreamMetrics, StudioSettings } from "../types";
import { isArabicText } from "../utils/ansi";
import { MarkdownView } from "./MarkdownView";

interface LiveActionPill {
  kind: "create" | "patch" | "think";
  label: string;
  done: boolean;
}

function parseStreamingOutput(raw: string): { cleanProse: string; pills: LiveActionPill[] } {
  const pills: LiveActionPill[] = [];
  let s = raw;

  // 1. Completed <think>...</think>
  s = s.replace(/<think>[\s\S]*?<\/think>/gi, () => {
    pills.push({ kind: "think", label: "تم التحليل والتفكير", done: true });
    return "";
  });
  // In-progress <think>...
  if (/<think>/i.test(s)) {
    pills.push({ kind: "think", label: "جاري التحليل والتفكير...", done: false });
    s = s.replace(/<think>[\s\S]*$/i, "");
  }

  // 2. Completed <file_edit path="...">...</file_edit>
  s = s.replace(/<file_edit\s+path="([^"]+)">[\s\S]*?<\/file_edit>/gi, (_m, path: string) => {
    pills.push({ kind: "create", label: `تم تجهيز الملف: ${path}`, done: true });
    return "";
  });
  // In-progress <file_edit path="...">...
  const openEdit = s.match(/<file_edit\s+path="([^"]+)"[^>]*>[\s\S]*$/i);
  if (openEdit) {
    pills.push({ kind: "create", label: `جاري إنشاء الملف: ${openEdit[1]}...`, done: false });
    s = s.slice(0, openEdit.index);
  }

  // 3. Completed <patch_file path="...">...</patch_file>
  s = s.replace(/<patch_file\s+path="([^"]+)">[\s\S]*?<\/patch_file>/gi, (_m, path: string) => {
    pills.push({ kind: "patch", label: `تم تجهيز التعديل: ${path}`, done: true });
    return "";
  });
  // In-progress <patch_file path="...">...
  const openPatch = s.match(/<patch_file\s+path="([^"]+)"[^>]*>[\s\S]*$/i);
  if (openPatch) {
    pills.push({ kind: "patch", label: `جاري تعديل الملف: ${openPatch[1]}...`, done: false });
    s = s.slice(0, openPatch.index);
  }

  // 4. Strip any partial/unclosed opening tag at the very tail (`<file_ed...`, `<patch_...`, `<tool_call...`)
  s = s.replace(/<(?:file_edit|patch_file|think|tool_call|arg_key|arg_value)[^>]*$/i, "");
  s = s.replace(/<tool_call>[\s\S]*?(?:<\/tool_call>|$)/gi, "");

  return { cleanProse: s.trim(), pills };
}

interface Props {
  width: number;
  locked: boolean;
  onWidthChange: (w: number) => void;
  onToggleLock: () => void;
  onClose: () => void;
  messages: ChatMessage[];
  attachments: ChatAttachment[];
  onRemoveAttachment: (id: string) => void;
  onAttachActiveFile: () => void;
  onJumpToAttachment: (att: ChatAttachment) => void;
  busy: boolean;
  streamingText: string;
  streamStatus: string;
  streamMetrics: StreamMetrics | null;
  settings: StudioSettings;
  onSend: (prompt: string) => void;
  onStop: () => void;
  onClearChat: () => void;
  onApproveProposal: (msgId: string, propIdx: number) => void;
  onRejectProposal: (msgId: string, propIdx: number) => void;
  onUndoProposal: (msgId: string, propIdx: number) => void;
  onApproveAllProposals: (msgId: string) => void;
  onRollbackToMessage: (msgId: string) => void;
  onInspectDiff: (proposal: AiProposal) => void;
  onOpenSettings: () => void;
}

export const AiPanel: React.FC<Props> = React.memo(({
  width,
  locked,
  onWidthChange,
  onToggleLock,
  onClose,
  messages,
  attachments,
  onRemoveAttachment,
  onAttachActiveFile,
  onJumpToAttachment,
  busy,
  streamingText,
  streamStatus,
  streamMetrics,
  settings,
  onSend,
  onStop,
  onClearChat,
  onApproveProposal,
  onRejectProposal,
  onUndoProposal,
  onApproveAllProposals,
  onRollbackToMessage,
  onInspectDiff,
  onOpenSettings,
}) => {
  const [input, setInput] = useState("");
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [messages, busy, streamingText]);

  const handleSend = () => {
    if (busy) return;
    if (!input.trim() && attachments.length === 0) return;
    const text = input.trim();
    setInput("");
    onSend(text);
  };

  const onResizeStart = (e: React.MouseEvent) => {
    if (locked) return;
    e.preventDefault();
    const startX = e.clientX;
    const startW = width;
    const onMove = (ev: MouseEvent) => {
      const next = Math.max(300, Math.min(560, startW + (startX - ev.clientX)));
      onWidthChange(next);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  return (
    <div
      style={{ width }}
      className="relative flex flex-col bg-[#0E121B] border-l border-[#1E2636] shrink-0 overflow-hidden"
    >
      {/* Explicit Left Resize Splitter (never auto-expands!) */}
      {!locked && (
        <div
          onMouseDown={onResizeStart}
          title="Drag to resize Chat width"
          className="absolute left-0 top-0 bottom-0 w-1 cursor-col-resize hover:bg-[#38BDF8]/70 z-20 transition-colors"
        />
      )}

      {/* Header */}
      <div className="h-11 px-3.5 bg-[#0B0F17] border-b border-[#1E2636] flex items-center justify-between shrink-0">
        <div className="flex items-center gap-2">
          <Sparkles className="w-4 h-4 text-[#38BDF8]" />
          <span className="text-[13px] font-semibold text-white">AI Agent</span>
          <button
            onClick={onToggleLock}
            title={locked ? "Unlock width" : "Lock/Pin chat panel width"}
            className={`px-2 py-0.5 text-[11px] font-medium rounded-md flex items-center gap-1 transition ${
              locked
                ? "bg-[#38BDF8]/20 text-[#38BDF8] border border-[#38BDF8]/40"
                : "bg-white/5 text-slate-400 hover:text-white border border-transparent"
            }`}
          >
            {locked ? <Lock className="w-3 h-3" /> : <Unlock className="w-3 h-3" />}
            {locked ? "Pinned" : "Pin"}
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          {streamMetrics && (
            <span className="px-2 py-0.5 rounded-md bg-emerald-500/12 border border-emerald-500/30 text-[10.5px] font-mono text-emerald-300">
              {streamMetrics.transport} • {streamMetrics.tok_per_sec} c/s • {streamMetrics.ttft_ms}ms
            </span>
          )}
          <button
            onClick={onClearChat}
            title="New Chat"
            className="p-1.5 text-slate-400 hover:text-white hover:bg-white/10 rounded-md transition"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={onClose}
            title="Close AI Panel"
            className="p-1.5 text-slate-400 hover:text-white hover:bg-white/10 rounded-md transition"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Messages Stream */}
      <div ref={scrollRef} className="flex-1 overflow-y-auto p-3.5 space-y-3 select-text">
        {messages.length === 0 ? (
          <div className="mt-8 text-center px-3 space-y-3">
            <div className="w-11 h-11 mx-auto rounded-2xl bg-gradient-to-br from-[#38BDF8]/20 to-[#818CF8]/20 border border-[#38BDF8]/30 flex items-center justify-center">
              <Sparkles className="w-5 h-5 text-[#38BDF8]" />
            </div>
            <h3 className="text-sm font-semibold text-white">vcode Studio AI</h3>
            <p className="text-xs text-slate-400 leading-relaxed">
              Select code in Monaco Editor and right-click{" "}
              <span className="text-[#38BDF8] font-medium">Add Selection to AI Chat</span> to attach
              interactive file & line tags.
            </p>
            <div className="flex flex-wrap justify-center gap-2 pt-2">
              {["Explain active file", "Find bugs & fix", "Refactor cleanly"].map((q) => (
                <button
                  key={q}
                  onClick={() => onSend(q)}
                  className="px-3 py-1.5 text-xs font-medium bg-[#141A27] hover:bg-[#1C2538] text-slate-200 border border-[#243047] rounded-lg transition"
                >
                  {q}
                </button>
              ))}
            </div>
          </div>
        ) : (
          messages.map((msg) => {
            const rtl = isArabicText(msg.content);
            return (
              <div
                key={msg.id}
                className={`rounded-xl p-3 border text-[13.5px] leading-relaxed ${
                  msg.role === "user"
                    ? "bg-[#141B2B] border-[#24324B] text-slate-100"
                    : "bg-[#0B0F17] border-[#1E2636] text-slate-200"
                }`}
              >
                <div className="flex items-center justify-between mb-1.5">
                  <span
                    className={`text-[11px] font-semibold uppercase tracking-wider ${
                      msg.role === "user" ? "text-[#38BDF8]" : "text-emerald-400"
                    }`}
                  >
                    {msg.role === "user" ? "You" : "Agent"}
                  </span>
                  {msg.role === "user" && !busy && (
                    <button
                      onClick={() => onRollbackToMessage(msg.id)}
                      title="Rollback conversation & revert applied edits after this message"
                      className="text-[11px] text-slate-400 hover:text-[#38BDF8] flex items-center gap-1 transition"
                    >
                      <RotateCcw className="w-3 h-3" /> Rollback
                    </button>
                  )}
                </div>

                {/* Attached File:Line Chips on User Message */}
                {msg.attachments && msg.attachments.length > 0 && (
                  <div className="flex flex-wrap gap-1.5 mb-2">
                    {msg.attachments.map((att) => (
                      <button
                        key={att.id}
                        onClick={() => onJumpToAttachment(att)}
                        className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md bg-[#0D1322] border border-[#38BDF8]/35 text-xs hover:border-[#38BDF8] transition"
                      >
                        <FileCode2 className="w-3.5 h-3.5 text-[#38BDF8]" />
                        <span className="text-slate-100 font-medium">{att.file_name}</span>
                        <span className="font-mono text-[11px] text-[#38BDF8]">
                          {att.start_line === att.end_line
                            ? `L${att.start_line}`
                            : `L${att.start_line}-L${att.end_line}`}
                        </span>
                      </button>
                    ))}
                  </div>
                )}

                {msg.role === "assistant" ? (
                  <MarkdownView content={msg.content} />
                ) : (
                  <div
                    dir={rtl ? "rtl" : "ltr"}
                    className={`whitespace-pre-wrap break-words ${rtl ? "text-right" : "text-left"}`}
                  >
                    {msg.content}
                  </div>
                )}

                {/* Live Diff Proposal Cards */}
                {msg.proposals && msg.proposals.length > 0 && (
                  <div className="mt-3 space-y-2">
                    {msg.proposals.length > 1 &&
                      msg.proposals.some((p) => p.status === "pending") && (
                        <div className="flex items-center justify-between px-2.5 py-1.5 rounded-lg bg-[#141D30] border border-[#38BDF8]/30">
                          <span className="text-[11px] text-slate-300 font-medium">
                            {msg.proposals.length} file changes proposed
                          </span>
                          <button
                            onClick={() => onApproveAllProposals(msg.id)}
                            className="px-2.5 py-1 text-[11px] font-semibold bg-emerald-500 hover:bg-emerald-400 text-[#07110D] rounded-md transition"
                          >
                            Apply All
                          </button>
                        </div>
                      )}
                    {msg.proposals.map((prop, idx) => {
                      const cleanPath = prop.path.replace(/\\/g, "/");
                      const parts = cleanPath.split("/");
                      const fileName = parts.pop() || cleanPath;
                      const dirPrefix = parts.join("/");
                      return (
                      <div
                        key={idx}
                        className="rounded-lg bg-[#111725] border border-[#24324B] p-2.5 space-y-2"
                      >
                        <div className="flex items-center justify-between gap-2" title={prop.full_path}>
                          <div className="flex items-center gap-1.5 min-w-0">
                            <FileCode2 className="w-3.5 h-3.5 text-[#38BDF8] shrink-0" />
                            <span className="text-xs font-semibold text-white truncate">
                              {fileName}
                            </span>
                            {dirPrefix && (
                              <span className="text-[11px] font-mono text-slate-500 truncate">
                                {dirPrefix}
                              </span>
                            )}
                          </div>
                          <span className="flex items-center gap-1.5 text-xs font-mono shrink-0">
                            <span className="text-emerald-400">+{prop.added}</span>
                            <span className="text-rose-400">-{prop.removed}</span>
                          </span>
                        </div>
                        {prop.warning && (
                          <div className="text-[11px] text-amber-400 bg-amber-500/10 border border-amber-500/30 rounded px-2 py-1">
                            {prop.warning}
                          </div>
                        )}
                        <div className="flex items-center gap-1.5 flex-wrap">
                          <button
                            onClick={() => onInspectDiff(prop)}
                            className="px-2.5 py-1 text-xs font-medium bg-[#1B2438] hover:bg-[#25314B] text-slate-200 rounded-md flex items-center gap-1 transition"
                          >
                            <GitCompare className="w-3.5 h-3.5 text-[#38BDF8]" /> Diff
                          </button>
                          {prop.status === "applied" ? (
                            <>
                              <span className="px-2.5 py-1 text-xs font-medium text-emerald-400 bg-emerald-500/15 rounded-md">
                                Applied ✓
                              </span>
                              <button
                                onClick={() => onUndoProposal(msg.id, idx)}
                                className="px-2.5 py-1 text-xs font-medium bg-amber-500/15 hover:bg-amber-500/25 text-amber-300 rounded-md flex items-center gap-1 transition"
                              >
                                <RotateCcw className="w-3 h-3" /> Undo
                              </button>
                            </>
                          ) : prop.status === "rejected" ? (
                            <span className="px-2.5 py-1 text-xs font-medium text-slate-400 bg-white/5 rounded-md">
                              Rejected
                            </span>
                          ) : (
                            <>
                              <button
                                onClick={() => onApproveProposal(msg.id, idx)}
                                className="px-2.5 py-1 text-xs font-semibold bg-emerald-500 hover:bg-emerald-400 text-[#07110D] rounded-md flex items-center gap-1 transition"
                              >
                                <Check className="w-3.5 h-3.5" /> Apply
                              </button>
                              <button
                                onClick={() => onRejectProposal(msg.id, idx)}
                                className="px-2.5 py-1 text-xs font-medium bg-rose-500/15 hover:bg-rose-500/25 text-rose-300 rounded-md transition"
                              >
                                Reject
                              </button>
                            </>
                          )}
                        </div>
                      </div>
                      );
                    })}
                  </div>
                )}
              </div>
            );
          })
        )}

        {/* Live Real-Time Token Streaming Bubble with Clean Action Step Pills */}
        {busy && (() => {
          const { cleanProse, pills } = parseStreamingOutput(streamingText);
          return (
            <div className="rounded-xl p-3 border bg-[#0B0F17] border-[#38BDF8]/40 text-slate-200 space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider text-[#38BDF8]">
                  <span className="w-2 h-2 rounded-full bg-[#38BDF8] animate-ping" />
                  {streamStatus || "جاري المعالجة..."}
                </span>
              </div>

              {cleanProse ? (
                <div>
                  <MarkdownView content={cleanProse} />
                  {pills.length === 0 && (
                    <span className="inline-block w-2 h-4 bg-[#38BDF8] animate-pulse align-middle ml-0.5 rounded-[1px]" />
                  )}
                </div>
              ) : pills.length === 0 ? (
                <div className="text-xs text-slate-400">جاري التحليل وقراءة السياق...</div>
              ) : null}

              {pills.length > 0 && (
                <div className="space-y-1.5 pt-1">
                  {pills.map((pill, i) => (
                    <div
                      key={i}
                      dir="rtl"
                      className={`px-2.5 py-1.5 rounded-lg border text-xs flex items-center gap-2 ${
                        pill.done
                          ? "bg-emerald-500/10 border-emerald-500/30 text-emerald-300"
                          : "bg-[#11192B] border-[#38BDF8]/45 text-[#7DD3FC]"
                      }`}
                    >
                      <span
                        className={`w-2 h-2 rounded-full shrink-0 ${
                          pill.done ? "bg-emerald-400" : "bg-[#38BDF8] animate-ping"
                        }`}
                      />
                      <span className="font-medium truncate">{pill.label}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })()}
      </div>

      {/* Composer Box with Interactive File:Line Tag Chips */}
      <div className="p-3 bg-[#0B0F17] border-t border-[#1E2636] shrink-0">
        <div className="rounded-xl bg-[#111725] border border-[#24324B] focus-within:border-[#38BDF8] transition-colors p-2.5">
          {/* Attached File:Line Tag Chips */}
          {attachments.length > 0 && (
            <div className="flex flex-wrap gap-1.5 mb-2">
              {attachments.map((att) => (
                <div
                  key={att.id}
                  title={`${att.rel_path} (L${att.start_line}-L${att.end_line})\n\n${att.code.slice(0, 260)}`}
                  className="inline-flex items-center gap-1.5 px-2 py-1 rounded-md bg-[#0B101D] border border-[#38BDF8]/45 text-xs"
                >
                  <button
                    onClick={() => onJumpToAttachment(att)}
                    className="inline-flex items-center gap-1.5 hover:text-[#38BDF8] transition"
                  >
                    <FileCode2 className="w-3.5 h-3.5 text-[#38BDF8]" />
                    <span className="font-medium text-slate-100">{att.file_name}</span>
                    <span className="font-mono text-[11px] font-semibold text-[#38BDF8]">
                      {att.start_line === att.end_line
                        ? `L${att.start_line}`
                        : `L${att.start_line}-L${att.end_line}`}
                    </span>
                  </button>
                  <button
                    onClick={() => onRemoveAttachment(att.id)}
                    className="text-slate-400 hover:text-rose-400 ml-0.5"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              ))}
            </div>
          )}

          <textarea
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                handleSend();
              }
            }}
            rows={2}
            dir={isArabicText(input) ? "rtl" : "ltr"}
            placeholder="Ask vcode Studio AI... (Enter to send, Shift+Enter for new line)"
            className="w-full bg-transparent text-[13.5px] text-slate-100 placeholder-slate-500 resize-none outline-none leading-relaxed"
          />

          <div className="flex items-center justify-between pt-2 mt-1 border-t border-[#1E2636]">
            <div className="flex items-center gap-1.5 min-w-0">
              <button
                onClick={onAttachActiveFile}
                title="Attach Active File as Tag"
                className="p-1.5 rounded-lg bg-[#182135] hover:bg-[#22304C] text-slate-300 hover:text-white transition"
              >
                <Plus className="w-3.5 h-3.5" />
              </button>
              <button
                onClick={onOpenSettings}
                title="Configure AI Provider & Model"
                className="px-2.5 py-1 text-xs font-medium text-slate-300 hover:text-white bg-[#182135] hover:bg-[#22304C] rounded-lg truncate max-w-[180px] transition"
              >
                {settings.provider} • {settings.model.split("/").pop()}
              </button>
            </div>

            {busy ? (
              <button
                onClick={onStop}
                title="Stop streaming"
                className="p-2 rounded-lg bg-rose-500 hover:bg-rose-400 text-white font-semibold transition"
              >
                <Square className="w-4 h-4 fill-current" />
              </button>
            ) : (
              <button
                onClick={handleSend}
                disabled={!input.trim() && attachments.length === 0}
                className="p-2 rounded-lg bg-[#38BDF8] hover:bg-[#7DD3FC] disabled:opacity-35 text-[#071019] font-semibold transition"
              >
                <ArrowUp className="w-4 h-4" />
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
});
