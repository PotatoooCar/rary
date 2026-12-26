<div align="center">

<img src="docs/rary-icon.png" width="128" alt="Rary" />

<h1 align="center">Rary</h1>

<p align="center">
<a href="docs/README.zh.md">简体中文</a> · <strong>English</strong> · <a href="docs/README.pt.md">Português (Brasil)</a> · <a href="docs/README.es.md">Español</a> · <a href="docs/README.ru.md">Русский</a>
</p>

</div>

Rary is a Windows uninstaller written in Rust. It runs a program's own uninstaller, scans for what remains, and keeps removals in a local quarantine.

## Why

Windows' built-in "Apps & features" invokes each program's own uninstaller, which frequently leaves behind files, registry entries, services, and shortcuts. Cleaners that match by name can remove unrelated software or personal files.

Rary scans after the uninstaller finishes, attaches a source and evidence to each leftover it finds, and stores removals in a local quarantine so they can be undone.

## Features

- **Uninstall and leftover cleanup** — runs the built-in uninstaller, then scans for leftover files, registry entries, services, and shortcuts; removals go into quarantine first.
- **Force removal** — cleans up by recorded traces when an uninstaller is missing or broken.
- **Startup items** — view, toggle, add, and delete startup entries, with icons and source details.
- **Install tracing** — runs an installer through Rary and records the files and registry keys it creates using Windows Event Tracing (ETW), with no driver required.
- **AI assistant** — ask about a program, startup entry, or leftover; works with the built-in service or a custom OpenAI-compatible endpoint, with the API key stored in Windows Credential Manager.
- **Interface** — English, Simplified Chinese, Brazilian Portuguese, Spanish, and Russian; dark and light themes.

## Build

Requires the Rust toolchain (2024 edition).

```powershell
cd client
cargo build --release -p rid-app       # desktop application
cargo build --release -p rid-cli       # command-line tool
cargo test -p rid-core                 # unit tests
```

The executable is produced at `client/target/release/rid-app.exe`. It requests administrator elevation through its manifest so uninstallers inherit those privileges.

## Project layout

```
client/
  crates/rid-core/   scanning, leftover rules, quarantine, ETW tracing, uninstall execution
  crates/rid-app/    native egui/eframe interface and Windows resource manifest
  crates/rid-cli/    command-line entry point
server/              optional AI rules and model server (Node.js)
```

## Server

By default the app connects to the built-in public service. Set `RARY_SERVER` at build time to point at your own instance; the server source lives in `server/`.

## Privacy

No accounts, analytics, or telemetry. The AI key is stored in Windows Credential Manager, never in configuration files.
