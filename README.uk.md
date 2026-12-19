# 🛡️ SaveVault

**Твій прогрес. Твій контроль.**

[![Release](https://img.shields.io/github/v/release/nukebattle/savevault?style=for-the-badge&color=blue)](https://github.com/nukebattle/savevault/releases)
[![Downloads](https://img.shields.io/github/downloads/nukebattle/savevault/total?style=for-the-badge&color=success)](https://github.com/nukebattle/savevault/releases)
[![Stars](https://img.shields.io/github/stars/nukebattle/savevault?style=for-the-badge&color=yellow)](https://github.com/nukebattle/savevault/stargazers)
[![License](https://img.shields.io/github/license/nukebattle/savevault?style=for-the-badge)](LICENSE)

[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://www.microsoft.com/windows/)
[![Telegram](https://img.shields.io/badge/Telegram-Devlog-26A5E4?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/nukebattle)
[![DonationAlerts](https://img.shields.io/badge/DonationAlerts-Support-F57D07?style=for-the-badge)](https://www.donationalerts.com/r/nukebattle)

🌐 **Мови:** [English](README.md) | [Українська](README.uk.md) | [Русский](README.ru.md)

---

## 📖 Про застосунок

SaveVault — легкий застосунок із відкритим вихідним
кодом для резервного копіювання файлів у Windows,
створений за допомогою Rust та egui.

Захищайте свій ігровий прогрес, експериментуйте
з модифікаціями та створюйте резервні копії
конфігурацій, не боячись втратити важливі файли.

Створюйте знімки, відновлюйте попередні стани
та зберігайте повний контроль над своїми файлами.

Без встановлення. Без зайвої складності.

## ✨ Можливості

- 🎮 **Ігрові профілі** — організація резервного
  копіювання окремих ігор та збірок модифікацій.

- 📦 **ZIP-знімки** — створення стиснених резервних
  копій із датами, розмірами та власними описами.

- 🛡️ **Захист під час відновлення** — збереження
  поточних файлів перед відновленням попередньої копії.

- ⚡ **Фонова обробка** — можливість користуватися
  інтерфейсом під час створення архівів.

- 📏 **Обмеження розміру папок** — захист від
  резервного копіювання надто великих каталогів.

- 🔄 **Автоматична ротація знімків** — керування
  дисковим простором через обмеження кількості копій.

- 🌍 **Багатомовний інтерфейс** — підтримка восьми мов.

- 🔔 **Сповіщення про оновлення** — перевірка
  наявності нових версій безпосередньо в застосунку.

- 📋 **Список змін** — перегляд нововведень
  після оновлення.

- 💻 **Портативність** — окремий виконуваний файл
  без додаткових залежностей.

## 📥 Завантаження

Остання версія доступна в GitHub Releases.

[![Download SaveVault](https://img.shields.io/badge/Download-SaveVault-238636?style=for-the-badge&logo=github&logoColor=white)](https://github.com/nukebattle/savevault/releases/latest)

1. Відкрийте сторінку Releases.
2. Завантажте `savevault.exe`.
3. Запустіть застосунок.
4. Створіть свій перший профіль та резервну копію.

Встановлення не потрібне.

## 🌍 Підтримувані мови

| Мова | Статус |
|------|--------|
| 🇬🇧 English | Підтримується |
| 🇺🇦 Українська | Підтримується |
| 🇷🇺 Русский | Підтримується |
| 🇩🇪 Deutsch | Підтримується |
| 🇪🇸 Español | Підтримується |
| 🇫🇷 Français | Підтримується |
| 🇵🇹 Português | Підтримується |
| 🇹🇷 Türkçe | Підтримується |

Мову інтерфейсу можна змінити в налаштуваннях.

## 🛠️ Збірка з вихідного коду

### Вимоги

- Windows
- Rust
- Cargo

Встановити Rust: https://www.rust-lang.org/

### Збірка

```bash
git clone https://github.com/nukebattle/savevault.git
cd savevault
cargo build --release
```

Скомпільований виконуваний файл буде доступний за шляхом:

```text
target/release/savevault.exe
```

## 📁 Зберігання даних

SaveVault зберігає профілі, налаштування та резервні
копії локально на вашому комп'ютері.

Стандартний каталог даних:

```text
%USERPROFILE%\.savevault_rs
```

## 🔧 Використані технології

| Технологія | Призначення |
|------------|-------------|
| Rust | Логіка застосунку |
| egui | Графічний інтерфейс |
| eframe | Фреймворк нативного застосунку |
| ZIP | Формат резервних копій |
| GitHub Releases | Поширення застосунку |

## 🚧 Стан розробки

SaveVault перебуває в активній розробці.

Нові можливості, покращення інтерфейсу та стабільності
поступово впроваджуються на шляху до першого
повноцінного релізу.

Слідкуйте за розробкою, щоб не пропустити
майбутні оновлення.

## 💬 Спільнота та щоденник розробки

Підписуйтеся на офіційний Telegram-канал, щоб отримувати:

- Новини розробки
- Анонси нових версій
- Інформацію про майбутні можливості
- Спойлери оновлень
- Новини проєкту

[![Join Telegram](https://img.shields.io/badge/Join-Telegram-26A5E4?style=for-the-badge&logo=telegram&logoColor=white)](https://t.me/nukebattle)

## ❤️ Підтримка проєкту

SaveVault — безкоштовний застосунок із відкритим кодом.

Ви можете підтримати його розвиток різними способами:

- ⭐ Поставити зірку репозиторію.
- 🐛 Повідомити про помилки.
- 💡 Запропонувати нові можливості.
- 📢 Поділитися SaveVault із друзями.
- 💬 Підписатися на Telegram-канал.

Також ви можете добровільно підтримати
розробку фінансово.

[![Support Development](https://img.shields.io/badge/DonationAlerts-Support_Development-F57D07?style=for-the-badge)](https://www.donationalerts.com/r/nukebattle)

Фінансова підтримка є повністю добровільною.

## 🤝 Участь у розробці

Відгуки, пропозиції, повідомлення про помилки
та внески в розвиток проєкту вітаються.

Якщо ви знайшли помилку або маєте ідею щодо
нової можливості, створіть Issue на GitHub.

[Повідомити про помилку або запропонувати ідею](https://github.com/nukebattle/savevault/issues)

## 👤 Розробник

Розроблено **Nukebattle**.

- GitHub: [@nukebattle](https://github.com/nukebattle)
- Telegram: [@nukebattle](https://t.me/nukebattle)

## 📄 Ліцензія

SaveVault поширюється за ліцензією [MIT](LICENSE).

---

<div align="center">

### SaveVault

**Твій прогрес. Твій контроль.**

Створено на Rust. Розроблено для простоти.

Зроблено з ❤️ від Nukebattle.

</div>
