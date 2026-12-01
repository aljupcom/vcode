# vcode — Native Rust AI Code Editor & IDE Suite

Two independent, high-performance native Windows IDE editions built with Rust:

## 1. `vcode-studio/` — Modern Desktop IDE (`v1.0.0`)
Built with **Rust (Tauri 2 + WebView2) + React 19 + TypeScript + Tailwind CSS v4 + Monaco Editor**:
- **Native Desktop Chrome**: Frameless VS Code-style titlebar, desktop menus (`File / View / Terminal / Help`), `Ctrl+P` Command Palette, native ClearType typography, and 4 live themes (**Quantum Obsidian**, **Neural Midnight**, **VS Code Dark+**, **Clean Light**).
- **Multi-Transport Real-Time AI Agent**: Token-by-token streaming over **SSE**, **Native WebSocket (`ws://`/`wss://`)**, and **Socket.IO v4 (`Engine.IO v4`)**, with live action pills, Markdown tables & code cards, `File:Line` context chips, Side-by-Side Diff Viewer, per-edit `Undo`, `Apply All`, and Conversation `Rollback`.
- **Safe Vault, Persistent Memory & Workspace Cache**: Automatic pre-edit/pre-delete snapshots, persistent strict AI rules, and symbol indexing.
- **Integrated Terminal (`Ctrl+` )**: Inline PowerShell & CMD console with ANSI colors, command history, 1-click `Run File`, and `Fix AI`.
- **Remote Auto-Updater**: Checks GitHub Releases & `latest.json` automatically with 1-click download, verify, and restart.

## 2. `vcode/` — Classic Ultra-Lightweight Native IDE (`v0.7.2`)
Pure Rust (`eframe`/`egui` + `syntect`) single-binary IDE with self-contained Windows GUI Installer/Uninstaller (`vcode-setup.exe`).

## Building
```powershell
# Modern Desktop Edition (vcode-studio)
cd vcode-studio
npm install
npm run build
cd src-tauri
cargo build --release

# Classic Native Edition (vcode)
cd vcode
cargo build --release --bin vcode
cargo build --release --bin vcode-setup --features bundle-installer
```
