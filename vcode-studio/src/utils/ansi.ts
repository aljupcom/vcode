export interface AnsiSpan {
  text: string;
  color?: string;
  bold?: boolean;
}

const ANSI_COLORS: Record<number, string> = {
  30: "#64748B",
  31: "#F87171",
  32: "#34D399",
  33: "#FBBF24",
  34: "#60A5FA",
  35: "#C084FC",
  36: "#38BDF8",
  37: "#E2E8F0",
  90: "#64748B",
  91: "#FCA5A5",
  92: "#6EE7B7",
  93: "#FDE68A",
  94: "#93C5FD",
  95: "#D8B4FE",
  96: "#7DD3FC",
  97: "#F8FAFC",
};

export function stripAnsi(input: string): string {
  return input
    .replace(/\x1b\][^\x07]*(?:\x07|\x1b\\)/g, "")
    .replace(/\x1b\[[0-9;?]*[A-Za-z]/g, "")
    .replace(/\r/g, "");
}

export function parseAnsi(input: string): AnsiSpan[] {
  const cleaned = input.replace(/\x1b\][^\x07]*(?:\x07|\x1b\\)/g, "").replace(/\r/g, "");
  const spans: AnsiSpan[] = [];
  const regex = /\x1b\[([0-9;?]*)([A-Za-z])/g;
  let lastIndex = 0;
  let color: string | undefined;
  let bold = false;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(cleaned)) !== null) {
    if (match.index > lastIndex) {
      spans.push({ text: cleaned.slice(lastIndex, match.index), color, bold });
    }
    if (match[2] === "m") {
      const codes = match[1] ? match[1].split(";").map((n) => parseInt(n, 10) || 0) : [0];
      for (const c of codes) {
        if (c === 0) {
          color = undefined;
          bold = false;
        } else if (c === 1) {
          bold = true;
        } else if (c === 22) {
          bold = false;
        } else if (c === 39) {
          color = undefined;
        } else if (ANSI_COLORS[c]) {
          color = ANSI_COLORS[c];
        }
      }
    }
    lastIndex = regex.lastIndex;
  }

  if (lastIndex < cleaned.length) {
    spans.push({ text: cleaned.slice(lastIndex), color, bold });
  }
  return spans.length > 0 ? spans : [{ text: "" }];
}

export function detectLanguage(filename: string): string {
  const lower = filename.toLowerCase();
  if (lower === "dockerfile") return "dockerfile";
  const ext = lower.split(".").pop() || "";
  const map: Record<string, string> = {
    ts: "typescript",
    tsx: "typescript",
    js: "javascript",
    jsx: "javascript",
    mjs: "javascript",
    cjs: "javascript",
    rs: "rust",
    py: "python",
    php: "php",
    html: "html",
    htm: "html",
    css: "css",
    scss: "scss",
    json: "json",
    md: "markdown",
    sql: "sql",
    yml: "yaml",
    yaml: "yaml",
    toml: "ini",
    xml: "xml",
    sh: "shell",
    ps1: "powershell",
    bat: "bat",
    go: "go",
    java: "java",
    c: "c",
    cpp: "cpp",
    h: "cpp",
    cs: "csharp",
  };
  return map[ext] || "plaintext";
}

export function isArabicText(text: string): boolean {
  return /[\u0600-\u06FF]/.test(text);
}
