import React, { useState } from "react";
import { Check, Copy } from "lucide-react";
import { isArabicText } from "../utils/ansi";

type Block =
  | { type: "code"; lang: string; code: string }
  | { type: "heading"; level: number; text: string }
  | { type: "list"; ordered: boolean; items: string[] }
  | { type: "table"; headers: string[]; rows: string[][] }
  | { type: "hr" }
  | { type: "quote"; text: string }
  | { type: "paragraph"; text: string };

function isTableSeparator(line: string): boolean {
  const t = line.trim();
  if (!t.includes("|") || !t.includes("-")) return false;
  return /^\|?(\s*:?-+:?\s*\|)+\s*:?-+:?\s*\|?$/.test(t);
}

function splitTableRow(line: string): string[] {
  let t = line.trim();
  if (t.startsWith("|")) t = t.slice(1);
  if (t.endsWith("|")) t = t.slice(0, -1);
  return t.split("|").map((cell) => cell.trim());
}

function parseMarkdown(md: string): Block[] {
  const blocks: Block[] = [];
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    if (!trimmed) {
      i++;
      continue;
    }

    // Fenced code block
    if (trimmed.startsWith("```")) {
      const lang = trimmed.slice(3).trim() || "code";
      i++;
      const codeLines: string[] = [];
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        codeLines.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++;
      blocks.push({ type: "code", lang, code: codeLines.join("\n") });
      continue;
    }

    // Horizontal rule (`---`, `***`, `___`)
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push({ type: "hr" });
      i++;
      continue;
    }

    // GitHub-Flavored Markdown Table
    if (
      trimmed.includes("|") &&
      i + 1 < lines.length &&
      isTableSeparator(lines[i + 1])
    ) {
      const headers = splitTableRow(trimmed);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().includes("|") && !lines[i].trim().startsWith("```")) {
        rows.push(splitTableRow(lines[i]));
        i++;
      }
      blocks.push({ type: "table", headers, rows });
      continue;
    }

    // Heading
    const hMatch = trimmed.match(/^(#{1,4})\s+(.*)$/);
    if (hMatch) {
      blocks.push({ type: "heading", level: hMatch[1].length, text: hMatch[2] });
      i++;
      continue;
    }

    // Blockquote
    if (trimmed.startsWith(">")) {
      const qLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith(">")) {
        qLines.push(lines[i].trim().replace(/^>\s?/, ""));
        i++;
      }
      blocks.push({ type: "quote", text: qLines.join("\n") });
      continue;
    }

    // Bullet / numbered list
    if (/^([-*•]|\d+[.)])\s+/.test(trimmed)) {
      const ordered = /^\d+[.)]\s+/.test(trimmed);
      const items: string[] = [];
      while (i < lines.length) {
        const lt = lines[i].trim();
        const m = lt.match(/^(?:[-*•]|\d+[.)])\s+(.*)$/);
        if (!m) break;
        items.push(m[1]);
        i++;
      }
      blocks.push({ type: "list", ordered, items });
      continue;
    }

    // Paragraph
    const para: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !lines[i].trim().startsWith("```") &&
      !/^(-{3,}|\*{3,}|_{3,})$/.test(lines[i].trim()) &&
      !/^#{1,4}\s+/.test(lines[i].trim()) &&
      !lines[i].trim().startsWith(">") &&
      !/^([-*•]|\d+[.)])\s+/.test(lines[i].trim()) &&
      !(lines[i].trim().includes("|") && i + 1 < lines.length && isTableSeparator(lines[i + 1]))
    ) {
      para.push(lines[i].trim());
      i++;
    }
    if (para.length > 0) {
      blocks.push({ type: "paragraph", text: para.join("\n") });
    }
  }

  return blocks;
}

function renderInline(text: string): React.ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return parts.map((part, idx) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
      return (
        <code
          key={idx}
          dir="ltr"
          className="px-1.5 py-0.5 mx-0.5 rounded bg-[#161E31] border border-[#24324B] text-[#7DD3FC] font-mono text-[12px]"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length >= 4) {
      return (
        <strong key={idx} className="font-semibold text-white">
          {part.slice(2, -2)}
        </strong>
      );
    }
    return <React.Fragment key={idx}>{part}</React.Fragment>;
  });
}

const CodeCard: React.FC<{ lang: string; code: string }> = ({ lang, code }) => {
  const [copied, setCopied] = useState(false);
  return (
    <div
      dir="ltr"
      className="my-2 rounded-lg bg-[#07090F] border border-[#1E2636] overflow-hidden text-left shadow-sm"
    >
      <div className="px-3 py-1.5 bg-[#0C1018] border-b border-[#1E2636] flex items-center justify-between text-[11px]">
        <span className="font-mono uppercase tracking-wider text-[#38BDF8] font-semibold">
          {lang}
        </span>
        <button
          onClick={() => {
            void navigator.clipboard.writeText(code);
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          }}
          className="flex items-center gap-1 px-1.5 py-0.5 rounded hover:bg-white/10 text-slate-300 hover:text-white transition"
        >
          {copied ? (
            <>
              <Check className="w-3 h-3 text-emerald-400" /> Copied
            </>
          ) : (
            <>
              <Copy className="w-3 h-3" /> Copy
            </>
          )}
        </button>
      </div>
      <pre className="p-3 overflow-x-auto font-mono text-[12.5px] leading-[1.6] text-[#E2E8F0]">
        <code>{code}</code>
      </pre>
    </div>
  );
};

export const MarkdownView: React.FC<{ content: string }> = React.memo(({ content }) => {
  const blocks = parseMarkdown(content);
  return (
    <div className="space-y-2.5 text-[13.5px] leading-relaxed text-slate-200">
      {blocks.map((b, idx) => {
        if (b.type === "code") {
          return <CodeCard key={idx} lang={b.lang} code={b.code} />;
        }
        if (b.type === "hr") {
          return <hr key={idx} className="my-2 border-t border-[#1E2636]" />;
        }
        if (b.type === "table") {
          const rtl =
            b.headers.some(isArabicText) ||
            b.rows.some((r) => r.some(isArabicText));
          return (
            <div
              key={idx}
              dir={rtl ? "rtl" : "ltr"}
              className="my-2 overflow-x-auto rounded-lg border border-[#24324B] bg-[#0B0F17]"
            >
              <table className="w-full border-collapse text-xs">
                <thead>
                  <tr className="bg-[#12192B] border-b border-[#24324B]">
                    {b.headers.map((h, hi) => (
                      <th
                        key={hi}
                        className={`px-3 py-2 font-semibold text-[#38BDF8] whitespace-nowrap ${
                          rtl ? "text-right" : "text-left"
                        }`}
                      >
                        {renderInline(h)}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#1E2636]">
                  {b.rows.map((row, ri) => (
                    <tr
                      key={ri}
                      className="hover:bg-white/[0.03] transition-colors"
                    >
                      {b.headers.map((_, ci) => (
                        <td
                          key={ci}
                          className={`px-3 py-2 text-slate-200 align-top ${
                            rtl ? "text-right" : "text-left"
                          }`}
                        >
                          {renderInline(row[ci] ?? "")}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          );
        }
        if (b.type === "quote") {
          const rtl = isArabicText(b.text);
          return (
            <blockquote
              key={idx}
              dir={rtl ? "rtl" : "ltr"}
              className={`px-3 py-1.5 rounded bg-[#111725] text-slate-300 text-[13px] ${
                rtl
                  ? "border-r-2 border-[#38BDF8] text-right"
                  : "border-l-2 border-[#38BDF8] text-left"
              }`}
            >
              {renderInline(b.text)}
            </blockquote>
          );
        }
        if (b.type === "heading") {
          const rtl = isArabicText(b.text);
          const cls =
            b.level <= 2
              ? "text-[15px] font-bold text-white pt-1"
              : "text-[14px] font-semibold text-[#38BDF8] pt-0.5";
          return (
            <div
              key={idx}
              dir={rtl ? "rtl" : "ltr"}
              className={`${cls} ${rtl ? "text-right" : "text-left"}`}
            >
              {renderInline(b.text)}
            </div>
          );
        }
        if (b.type === "list") {
          const rtl = b.items.some(isArabicText);
          const Tag = b.ordered ? "ol" : "ul";
          return (
            <Tag
              key={idx}
              dir={rtl ? "rtl" : "ltr"}
              className={`space-y-1 ${rtl ? "pr-5 text-right" : "pl-5 text-left"} ${
                b.ordered ? "list-decimal" : "list-disc"
              } marker:text-[#38BDF8]`}
            >
              {b.items.map((item, j) => (
                <li key={j}>{renderInline(item)}</li>
              ))}
            </Tag>
          );
        }
        const rtl = isArabicText(b.text);
        return (
          <p
            key={idx}
            dir={rtl ? "rtl" : "ltr"}
            className={`whitespace-pre-wrap break-words ${rtl ? "text-right" : "text-left"}`}
          >
            {renderInline(b.text)}
          </p>
        );
      })}
    </div>
  );
});
