# 🛡️ SaveVault

**Твой прогресс. Твой контроль.**

[![Release](https://img.shields.io/github/v/release/nukebattle/savevault?style=for-the-badge&color=blue)](https://github.com/nukebattle/savevault/releases)
[![Downloads](https://img.shields.io/github/downloads/nukebattle/savevault/total?style=for-the-badge&color=success)](https://github.com/nukebattle/savevault/releases)
[![Stars](https://img.shields.io/github/stars/nukebattle/savevault?style=for-the-badge&color=yellow)](https://github.com/nukebattle/savevault/stargazers)
[![License](https://img.shields.io/github/license/nukebattle/savevault?style=for-the-badge)](LICENSE)

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://www.microsoft.com/windows/)
[![Telegram](https://img.shields.io/badge/Telegram-Devlog-26A5E4?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/nukebattle)
[![DonationAlerts](https://img.shields.io/badge/DonationAlerts-Support-F57D07?style=for-the-badge)](https://www.donationalerts.com/r/nukebattle)

🌐 **Языки:** [English](README.md) | [Українська](README.uk.md) | [Русский](README.ru.md)

---

## 📖 О приложении

SaveVault — легковесное приложение с открытым
исходным кодом для резервного копирования файлов
в Windows, созданное с использованием Rust и egui.

Защищайте свой игровой прогресс, экспериментируйте
с модификациями и создавайте резервные копии
конфигураций, не боясь потерять важные файлы.

Создавайте снимки, восстанавливайте предыдущие
состояния и сохраняйте полный контроль над файлами.

Без установки. Без лишней сложности.

## ✨ Возможности

- 🎮 **Игровые профили** — организация резервного
  копирования отдельных игр и сборок модификаций.

- 📦 **ZIP-снимки** — создание сжатых резервных
  копий с датами, размерами и собственными описаниями.

- 🛡️ **Защита при восстановлении** — сохранение
  текущих файлов перед восстановлением предыдущей копии.

- ⚡ **Фоновая обработка** — возможность пользоваться
  интерфейсом во время создания архивов.

- 📏 **Ограничение размера папок** — защита от
  резервного копирования слишком больших каталогов.

- 🔄 **Автоматическая ротация снимков** — управление
  дисковым пространством через ограничение количества копий.

- 🌍 **Многоязычный интерфейс** — поддержка восьми языков.

- 🔔 **Уведомления об обновлениях** — проверка
  наличия новых версий непосредственно в приложении.

- 📋 **Список изменений** — просмотр нововведений
  после обновления.

- 💻 **Портативность** — отдельный исполняемый файл
  без дополнительных зависимостей.

## 📥 Скачать

Последняя версия доступна в GitHub Releases.

[![Download SaveVault](https://img.shields.io/badge/Download-SaveVault-238636?style=for-the-badge&logo=github&logoColor=white)](https://github.com/nukebattle/savevault/releases/latest)

1. Откройте страницу Releases.
2. Скачайте `savevault.exe`.
3. Запустите приложение.
4. Создайте свой первый профиль и резервную копию.

Установка не требуется.

## 🌍 Поддерживаемые языки

| Язык | Статус |
|------|--------|
| 🇬🇧 English | Поддерживается |
| 🇺🇦 Українська | Поддерживается |
| 🇷🇺 Русский | Поддерживается |
| 🇩🇪 Deutsch | Поддерживается |
| 🇪🇸 Español | Поддерживается |
| 🇫🇷 Français | Поддерживается |
| 🇵🇹 Português | Поддерживается |
| 🇹🇷 Türkçe | Поддерживается |

Язык интерфейса можно изменить в настройках.

## 🛠️ Сборка из исходного кода

### Требования

- Windows
- Rust
- Cargo

Установить Rust: https://www.rust-lang.org/

### Сборка

```bash
git clone https://github.com/nukebattle/savevault.git
cd savevault
cargo build --release
```

Скомпилированный исполняемый файл будет доступен по пути:

```text
target/release/savevault.exe
```

## 📁 Хранение данных

SaveVault хранит профили, настройки и резервные
копии локально на вашем компьютере.

Стандартный каталог данных:

```text
%USERPROFILE%\.savevault_rs
```

## 🔧 Используемые технологии

| Технология | Назначение |
|------------|------------|
| Rust | Логика приложения |
| egui | Графический интерфейс |
| eframe | Фреймворк нативного приложения |
| ZIP | Формат резервных копий |
| GitHub Releases | Распространение приложения |

## 🚧 Статус разработки

SaveVault находится в активной разработке.

Новые возможности, улучшения интерфейса и стабильности
постепенно внедряются на пути к первому
полноценному релизу.

Следите за разработкой, чтобы не пропустить
будущие обновления.

## 💬 Сообщество и дневник разработки

Подписывайтесь на официальный Telegram-канал,
чтобы получать:

- Новости разработки
- Анонсы новых версий
- Информацию о будущих возможностях
- Спойлеры обновлений
- Новости проекта

[![Join Telegram](https://img.shields.io/badge/Join-Telegram-26A5E4?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/nukebattle)

## ❤️ Поддержка проекта

SaveVault — бесплатное приложение с открытым
исходным кодом.

Вы можете поддержать его развитие разными способами:

- ⭐ Поставить звезду репозиторию.
- 🐛 Сообщить об ошибках.
- 💡 Предложить новые возможности.
- 📢 Поделиться SaveVault с друзьями.
- 💬 Подписаться на Telegram-канал.

Также вы можете добровольно поддержать
разработку финансово.

[![Support Development](https://img.shields.io/badge/DonationAlerts-Support_Development-F57D07?style=for-the-badge)](https://www.donationalerts.com/r/nukebattle)

Финансовая поддержка полностью добровольная.

## 🤝 Участие в разработке

Отзывы, предложения, сообщения об ошибках
и вклад в развитие проекта приветствуются.

Если вы обнаружили ошибку или у вас есть идея
для новой функции, создайте Issue на GitHub.

[Сообщить об ошибке или предложить идею](https://github.com/nukebattle/savevault/issues)

## 👤 Разработчик

Разработано **Nukebattle**.

- GitHub: [@nukebattle](https://github.com/nukebattle)
- Telegram: [@nukebattle](https://t.me/nukebattle)

## 📄 Лицензия

SaveVault распространяется под лицензией [MIT](LICENSE).

---

<div align="center">

### SaveVault

**Твой прогресс. Твой контроль.**

Создано на Rust. Разработано для простоты.

Сделано с ❤️ от Nukebattle.

</div>
