import type * as monacoType from "monaco-editor";

export interface StudioThemeDef {
  id: string;
  name: string;
  desc: string;
  mode: "dark" | "light";
  bg: string;
  panel: string;
  elevated: string;
  card: string;
  border: string;
  borderStrong: string;
  accent: string;
  accentSoft: string;
  text: string;
  textMuted: string;
  lineHighlight: string;
  selection: string;
  lineNumber: string;
  syntax: {
    comment: string;
    keyword: string;
    string: string;
    number: string;
    type: string;
  };
}

export const STUDIO_THEMES: StudioThemeDef[] = [
  {
    id: "quantum-obsidian",
    name: "Quantum Obsidian",
    desc: "Deep obsidian slate with electric cyan",
    mode: "dark",
    bg: "#090C12",
    panel: "#0B0F17",
    elevated: "#0E131D",
    card: "#121725",
    border: "#1E2636",
    borderStrong: "#28354B",
    accent: "#38BDF8",
    accentSoft: "rgba(56, 189, 248, 0.18)",
    text: "#E2E8F0",
    textMuted: "#94A3B8",
    lineHighlight: "#111725",
    selection: "#1D4ED844",
    lineNumber: "#475569",
    syntax: {
      comment: "64748B",
      keyword: "C084FC",
      string: "34D399",
      number: "FBBF24",
      type: "38BDF8",
    },
  },
  {
    id: "neural-midnight",
    name: "Neural Midnight",
    desc: "Indigo night with violet neural glow",
    mode: "dark",
    bg: "#0D0B16",
    panel: "#110E1D",
    elevated: "#161226",
    card: "#1B1630",
    border: "#292244",
    borderStrong: "#3A3060",
    accent: "#A78BFA",
    accentSoft: "rgba(167, 139, 250, 0.18)",
    text: "#EDE9FE",
    textMuted: "#A59CC4",
    lineHighlight: "#161226",
    selection: "#6D28D944",
    lineNumber: "#5B5478",
    syntax: {
      comment: "7C729C",
      keyword: "A78BFA",
      string: "34D399",
      number: "FBBF24",
      type: "60A5FA",
    },
  },
  {
    id: "emerald-matrix",
    name: "Emerald Matrix",
    desc: "Carbon jade black with neon emerald",
    mode: "dark",
    bg: "#07100E",
    panel: "#0A1513",
    elevated: "#0E1D1A",
    card: "#122420",
    border: "#1C3630",
    borderStrong: "#284E45",
    accent: "#10B981",
    accentSoft: "rgba(16, 185, 129, 0.18)",
    text: "#E2F5EE",
    textMuted: "#86AFA1",
    lineHighlight: "#0E1D1A",
    selection: "#05966944",
    lineNumber: "#436B5E",
    syntax: {
      comment: "5B8073",
      keyword: "34D399",
      string: "A7F3D0",
      number: "FCD34D",
      type: "2DD4BF",
    },
  },
  {
    id: "cyberpunk-rose",
    name: "Cyberpunk Rose",
    desc: "Plum noir with vibrant rose magenta",
    mode: "dark",
    bg: "#120911",
    panel: "#170C16",
    elevated: "#1E101D",
    card: "#261425",
    border: "#3B1E38",
    borderStrong: "#522A4E",
    accent: "#F43F5E",
    accentSoft: "rgba(244, 63, 94, 0.20)",
    text: "#FCE7F3",
    textMuted: "#C295B0",
    lineHighlight: "#1E101D",
    selection: "#E11D4844",
    lineNumber: "#784C68",
    syntax: {
      comment: "8F647E",
      keyword: "FB7185",
      string: "FDE047",
      number: "38BDF8",
      type: "E879F9",
    },
  },
  {
    id: "amber-forge",
    name: "Amber Forge",
    desc: "Warm charcoal espresso with molten gold",
    mode: "dark",
    bg: "#110E0B",
    panel: "#17130F",
    elevated: "#1F1913",
    card: "#272018",
    border: "#3B3024",
    borderStrong: "#524332",
    accent: "#F59E0B",
    accentSoft: "rgba(245, 158, 11, 0.18)",
    text: "#FEF3C7",
    textMuted: "#BFA98B",
    lineHighlight: "#1F1913",
    selection: "#D9770644",
    lineNumber: "#786550",
    syntax: {
      comment: "8A7661",
      keyword: "F59E0B",
      string: "86EFAC",
      number: "FB923C",
      type: "FDE047",
    },
  },
  {
    id: "nordic-frost",
    name: "Nordic Frost",
    desc: "Polar slate blue with arctic frost",
    mode: "dark",
    bg: "#242933",
    panel: "#292F3B",
    elevated: "#2E3440",
    card: "#343B49",
    border: "#434C5E",
    borderStrong: "#525D73",
    accent: "#88C0D0",
    accentSoft: "rgba(136, 192, 208, 0.20)",
    text: "#ECEFF4",
    textMuted: "#AEB7C7",
    lineHighlight: "#2E3440",
    selection: "#5E81AC55",
    lineNumber: "#6C788E",
    syntax: {
      comment: "7B88A1",
      keyword: "81A1C1",
      string: "A3BE8C",
      number: "B48EAD",
      type: "88C0D0",
    },
  },
  {
    id: "dracula-pro",
    name: "Dracula Pro",
    desc: "Iconic dark violet with orchid highlights",
    mode: "dark",
    bg: "#1E1F29",
    panel: "#232531",
    elevated: "#282A36",
    card: "#303341",
    border: "#44475A",
    borderStrong: "#565A72",
    accent: "#BD93F9",
    accentSoft: "rgba(189, 147, 249, 0.20)",
    text: "#F8F8F2",
    textMuted: "#A5ADC6",
    lineHighlight: "#282A36",
    selection: "#44475A99",
    lineNumber: "#6272A4",
    syntax: {
      comment: "6272A4",
      keyword: "FF79C6",
      string: "F1FA8C",
      number: "BD93F9",
      type: "8BE9FD",
    },
  },
  {
    id: "vscode-dark",
    name: "VS Code Dark+",
    desc: "Classic Microsoft dark studio palette",
    mode: "dark",
    bg: "#1E1E1E",
    panel: "#181818",
    elevated: "#252526",
    card: "#2B2B2C",
    border: "#333333",
    borderStrong: "#454545",
    accent: "#3794FF",
    accentSoft: "rgba(55, 148, 255, 0.20)",
    text: "#D4D4D4",
    textMuted: "#9D9D9D",
    lineHighlight: "#2A2D2E",
    selection: "#264F7888",
    lineNumber: "#858585",
    syntax: {
      comment: "6A9955",
      keyword: "569CD6",
      string: "CE9178",
      number: "B5CEA8",
      type: "4EC9B0",
    },
  },
  {
    id: "solarized-paper",
    name: "Solarized Paper",
    desc: "Warm eye-friendly cream daylight theme",
    mode: "light",
    bg: "#FDF6E3",
    panel: "#F5ECD7",
    elevated: "#EFE5CC",
    card: "#F8F1DF",
    border: "#DDD3BA",
    borderStrong: "#C8BCA0",
    accent: "#268BD2",
    accentSoft: "rgba(38, 139, 210, 0.16)",
    text: "#35444A",
    textMuted: "#657B83",
    lineHighlight: "#EEE8D5",
    selection: "#268BD233",
    lineNumber: "#93A1A1",
    syntax: {
      comment: "93A1A1",
      keyword: "859900",
      string: "2AA198",
      number: "D33682",
      type: "268BD2",
    },
  },
  {
    id: "clean-light",
    name: "Clean Light",
    desc: "Crisp modern daylight studio theme",
    mode: "light",
    bg: "#FFFFFF",
    panel: "#F4F6FA",
    elevated: "#EBEEF5",
    card: "#F8FAFC",
    border: "#DCE2EC",
    borderStrong: "#C5D0E0",
    accent: "#2563EB",
    accentSoft: "rgba(37, 99, 235, 0.14)",
    text: "#0F172A",
    textMuted: "#475569",
    lineHighlight: "#F1F5F9",
    selection: "#2563EB28",
    lineNumber: "#94A3B8",
    syntax: {
      comment: "64748B",
      keyword: "7C3AED",
      string: "059669",
      number: "D97706",
      type: "0284C7",
    },
  },
];

export function getThemeDef(themeId: string): StudioThemeDef {
  return STUDIO_THEMES.find((t) => t.id === themeId) || STUDIO_THEMES[0];
}

export function getMonacoThemeId(themeId: string): string {
  return getThemeDef(themeId).id;
}

export function registerMonacoThemes(monaco: typeof monacoType) {
  for (const t of STUDIO_THEMES) {
    const isLight = t.mode === "light";
    monaco.editor.defineTheme(t.id, {
      base: isLight ? "vs" : "vs-dark",
      inherit: true,
      rules: [
        { token: "comment", foreground: t.syntax.comment, fontStyle: "italic" },
        { token: "keyword", foreground: t.syntax.keyword },
        { token: "string", foreground: t.syntax.string },
        { token: "number", foreground: t.syntax.number },
        { token: "type", foreground: t.syntax.type },
      ],
      colors: {
        "editor.background": t.bg,
        "editor.foreground": t.text,
        "editor.lineHighlightBackground": t.lineHighlight,
        "editor.selectionBackground": t.selection,
        "editorLineNumber.foreground": t.lineNumber,
        "editorLineNumber.activeForeground": t.accent,
        "editorCursor.foreground": t.accent,
        "diffEditor.insertedTextBackground": isLight ? "#10B98133" : "#10B98126",
        "diffEditor.insertedLineBackground": isLight ? "#10B9811A" : "#10B98118",
        "diffEditor.removedTextBackground": isLight ? "#F43F5E33" : "#F43F5E2B",
        "diffEditor.removedLineBackground": isLight ? "#F43F5E1A" : "#F43F5E18",
        "diffEditor.border": t.border,
        "diffEditorGutter.insertedLineBackground": "#10B98133",
        "diffEditorGutter.removedLineBackground": "#F43F5E33",
      },
    });
  }
}

export function applyThemeToDocument(themeId: string) {
  const t = getThemeDef(themeId);
  const root = document.documentElement;
  root.dataset.theme = t.id;
  root.dataset.mode = t.mode;
  root.classList.toggle("dark", t.mode === "dark");
  root.style.setProperty("--v-bg", t.bg);
  root.style.setProperty("--v-panel", t.panel);
  root.style.setProperty("--v-elevated", t.elevated);
  root.style.setProperty("--v-card", t.card);
  root.style.setProperty("--v-border", t.border);
  root.style.setProperty("--v-border-strong", t.borderStrong);
  root.style.setProperty("--v-accent", t.accent);
  root.style.setProperty("--v-accent-soft", t.accentSoft);
  root.style.setProperty("--v-text", t.text);
  root.style.setProperty("--v-text-muted", t.textMuted);
}
