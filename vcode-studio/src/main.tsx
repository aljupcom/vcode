import React from "react";
import ReactDOM from "react-dom/client";
import { loader } from "@monaco-editor/react";
import * as monaco from "monaco-editor";
import App from "./App";
import { applyThemeToDocument, registerMonacoThemes } from "./themes";
import "./index.css";

// Bundle Monaco locally so vcode Studio works 100% offline with zero CDN lag
loader.config({ monaco });

// Register all 10 IDE & Diff themes globally BEFORE any Editor or DiffEditor mounts
registerMonacoThemes(monaco);
applyThemeToDocument("quantum-obsidian");

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
