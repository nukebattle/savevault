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
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum Language {
    En,
    Uk,
    Ru,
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
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::Ru,
            auto_backup_on_restore: true,
            max_backups_per_profile: default_max_backups(),
            max_folder_size_mb: default_max_folder_mb(),
            compression_mode: CompressionMode::Fast,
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
    unlimited: &'static str,
    storage_label: &'static str,
    open_storage_btn: &'static str,
    back_btn: &'static str,
    default_comment: &'static str,
    auto_safety_comment: &'static str,
    folder_too_large: fn(u64, u64) -> String,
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
            rotation_hint: "Oldest snapshots are automatically deleted when the limit is exceeded:",
            size_limit_label: "Max Folder Size Protection",
            size_limit_hint: "Prevents accidental archiving of huge game directories:",
            unlimited: "Unlimited",
            storage_label: "Backup Storage",
            open_storage_btn: "Open Storage Folder",
            back_btn: "Back",
            default_comment: "Manual backup",
            auto_safety_comment: "[Auto-safety backup before restore]",
            folder_too_large: err_too_large_en,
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
            rotation_hint: "Найстаріші снапшоти видаляються автоматично при перевищенні ліміту:",
            size_limit_label: "Захист від занадто великих папок",
            size_limit_hint: "Блокує випадкову архівацію величезних папок з іграми:",
            unlimited: "Без ліміту",
            storage_label: "Сховище бекапів",
            open_storage_btn: "Відкрити папку сховища",
            back_btn: "Назад",
            default_comment: "Ручний бекап",
            auto_safety_comment: "[Авто-страховка перед відкатом]",
            folder_too_large: err_too_large_uk,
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
            rotation_hint: "Самые старые снапшоты удаляются автоматически при превышении лимита:",
            size_limit_label: "Защита от слишком больших папок",
            size_limit_hint: "Предупреждает при попытке заархивировать гигантскую папку с игрой:",
            unlimited: "Без лимита",
            storage_label: "Хранилище бэкапов",
            open_storage_btn: "Открыть папку хранилища",
            back_btn: "Назад",
            default_comment: "Ручной бэкап",
            auto_safety_comment: "[Авто-страховка перед откатом]",
            folder_too_large: err_too_large_ru,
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
        };

        app.load_settings();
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
                });
            }
        }

        items.sort_by(|a, b| b.zip_path.cmp(&a.zip_path));
        self.backups = items;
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

    fn count_files(path: &Path) -> usize {
        if path.is_file() {
            return 1;
        }
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    count += Self::count_files(&p);
                } else if p.is_file() {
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
        progress: Option<&Arc<(AtomicUsize, AtomicUsize)>>,
        ctx: Option<&egui::Context>,
    ) -> Result<(), String> {
        let target = Path::new(&profile.target_path);
        if !target.exists() {
            return Err(format!("Path not found: {}", profile.target_path));
        }

        if let Some(prog) = progress {
            let total = Self::count_files(target);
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
            Self::add_dir_to_zip(&mut zip, target, target, options, progress, ctx)?;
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
        let mut zips: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("zip"))
            .collect();

        zips.sort();
        while zips.len() > max_backups {
            let oldest = zips.remove(0);
            let meta = oldest.with_extension("json");
            let _ = fs::remove_file(&oldest);
            let _ = fs::remove_file(&meta);
        }
    }

    fn add_dir_to_zip<W: Write + io::Seek>(
        zip: &mut ZipWriter<W>,
        base: &Path,
        current: &Path,
        options: SimpleFileOptions,
        progress: Option<&Arc<(AtomicUsize, AtomicUsize)>>,
        ctx: Option<&egui::Context>,
    ) -> Result<(), String> {
        for entry in fs::read_dir(current).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");

            if path.is_dir() {
                if !rel_str.is_empty() {
                    let _ = zip.add_directory(format!("{rel_str}/"), options);
                }
                Self::add_dir_to_zip(zip, base, &path, options, progress, ctx)?;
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
}

impl eframe::App for SaveVaultApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let t = get_texts(self.settings.language);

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
                        egui::RichText::new("v0.4.1")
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
                                ui.horizontal(|ui| {
                                    let langs = [
                                        (Language::En, "English"),
                                        (Language::Uk, "Українська"),
                                        (Language::Ru, "Русский"),
                                    ];
                                    for (lang_val, label) in langs {
                                        let active = self.settings.language == lang_val;
                                        let fill = if active {
                                            egui::Color32::from_rgb(37, 99, 235)
                                        } else {
                                            egui::Color32::from_rgb(36, 41, 54)
                                        };
                                        if ui
                                            .add_sized(
                                                [120.0, 32.0],
                                                egui::Button::new(label).fill(fill),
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
                                                        ui.label(
                                                            egui::RichText::new(&b.comment)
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