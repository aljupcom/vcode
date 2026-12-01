<div align="center">

# ⚡ vcode — Native Rust AI Code Editor & Desktop IDE Suite

**Two purpose-built, ultra-fast native Windows IDEs powered by Rust, real-time multi-transport AI streaming, and zero-bloat architecture.**

<p>
  <a href="https://github.com/aljupcom/vcode/releases/tag/v1.0.3">
    <img src="https://img.shields.io/badge/vcode_Studio-v1.0.3_(99a024c)-6366f1?style=for-the-badge&logo=rust&logoColor=white" alt="vcode Studio v1.0.3" />
  </a>
  <a href="https://github.com/aljupcom/vcode/releases/tag/v1.0.0">
    <img src="https://img.shields.io/badge/vcode_Classic-v0.7.2-0ea5e9?style=for-the-badge&logo=rust&logoColor=white" alt="vcode Classic v0.7.2" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows_10_%2F_11_(x64)-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Engine-Tauri_2_+_React_19_+_Monaco-10b981?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri 2 + React 19 + Monaco" />
</p>

<p>
  <a href="https://github.com/aljupcom/vcode/releases/latest/download/vcode-studio-setup.exe">
    <img src="https://img.shields.io/badge/%E2%AC%87%EF%B8%8F_Download_vcode_Studio_Setup-v1.0.3_(30.3_MB)-2563eb?style=for-the-badge" alt="Download vcode Studio Setup" />
  </a>
  <a href="https://github.com/aljupcom/vcode/releases/latest">
    <img src="https://img.shields.io/badge/%F0%9F%9A%80_GitHub_Releases-Latest-1f2937?style=for-the-badge&logo=github&logoColor=white" alt="GitHub Releases" />
  </a>
  <a href="#-changelog">
    <img src="https://img.shields.io/badge/%F0%9F%93%9C_Changelog-View_History-7c3aed?style=for-the-badge" alt="Changelog" />
  </a>
  <a href="https://github.com/aljupcom/vcode/issues">
    <img src="https://img.shields.io/badge/%F0%9F%90%9B_Issues-Report_Bug-dc2626?style=for-the-badge&logo=github&logoColor=white" alt="Report Bug" />
  </a>
</p>

</div>

---

## 🚀 Latest Update — `v1.0.3` · Commit `99a024c` (2026-12-01)

> [!IMPORTANT]
> **vcode Studio v1.0.3 (`99a024c`) is now live!** Fixes full-IDE live theme switching across Chrome, Explorer, AI Chat, Terminal, Monaco Editor, and DiffEditor, and introduces **6 new hand-crafted themes** (**Emerald Matrix**, **Cyberpunk Rose**, **Amber Forge**, **Nordic Frost**, **Dracula Pro**, and **Solarized Paper**) — 10 total built-in themes!

| Release Asset | Edition | Included Payload | Recommended For | Download |
| :--- | :--- | :--- | :--- | :---: |
| **`vcode-studio-setup.exe`** | Modern IDE (`v1.0.3`) | Self-contained GUI Installer + `vcode-studio.exe` + `WebView2Loader.dll` + Uninstaller | **Most Users (Recommended)** | [![Download](https://img.shields.io/badge/Download-Setup-2563eb?style=flat-square)](https://github.com/aljupcom/vcode/releases/latest/download/vcode-studio-setup.exe) |
| **`vcode-studio.exe`** | Modern IDE (`v1.0.3`) | Standalone binary (used by in-app Auto-Updater; requires `WebView2Loader.dll`) | Portable / Auto-Updates | [![Download](https://img.shields.io/badge/Download-EXE-0ea5e9?style=flat-square)](https://github.com/aljupcom/vcode/releases/latest/download/vcode-studio.exe) |
| **`WebView2Loader.dll`** | Runtime DLL (`v1.0.3`) | Microsoft WebView2 native loader (place next to portable `vcode-studio.exe`) | Portable setups | [![Download](https://img.shields.io/badge/Download-DLL-64748b?style=flat-square)](https://github.com/aljupcom/vcode/releases/latest/download/WebView2Loader.dll) |
| **`vcode-setup.exe`** | Classic IDE (`v0.7.2`) | Pure Rust `eframe`/`egui` single-binary IDE + GUI Installer/Uninstaller | Ultra-low RAM / Minimalist | [![Download](https://img.shields.io/badge/Download-Classic-10b981?style=flat-square)](https://github.com/aljupcom/vcode/releases/download/v1.0.0/vcode-setup.exe) |

---

## 🏗️ Architecture Overview

```mermaid
flowchart LR
    subgraph UI["vcode Studio Desktop UI (React 19 + Tailwind CSS v4 + Monaco)"]
        Chrome["Frameless Native Titlebar & Menus"]
        Editor["Monaco Editor + Dark DiffViewer + Outline"]
        AgentUI["AI Agent Panel (Markdown Tables, Pills, Chips)"]
        TermUI["Integrated PowerShell / CMD Terminal"]
    end

    subgraph Core["Rust Native Backend (Tauri 2 Async Commands)"]
        FS["Workspace FS & Safe Vault Snapshots"]
        Mem["Project Memory & Symbol Cache"]
        Trans["Multi-Transport Engine (SSE / WebSocket / Socket.IO v4)"]
        Upd["Remote Auto-Updater (GitHub Releases + latest.json)"]
    end

    subgraph Providers["AI & Cloud Endpoints"]
        LLM["OpenRouter / OpenAI / Anthropic / Gemini / Ollama"]
        GH["GitHub Releases (aljupcom/vcode)"]
    end

    UI <-->|Tauri IPC + Live Events| Core
    Trans <-->|Real-Time Token Stream| LLM
    Upd <-->|Instant Launch Check & 1-Click Update| GH
```

---

## ✨ Editions Comparison

| Capability | ⚡ `vcode Studio` (`vcode-studio/`) | 🪶 `vcode Classic` (`vcode/`) |
| :--- | :---: | :---: |
| **Current Version** | `v1.0.3` (`99a024c`) | `v0.7.2` |
| **Core Stack** | Rust + Tauri 2 + React 19 + TypeScript + Monaco | Pure Rust (`eframe`/`egui` + `syntect`) |
| **Window Chrome** | Frameless Native Desktop Titlebar + Menus + `Ctrl+P` | Pure Native Immediate-Mode Window |
| **Code Editor** | Full Monaco Editor (IntelliSense, Minimap, Folding, DiffEditor) | Custom Fast Rust Editor with 1:1 Arabic RTL Shaping |
| **AI Agent Streaming** | **SSE**, **Native WebSocket**, **Socket.IO v4** + Telemetry (`c/s`, `ms`) | HTTP Streaming + Context Chips |
| **Rich AI Rendering** | Formatted Markdown Tables, Code Cards, Live Action Pills | Clean Text & Code Blocks |
| **Safe Vault & Memory** | Auto Pre-Edit Snapshots + Persistent Project Rules + Symbol Cache | Local Snapshots & Rollback |
| **Integrated Terminal** | PowerShell & CMD, ANSI Stripping for AI Fix, 1-Click `Run File` | Inline ANSI Integrated Terminal |
| **Remote Auto-Updater** | Instant Launch Check + 1-Click Download, Swap & Restart | Manual Setup Upgrade |
| **Self-Contained Installer** | `vcode-studio-setup.exe` (`Programs\vcode-studio\`) | `vcode-setup.exe` (`Programs\vcode\`) |

---

## 🤖 Multi-Transport AI Agent & Developer Features

| Feature | Description |
| :--- | :--- |
| **Multi-Transport Engine** | Supports **SSE**, **Native WebSocket (`ws://`/`wss://`)**, and **Socket.IO v4 (`Engine.IO v4`)** with live token-by-token streaming, `Stop` button, and real-time `c/s` + latency telemetry. |
| **Live Action Pills** | Displays clean status indicators (*Creating file…*, *Reading…*, *Editing…*, *Analyzing…*) while hiding raw `<tool_call>` payloads. |
| **Safe Vault & Rollback** | Automatically snapshots existing files before AI edits or deletions; supports per-file `Diff`, `Apply`, `Apply All`, `Undo`, and full conversation `Rollback`. |
| **Smart Project Defaults** | Automatically creates new AI-generated projects inside your Windows `Documents` folder when no workspace is open. |
| **File:Line Context Chips** | Attach exact file snippets and line ranges (`file.ts:10-45`) directly into your AI prompt. |
| **Themes & Laptop Ergonomics** | Includes **Quantum Obsidian**, **Neural Midnight**, **VS Code Dark+**, and **Clean Light**, tuned for 13"/14"/15" laptop screens (`1160×720` default). |
| **Instant Auto-Updater** | Checks GitHub Releases (`latest.json` + API) immediately upon startup and provides 1-click download, verification, and restart. |

---

## ⌨️ Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + P` | Open Quick File Switcher / Command Palette |
| `Ctrl + Shift + P` | Open Full Command Palette |
| `Ctrl + S` | Save Active File |
| `Ctrl + `` ` | Toggle Integrated Terminal |
| `Ctrl + B` | Toggle Left Sidebar (Explorer / Search / Outline / Vault) |
| `Enter` | Send Message in AI Agent Chat |
| `Shift + Enter` | Insert New Line in AI Agent Chat |

---

## 🛠️ Build from Source

<details>
<summary><b>Click to expand Windows build instructions (Rust + Node.js)</b></summary>

### Prerequisites
- **Rust** (stable toolchain, `cargo`)
- **Node.js** 20+ & `npm`
- **Windows 10 / 11** with WebView2 Runtime

### 1. Build `vcode Studio` + Self-Contained Installer
```powershell
# Build Frontend (React 19 + Tailwind CSS v4 + Monaco)
cd vcode-studio
npm install
npm run build

# Build Native Tauri 2 Binary
cd src-tauri
cargo build --release

# Copy release payload
Copy-Item target\release\vcode-studio.exe ..\release\vcode-studio.exe -Force
Copy-Item target\release\WebView2Loader.dll ..\release\WebView2Loader.dll -Force

# Build Self-Contained GUI Installer (embeds both exe + WebView2Loader.dll)
cd ..\installer
cargo build --release
Copy-Item target\release\vcode-studio-setup.exe ..\release\vcode-studio-setup.exe -Force
```

### 2. Build `vcode Classic` + Installer
```powershell
cd vcode
cargo build --release --bin vcode
cargo build --release --bin vcode-setup --features bundle-installer
```

</details>

---

## 📜 Changelog

### `v1.0.3` (`99a024c`) — 2026-12-01 (Latest)
> [!TIP]
> **Full-IDE Live Theme Engine & 10 Built-In Themes**
- **Fixed Theme Application Bug**: Removed hardcoded `theme="quantum-obsidian"` on `<Editor>` and added CSS variable surface mapping (`html[data-theme]`) so switching themes updates the entire IDE Chrome, Titlebar, Explorer, AI Chat, Terminal, Settings Modal, Monaco Editor, and DiffEditor instantaneously.
- **6 New Distinctive Themes**: Added **Emerald Matrix**, **Cyberpunk Rose**, **Amber Forge**, **Nordic Frost**, **Dracula Pro**, and **Solarized Paper** (alongside **Quantum Obsidian**, **Neural Midnight**, **VS Code Dark+**, and **Clean Light**).

### `v1.0.2` (`b635803`) — 2026-12-01
> [!TIP]
> **Unified Dynamic Versioning & Compact Header Update Pill**
- **Single Source of Truth for App Version**: Added `src/version.ts` pulling `APP_VERSION` directly from `package.json`, eliminating all stale hardcoded `v1.0.0` strings across menus, settings, and dialogs.
- **Compact Header Update Button**: Refined the short-height (`h-5`) emerald Update pill in the titlebar, displayed exclusively when an update is available.
- **Concise Update Labels**: Shortened update-check buttons and status text (`Check`, `Up to date`, `Install v...`).

### `v1.0.1` (`a6e5afa`) — 2026-12-01
> [!TIP]
> **Installer Freeze Fix & Commit-Linked Auto-Updater**
- **Fixed Installer 94% Freeze**: Replaced PowerShell wildcard `-Path` on `HKCU\Software\Classes\*\shell\vcodeStudio` with instant native `reg.exe` calls so context-menu and Installed Apps registration completes in milliseconds without hanging.
- **Commit-Linked Auto-Updater**: Embedded the exact Git short commit SHA at compile time (`VCODE_BUILD_COMMIT`) and linked `check_for_updates` to cache-busted `latest.json` (`version` + `commit`) + GitHub Releases, displaying both version and commit hash in Settings.
- **Zero-Delay Startup Check**: Removed the 4-second delay so `vcode Studio` checks for updates immediately on launch.

### `v1.0.0` — 2026-12-01
> [!TIP]
> **Major Release — `vcode Studio` Desktop IDE & Unified Installer**
- **Self-Contained Installer (`vcode-studio-setup.exe`)**: Bundles both `vcode-studio.exe` and `WebView2Loader.dll` into one standalone Windows GUI installer/uninstaller with Start Menu, Desktop shortcut, User `PATH`, Explorer `"Open with vcode Studio"`, and Windows Installed Apps registration.
- **Native Desktop Chrome**: Frameless VS Code-style titlebar, desktop menus (`File / View / Terminal / Help`), `Ctrl+P` Command Palette, and laptop-optimized `1160×720` geometry.
- **Multi-Transport Real-Time AI**: Added **SSE**, **Native WebSocket**, and **Socket.IO v4** streaming with live telemetry (`c/s`, `ms`), Markdown tables, formatted code cards, live action pills, and `Enter`-to-send.
- **Diff & Workspace Polish**: Dark global Monaco `DiffEditor` themes, normalized relative file paths, default new projects in Windows `Documents`, and rich status bar metadata (language, line/column, encoding, EOL).
- **Terminal & AI Diagnostics**: Added ANSI escape stripping (`stripAnsi`) before sending terminal output to `Fix AI`.
- **Remote Auto-Updater**: Added instant startup update check against GitHub Releases & `latest.json` with 1-click download and restart.

### `v0.7.2` — Classic Native Edition
- Pure Rust (`eframe`/`egui` + `syntect`) IDE with **Quantum Obsidian** & **Neural Midnight** themes, vector `Quantum V` logo, 1-to-1 Arabic shaping/RTL inside the editor, inline ANSI terminal, `File:Line` AI chips, and unified `vcode-setup.exe` (`35/35` unit tests passing).

---

<div align="center">
  <sub>Built with 🦀 Rust & ⚡ TypeScript — Maintained at <a href="https://github.com/aljupcom/vcode">github.com/aljupcom/vcode</a></sub>
</div>
