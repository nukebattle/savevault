# 🛡 SaveVault

🌐 **Languages:** [English](README.md) | [Українська](README.uk.md) | [Русский](README.ru.md)

A lightweight native Windows utility written in **Rust** with **egui** for creating fast `.zip` snapshots of game saves, mod packs, and configuration files.

## ✨ Features

- **Profile Management:** Quickly switch between different games, mod setups, or config directories with automatic folder size calculation when adding a profile.
- **Annotated Snapshots:** Create compressed `.zip` archives with timestamps, archive sizes, and custom notes (e.g., *"Before installing mods"*).
- **Safe Rollback Protection:** Automatically creates a safety backup of the current folder state before restoring an older snapshot (toggleable in Settings).
- **Background Archiving & Large Folder Guard:** Compression runs in a background thread so the UI stays responsive, while a configurable folder size limit prevents accidentally archiving huge game directories.
- **Snapshot Auto-Rotation:** Automatically removes the oldest backups when a profile exceeds the configured snapshot limit.
- **Multi-Language UI:** Switch seamlessly between English, Українська, Русский, Deutsch, Español, Français, Português, and Türkçe in Settings.
- **Update Check & What's New:** Automatic background release check via GitHub with a "What's New" modal after updates.
- **Single Portable Executable:** Compiles into a standalone `savevault.exe` with no runtime dependencies required.

## 📥 Download & Run

1. Go to the **[Releases](https://github.com/nukebattle/savevault/releases)** page.
2. Download the latest `savevault.exe`.
3. Run it directly — no installation or external runtimes needed.

## 🛠 Build from Source

Make sure [Rust](https://www.rust-lang.org/) (`rustc` and `cargo`) is installed.

```bash
git clone https://github.com/nukebattle/savevault.git
cd savevault
cargo build --release
```

The compiled executable will be located at `target/release/savevault.exe`.

## 📁 Data Storage

Profiles, settings, and backup archives are stored locally in your user directory:
`%USERPROFILE%\.savevault_rs`

## Demo

Click the preview below to watch the full demo on YouTube:

[![SaveVault Demo](https://github.com/user-attachments/assets/75155678-8cac-44fd-ae18-6a79e9790b36)](https://youtu.be/IEXdVdfGO9c)




## 👤 Author

Created by **Nukebattle** — Devlog & updates on Telegram: [@nukebattle](https://t.me/nukebattle).

## 📄 License

This project is licensed under the **MIT License**.
