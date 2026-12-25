# 🛡️ SaveVault

**Your progress. Your control.**

[![Release](https://img.shields.io/github/v/release/nukebattle/savevault?style=for-the-badge&color=blue)](https://github.com/nukebattle/savevault/releases)
[![Downloads](https://img.shields.io/github/downloads/nukebattle/savevault/total?style=for-the-badge&color=success)](https://github.com/nukebattle/savevault/releases)
[![Stars](https://img.shields.io/github/stars/nukebattle/savevault?style=for-the-badge&color=yellow)](https://github.com/nukebattle/savevault/stargazers)
[![License](https://img.shields.io/github/license/nukebattle/savevault?style=for-the-badge)](LICENSE)

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://www.microsoft.com/windows/)
[![Telegram](https://img.shields.io/badge/Telegram-Devlog-26A5E4?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/nukebattle)
[![DonationAlerts](https://img.shields.io/badge/DonationAlerts-Support-F57D07?style=for-the-badge)](https://www.donationalerts.com/r/nukebattle)

🌐 **Languages:** [English](README.md) | [Українська](README.uk.md) | [Русский](README.ru.md)

---

## 📖 About

SaveVault is a lightweight, open-source backup utility
for Windows, built with Rust and egui.

Protect your game progress, experiment with mods,
and manage configuration backups without worrying
about losing important files.

Create snapshots, restore previous states, and keep
your files under your control.

No installation. No unnecessary complexity.

## ✨ Features

- 🎮 **Game Profiles** — organize game saves, mods, and configurations into separate profiles.
- 🧠 **Smart Backup** — detect changed, added, and deleted files through byte-by-byte comparison, automatically skipping identical backups.
- 📦 **ZIP Snapshots** — create compressed backups with timestamps, file sizes, and personal notes.
- 🛡️ **Safe Restoration** — optionally create a safety backup before restoring previous files.
- ✅ **Verify All** — check backup integrity using CRC32 and file-size validation, with background progress and detailed results.
- 🔒 **Atomic Backups** — validate ZIP archives before finalizing them and protect existing backups against accidental overwrites.
- 💾 **Reliable Data Storage** — use atomic JSON writes for application settings, profiles, and backup metadata.
- ⚡ **Background Operations** — perform backup and verification tasks without freezing the interface.
- 🔄 **Automatic Rotation** — limit the number of retained snapshots per profile.
- 📏 **Folder Size Limits** — avoid accidentally archiving oversized directories.
- 🌍 **8 Languages** — English, Ukrainian, Russian, German, Spanish, French, Portuguese, and Turkish.
- 🔔 **Update Notifications** — check for new releases and review changes in the What's New dialog.
- 💻 **Portable Windows App** — run SaveVault directly without an installer.

## 📥 Download

Get the latest version from GitHub Releases.

[![Download SaveVault](https://img.shields.io/badge/Download-SaveVault-238636?style=for-the-badge&logo=github&logoColor=white)](https://github.com/nukebattle/savevault/releases/latest)

1. Open the Releases page.
2. Download `savevault.exe`.
3. Launch the application.
4. Create your first profile and snapshot.

No installation required.

## 🌍 Supported Languages

| Language | Status |
|----------|--------|
| 🇬🇧 English | Supported |
| 🇺🇦 Українська | Supported |
| 🇷🇺 Русский | Supported |
| 🇩🇪 Deutsch | Supported |
| 🇪🇸 Español | Supported |
| 🇫🇷 Français | Supported |
| 🇵🇹 Português | Supported |
| 🇹🇷 Türkçe | Supported |

You can change the interface language in Settings.

## 🛠️ Build from Source

### Requirements

- Windows
- Rust
- Cargo

Install Rust from https://www.rust-lang.org/

### Build

```bash
git clone https://github.com/nukebattle/savevault.git
cd savevault
cargo build --release
```

The compiled executable will be available at:

```text
target/release/savevault.exe
```

## 📁 Data Storage

SaveVault stores its profiles, preferences, and
backup archives locally.

Default data directory:

```text
%USERPROFILE%\.savevault_rs
```

## 🔧 Technology Stack

| Technology | Purpose |
|------------|---------|
| Rust | Application logic |
| egui | Graphical user interface |
| eframe | Native application framework |
| ZIP | Snapshot archive format |
| GitHub Releases | Application distribution |

## 🚧 Development Status

SaveVault is currently under active development.

New features, interface improvements, and stability
updates are being introduced as the project evolves
toward its first major release.

Follow the development to stay informed about
upcoming versions.

## 💬 Community & Devlog

Follow the official Telegram channel for:

- Development updates
- Release announcements
- Upcoming features
- Sneak peeks
- Project news

[![Join Telegram](https://img.shields.io/badge/Join-Telegram-26A5E4?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/nukebattle)

## ❤️ Support the Project

SaveVault is free and open-source software.

There are several ways to support its development:

- ⭐ Star this repository.
- 🐛 Report bugs.
- 💡 Suggest new features.
- 📢 Share SaveVault with your friends.
- 💬 Follow the development on Telegram.

If you would like to support the project financially,
you can also make a voluntary donation.

[![Support Development](https://img.shields.io/badge/DonationAlerts-Support_Development-F57D07?style=for-the-badge)](https://www.donationalerts.com/r/nukebattle)

Donations are entirely optional.

## 🤝 Contributing

Feedback, suggestions, bug reports, and contributions
are welcome.

If you encounter an issue or have an idea for a new
feature, feel free to open an issue on GitHub.

[Report a Bug or Suggest a Feature](https://github.com/nukebattle/savevault/issues)

## 👤 Developer

Developed by **Nukebattle**.

- GitHub: [@nukebattle](https://github.com/nukebattle)
- Telegram: [@nukebattle](https://t.me/nukebattle)

## 📄 License

SaveVault is released under the [MIT License](LICENSE).

---

<div align="center">

### SaveVault

**Your progress. Your control.**

Built with Rust. Designed for simplicity.

Made with ❤️ by Nukebattle.

</div>
