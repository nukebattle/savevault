#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use chrono::Local;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CURRENT_VERSION: &str = "0.4.2";
const GITHUB_LATEST_URL: &str =
    "https://api.github.com/repos/nukebattle/savevault/releases/latest";

#[derive(Deserialize, Clone)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum Language {
    En,
    Uk,
    Ru,
    De,
    Es,
    Fr,
    Pt,
    Tr,
}

impl Language {
    const ALL: [Language; 8] = [
        Language::En,
        Language::Uk,
        Language::Ru,
        Language::De,
        Language::Es,
        Language::Fr,
        Language::Pt,
        Language::Tr,
    ];

    fn native_name(&self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Uk => "Українська",
            Language::Ru => "Русский",
            Language::De => "Deutsch",
            Language::Es => "Español",
            Language::Fr => "Français",
            Language::Pt => "Português",
            Language::Tr => "Türkçe",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum CompressionMode {
    Stored,
    Fast,
    Compact,
}

impl Default for CompressionMode {
    fn default() -> Self {
        Self::Fast
    }
}

fn default_max_backups() -> usize {
    15
}

fn default_max_folder_mb() -> u64 {
    500
}

fn default_true() -> bool {
    true
}

fn default_ignore_patterns() -> String {
    "*.log, *.tmp, cache/, temp/".to_string()
}

#[derive(Serialize, Deserialize, Clone)]
struct AppSettings {
    language: Language,
    auto_backup_on_restore: bool,
    #[serde(default = "default_max_backups")]
    max_backups_per_profile: usize,
    #[serde(default = "default_max_folder_mb")]
    max_folder_size_mb: u64,
    #[serde(default)]
    compression_mode: CompressionMode,
    #[serde(default)]
    last_seen_version: String,
    #[serde(default = "default_true")]
    check_updates_on_startup: bool,
    #[serde(default = "default_ignore_patterns")]
    ignore_patterns: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::Ru,
            auto_backup_on_restore: true,
            max_backups_per_profile: default_max_backups(),
            max_folder_size_mb: default_max_folder_mb(),
            compression_mode: CompressionMode::Fast,
            last_seen_version: String::new(),
            check_updates_on_startup: true,
            ignore_patterns: default_ignore_patterns(),
        }
    }
}

struct Texts {
    add_profile: &'static str,
    settings: &'static str,
    profiles_header: &'static str,
    new_profile_title: &'static str,
    new_profile_sub: &'static str,
    profile_name_label: &'static str,
    profile_name_hint: &'static str,
    choose_folder: &'static str,
    no_folder_selected: &'static str,
    save: &'static str,
    cancel: &'static str,
    comment_hint: &'static str,
    create_backup: &'static str,
    archiving: &'static str,
    open_folder: &'static str,
    snapshots_header: &'static str,
    no_snapshots: &'static str,
    restore: &'static str,
    delete_btn: &'static str,
    pin_btn: &'static str,
    unpin_btn: &'static str,
    empty_title: &'static str,
    empty_sub: &'static str,
    hide: &'static str,
    backup_created: &'static str,
    restored_ok: &'static str,
    snapshot_deleted: &'static str,
    profile_created: &'static str,
    fill_all_fields: &'static str,
    settings_title: &'static str,
    language_label: &'static str,
    safety_label: &'static str,
    auto_backup_checkbox: &'static str,
    compression_label: &'static str,
    compression_hint: &'static str,
    comp_stored: &'static str,
    comp_fast: &'static str,
    comp_compact: &'static str,
    rotation_label: &'static str,
    rotation_hint: &'static str,
    size_limit_label: &'static str,
    size_limit_hint: &'static str,
    ignore_label: &'static str,
    ignore_hint: &'static str,
    unlimited: &'static str,
    storage_label: &'static str,
    open_storage_btn: &'static str,
    back_btn: &'static str,
    default_comment: &'static str,
    auto_safety_comment: &'static str,
    folder_too_large: fn(u64, u64) -> String,
    whats_new_title: &'static str,
    whats_new_items: &'static [&'static str],
    got_it: &'static str,
    check_updates_label: &'static str,
    update_available_prefix: &'static str,
    download_btn: &'static str,
}

fn err_too_large_en(actual: u64, limit: u64) -> String {
    format!("Folder is too large ({actual} MB). Limit: {limit} MB (change in Settings).")
}

fn err_too_large_uk(actual: u64, limit: u64) -> String {
    format!("Папка занадто велика ({actual} МБ). Ліміт: {limit} МБ (змінюється в Налаштуваннях).")
}

fn err_too_large_ru(actual: u64, limit: u64) -> String {
    format!("Папка слишком большая ({actual} МБ). Лимит: {limit} МБ (можно изменить в Настройках).")
}

fn err_too_large_de(actual: u64, limit: u64) -> String {
    format!("Ordner ist zu groß ({actual} MB). Limit: {limit} MB (in den Einstellungen änderbar).")
}

fn err_too_large_es(actual: u64, limit: u64) -> String {
    format!("La carpeta es demasiado grande ({actual} MB). Límite: {limit} MB (cámbialo en Ajustes).")
}

fn err_too_large_fr(actual: u64, limit: u64) -> String {
    format!("Le dossier est trop volumineux ({actual} Mo). Limite : {limit} Mo (dans les Paramètres).")
}

fn err_too_large_pt(actual: u64, limit: u64) -> String {
    format!("A pasta é grande demais ({actual} MB). Limite: {limit} MB (altere em Configurações).")
}

fn err_too_large_tr(actual: u64, limit: u64) -> String {
    format!("Klasör çok büyük ({actual} MB). Sınır: {limit} MB (Ayarlar'dan değiştirilebilir).")
}

fn get_texts(lang: Language) -> Texts {
    match lang {
        Language::En => Texts {
            add_profile: "+ Add Profile",
            settings: "Settings",
            profiles_header: "PROFILES",
            new_profile_title: "New Profile",
            new_profile_sub: "Select a game save folder, mod directory, or config folder.",
            profile_name_label: "Profile Name:",
            profile_name_hint: "e.g., Cyberpunk 2077 Saves",
            choose_folder: "Choose Folder...",
            no_folder_selected: "No folder selected",
            save: "Save Profile",
            cancel: "Cancel",
            comment_hint: "Snapshot note (e.g., Before installing mods)...",
            create_backup: "Create Backup",
            archiving: "Archiving",
            open_folder: "Open Folder",
            snapshots_header: "SNAPSHOT HISTORY",
            no_snapshots: "No snapshots yet. Create your first backup above.",
            restore: "Restore",
            delete_btn: "Delete",
            pin_btn: "Pin",
            unpin_btn: "Unpin",
            empty_title: "Welcome to SaveVault",
            empty_sub: "Click '+ Add Profile' on the left to add your first folder.",
            hide: "Hide",
            backup_created: "Backup created successfully!",
            restored_ok: "Files restored successfully!",
            snapshot_deleted: "Snapshot deleted.",
            profile_created: "Profile added!",
            fill_all_fields: "Enter a profile name and select a folder.",
            settings_title: "Settings",
            language_label: "Interface Language",
            safety_label: "Rollback Protection",
            auto_backup_checkbox: "Create an automatic safety backup before restoring",
            compression_label: "Archive Compression Mode",
            compression_hint: "Use Fast or Store for large mod folders (500 MB+):",
            comp_stored: "Store (Instant)",
            comp_fast: "Fast (Balanced)",
            comp_compact: "Compact",
            rotation_label: "Snapshot Limit per Profile",
            rotation_hint: "Oldest unpinned snapshots are automatically deleted when exceeded:",
            size_limit_label: "Max Folder Size Protection",
            size_limit_hint: "Prevents accidental archiving of huge game directories:",
            ignore_label: "Ignore Patterns",
            ignore_hint: "Comma-separated masks or folders to skip (e.g., *.log, *.tmp, cache/):",
            unlimited: "Unlimited",
            storage_label: "Backup Storage",
            open_storage_btn: "Open Storage Folder",
            back_btn: "Back",
            default_comment: "Manual backup",
            auto_safety_comment: "[Auto-safety backup before restore]",
            folder_too_large: err_too_large_en,
            whats_new_title: "What's New in v0.4.2",
            whats_new_items: &[
                "Added German, Spanish, French, Portuguese, and Turkish languages.",
                "Added snapshot pinning (Pin) to protect important backups from rotation.",
                "Added Ignore Patterns to skip logs, temp files, and cache folders.",
                "Added automatic update checks via GitHub.",
            ],
            got_it: "Got it",
            check_updates_label: "Check for updates on startup",
            update_available_prefix: "New version available:",
            download_btn: "Download",
        },
        Language::Uk => Texts {
            add_profile: "+ Додати профіль",
            settings: "Налаштування",
            profiles_header: "ПРОФІЛІ",
            new_profile_title: "Новий профіль",
            new_profile_sub: "Оберіть папку зі збереженнями гри, модами або конфігами.",
            profile_name_label: "Назва профілю:",
            profile_name_hint: "Наприклад: S.T.A.L.K.E.R. 2 Saves",
            choose_folder: "Обрати папку...",
            no_folder_selected: "Папку не обрано",
            save: "Зберегти",
            cancel: "Скасувати",
            comment_hint: "Коментар (наприклад: Перед встановленням модів)...",
            create_backup: "Створити бекап",
            archiving: "Архівація",
            open_folder: "Відкрити папку",
            snapshots_header: "ІСТОРІЯ СНАПШОТІВ",
            no_snapshots: "Снапшотів поки немає. Створіть перший бекап вище.",
            restore: "Відновити",
            delete_btn: "Видалити",
            pin_btn: "Закріпити",
            unpin_btn: "Відкріпити",
            empty_title: "Ласкаво просимо до SaveVault",
            empty_sub: "Натисніть «+ Додати профіль» зліва, щоб додати першу папку.",
            hide: "Сховати",
            backup_created: "Бекап успішно створено!",
            restored_ok: "Файли успішно відновлено!",
            snapshot_deleted: "Снапшот видалено.",
            profile_created: "Профіль додано!",
            fill_all_fields: "Введіть назву профілю та оберіть папку.",
            settings_title: "Налаштування",
            language_label: "Мова інтерфейсу",
            safety_label: "Захист під час відкату",
            auto_backup_checkbox: "Автоматично створювати страхувальний бекап перед відновленням",
            compression_label: "Режим стиснення архіву",
            compression_hint: "Для великих папок з модами (500+ МБ) краще Швидке або Без стиснення:",
            comp_stored: "Без стиснення",
            comp_fast: "Швидке",
            comp_compact: "Сильне",
            rotation_label: "Ліміт снапшотів на профіль",
            rotation_hint: "Найстаріші незакріплені снапшоти видаляються при перевищенні ліміту:",
            size_limit_label: "Захист від занадто великих папок",
            size_limit_hint: "Блокує випадкову архівацію величезних папок з іграми:",
            ignore_label: "Винятки (Ignore list)",
            ignore_hint: "Маски файлів і папок через кому (наприклад: *.log, *.tmp, cache/):",
            unlimited: "Без ліміту",
            storage_label: "Сховище бекапів",
            open_storage_btn: "Відкрити папку сховища",
            back_btn: "Назад",
            default_comment: "Ручний бекап",
            auto_safety_comment: "[Авто-страховка перед відкатом]",
            folder_too_large: err_too_large_uk,
            whats_new_title: "Що нового у v0.4.2",
            whats_new_items: &[
                "Додано німецьку, іспанську, французьку, португальську та турецьку мови.",
                "Додано закріплення важливих снапшотів (Pin), щоб авто-ротація їх не видаляла.",
                "Додано фільтри винятків (Ignore list) для пропуску логів і кешу.",
                "Додано автоматичну перевірку оновлень через GitHub.",
            ],
            got_it: "Зрозуміло",
            check_updates_label: "Перевіряти оновлення під час запуску",
            update_available_prefix: "Доступна нова версія:",
            download_btn: "Завантажити",
        },
        Language::Ru => Texts {
            add_profile: "+ Добавить профиль",
            settings: "Настройки",
            profiles_header: "ПРОФИЛИ",
            new_profile_title: "Новый профиль",
            new_profile_sub: "Выбери папку с сохранениями игры, модами или конфигами.",
            profile_name_label: "Название профиля:",
            profile_name_hint: "Например: GTA V Mods",
            choose_folder: "Выбрать папку...",
            no_folder_selected: "Папка не выбрана",
            save: "Сохранить",
            cancel: "Отмена",
            comment_hint: "Комментарий (например: Перед установкой модов)...",
            create_backup: "Создать бэкап",
            archiving: "Архивация",
            open_folder: "Открыть папку",
            snapshots_header: "ИСТОРИЯ СНАПШОТОВ",
            no_snapshots: "Снапшотов пока нет. Создай первый бэкап выше.",
            restore: "Восстановить",
            delete_btn: "Удалить",
            pin_btn: "Закрепить",
            unpin_btn: "Открепить",
            empty_title: "Добро пожаловать в SaveVault",
            empty_sub: "Нажми «+ Добавить профиль» слева, чтобы добавить первую папку.",
            hide: "Скрыть",
            backup_created: "Бэкап успешно создан!",
            restored_ok: "Файлы успешно восстановлены!",
            snapshot_deleted: "Снапшот удалён.",
            profile_created: "Профиль добавлен!",
            fill_all_fields: "Введи название профиля и выбери папку.",
            settings_title: "Настройки",
            language_label: "Язык интерфейса",
            safety_label: "Защита при откате",
            auto_backup_checkbox: "Автоматически создавать страховочный бэкап перед восстановлением",
            compression_label: "Скорость сжатия архива",
            compression_hint: "Для больших папок с модами (500+ МБ) лучше Быстрое или Без сжатия:",
            comp_stored: "Без сжатия",
            comp_fast: "Быстрое",
            comp_compact: "Сильное",
            rotation_label: "Лимит снапшотов на профиль",
            rotation_hint: "Самые старые незакреплённые снапшоты удаляются при превышении лимита:",
            size_limit_label: "Защита от слишком больших папок",
            size_limit_hint: "Предупреждает при попытке заархивировать гигантскую папку с игрой:",
            ignore_label: "Исключения (Ignore list)",
            ignore_hint: "Маски файлов и папок через запятую (например: *.log, *.tmp, cache/):",
            unlimited: "Без лимита",
            storage_label: "Хранилище бэкапов",
            open_storage_btn: "Открыть папку хранилища",
            back_btn: "Назад",
            default_comment: "Ручной бэкап",
            auto_safety_comment: "[Авто-страховка перед откатом]",
            folder_too_large: err_too_large_ru,
            whats_new_title: "Что нового в v0.4.2",
            whats_new_items: &[
                "Добавлены немецкий, испанский, французский, португальский и турецкий языки.",
                "Добавлено закрепление важных снапшотов (Pin) от автоудаления при ротации.",
                "Добавлен список исключений (Ignore list) для пропуска логов, кэша и мусора.",
                "Добавлена автоматическая проверка обновлений через GitHub.",
            ],
            got_it: "Понятно",
            check_updates_label: "Проверять обновления при запуске",
            update_available_prefix: "Доступна новая версия:",
            download_btn: "Скачать",
        },
        Language::De => Texts {
            add_profile: "+ Profil hinzufügen",
            settings: "Einstellungen",
            profiles_header: "PROFILE",
            new_profile_title: "Neues Profil",
            new_profile_sub: "Wähle einen Spielstand-, Mod- oder Konfigurationsordner.",
            profile_name_label: "Profilname:",
            profile_name_hint: "z. B. Cyberpunk 2077 Spielstände",
            choose_folder: "Ordner wählen...",
            no_folder_selected: "Kein Ordner gewählt",
            save: "Speichern",
            cancel: "Abbrechen",
            comment_hint: "Notiz (z. B. Vor der Mod-Installation)...",
            create_backup: "Backup erstellen",
            archiving: "Archiviere",
            open_folder: "Ordner öffnen",
            snapshots_header: "SNAPSHOT-VERLAUF",
            no_snapshots: "Noch keine Snapshots. Erstelle oben dein erstes Backup.",
            restore: "Wiederherstellen",
            delete_btn: "Löschen",
            pin_btn: "Anheften",
            unpin_btn: "Lösen",
            empty_title: "Willkommen bei SaveVault",
            empty_sub: "Klicke links auf „+ Profil hinzufügen“, um deinen ersten Ordner anzulegen.",
            hide: "Ausblenden",
            backup_created: "Backup erfolgreich erstellt!",
            restored_ok: "Dateien erfolgreich wiederhergestellt!",
            snapshot_deleted: "Snapshot gelöscht.",
            profile_created: "Profil hinzugefügt!",
            fill_all_fields: "Gib einen Profilnamen ein und wähle einen Ordner.",
            settings_title: "Einstellungen",
            language_label: "Sprache der Oberfläche",
            safety_label: "Rollback-Schutz",
            auto_backup_checkbox: "Vor dem Wiederherstellen automatisch ein Sicherheits-Backup anlegen",
            compression_label: "Komprimierungsmodus",
            compression_hint: "Für große Mod-Ordner (500+ MB) Schnell oder Speichern nutzen:",
            comp_stored: "Ohne (Sofort)",
            comp_fast: "Schnell",
            comp_compact: "Kompakt",
            rotation_label: "Snapshot-Limit pro Profil",
            rotation_hint: "Älteste nicht angeheftete Snapshots werden automatisch gelöscht:",
            size_limit_label: "Schutz vor zu großen Ordnern",
            size_limit_hint: "Verhindert versehentliches Archivieren riesiger Spielordner:",
            ignore_label: "Ausschlüsse (Ignore-Liste)",
            ignore_hint: "Kommagetrennte Masken oder Ordner (z. B. *.log, *.tmp, cache/):",
            unlimited: "Unbegrenzt",
            storage_label: "Backup-Speicher",
            open_storage_btn: "Speicherordner öffnen",
            back_btn: "Zurück",
            default_comment: "Manuelles Backup",
            auto_safety_comment: "[Auto-Sicherheitsbackup vor Wiederherstellung]",
            folder_too_large: err_too_large_de,
            whats_new_title: "Neuigkeiten in v0.4.2",
            whats_new_items: &[
                "Deutsch, Spanisch, Französisch, Portugiesisch und Türkisch hinzugefügt.",
                "Snapshot-Anheften (Pin) zum Schutz vor automatischem Löschen hinzugefügt.",
                "Ausschlussliste (Ignore-Liste) für Logs und Cache-Ordner hinzugefügt.",
                "Automatische Update-Prüfung über GitHub hinzugefügt.",
            ],
            got_it: "Verstanden",
            check_updates_label: "Beim Start nach Updates suchen",
            update_available_prefix: "Neue Version verfügbar:",
            download_btn: "Herunterladen",
        },
        Language::Es => Texts {
            add_profile: "+ Añadir perfil",
            settings: "Ajustes",
            profiles_header: "PERFILES",
            new_profile_title: "Nuevo perfil",
            new_profile_sub: "Elige una carpeta de partidas guardadas, mods o configuraciones.",
            profile_name_label: "Nombre del perfil:",
            profile_name_hint: "Ej.: Partidas Cyberpunk 2077",
            choose_folder: "Elegir carpeta...",
            no_folder_selected: "Ninguna carpeta elegida",
            save: "Guardar",
            cancel: "Cancelar",
            comment_hint: "Nota (ej.: Antes de instalar mods)...",
            create_backup: "Crear copia",
            archiving: "Comprimiendo",
            open_folder: "Abrir carpeta",
            snapshots_header: "HISTORIAL DE COPIAS",
            no_snapshots: "Aún no hay copias. Crea la primera arriba.",
            restore: "Restaurar",
            delete_btn: "Eliminar",
            pin_btn: "Fijar",
            unpin_btn: "Desfijar",
            empty_title: "Bienvenido a SaveVault",
            empty_sub: "Pulsa «+ Añadir perfil» a la izquierda para agregar tu primera carpeta.",
            hide: "Ocultar",
            backup_created: "¡Copia creada con éxito!",
            restored_ok: "¡Archivos restaurados con éxito!",
            snapshot_deleted: "Copia eliminada.",
            profile_created: "¡Perfil añadido!",
            fill_all_fields: "Escribe un nombre de perfil y elige una carpeta.",
            settings_title: "Ajustes",
            language_label: "Idioma de la interfaz",
            safety_label: "Protección al restaurar",
            auto_backup_checkbox: "Crear una copia de seguridad automática antes de restaurar",
            compression_label: "Modo de compresión",
            compression_hint: "Para carpetas de mods grandes (500+ MB) usa Rápida o Sin compresión:",
            comp_stored: "Sin compresión",
            comp_fast: "Rápida",
            comp_compact: "Compacta",
            rotation_label: "Límite de copias por perfil",
            rotation_hint: "Las copias no fijadas más antiguas se borran al pasar el límite:",
            size_limit_label: "Límite de tamaño de carpeta",
            size_limit_hint: "Evita comprimir por error carpetas enormes de juegos:",
            ignore_label: "Exclusiones (Ignore list)",
            ignore_hint: "Máscaras o carpetas separadas por comas (ej.: *.log, *.tmp, cache/):",
            unlimited: "Sin límite",
            storage_label: "Almacenamiento de copias",
            open_storage_btn: "Abrir carpeta de copias",
            back_btn: "Volver",
            default_comment: "Copia manual",
            auto_safety_comment: "[Copia automática antes de restaurar]",
            folder_too_large: err_too_large_es,
            whats_new_title: "Novedades en v0.4.2",
            whats_new_items: &[
                "Añadidos alemán, español, francés, portugués y turco.",
                "Añadida opción para fijar copias importantes y evitar su borrado.",
                "Añadida lista de exclusiones para omitir registros y caché.",
                "Añadida comprobación automática de actualizaciones en GitHub.",
            ],
            got_it: "Entendido",
            check_updates_label: "Buscar actualizaciones al iniciar",
            update_available_prefix: "Nueva versión disponible:",
            download_btn: "Descargar",
        },
        Language::Fr => Texts {
            add_profile: "+ Ajouter un profil",
            settings: "Paramètres",
            profiles_header: "PROFILS",
            new_profile_title: "Nouveau profil",
            new_profile_sub: "Choisissez un dossier de sauvegardes, de mods ou de config.",
            profile_name_label: "Nom du profil :",
            profile_name_hint: "Ex. : Sauvegardes Cyberpunk 2077",
            choose_folder: "Choisir un dossier...",
            no_folder_selected: "Aucun dossier sélectionné",
            save: "Enregistrer",
            cancel: "Annuler",
            comment_hint: "Note (ex. : Avant installation des mods)...",
            create_backup: "Créer une sauvegarde",
            archiving: "Archivage",
            open_folder: "Ouvrir le dossier",
            snapshots_header: "HISTORIQUE DES SNAPSHOTS",
            no_snapshots: "Aucun snapshot pour l'instant. Créez-en un ci-dessus.",
            restore: "Restaurer",
            delete_btn: "Supprimer",
            pin_btn: "Épingler",
            unpin_btn: "Détacher",
            empty_title: "Bienvenue dans SaveVault",
            empty_sub: "Cliquez sur « + Ajouter un profil » à gauche pour ajouter un dossier.",
            hide: "Masquer",
            backup_created: "Sauvegarde créée avec succès !",
            restored_ok: "Fichiers restaurés avec succès !",
            snapshot_deleted: "Snapshot supprimé.",
            profile_created: "Profil ajouté !",
            fill_all_fields: "Saisissez un nom de profil et choisissez un dossier.",
            settings_title: "Paramètres",
            language_label: "Langue de l'interface",
            safety_label: "Protection de restauration",
            auto_backup_checkbox: "Créer une sauvegarde de sécurité automatique avant restauration",
            compression_label: "Mode de compression",
            compression_hint: "Pour les gros dossiers de mods (500+ Mo), préférez Rapide ou Stockage :",
            comp_stored: "Sans compression",
            comp_fast: "Rapide",
            comp_compact: "Compacte",
            rotation_label: "Limite de snapshots par profil",
            rotation_hint: "Les plus anciens non épinglés sont supprimés au-delà de la limite :",
            size_limit_label: "Protection contre les gros dossiers",
            size_limit_hint: "Évite d'archiver par erreur d'immenses dossiers de jeux :",
            ignore_label: "Exclusions (Ignore list)",
            ignore_hint: "Masques ou dossiers séparés par des virgules (ex. : *.log, *.tmp, cache/) :",
            unlimited: "Illimité",
            storage_label: "Stockage des sauvegardes",
            open_storage_btn: "Ouvrir le dossier de stockage",
            back_btn: "Retour",
            default_comment: "Sauvegarde manuelle",
            auto_safety_comment: "[Sauvegarde auto avant restauration]",
            folder_too_large: err_too_large_fr,
            whats_new_title: "Nouveautés de la v0.4.2",
            whats_new_items: &[
                "Ajout des langues allemande, espagnole, française, portugaise et turque.",
                "Ajout de l'épinglage des snapshots pour les protéger de la rotation.",
                "Ajout d'une liste d'exclusions pour ignorer les logs et le cache.",
                "Ajout de la vérification automatique des mises à jour via GitHub.",
            ],
            got_it: "Compris",
            check_updates_label: "Vérifier les mises à jour au démarrage",
            update_available_prefix: "Nouvelle version disponible :",
            download_btn: "Télécharger",
        },
        Language::Pt => Texts {
            add_profile: "+ Adicionar perfil",
            settings: "Configurações",
            profiles_header: "PERFIS",
            new_profile_title: "Novo perfil",
            new_profile_sub: "Escolha uma pasta de saves, mods ou configurações.",
            profile_name_label: "Nome do perfil:",
            profile_name_hint: "Ex.: Saves Cyberpunk 2077",
            choose_folder: "Escolher pasta...",
            no_folder_selected: "Nenhuma pasta selecionada",
            save: "Salvar",
            cancel: "Cancelar",
            comment_hint: "Nota (ex.: Antes de instalar mods)...",
            create_backup: "Criar backup",
            archiving: "Compactando",
            open_folder: "Abrir pasta",
            snapshots_header: "HISTÓRICO DE SNAPSHOTS",
            no_snapshots: "Nenhum snapshot ainda. Crie o primeiro acima.",
            restore: "Restaurar",
            delete_btn: "Excluir",
            pin_btn: "Fixar",
            unpin_btn: "Desafixar",
            empty_title: "Bem-vindo ao SaveVault",
            empty_sub: "Clique em «+ Adicionar perfil» à esquerda para adicionar sua primeira pasta.",
            hide: "Ocultar",
            backup_created: "Backup criado com sucesso!",
            restored_ok: "Arquivos restaurados com sucesso!",
            snapshot_deleted: "Snapshot excluído.",
            profile_created: "Perfil adicionado!",
            fill_all_fields: "Digite um nome de perfil e escolha uma pasta.",
            settings_title: "Configurações",
            language_label: "Idioma da interface",
            safety_label: "Proteção na restauração",
            auto_backup_checkbox: "Criar um backup de segurança automático antes de restaurar",
            compression_label: "Modo de compressão",
            compression_hint: "Para pastas grandes de mods (500+ MB), use Rápida ou Sem compressão:",
            comp_stored: "Sem compressão",
            comp_fast: "Rápida",
            comp_compact: "Compacta",
            rotation_label: "Limite de snapshots por perfil",
            rotation_hint: "Os mais antigos não fixados são removidos ao passar do limite:",
            size_limit_label: "Limite de tamanho da pasta",
            size_limit_hint: "Evita compactar por engano pastas gigantes de jogos:",
            ignore_label: "Exclusões (Ignore list)",
            ignore_hint: "Máscaras ou pastas separadas por vírgula (ex.: *.log, *.tmp, cache/):",
            unlimited: "Ilimitado",
            storage_label: "Armazenamento de backups",
            open_storage_btn: "Abrir pasta de backups",
            back_btn: "Voltar",
            default_comment: "Backup manual",
            auto_safety_comment: "[Backup automático antes de restaurar]",
            folder_too_large: err_too_large_pt,
            whats_new_title: "Novidades da v0.4.2",
            whats_new_items: &[
                "Adicionados alemão, espanhol, francês, português e turco.",
                "Adicionada fixação de snapshots para protegê-los da rotação.",
                "Adicionada lista de exclusões para ignorar logs e cache.",
                "Adicionada verificação automática de atualizações pelo GitHub.",
            ],
            got_it: "Entendi",
            check_updates_label: "Verificar atualizações ao iniciar",
            update_available_prefix: "Nova versão disponível:",
            download_btn: "Baixar",
        },
        Language::Tr => Texts {
            add_profile: "+ Profil Ekle",
            settings: "Ayarlar",
            profiles_header: "PROFİLLER",
            new_profile_title: "Yeni Profil",
            new_profile_sub: "Kayıt dosyası, mod veya yapılandırma klasörü seçin.",
            profile_name_label: "Profil Adı:",
            profile_name_hint: "Örn.: Cyberpunk 2077 Kayıtları",
            choose_folder: "Klasör Seç...",
            no_folder_selected: "Klasör seçilmedi",
            save: "Kaydet",
            cancel: "İptal",
            comment_hint: "Not (örn.: Mod kurmadan önce)...",
            create_backup: "Yedek Oluştur",
            archiving: "Arşivleniyor",
            open_folder: "Klasörü Aç",
            snapshots_header: "ANLIK GÖRÜNTÜ GEÇMİŞİ",
            no_snapshots: "Henüz kayıt yok. Yukarıdan ilk yedeği oluşturun.",
            restore: "Geri Yükle",
            delete_btn: "Sil",
            pin_btn: "Sabitle",
            unpin_btn: "Kaldır",
            empty_title: "SaveVault'a Hoş Geldiniz",
            empty_sub: "İlk klasörünüzü eklemek için soldan «+ Profil Ekle» düğmesine basın.",
            hide: "Gizle",
            backup_created: "Yedek başarıyla oluşturuldu!",
            restored_ok: "Dosyalar başarıyla geri yüklendi!",
            snapshot_deleted: "Kayıt silindi.",
            profile_created: "Profil eklendi!",
            fill_all_fields: "Bir profil adı girin ve klasör seçin.",
            settings_title: "Ayarlar",
            language_label: "Arayüz Dili",
            safety_label: "Geri Yükleme Koruması",
            auto_backup_checkbox: "Geri yüklemeden önce otomatik güvenlik yedeği al",
            compression_label: "Arşiv Sıkıştırma Modu",
            compression_hint: "Büyük mod klasörleri (500+ MB) için Hızlı veya Sıkıştırmasız seçin:",
            comp_stored: "Sıkıştırmasız",
            comp_fast: "Hızlı",
            comp_compact: "Kompakt",
            rotation_label: "Profil Başına Kayıt Sınırı",
            rotation_hint: "Sınır aşıldığında sabitlenmemiş en eski kayıtlar otomatik silinir:",
            size_limit_label: "Büyük Klasör Koruması",
            size_limit_hint: "Devasa oyun klasörlerinin yanlışlıkla arşivlenmesini önler:",
            ignore_label: "Yoksayılanlar (Ignore list)",
            ignore_hint: "Virgülle ayrılmış dosya maskeleri veya klasörler (örn.: *.log, *.tmp, cache/):",
            unlimited: "Sınırsız",
            storage_label: "Yedek Depolama",
            open_storage_btn: "Depo Klasörünü Aç",
            back_btn: "Geri",
            default_comment: "Manuel yedek",
            auto_safety_comment: "[Geri yükleme öncesi oto-yedek]",
            folder_too_large: err_too_large_tr,
            whats_new_title: "v0.4.2 Yenilikleri",
            whats_new_items: &[
                "Almanca, İspanyolca, Fransızca, Portekizce ve Türkçe dilleri eklendi.",
                "Önemli yedekleri otomatik silinmeye karşı korumak için sabitleme (Pin) eklendi.",
                "Günlük ve önbellek dosyalarını atlamak için yoksayma listesi eklendi.",
                "GitHub üzerinden otomatik güncelleme kontrolü eklendi.",
            ],
            got_it: "Anladım",
            check_updates_label: "Başlangıçta güncellemeleri denetle",
            update_available_prefix: "Yeni sürüm mevcut:",
            download_btn: "İndir",
        },
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Profile {
    id: String,
    name: String,
    target_path: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct BackupMeta {
    timestamp: String,
    comment: String,
    size_kb: f64,
    zip_path: String,
    #[serde(default)]
    pinned: bool,
}

#[derive(PartialEq, Eq)]
enum ActiveView {
    Main,
    AddProfile,
    Settings,
}

struct SaveVaultApp {
    data_dir: PathBuf,
    settings: AppSettings,
    profiles: Vec<Profile>,
    selected_idx: Option<usize>,
    active_view: ActiveView,
    new_profile_name: String,
    new_profile_path: Option<PathBuf>,
    new_profile_size_mb: Option<f64>,
    comment_input: String,
    backups: Vec<BackupMeta>,
    status_msg: Option<(String, bool)>,
    backup_rx: Option<Receiver<Result<(), String>>>,
    backup_progress: Option<Arc<(AtomicUsize, AtomicUsize)>>,
    show_whats_new: bool,
    update_rx: Option<Receiver<Option<GithubRelease>>>,
    latest_release: Option<GithubRelease>,
}

fn parse_ver(s: &str) -> (u32, u32, u32) {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let mut it = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

fn start_update_check(ctx: &egui::Context) -> Receiver<Option<GithubRelease>> {
    let (tx, rx) = mpsc::channel();
    let ctx_clone = ctx.clone();

    thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(4))
            .timeout_read(Duration::from_secs(4))
            .build();

        let found = agent
            .get(GITHUB_LATEST_URL)
            .set("User-Agent", "SaveVault-App")
            .set("Accept", "application/vnd.github+json")
            .call()
            .ok()
            .and_then(|r| r.into_json::<GithubRelease>().ok())
            .filter(|rel| parse_ver(&rel.tag_name) > parse_ver(CURRENT_VERSION));

        let _ = tx.send(found);
        ctx_clone.request_repaint();
    });

    rx
}

impl SaveVaultApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::configure_style(&cc.egui_ctx);

        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let data_dir = home.join(".savevault_rs");
        let _ = fs::create_dir_all(data_dir.join("backups"));

        let mut app = Self {
            data_dir,
            settings: AppSettings::default(),
            profiles: Vec::new(),
            selected_idx: None,
            active_view: ActiveView::Main,
            new_profile_name: String::new(),
            new_profile_path: None,
            new_profile_size_mb: None,
            comment_input: String::new(),
            backups: Vec::new(),
            status_msg: None,
            backup_rx: None,
            backup_progress: None,
            show_whats_new: false,
            update_rx: None,
            latest_release: None,
        };

        app.load_settings();
        app.show_whats_new = app.settings.last_seen_version != CURRENT_VERSION;
        if app.settings.check_updates_on_startup {
            app.update_rx = Some(start_update_check(&cc.egui_ctx));
        }

        app.load_profiles();
        if !app.profiles.is_empty() {
            app.select_profile(0);
        }
        app
    }

    fn configure_style(ctx: &egui::Context) {
        let mut style = (*ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.window_fill = egui::Color32::from_rgb(18, 20, 26);
        style.visuals.panel_fill = egui::Color32::from_rgb(23, 26, 33);
        style.visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(31, 35, 45);
        style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(36, 41, 54);
        style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(52, 62, 82);
        style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(59, 130, 246);
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        ctx.set_style(style);
    }

    fn settings_file(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    fn load_settings(&mut self) {
        if let Ok(content) = fs::read_to_string(self.settings_file()) {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&content) {
                self.settings = parsed;
            }
        }
    }

    fn save_settings(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.settings) {
            let _ = fs::write(self.settings_file(), json);
        }
    }

    fn profiles_file(&self) -> PathBuf {
        self.data_dir.join("profiles.json")
    }

    fn load_profiles(&mut self) {
        if let Ok(content) = fs::read_to_string(self.profiles_file()) {
            if let Ok(list) = serde_json::from_str::<Vec<Profile>>(&content) {
                self.profiles = list;
            }
        }
    }

    fn save_profiles(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.profiles) {
            let _ = fs::write(self.profiles_file(), json);
        }
    }

    fn select_profile(&mut self, idx: usize) {
        if idx < self.profiles.len() {
            self.selected_idx = Some(idx);
            self.active_view = ActiveView::Main;
            self.refresh_backups();
        }
    }

    fn refresh_backups(&mut self) {
        self.backups.clear();
        let Some(idx) = self.selected_idx else { return };
        let Some(profile) = self.profiles.get(idx) else { return };

        let prof_dir = self.data_dir.join("backups").join(&profile.id);
        let Ok(entries) = fs::read_dir(prof_dir) else { return };

        let mut items: Vec<BackupMeta> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("zip") {
                let meta_path = path.with_extension("json");
                let size_kb = fs::metadata(&path)
                    .map(|m| (m.len() as f64 / 1024.0 * 10.0).round() / 10.0)
                    .unwrap_or(0.0);

                if let Ok(meta_str) = fs::read_to_string(&meta_path) {
                    if let Ok(mut meta) = serde_json::from_str::<BackupMeta>(&meta_str) {
                        meta.zip_path = path.to_string_lossy().to_string();
                        meta.size_kb = size_kb;
                        items.push(meta);
                        continue;
                    }
                }

                items.push(BackupMeta {
                    timestamp: path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    comment: "Snapshot".to_string(),
                    size_kb,
                    zip_path: path.to_string_lossy().to_string(),
                    pinned: false,
                });
            }
        }

        items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.zip_path.cmp(&a.zip_path))
        });
        self.backups = items;
    }

    fn parse_ignore_patterns(raw: &str) -> Vec<String> {
        raw.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn is_ignored(rel_str: &str, name: &str, is_dir: bool, patterns: &[String]) -> bool {
        let rel_low = rel_str.to_lowercase();
        let name_low = name.to_lowercase();

        for raw in patterns {
            let pat = raw.trim().to_lowercase();
            if pat.is_empty() {
                continue;
            }
            if let Some(dir_pat) = pat.strip_suffix('/') {
                if (is_dir && name_low == dir_pat)
                    || rel_low.split('/').any(|seg| seg == dir_pat)
                {
                    return true;
                }
            } else if let Some(ext) = pat.strip_prefix("*.") {
                if !is_dir && name_low.ends_with(&format!(".{ext}")) {
                    return true;
                }
            } else if name_low == pat || rel_low == pat {
                return true;
            }
        }
        false
    }

    fn calculate_path_size(path: &Path) -> u64 {
        if path.is_file() {
            return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        }
        let mut total = 0;
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    total += Self::calculate_path_size(&p);
                } else if let Ok(m) = fs::metadata(&p) {
                    total += m.len();
                }
            }
        }
        total
    }

    fn count_files(base: &Path, current: &Path, ignore_patterns: &[String]) -> usize {
        if current.is_file() {
            return 1;
        }
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(current) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(rel) = path.strip_prefix(base) else { continue };
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                let file_name = entry.file_name().to_string_lossy().to_string();
                let is_dir = path.is_dir();

                if Self::is_ignored(&rel_str, &file_name, is_dir, ignore_patterns) {
                    continue;
                }

                if is_dir {
                    count += Self::count_files(base, &path, ignore_patterns);
                } else if path.is_file() {
                    count += 1;
                }
            }
        }
        count
    }

    fn total_storage_mb(&self) -> f64 {
        let bytes = Self::calculate_path_size(&self.data_dir.join("backups"));
        (bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0
    }

    fn start_backup_async(&mut self, ctx: &egui::Context, profile: Profile, comment: String) {
        if self.backup_rx.is_some() {
            return;
        }

        let t = get_texts(self.settings.language);
        let target = Path::new(&profile.target_path);
        if !target.exists() {
            self.status_msg = Some((format!("Path not found: {}", profile.target_path), true));
            return;
        }

        if self.settings.max_folder_size_mb > 0 {
            let size_bytes = Self::calculate_path_size(target);
            let size_mb = size_bytes / (1024 * 1024);
            if size_mb > self.settings.max_folder_size_mb {
                self.status_msg = Some((
                    (t.folder_too_large)(size_mb, self.settings.max_folder_size_mb),
                    true,
                ));
                return;
            }
        }

        let data_dir = self.data_dir.clone();
        let default_comment = t.default_comment.to_string();
        let max_backups = self.settings.max_backups_per_profile;
        let compression_mode = self.settings.compression_mode;
        let ignore_patterns = Self::parse_ignore_patterns(&self.settings.ignore_patterns);
        let ctx_clone = ctx.clone();

        let progress = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let progress_worker = Arc::clone(&progress);
        self.backup_progress = Some(progress);

        let (tx, rx) = mpsc::channel();
        self.backup_rx = Some(rx);

        thread::spawn(move || {
            let res = Self::perform_backup_job(
                &data_dir,
                &profile,
                &comment,
                &default_comment,
                max_backups,
                compression_mode,
                &ignore_patterns,
                Some(&progress_worker),
                Some(&ctx_clone),
            );
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn perform_backup_job(
        data_dir: &Path,
        profile: &Profile,
        comment: &str,
        default_comment: &str,
        max_backups: usize,
        compression_mode: CompressionMode,
        ignore_patterns: &[String],
        progress: Option<&Arc<(AtomicUsize, AtomicUsize)>>,
        ctx: Option<&egui::Context>,
    ) -> Result<(), String> {
        let target = Path::new(&profile.target_path);
        if !target.exists() {
            return Err(format!("Path not found: {}", profile.target_path));
        }

        if let Some(prog) = progress {
            let total = Self::count_files(target, target, ignore_patterns);
            prog.1.store(total, Ordering::Relaxed);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        }

        let prof_dir = data_dir.join("backups").join(&profile.id);
        fs::create_dir_all(&prof_dir).map_err(|e| e.to_string())?;

        let stamp = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
        let pretty_time = Local::now().format("%d.%m.%Y %H:%M:%S").to_string();
        let zip_path = prof_dir.join(format!("{stamp}.zip"));
        let meta_path = prof_dir.join(format!("{stamp}.json"));

        let file = File::create(&zip_path).map_err(|e| e.to_string())?;
        let writer = BufWriter::with_capacity(512 * 1024, file);
        let mut zip = ZipWriter::new(writer);

        let options = match compression_mode {
            CompressionMode::Stored => {
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
            }
            CompressionMode::Fast => SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(1)),
            CompressionMode::Compact => {
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
            }
        };

        if target.is_file() {
            let name = target.file_name().unwrap_or_default().to_string_lossy();
            zip.start_file(name.as_ref(), options)
                .map_err(|e| e.to_string())?;
            let f = File::open(target).map_err(|e| e.to_string())?;
            let mut reader = BufReader::with_capacity(256 * 1024, f);
            io::copy(&mut reader, &mut zip).map_err(|e| e.to_string())?;

            if let Some(prog) = progress {
                prog.0.fetch_add(1, Ordering::Relaxed);
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            }
        } else {
            Self::add_dir_to_zip(
                &mut zip,
                target,
                target,
                options,
                ignore_patterns,
                progress,
                ctx,
            )?;
        }

        let mut finished_writer = zip.finish().map_err(|e| e.to_string())?;
        finished_writer.flush().map_err(|e| e.to_string())?;

        let meta = BackupMeta {
            timestamp: pretty_time,
            comment: if comment.trim().is_empty() {
                default_comment.to_string()
            } else {
                comment.trim().to_string()
            },
            size_kb: 0.0,
            zip_path: zip_path.to_string_lossy().to_string(),
            pinned: false,
        };

        let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(meta_path, meta_json).map_err(|e| e.to_string())?;

        Self::enforce_backup_limit(&prof_dir, max_backups);
        Ok(())
    }

    fn enforce_backup_limit(prof_dir: &Path, max_backups: usize) {
        if max_backups == 0 {
            return;
        }
        let Ok(entries) = fs::read_dir(prof_dir) else { return };
        let mut unpinned_zips: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("zip"))
            .filter(|p| {
                fs::read_to_string(p.with_extension("json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<BackupMeta>(&s).ok())
                    .map(|m| !m.pinned)
                    .unwrap_or(true)
            })
            .collect();

        unpinned_zips.sort();
        while unpinned_zips.len() > max_backups {
            let oldest = unpinned_zips.remove(0);
            let meta = oldest.with_extension("json");
            let _ = fs::remove_file(&oldest);
            let _ = fs::remove_file(&meta);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_dir_to_zip<W: Write + io::Seek>(
        zip: &mut ZipWriter<W>,
        base: &Path,
        current: &Path,
        options: SimpleFileOptions,
        ignore_patterns: &[String],
        progress: Option<&Arc<(AtomicUsize, AtomicUsize)>>,
        ctx: Option<&egui::Context>,
    ) -> Result<(), String> {
        for entry in fs::read_dir(current).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let file_name = entry.file_name().to_string_lossy().to_string();
            let is_dir = path.is_dir();

            if Self::is_ignored(&rel_str, &file_name, is_dir, ignore_patterns) {
                continue;
            }

            if is_dir {
                if !rel_str.is_empty() {
                    let _ = zip.add_directory(format!("{rel_str}/"), options);
                }
                Self::add_dir_to_zip(
                    zip,
                    base,
                    &path,
                    options,
                    ignore_patterns,
                    progress,
                    ctx,
                )?;
            } else if path.is_file() {
                zip.start_file(rel_str, options)
                    .map_err(|e| e.to_string())?;
                let f = File::open(&path).map_err(|e| e.to_string())?;
                let mut reader = BufReader::with_capacity(256 * 1024, f);
                io::copy(&mut reader, zip).map_err(|e| e.to_string())?;

                if let Some(prog) = progress {
                    prog.0.fetch_add(1, Ordering::Relaxed);
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                }
            }
        }
        Ok(())
    }

    fn toggle_pin(&mut self, zip_path_str: &str) {
        let zip_path = Path::new(zip_path_str);
        let meta_path = zip_path.with_extension("json");
        if let Ok(raw) = fs::read_to_string(&meta_path) {
            if let Ok(mut meta) = serde_json::from_str::<BackupMeta>(&raw) {
                meta.pinned = !meta.pinned;
                if let Ok(updated) = serde_json::to_string_pretty(&meta) {
                    let _ = fs::write(&meta_path, updated);
                }
                self.refresh_backups();
            }
        }
    }

    fn restore_backup(&mut self, zip_path_str: &str) {
        let t = get_texts(self.settings.language);
        let Some(idx) = self.selected_idx else { return };
        let Some(profile) = self.profiles.get(idx).cloned() else { return };

        if self.settings.auto_backup_on_restore {
            let _ = Self::perform_backup_job(
                &self.data_dir,
                &profile,
                t.auto_safety_comment,
                t.default_comment,
                self.settings.max_backups_per_profile,
                self.settings.compression_mode,
                &[],
                None,
                None,
            );
        }

        let target = Path::new(&profile.target_path);
        if target.exists() {
            if target.is_file() {
                let _ = fs::remove_file(target);
            } else {
                let _ = fs::remove_dir_all(target);
            }
        }
        if let Err(e) = fs::create_dir_all(target) {
            self.status_msg = Some((format!("Error: {e}"), true));
            return;
        }

        match File::open(zip_path_str) {
            Ok(file) => {
                let reader = BufReader::with_capacity(256 * 1024, file);
                match ZipArchive::new(reader) {
                    Ok(mut archive) => {
                        if let Err(e) = archive.extract(target) {
                            self.status_msg = Some((format!("Error: {e}"), true));
                            return;
                        }
                        self.refresh_backups();
                        self.status_msg = Some((t.restored_ok.to_string(), false));
                    }
                    Err(e) => self.status_msg = Some((format!("Error: {e}"), true)),
                }
            }
            Err(e) => self.status_msg = Some((format!("Error: {e}"), true)),
        }
    }

    fn delete_backup(&mut self, zip_path_str: &str) {
        let t = get_texts(self.settings.language);
        let zip_path = Path::new(zip_path_str);
        let meta_path = zip_path.with_extension("json");
        let _ = fs::remove_file(zip_path);
        let _ = fs::remove_file(meta_path);
        self.refresh_backups();
        self.status_msg = Some((t.snapshot_deleted.to_string(), false));
    }

    fn open_in_explorer(path: &Path) {
        #[cfg(target_os = "windows")]
        {
            let _ = Command::new("explorer").arg(path).spawn();
        }
    }

    fn open_url(url: &str) {
        #[cfg(target_os = "windows")]
        {
            let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
        }
    }
}

impl eframe::App for SaveVaultApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t = get_texts(self.settings.language);

        if let Some(rx) = &self.update_rx {
            if let Ok(rel) = rx.try_recv() {
                self.latest_release = rel;
                self.update_rx = None;
            }
        }

        if let Some(rx) = &self.backup_rx {
            if let Ok(result) = rx.try_recv() {
                self.backup_rx = None;
                self.backup_progress = None;
                match result {
                    Ok(()) => {
                        self.comment_input.clear();
                        self.refresh_backups();
                        self.status_msg = Some((t.backup_created.to_string(), false));
                    }
                    Err(e) => {
                        self.status_msg = Some((e, true));
                    }
                }
            }
        }

        let is_archiving = self.backup_rx.is_some();
        let progress_vals = self.backup_progress.as_ref().map(|p| {
            (
                p.0.load(Ordering::Relaxed),
                p.1.load(Ordering::Relaxed),
            )
        });

        // Левая боковая панель
        egui::SidePanel::left("left_sidebar")
            .resizable(false)
            .exact_width(250.0)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.heading("SaveVault");
                    ui.label(
                        egui::RichText::new(format!("v{CURRENT_VERSION}"))
                            .small()
                            .color(egui::Color32::from_rgb(96, 165, 250)),
                    );
                });
                ui.add_space(8.0);

                if ui
                    .add_sized(
                        [218.0, 32.0],
                        egui::Button::new(t.add_profile).fill(
                            if self.active_view == ActiveView::AddProfile {
                                egui::Color32::from_rgb(37, 99, 235)
                            } else {
                                egui::Color32::from_rgb(36, 41, 54)
                            },
                        ),
                    )
                    .clicked()
                {
                    self.new_profile_name.clear();
                    self.new_profile_path = None;
                    self.new_profile_size_mb = None;
                    self.active_view = ActiveView::AddProfile;
                }

                ui.add_space(6.0);

                if ui
                    .add_sized(
                        [218.0, 32.0],
                        egui::Button::new(t.settings).fill(
                            if self.active_view == ActiveView::Settings {
                                egui::Color32::from_rgb(37, 99, 235)
                            } else {
                                egui::Color32::from_rgb(36, 41, 54)
                            },
                        ),
                    )
                    .clicked()
                {
                    self.active_view = ActiveView::Settings;
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(t.profiles_header)
                        .small()
                        .strong()
                        .weak(),
                );
                ui.add_space(4.0);

                let mut to_select: Option<usize> = None;
                let mut to_delete: Option<usize> = None;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, prof) in self.profiles.iter().enumerate() {
                        ui.push_id(&prof.id, |ui| {
                            let is_selected =
                                self.active_view == ActiveView::Main && self.selected_idx == Some(i);
                            ui.horizontal(|ui| {
                                let btn_fill = if is_selected {
                                    egui::Color32::from_rgb(37, 99, 235)
                                } else {
                                    egui::Color32::from_rgb(32, 36, 46)
                                };
                                if ui
                                    .add_sized(
                                        [182.0, 30.0],
                                        egui::Button::new(&prof.name).fill(btn_fill),
                                    )
                                    .clicked()
                                {
                                    to_select = Some(i);
                                }
                                if ui.add_sized([28.0, 30.0], egui::Button::new("X")).clicked() {
                                    to_delete = Some(i);
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });

                if let Some(i) = to_select {
                    self.select_profile(i);
                }

                if let Some(i) = to_delete {
                    let removed = self.profiles.remove(i);
                    let _ = fs::remove_dir_all(self.data_dir.join("backups").join(&removed.id));
                    self.save_profiles();
                    if self.profiles.is_empty() {
                        self.selected_idx = None;
                        self.backups.clear();
                    } else {
                        self.select_profile(0);
                    }
                }
            });

        // Правая основная панель
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(8.0);

            if let Some(rel) = self.latest_release.clone() {
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(30, 58, 95))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} {}",
                                    t.update_available_prefix, rel.tag_name
                                ))
                                .color(egui::Color32::from_rgb(147, 197, 253)),
                            );
                            if ui.button(t.download_btn).clicked() {
                                Self::open_url(&rel.html_url);
                            }
                            if ui.small_button(t.hide).clicked() {
                                self.latest_release = None;
                            }
                        });
                    });
                ui.add_space(8.0);
            }

            if let Some((msg, is_err)) = self.status_msg.clone() {
                let color = if is_err {
                    egui::Color32::from_rgb(248, 113, 113)
                } else {
                    egui::Color32::from_rgb(74, 222, 128)
                };
                egui::Frame::group(ui.style())
                    .fill(egui::Color32::from_rgb(30, 34, 44))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(msg).color(color));
                            if ui.small_button(t.hide).clicked() {
                                self.status_msg = None;
                            }
                        });
                    });
                ui.add_space(8.0);
            }

            match self.active_view {
                ActiveView::AddProfile => {
                    ui.heading(t.new_profile_title);
                    ui.label(egui::RichText::new(t.new_profile_sub).weak());
                    ui.add_space(12.0);

                    egui::Frame::group(ui.style())
                        .fill(egui::Color32::from_rgb(27, 31, 40))
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(t.profile_name_label).strong());
                            ui.add_space(4.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.new_profile_name)
                                    .hint_text(t.profile_name_hint)
                                    .desired_width(360.0),
                            );

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized([150.0, 32.0], egui::Button::new(t.choose_folder))
                                    .clicked()
                                {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        if self.new_profile_name.trim().is_empty() {
                                            if let Some(name) = folder.file_name() {
                                                self.new_profile_name =
                                                    name.to_string_lossy().to_string();
                                            }
                                        }
                                        let bytes = Self::calculate_path_size(&folder);
                                        let mb = (bytes as f64 / (1024.0 * 1024.0) * 10.0).round()
                                            / 10.0;
                                        self.new_profile_size_mb = Some(mb);
                                        self.new_profile_path = Some(folder);
                                    }
                                }

                                let path_text = match (&self.new_profile_path, self.new_profile_size_mb) {
                                    (Some(p), Some(mb)) => format!("{} ({} MB)", p.display(), mb),
                                    (Some(p), None) => p.display().to_string(),
                                    _ => t.no_folder_selected.to_string(),
                                };
                                ui.label(egui::RichText::new(path_text).small().weak());
                            });

                            ui.add_space(16.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized(
                                        [130.0, 32.0],
                                        egui::Button::new(t.save)
                                            .fill(egui::Color32::from_rgb(37, 99, 235)),
                                    )
                                    .clicked()
                                {
                                    if !self.new_profile_name.trim().is_empty() {
                                        if let Some(path) = self.new_profile_path.take() {
                                            let id = format!("prof_{}", Local::now().timestamp());
                                            self.profiles.push(Profile {
                                                id,
                                                name: self.new_profile_name.trim().to_string(),
                                                target_path: path.to_string_lossy().to_string(),
                                            });
                                            self.save_profiles();
                                            let last = self.profiles.len() - 1;
                                            self.select_profile(last);
                                            self.status_msg =
                                                Some((t.profile_created.to_string(), false));
                                        } else {
                                            self.status_msg =
                                                Some((t.fill_all_fields.to_string(), true));
                                        }
                                    } else {
                                        self.status_msg =
                                            Some((t.fill_all_fields.to_string(), true));
                                    }
                                }

                                if ui
                                    .add_sized([100.0, 32.0], egui::Button::new(t.cancel))
                                    .clicked()
                                {
                                    self.active_view = ActiveView::Main;
                                }
                            });
                        });
                }

                ActiveView::Settings => {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.heading(t.settings_title);
                            if ui
                                .add_sized([90.0, 30.0], egui::Button::new(t.back_btn))
                                .clicked()
                            {
                                self.active_view = ActiveView::Main;
                            }
                        });

                        ui.add_space(12.0);

                        // Язык
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.language_label).strong());
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    for lang_val in Language::ALL {
                                        let active = self.settings.language == lang_val;
                                        let fill = if active {
                                            egui::Color32::from_rgb(37, 99, 235)
                                        } else {
                                            egui::Color32::from_rgb(36, 41, 54)
                                        };
                                        if ui
                                            .add_sized(
                                                [125.0, 32.0],
                                                egui::Button::new(lang_val.native_name())
                                                    .fill(fill),
                                            )
                                            .clicked()
                                        {
                                            self.settings.language = lang_val;
                                            self.save_settings();
                                        }
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Режим сжатия
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.compression_label).strong());
                                ui.label(egui::RichText::new(t.compression_hint).small().weak());
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let modes = [
                                        (CompressionMode::Stored, t.comp_stored),
                                        (CompressionMode::Fast, t.comp_fast),
                                        (CompressionMode::Compact, t.comp_compact),
                                    ];
                                    for (mode_val, label) in modes {
                                        let active = self.settings.compression_mode == mode_val;
                                        let fill = if active {
                                            egui::Color32::from_rgb(37, 99, 235)
                                        } else {
                                            egui::Color32::from_rgb(36, 41, 54)
                                        };
                                        if ui
                                            .add_sized(
                                                [135.0, 32.0],
                                                egui::Button::new(label).fill(fill),
                                            )
                                            .clicked()
                                        {
                                            self.settings.compression_mode = mode_val;
                                            self.save_settings();
                                        }
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Авто-страховка при откате
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.safety_label).strong());
                                ui.add_space(4.0);
                                if ui
                                    .checkbox(
                                        &mut self.settings.auto_backup_on_restore,
                                        t.auto_backup_checkbox,
                                    )
                                    .changed()
                                {
                                    self.save_settings();
                                }
                            });

                        ui.add_space(10.0);

                        // Лимит бэкапов на профиль (авто-ротация)
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.rotation_label).strong());
                                ui.label(egui::RichText::new(t.rotation_hint).small().weak());
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let options = [5usize, 10, 15, 30, 0];
                                    for val in options {
                                        let label = if val == 0 {
                                            t.unlimited.to_string()
                                        } else {
                                            val.to_string()
                                        };
                                        let active = self.settings.max_backups_per_profile == val;
                                        let fill = if active {
                                            egui::Color32::from_rgb(37, 99, 235)
                                        } else {
                                            egui::Color32::from_rgb(36, 41, 54)
                                        };
                                        if ui
                                            .add_sized(
                                                [85.0, 30.0],
                                                egui::Button::new(label).fill(fill),
                                            )
                                            .clicked()
                                        {
                                            self.settings.max_backups_per_profile = val;
                                            self.save_settings();
                                        }
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Лимит размера папки
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.size_limit_label).strong());
                                ui.label(egui::RichText::new(t.size_limit_hint).small().weak());
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let limits = [250u64, 500, 1024, 2048, 0];
                                    for mb in limits {
                                        let label = if mb == 0 {
                                            t.unlimited.to_string()
                                        } else {
                                            format!("{mb} MB")
                                        };
                                        let active = self.settings.max_folder_size_mb == mb;
                                        let fill = if active {
                                            egui::Color32::from_rgb(37, 99, 235)
                                        } else {
                                            egui::Color32::from_rgb(36, 41, 54)
                                        };
                                        if ui
                                            .add_sized(
                                                [88.0, 30.0],
                                                egui::Button::new(label).fill(fill),
                                            )
                                            .clicked()
                                        {
                                            self.settings.max_folder_size_mb = mb;
                                            self.save_settings();
                                        }
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Фильтры исключений (Ignore list)
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.ignore_label).strong());
                                ui.label(egui::RichText::new(t.ignore_hint).small().weak());
                                ui.add_space(6.0);
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(
                                            &mut self.settings.ignore_patterns,
                                        )
                                        .desired_width(440.0),
                                    )
                                    .changed()
                                {
                                    self.save_settings();
                                }
                            });

                        ui.add_space(10.0);

                        // Проверка обновлений
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                if ui
                                    .checkbox(
                                        &mut self.settings.check_updates_on_startup,
                                        t.check_updates_label,
                                    )
                                    .changed()
                                {
                                    self.save_settings();
                                }
                            });

                        ui.add_space(10.0);

                        // Хранилище
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.storage_label).strong());
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} ({} MB)",
                                        self.data_dir.display(),
                                        self.total_storage_mb()
                                    ))
                                    .small()
                                    .weak(),
                                );
                                ui.add_space(8.0);
                                if ui
                                    .add_sized([190.0, 32.0], egui::Button::new(t.open_storage_btn))
                                    .clicked()
                                {
                                    Self::open_in_explorer(&self.data_dir);
                                }
                            });
                    });
                }

                ActiveView::Main => {
                    let current_profile =
                        self.selected_idx.and_then(|i| self.profiles.get(i)).cloned();

                    if let Some(profile) = current_profile {
                        ui.heading(&profile.name);
                        ui.label(egui::RichText::new(&profile.target_path).small().weak());
                        ui.add_space(12.0);

                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_enabled(
                                        !is_archiving,
                                        egui::TextEdit::singleline(&mut self.comment_input)
                                            .hint_text(t.comment_hint)
                                            .desired_width(280.0),
                                    );

                                    let btn_label = if is_archiving {
                                        match progress_vals {
                                            Some((done, total)) if total > 0 => {
                                                format!("{} ({done}/{total})...", t.archiving)
                                            }
                                            _ => format!("{}...", t.archiving),
                                        }
                                    } else {
                                        t.create_backup.to_string()
                                    };

                                    if ui
                                        .add_enabled(
                                            !is_archiving,
                                            egui::Button::new(btn_label)
                                                .fill(egui::Color32::from_rgb(37, 99, 235))
                                                .min_size(egui::vec2(155.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        let comment = self.comment_input.clone();
                                        self.start_backup_async(ctx, profile.clone(), comment);
                                    }

                                    if ui
                                        .add_sized([115.0, 30.0], egui::Button::new(t.open_folder))
                                        .clicked()
                                    {
                                        Self::open_in_explorer(Path::new(&profile.target_path));
                                    }
                                });

                                if is_archiving {
                                    if let Some((done, total)) = progress_vals {
                                        if total > 0 {
                                            ui.add_space(6.0);
                                            let frac = (done as f32 / total as f32).clamp(0.0, 1.0);
                                            ui.add(
                                                egui::ProgressBar::new(frac)
                                                    .desired_height(6.0)
                                                    .show_percentage(),
                                            );
                                        }
                                    }
                                }
                            });

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(t.snapshots_header)
                                .small()
                                .strong()
                                .weak(),
                        );
                        ui.add_space(6.0);

                        let mut pin_target: Option<String> = None;
                        let mut restore_target: Option<String> = None;
                        let mut delete_target: Option<String> = None;

                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if self.backups.is_empty() {
                                ui.add_space(20.0);
                                ui.label(egui::RichText::new(t.no_snapshots).weak());
                            } else {
                                for b in &self.backups {
                                    ui.push_id(&b.zip_path, |ui| {
                                        egui::Frame::group(ui.style())
                                            .fill(egui::Color32::from_rgb(28, 32, 42))
                                            .inner_margin(10.0)
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.vertical(|ui| {
                                                        let title_text = if b.pinned {
                                                            format!("📌 {}", b.comment)
                                                        } else {
                                                            b.comment.clone()
                                                        };
                                                        ui.label(
                                                            egui::RichText::new(title_text)
                                                                .strong(),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{}  •  {} KB",
                                                                b.timestamp, b.size_kb
                                                            ))
                                                            .small()
                                                            .weak(),
                                                        );
                                                    });

                                                    let pin_label = if b.pinned {
                                                        t.unpin_btn
                                                    } else {
                                                        t.pin_btn
                                                    };
                                                    let pin_fill = if b.pinned {
                                                        egui::Color32::from_rgb(180, 83, 9)
                                                    } else {
                                                        egui::Color32::from_rgb(55, 65, 81)
                                                    };

                                                    if ui
                                                        .add_enabled(
                                                            !is_archiving,
                                                            egui::Button::new(pin_label)
                                                                .fill(pin_fill)
                                                                .min_size(egui::vec2(95.0, 30.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        pin_target = Some(b.zip_path.clone());
                                                    }

                                                    if ui
                                                        .add_enabled(
                                                            !is_archiving,
                                                            egui::Button::new(t.restore)
                                                                .fill(egui::Color32::from_rgb(
                                                                    22, 163, 74,
                                                                ))
                                                                .min_size(egui::vec2(110.0, 30.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        restore_target =
                                                            Some(b.zip_path.clone());
                                                    }

                                                    if ui
                                                        .add_enabled(
                                                            !is_archiving,
                                                            egui::Button::new(t.delete_btn)
                                                                .fill(egui::Color32::from_rgb(
                                                                    127, 29, 29,
                                                                ))
                                                                .min_size(egui::vec2(80.0, 30.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        delete_target =
                                                            Some(b.zip_path.clone());
                                                    }
                                                });
                                            });
                                    });
                                    ui.add_space(4.0);
                                }
                            }
                        });

                        if let Some(zp) = pin_target {
                            self.toggle_pin(&zp);
                        }
                        if let Some(zp) = restore_target {
                            self.restore_backup(&zp);
                        }
                        if let Some(zp) = delete_target {
                            self.delete_backup(&zp);
                        }
                    } else {
                        ui.add_space(40.0);
                        ui.heading(t.empty_title);
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(t.empty_sub).weak());
                    }
                }
            }
        });

        if self.show_whats_new {
            let mut close_modal = false;
            egui::Window::new(t.whats_new_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    for line in t.whats_new_items {
                        ui.label(format!("• {line}"));
                    }
                    ui.add_space(10.0);
                    if ui.button(t.got_it).clicked() {
                        close_modal = true;
                    }
                });

            if close_modal {
                self.show_whats_new = false;
                self.settings.last_seen_version = CURRENT_VERSION.to_string();
                self.save_settings();
            }
        }
    }
}

fn create_window_icon() -> egui::IconData {
    let w = 32u32;
    let h = 32u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);

    for y in 0..h {
        for x in 0..w {
            let in_shield = if (3..=16).contains(&y) {
                (5..=26).contains(&x)
            } else if (17..=29).contains(&y) {
                let inset = ((y - 17) * 10) / 12;
                x >= 5 + inset && x <= 26 - inset
            } else {
                false
            };

            let (r, g, b, a) = if !in_shield {
                (0, 0, 0, 0)
            } else {
                let is_border = if (3..=4).contains(&y) {
                    true
                } else if (5..=16).contains(&y) {
                    x <= 6 || x >= 25
                } else {
                    let inset = ((y - 17) * 10) / 12;
                    x <= 6 + inset || x >= 25 - inset || y >= 28
                };

                if is_border {
                    (59, 130, 246, 255)
                } else if ((13..=18).contains(&x) && (10..=14).contains(&y))
                    || ((14..=17).contains(&x) && (15..=20).contains(&y))
                {
                    (250, 204, 21, 255)
                } else {
                    (23, 37, 84, 255)
                }
            };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }

    egui::IconData {
        rgba,
        width: w,
        height: h,
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 580.0])
            .with_min_inner_size([760.0, 480.0])
            .with_icon(Arc::new(create_window_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "SaveVault",
        options,
        Box::new(|cc| Ok(Box::new(SaveVaultApp::new(cc)))),
    )
}
