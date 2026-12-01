import React from "react";
import ReactDOM from "react-dom/client";
import { loader } from "@monaco-editor/react";
import * as monaco from "monaco-editor";
import App from "./App";
import "./index.css";

// Bundle Monaco locally so vcode Studio works 100% offline with zero CDN lag
loader.config({ monaco });

// Register custom dark IDE & Diff themes globally BEFORE any Editor or DiffEditor mounts!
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
    "diffEditor.insertedTextBackground": "#10B98126",
    "diffEditor.insertedLineBackground": "#10B98118",
    "diffEditor.removedTextBackground": "#F43F5E2B",
    "diffEditor.removedLineBackground": "#F43F5E18",
    "diffEditor.border": "#1E2636",
    "diffEditorGutter.insertedLineBackground": "#10B98133",
    "diffEditorGutter.removedLineBackground": "#F43F5E33",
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
    "diffEditor.insertedTextBackground": "#10B98126",
    "diffEditor.insertedLineBackground": "#10B98118",
    "diffEditor.removedTextBackground": "#F43F5E2B",
    "diffEditor.removedLineBackground": "#F43F5E18",
    "diffEditor.border": "#251F3D",
  },
});

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
