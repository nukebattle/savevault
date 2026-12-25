#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod sound_ui;
mod integrity;
mod atomic_backup;
mod smart_backup;
mod guardian;

use i18n::{get_texts, Language};
use chrono::{Datelike, Local};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
#[cfg(target_os = "windows")]
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_URL: &str =
    "https://api.github.com/repos/nukebattle/savevault/releases/latest";

// Write beside the destination so replacement stays on the same filesystem.
fn write_json_atomic(path: &Path, json: &str) -> io::Result<()> {
    static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);
    let mut temp = path.as_os_str().to_os_string();
    temp.push(format!(".{}.{}.tmp", std::process::id(), NEXT_TEMP.fetch_add(1, Ordering::Relaxed)));
    let temp = PathBuf::from(temp);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result = (|| {
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod atomic_json_tests {
    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "savevault-atomic-test-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("Cannot create isolated test directory: {err}"),
                }
            }
        }

        fn entry_count(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn creates_json_without_leftover_temp_files() {
        let dir = TestDir::new();
        let path = dir.0.join("settings.json");
        let json = serde_json::json!({"enabled": true, "name": "SaveVault"});
        write_json_atomic(&path, &json.to_string()).unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved, json);
        assert_eq!(dir.entry_count(), 1);
    }

    #[test]
    fn replaces_existing_json_with_shorter_content() {
        let dir = TestDir::new();
        let path = dir.0.join("profiles.json");
        write_json_atomic(&path, r#"[{"name":"first"},{"name":"second"}]"#).unwrap();
        write_json_atomic(&path, "[]").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[]");
        assert_eq!(dir.entry_count(), 1);
    }

    #[test]
    fn failed_replacement_preserves_destination_and_removes_temp() {
        let dir = TestDir::new();
        let path = dir.0.join("settings.json");
        fs::create_dir(&path).unwrap();
        let marker = path.join("keep.txt");
        fs::write(&marker, "unchanged").unwrap();
        assert!(write_json_atomic(&path, "{}").is_err());
        assert_eq!(fs::read_to_string(&marker).unwrap(), "unchanged");
        assert_eq!(dir.entry_count(), 1);
    }

    #[test]
    fn missing_parent_returns_error() {
        let dir = TestDir::new();
        let path = dir.0.join("missing").join("settings.json");
        assert!(write_json_atomic(&path, "{}").is_err());
        assert_eq!(dir.entry_count(), 0);
    }
}

static WAV_SUCCESS: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_ERROR: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_DELETE: OnceLock<Vec<u8>> = OnceLock::new();
static WAV_NOTIFY: OnceLock<Vec<u8>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq)]
enum SoundKind {
    Success,
    Error,
    Delete,
    Notify,
}

fn encode_pcm_wav(sample_rate: u32, samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let file_size = 36 + data_bytes;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&file_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let pcm = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

fn build_success_wav() -> Vec<u8> {
    let sr = 44100u32;
    let total = (sr as f32 * 0.42) as usize;
    let mut buf = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f32 / sr as f32;
        let mut s = 0.0f32;
        if t < 0.18 {
            let env = (t / 0.012).min(1.0) * (-t * 14.0).exp();
            s += ((2.0 * PI * 523.25 * t).sin() + 0.25 * (2.0 * PI * 1046.5 * t).sin())
                * env
                * 0.35;
        }
        if t >= 0.12 {
            let t2 = t - 0.12;
            let env = (t2 / 0.012).min(1.0) * (-t2 * 9.5).exp();
            s += ((2.0 * PI * 783.99 * t2).sin() + 0.2 * (2.0 * PI * 1567.98 * t2).sin())
                * env
                * 0.40;
        }
        buf.push(s);
    }
    encode_pcm_wav(sr, &buf)
}

fn build_error_wav() -> Vec<u8> {
    let sr = 44100u32;
    let total = (sr as f32 * 0.38) as usize;
    let mut buf = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f32 / sr as f32;
        let mut s = 0.0f32;
        // Первый низкий тон (E4 -> 329.63 Гц)
        if t < 0.16 {
            let env = (t / 0.010).min(1.0) * (-t * 15.0).exp();
            let wave = (2.0 * PI * 329.63 * t).sin() + 0.22 * (2.0 * PI * 659.26 * t).sin();
            s += wave * env * 0.36;
        }
        // Второй более низкий тон (Bb3 -> 233.08 Гц)
        if t >= 0.14 {
            let t2 = t - 0.14;
            let env = (t2 / 0.010).min(1.0) * (-t2 * 11.0).exp();
            let wave = (2.0 * PI * 233.08 * t2).sin() + 0.25 * (2.0 * PI * 466.16 * t2).sin();
            s += wave * env * 0.40;
        }
        buf.push(s);
    }
    encode_pcm_wav(sr, &buf)
}

fn build_delete_wav() -> Vec<u8> {
    let sr = 44100u32;
    let dur = 0.22f32;
    let total = (sr as f32 * dur) as usize;
    let mut buf = Vec::with_capacity(total);
    let mut phase = 0.0f32;
    for i in 0..total {
        let t = i as f32 / sr as f32;
        let progress = t / dur;
        let freq = 620.0 - 380.0 * progress;
        phase += 2.0 * PI * freq / sr as f32;
        let env = (t / 0.008).min(1.0) * (1.0 - progress).powf(1.6);
        buf.push(phase.sin() * env * 0.32);
    }
    encode_pcm_wav(sr, &buf)
}

fn build_notify_wav() -> Vec<u8> {
    let sr = 44100u32;
    let total = (sr as f32 * 0.20) as usize;
    let mut buf = Vec::with_capacity(total);
    for i in 0..total {
        let t = i as f32 / sr as f32;
        let env = (t / 0.006).min(1.0) * (-t * 18.0).exp();
        let wave = (2.0 * PI * 880.0 * t).sin() + 0.18 * (2.0 * PI * 1318.51 * t).sin();
        buf.push(wave * env * 0.30);
    }
    encode_pcm_wav(sr, &buf)
}

#[cfg(target_os = "windows")]
mod win_audio {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    const SND_FILENAME: u32 = 0x00020000;

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(psz_sound: *const u16, hmod: isize, fdw_sound: u32) -> i32;
    }

    pub fn play_memory_wav(wav_bytes: &'static [u8]) {
        unsafe {
            PlaySoundW(
                wav_bytes.as_ptr() as *const u16,
                0,
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }

    pub fn play_wav_file(path: &Path) -> bool {
        let wide: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe { PlaySoundW(wide.as_ptr(), 0, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) != 0 }
    }
}

fn validate_wav_header(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() < 44 {
        return false;
    }
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 16];
    if f.read_exact(&mut hdr).is_err() {
        return false;
    }
    &hdr[0..4] == b"RIFF" && &hdr[8..12] == b"WAVE" && &hdr[12..16] == b"fmt "
}

fn trigger_sound(kind: SoundKind, custom_path: &str) {
    #[cfg(target_os = "windows")]
    {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            let p = Path::new(trimmed);
            if validate_wav_header(p) && win_audio::play_wav_file(p) {
                return;
            }
        }
        let wav = match kind {
            SoundKind::Success => WAV_SUCCESS.get_or_init(build_success_wav),
            SoundKind::Error => WAV_ERROR.get_or_init(build_error_wav),
            SoundKind::Delete => WAV_DELETE.get_or_init(build_delete_wav),
            SoundKind::Notify => WAV_NOTIFY.get_or_init(build_notify_wav),
        };
        win_audio::play_memory_wav(wav.as_slice());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (kind, custom_path);
    }
}

#[derive(Deserialize, Clone)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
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

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
enum SnowMode {
    Auto,
    On,
    Off,
}

impl Default for SnowMode {
    fn default() -> Self {
        Self::Auto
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
    #[serde(default = "default_true")]
    smart_backup_enabled: bool,
    #[serde(default)]
    guardian: guardian::Settings,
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
    #[serde(default = "default_true")]
    sound_enabled: bool,
    #[serde(default, alias = "custom_sound_path")]
    custom_sound_success: String,
    #[serde(default)]
    custom_sound_error: String,
    #[serde(default)]
    custom_sound_delete: String,
    #[serde(default)]
    custom_sound_notify: String,
    #[serde(default = "default_true")]
    notify_on_complete: bool,
    #[serde(default = "default_true")]
    animations_enabled: bool,
    #[serde(default)]
    snow_mode: SnowMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::Ru,
            auto_backup_on_restore: true,
            smart_backup_enabled: true,
            guardian: guardian::Settings::default(),
            max_backups_per_profile: default_max_backups(),
            max_folder_size_mb: default_max_folder_mb(),
            compression_mode: CompressionMode::Fast,
            last_seen_version: String::new(),
            check_updates_on_startup: true,
            ignore_patterns: default_ignore_patterns(),
            sound_enabled: true,
            custom_sound_success: String::new(),
            custom_sound_error: String::new(),
            custom_sound_delete: String::new(),
            custom_sound_notify: String::new(),
            notify_on_complete: true,
            animations_enabled: true,
            snow_mode: SnowMode::Auto,
        }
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

#[derive(Clone)]
struct ZipEntryInfo {
    path: String,
    size_kb: f64,
    is_dir: bool,
}

struct ZipViewerState {
    title: String,
    entries: Vec<ZipEntryInfo>,
    search: String,
    opened_at: Instant,
}

#[derive(Clone)]
struct SnowFlake {
    x: f32,
    y: f32,
    radius: f32,
    speed_y: f32,
    sway_amp: f32,
    sway_freq: f32,
    phase: f32,
    alpha: u8,
}

impl SnowFlake {
    fn generate_field(count: usize) -> Vec<Self> {
        let mut seed: u64 = 0x5A7E_BA11_2026_1207;
        let mut next_f32 = || -> f32 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed & 0x00FF_FFFF) as f32 / 16_777_215.0
        };

        (0..count)
            .map(|_| {
                let depth = next_f32(); // 0.0 (дальний план) .. 1.0 (ближний план)
                Self {
                    x: next_f32() * 1400.0,
                    y: next_f32() * 900.0,
                    radius: 1.4 + depth * 2.3,
                    speed_y: 22.0 + depth * 38.0,
                    sway_amp: 8.0 + depth * 16.0,
                    sway_freq: 0.9 + next_f32() * 1.4,
                    phase: next_f32() * PI * 2.0,
                    alpha: (85.0 + depth * 115.0) as u8,
                }
            })
            .collect()
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum ActiveView {
    Main,
    AddProfile,
    Settings,
}

#[derive(Debug, PartialEq, Eq)]
enum BackupOutcome {
    Created,
    Unchanged,
}

struct SaveVaultApp {
    data_dir: PathBuf,
    settings: AppSettings,
    profiles: Vec<Profile>,
    selected_idx: Option<usize>,
    active_view: ActiveView,
    view_changed_at: Instant,
    new_profile_name: String,
    new_profile_path: Option<PathBuf>,
    new_profile_size_mb: Option<f64>,
    comment_input: String,
    backups: Vec<BackupMeta>,
    status_msg: Option<(String, bool)>,
    status_shown_at: Option<Instant>,
    last_backup_flash: Option<Instant>,
    backup_rx: Option<Receiver<Result<BackupOutcome, String>>>,
    backup_job: Option<(String, String, bool)>,
    guardian: guardian::State,
    backup_progress: Option<Arc<(AtomicUsize, AtomicUsize, AtomicUsize)>>,
    integrity: integrity::VerifyState,
    show_whats_new: bool,
    whats_new_opened_at: Instant,
    update_rx: Option<Receiver<Option<GithubRelease>>>,
    latest_release: Option<GithubRelease>,
    zip_viewer: Option<ZipViewerState>,
    snow_flakes: Vec<SnowFlake>,
    last_frame_time: Option<Instant>,
    elapsed_time: f32,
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

        let now = Instant::now();
        let guardian = guardian::State::load(&data_dir);
        let mut app = Self {
            data_dir,
            settings: AppSettings::default(),
            profiles: Vec::new(),
            selected_idx: None,
            active_view: ActiveView::Main,
            view_changed_at: now,
            new_profile_name: String::new(),
            new_profile_path: None,
            new_profile_size_mb: None,
            comment_input: String::new(),
            backups: Vec::new(),
            status_msg: None,
            status_shown_at: None,
            last_backup_flash: None,
            backup_rx: None,
            backup_job: None,
            guardian,
            backup_progress: None,
            integrity: integrity::VerifyState::default(),
            show_whats_new: false,
            whats_new_opened_at: now,
            update_rx: None,
            latest_release: None,
            zip_viewer: None,
            snow_flakes: SnowFlake::generate_field(70),
            last_frame_time: None,
            elapsed_time: 0.0,
        };

        app.load_settings();
        app.show_whats_new = app.settings.last_seen_version != CURRENT_VERSION;
        app.whats_new_opened_at = Instant::now();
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

    fn is_snow_active(&self) -> bool {
        match self.settings.snow_mode {
            SnowMode::On => true,
            SnowMode::Off => false,
            SnowMode::Auto => {
                let now = Local::now();
                let m = now.month();
                let d = now.day();
                (m == 12 && d >= 15) || (m == 1 && d <= 15)
            }
        }
    }

    fn anim_factor(&self, started_at: Instant, duration_sec: f32) -> f32 {
        if !self.settings.animations_enabled {
            return 1.0;
        }
        let t = (started_at.elapsed().as_secs_f32() / duration_sec).clamp(0.0, 1.0);
        // Smoothstep ease-out
        t * t * (3.0 - 2.0 * t)
    }

    fn switch_view(&mut self, view: ActiveView) {
        if self.active_view != view {
            self.active_view = view;
            self.view_changed_at = Instant::now();
        }
    }

    fn custom_path_for(&self, kind: SoundKind) -> &str {
        match kind {
            SoundKind::Success => &self.settings.custom_sound_success,
            SoundKind::Error => &self.settings.custom_sound_error,
            SoundKind::Delete => &self.settings.custom_sound_delete,
            SoundKind::Notify => &self.settings.custom_sound_notify,
        }
    }

    fn play_sound(&self, kind: SoundKind) {
        if self.settings.sound_enabled {
            trigger_sound(kind, self.custom_path_for(kind));
        }
    }

    fn preview_sound(&self, kind: SoundKind) {
        trigger_sound(kind, self.custom_path_for(kind));
    }

    fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_msg = Some((msg.into(), is_err));
        self.status_shown_at = Some(Instant::now());
        if is_err {
            self.play_sound(SoundKind::Error);
        }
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
            if let Err(err) = write_json_atomic(&self.settings_file(), &json) {
                eprintln!("Failed to save settings: {err}");
            }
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
            if let Err(err) = write_json_atomic(&self.profiles_file(), &json) {
                eprintln!("Failed to save profiles: {err}");
            }
        }
    }

    fn export_profiles(&mut self) {
        let t = get_texts(self.settings.language);
        let Some(mut path) = rfd::FileDialog::new()
            .set_file_name("savevault_profiles.json")
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };

        if path.extension().is_none() {
            path.set_extension("json");
        }

        match serde_json::to_string_pretty(&self.profiles) {
            Ok(json) => match write_json_atomic(&path, &json) {
                Ok(()) => {
                    self.set_status(t.profiles_exported, false);
                    self.play_sound(SoundKind::Notify);
                }
                Err(e) => {
                    self.set_status(format!("Error: {e}"), true);
                }
            },
            Err(e) => {
                self.set_status(format!("Error: {e}"), true);
            }
        }
    }

    fn import_profiles(&mut self) {
        let t = get_texts(self.settings.language);
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return;
        };

        let raw = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(e) => {
                self.set_status(format!("Error: {e}"), true);
                return;
            }
        };

        let incoming: Vec<Profile> = match serde_json::from_str(&raw) {
            Ok(list) => list,
            Err(_) => {
                self.set_status(t.profiles_import_err, true);
                return;
            }
        };

        let base_ts = Local::now().timestamp_millis();
        let mut added = 0usize;
        let mut skipped = 0usize;

        for item in incoming {
            let name = item.name.trim().to_string();
            let target_path = item.target_path.trim().to_string();
            if name.is_empty() || target_path.is_empty() {
                skipped += 1;
                continue;
            }

            let exists = self
                .profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&name) && p.target_path == target_path);

            if exists {
                skipped += 1;
            } else {
                self.profiles.push(Profile {
                    id: format!("prof_{}_{}", base_ts, added),
                    name,
                    target_path,
                });
                added += 1;
            }
        }

        if added > 0 {
            self.save_profiles();
            if self.selected_idx.is_none() {
                self.selected_idx = Some(0);
                self.refresh_backups();
            }
        }

        self.set_status((t.profiles_imported)(added, skipped), false);
        self.play_sound(SoundKind::Success);
    }

    fn export_profile_pack(&mut self, profile: &Profile) {
        let t = get_texts(self.settings.language);
        let safe_name: String = profile
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let default_filename = format!("{safe_name}.svpack");

        let Some(mut out_path) = rfd::FileDialog::new()
            .set_file_name(&default_filename)
            .add_filter("SaveVault Pack", &["svpack", "zip"])
            .save_file()
        else {
            return;
        };

        if out_path.extension().is_none() {
            out_path.set_extension("svpack");
        }

        let res: Result<(), String> = (|| {
            let file = File::create(&out_path).map_err(|e| e.to_string())?;
            let writer = BufWriter::with_capacity(512 * 1024, file);
            let mut zip = ZipWriter::new(writer);

            let stored_opts =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            let json_opts = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .compression_level(Some(1));

            let prof_json = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
            zip.start_file("profile.json", json_opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(prof_json.as_bytes())
                .map_err(|e| e.to_string())?;

            let prof_dir = self.data_dir.join("backups").join(&profile.id);
            if prof_dir.exists() {
                let _ = zip.add_directory("snapshots/", stored_opts);
                for entry in fs::read_dir(&prof_dir).map_err(|e| e.to_string())? {
                    let entry = entry.map_err(|e| e.to_string())?;
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                    if ext != "zip" && ext != "json" {
                        continue;
                    }
                    let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    let opts = if ext == "zip" { stored_opts } else { json_opts };
                    zip.start_file(format!("snapshots/{fname}"), opts)
                        .map_err(|e| e.to_string())?;
                    let f = File::open(&path).map_err(|e| e.to_string())?;
                    let mut reader = BufReader::with_capacity(256 * 1024, f);
                    io::copy(&mut reader, &mut zip).map_err(|e| e.to_string())?;
                }
            }

            let mut finished = zip.finish().map_err(|e| e.to_string())?;
            finished.flush().map_err(|e| e.to_string())?;
            Ok(())
        })();

        match res {
            Ok(()) => {
                self.set_status(t.pack_exported, false);
                self.play_sound(SoundKind::Notify);
            }
            Err(e) => {
                self.set_status(format!("Error: {e}"), true);
            }
        }
    }

    fn import_profile_pack(&mut self) {
        if self.integrity.running() || self.backup_rx.is_some() { return; }
        self.integrity.invalidate();
        let t = get_texts(self.settings.language);
        let Some(pack_path) = rfd::FileDialog::new()
            .add_filter("SaveVault Pack", &["svpack", "zip"])
            .pick_file()
        else {
            return;
        };

        let res: Result<(String, usize), String> = (|| {
            let file = File::open(&pack_path).map_err(|e| e.to_string())?;
            let reader = BufReader::with_capacity(256 * 1024, file);
            let mut archive = ZipArchive::new(reader).map_err(|_| t.pack_import_err.to_string())?;

            let mut incoming_profile: Profile = {
                let mut prof_entry = archive
                    .by_name("profile.json")
                    .map_err(|_| t.pack_import_err.to_string())?;
                let mut raw = String::new();
                io::Read::read_to_string(&mut prof_entry, &mut raw)
                    .map_err(|_| t.pack_import_err.to_string())?;
                serde_json::from_str(&raw).map_err(|_| t.pack_import_err.to_string())?
            };

            let name = incoming_profile.name.trim().to_string();
            let target_path = incoming_profile.target_path.trim().to_string();
            if name.is_empty() || target_path.is_empty() {
                return Err(t.pack_import_err.to_string());
            }

            let new_id = format!("prof_{}", Local::now().timestamp_millis());
            incoming_profile.id = new_id.clone();
            incoming_profile.name = name.clone();
            incoming_profile.target_path = target_path;

            let dest_dir = self.data_dir.join("backups").join(&new_id);
            fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;

            let mut snap_zips = 0usize;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                if entry.is_dir() {
                    continue;
                }
                let entry_name = entry.name().replace('\\', "/");
                if !entry_name.starts_with("snapshots/") {
                    continue;
                }
                let Some(file_name) = Path::new(&entry_name).file_name().and_then(|s| s.to_str())
                else {
                    continue;
                };
                let ext = Path::new(file_name)
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if ext != "zip" && ext != "json" {
                    continue;
                }

                let out_file_path = dest_dir.join(file_name);
                let mut out_file = File::create(&out_file_path).map_err(|e| e.to_string())?;
                io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
                out_file.flush().map_err(|e| e.to_string())?;

                if ext == "zip" {
                    snap_zips += 1;
                }
            }

            if let Ok(entries) = fs::read_dir(&dest_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("json") {
                        if let Ok(raw_meta) = fs::read_to_string(&p) {
                            if let Ok(mut meta) = serde_json::from_str::<BackupMeta>(&raw_meta) {
                                meta.zip_path = p.with_extension("zip").to_string_lossy().to_string();
                                if let Ok(updated) = serde_json::to_string_pretty(&meta) {
                                    if let Err(err) = write_json_atomic(&p, &updated) {
                                        eprintln!("Failed to update imported backup metadata: {err}");
                                    }
                                }
                            }
                        }
                    }
                }
            }

            self.profiles.push(incoming_profile);
            self.save_profiles();
            let last_idx = self.profiles.len() - 1;
            self.select_profile(last_idx);

            Ok((name, snap_zips))
        })();

        match res {
            Ok((name, snaps)) => {
                self.set_status((t.pack_imported)(&name, snaps), false);
                self.play_sound(SoundKind::Success);
            }
            Err(e) => {
                self.set_status(e, true);
            }
        }
    }

    fn select_profile(&mut self, idx: usize) {
        if idx < self.profiles.len() {
            if self.selected_idx != Some(idx) || self.active_view != ActiveView::Main {
                self.view_changed_at = Instant::now();
            }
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

    fn start_backup_async(&mut self, ctx: &egui::Context, profile: Profile, comment: String, automatic: bool) {
        if self.backup_rx.is_some() || self.integrity.running() {
            return;
        }
        self.integrity.invalidate();

        let t = get_texts(self.settings.language);
        let data_dir = self.data_dir.clone();
        let default_comment = if automatic { "Guardian".to_string() } else { t.default_comment.to_string() };
        let max_backups = self.settings.max_backups_per_profile;
        let max_folder_mb = self.settings.max_folder_size_mb;
        let folder_too_large = t.folder_too_large;
        let smart_backup = automatic || (self.settings.smart_backup_enabled && comment.trim().is_empty());
        let compression_mode = self.settings.compression_mode;
        let ignore_patterns = Self::parse_ignore_patterns(&self.settings.ignore_patterns);
        let ctx_clone = ctx.clone();

        let progress = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)));
        let progress_worker = Arc::clone(&progress);
        self.backup_progress = Some(progress);

        let (tx, rx) = mpsc::channel();
        self.backup_rx = Some(rx);
        self.backup_job = Some((profile.id.clone(), profile.name.clone(), automatic));

        thread::spawn(move || {
            let res = (|| {
                let target = Path::new(&profile.target_path);
                if automatic {
                    guardian::check_source(&data_dir, &profile, max_folder_mb)?;
                } else {
                    if !target.exists() {
                        return Err(format!("Path not found: {}", profile.target_path));
                    }
                    if max_folder_mb > 0 {
                        let size_mb = Self::calculate_path_size(target) / (1024 * 1024);
                        if size_mb > max_folder_mb {
                            return Err(folder_too_large(size_mb, max_folder_mb));
                        }
                    }
                }
                let _pending = guardian::pending(&data_dir, &profile)?;
                Self::perform_backup_job(
                &data_dir,
                &profile,
                &comment,
                &default_comment,
                max_backups,
                compression_mode,
                &ignore_patterns,
                smart_backup,
                automatic,
                Some(&progress_worker),
                Some(&ctx_clone),
                )
            })();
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
        smart_backup: bool,
        verify_source: bool,
        progress: Option<&Arc<(AtomicUsize, AtomicUsize, AtomicUsize)>>,
        ctx: Option<&egui::Context>,
    ) -> Result<BackupOutcome, String> {
        let target = Path::new(&profile.target_path);
        if !target.exists() {
            return Err(format!("Path not found: {}", profile.target_path));
        }

        let prof_dir = data_dir.join("backups").join(&profile.id);
        fs::create_dir_all(&prof_dir).map_err(|e| e.to_string())?;
        if target.is_dir() && prof_dir.canonicalize().map_err(|e| e.to_string())?
            .starts_with(target.canonicalize().map_err(|e| e.to_string())?) {
            return Err("The backup destination is inside the source directory".into());
        }

        if smart_backup && comment.trim().is_empty() {
            if let Some(prog) = progress {
                prog.2.store(1, Ordering::Relaxed);
            }
            if let Some(c) = ctx { c.request_repaint(); }
            if smart_backup::same_as_latest(&prof_dir, target, |rel, name, is_dir| {
                Self::is_ignored(rel, name, is_dir, ignore_patterns)
            }) {
                return Ok(BackupOutcome::Unchanged);
            }
            if let Some(prog) = progress {
                prog.2.store(0, Ordering::Relaxed);
            }
        }

        if let Some(prog) = progress {
            let total = Self::count_files(target, target, ignore_patterns);
            prog.1.store(total, Ordering::Relaxed);
            if let Some(c) = ctx {
                c.request_repaint();
            }
        }

        let now = Local::now();
        let stamp = now.format("%Y-%m-%d_%H-%M-%S%.9f");
        let pretty_time = now.format("%d.%m.%Y %H:%M:%S").to_string();
        let mut staged = atomic_backup::stage(&prof_dir)?;
        let unique = staged.path().file_stem().unwrap_or_default().to_string_lossy();
        let zip_path = prof_dir.join(format!("{stamp}_{unique}.zip"));

        let writer = BufWriter::with_capacity(512 * 1024, staged.as_file_mut());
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
        drop(finished_writer);
        if let Some(prog) = progress { prog.2.store(2, Ordering::Relaxed); }
        if let Some(c) = ctx { c.request_repaint(); }
        atomic_backup::seal(&staged)?;
        if verify_source {
            // A game may still be writing to the save. Do not publish a snapshot
            // which no longer matches its source; retry on the next scheduled check.
            guardian::check_source(data_dir, profile, 0)?;
            if !smart_backup::matches_source(staged.path(), target, |rel, name, is_dir| {
                Self::is_ignored(rel, name, is_dir, ignore_patterns)
            }).unwrap_or(false) {
                return Err("Guardian: source changed during the backup; will retry on the next check".into());
            }
        }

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
        atomic_backup::publish(staged, &zip_path, &meta_json)?;

        Self::enforce_backup_limit(&prof_dir, max_backups);
        Ok(BackupOutcome::Created)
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
        progress: Option<&Arc<(AtomicUsize, AtomicUsize, AtomicUsize)>>,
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
                    zip.add_directory(format!("{rel_str}/"), options).map_err(|e| e.to_string())?;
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
                    if let Err(err) = write_json_atomic(&meta_path, &updated) {
                        self.set_status(format!("Error: {err}"), true);
                        return;
                    }
                }
                self.refresh_backups();
                self.play_sound(SoundKind::Notify);
            }
        }
    }

    fn open_zip_viewer(&mut self, zip_path_str: &str, comment: &str) {
        let t = get_texts(self.settings.language);
        let Ok(file) = File::open(zip_path_str) else {
            self.set_status(t.zip_open_error, true);
            return;
        };
        let reader = BufReader::new(file);
        let Ok(mut archive) = ZipArchive::new(reader) else {
            self.set_status(t.zip_read_error, true);
            return;
        };

        let mut entries = Vec::with_capacity(archive.len());
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                let size_kb = (entry.size() as f64 / 1024.0 * 10.0).round() / 10.0;
                entries.push(ZipEntryInfo {
                    path: entry.name().to_string(),
                    size_kb,
                    is_dir: entry.is_dir(),
                });
            }
        }

        self.zip_viewer = Some(ZipViewerState {
            title: comment.to_string(),
            entries,
            search: String::new(),
            opened_at: Instant::now(),
        });
        self.play_sound(SoundKind::Notify);
    }

    fn restore_backup(&mut self, zip_path_str: &str) {
        if self.integrity.running() { return; }
        self.integrity.invalidate();
        let t = get_texts(self.settings.language);
        let Some(idx) = self.selected_idx else { return };
        let Some(profile) = self.profiles.get(idx).cloned() else { return };

        // 1. Открываем и валидируем архив ДО любых изменений целевой папки.
        let archive_file = match File::open(zip_path_str) {
            Ok(f) => f,
            Err(e) => {
                self.set_status(format!("Error: {e}"), true);
                self.play_sound(SoundKind::Error);
                return;
            }
        };
        let reader = BufReader::with_capacity(256 * 1024, archive_file);
        let mut archive = match ZipArchive::new(reader) {
            Ok(a) if !a.is_empty() => a,
            Ok(_) => {
                self.set_status("Error: empty backup archive", true);
                self.play_sound(SoundKind::Error);
                return;
            }
            Err(e) => {
                self.set_status(format!("Error: {e}"), true);
                self.play_sound(SoundKind::Error);
                return;
            }
        };

        // 2. Страховочный автобэкап с проверкой результата.
        if self.settings.auto_backup_on_restore {
            if let Err(e) = Self::perform_backup_job(
                &self.data_dir,
                &profile,
                t.auto_safety_comment,
                t.default_comment,
                self.settings.max_backups_per_profile,
                self.settings.compression_mode,
                &[],
                false,
                false,
                None,
                None,
            ) {
                self.set_status(format!("Safety backup failed: {e}"), true);
                self.play_sound(SoundKind::Error);
                return;
            }
        }

        // 3. Распаковка во временную папку рядом с target и безопасная замена.
        let target = Path::new(&profile.target_path);
        let parent = target.parent().unwrap_or_else(|| Path::new("."));
        let _ = fs::create_dir_all(parent);
        let stage_dir = parent.join(format!(
            ".savevault_restore_stage_{}_{}",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        if let Err(e) = fs::create_dir_all(&stage_dir) {
            self.set_status(format!("Error: {e}"), true);
            self.play_sound(SoundKind::Error);
            return;
        }
        if let Err(e) = archive.extract(&stage_dir) {
            let _ = fs::remove_dir_all(&stage_dir);
            self.set_status(format!("Error: {e}"), true);
            self.play_sound(SoundKind::Error);
            return;
        }

        let backup_old = parent.join(format!(
            ".savevault_restore_old_{}_{}",
            std::process::id(),
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let had_old = target.exists();
        if had_old {
            if let Err(e) = fs::rename(target, &backup_old) {
                let _ = fs::remove_dir_all(&stage_dir);
                self.set_status(format!("Error: {e}"), true);
                self.play_sound(SoundKind::Error);
                return;
            }
        }

        if let Err(e) = fs::rename(&stage_dir, target) {
            if had_old {
                let _ = fs::rename(&backup_old, target);
            }
            let _ = fs::remove_dir_all(&stage_dir);
            self.set_status(format!("Error: {e}"), true);
            self.play_sound(SoundKind::Error);
            return;
        }

        if had_old {
            let _ = fs::remove_dir_all(&backup_old);
        }

        self.refresh_backups();
        self.set_status(t.restored_ok, false);
        self.play_sound(SoundKind::Success);
    }

    fn delete_backup(&mut self, zip_path_str: &str) {
        if self.integrity.running() { return; }
        self.integrity.invalidate();
        let t = get_texts(self.settings.language);
        let zip_path = Path::new(zip_path_str);
        let meta_path = zip_path.with_extension("json");
        let _ = fs::remove_file(zip_path);
        let _ = fs::remove_file(meta_path);
        self.refresh_backups();
        self.set_status(t.snapshot_deleted, false);
        self.play_sound(SoundKind::Delete);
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

        let now = Instant::now();
        let dt = self
            .last_frame_time
            .map(|prev| now.duration_since(prev).as_secs_f32().min(0.05))
            .unwrap_or(0.016);
        self.last_frame_time = Some(now);
        self.elapsed_time += dt;

        let mut needs_continuous_repaint = false;

        if let Some(rx) = &self.update_rx {
            if let Ok(rel) = rx.try_recv() {
                self.latest_release = rel;
                self.update_rx = None;
            }
        }

        if let Some(rx) = &self.backup_rx {
            let result = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("Backup worker stopped unexpectedly".into())),
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.backup_rx = None;
                self.backup_progress = None;
                let (id, name, automatic) = self.backup_job.take().unwrap_or_default();
                let (outcome, detail) = match &result {
                    Ok(BackupOutcome::Created) => (guardian::Outcome::Created, String::new()),
                    Ok(BackupOutcome::Unchanged) => (guardian::Outcome::Unchanged, String::new()),
                    Err(e) => (guardian::Outcome::Failed, e.clone()),
                };
                self.guardian.record(&self.data_dir, name.clone(), automatic, outcome, detail);
                if automatic { self.guardian.finished(&id, &self.settings.guardian); }
                let prefix = if automatic { format!("Guardian · {name}: ") } else { String::new() };
                let quiet = automatic && outcome == guardian::Outcome::Unchanged;
                match result {
                    Ok(BackupOutcome::Created) => {
                        if !automatic { self.comment_input.clear(); }
                        self.refresh_backups();
                        self.set_status(format!("{prefix}{}", t.backup_created), false);
                        self.play_sound(SoundKind::Success);
                        self.last_backup_flash = Some(Instant::now());
                    }
                    Ok(BackupOutcome::Unchanged) => {
                        if !quiet {
                            self.set_status(t.smart_skipped, false);
                            self.play_sound(SoundKind::Notify);
                        }
                    }
                    Err(e) => {
                        self.set_status(format!("{prefix}{e}"), true);
                    }
                }
                if !quiet && self.settings.notify_on_complete {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                        egui::UserAttentionType::Informational,
                    ));
                }
            }
        }

        self.integrity.poll(ctx);
        self.guardian.poll_recovery();
        let idle = self.backup_rx.is_none() && !self.integrity.running() && !self.guardian.recovery_running() && !self.show_whats_new;
        if let Some(id) = self.guardian.next(ctx, &self.settings.guardian, &self.profiles, idle) {
            if let Some(profile) = self.profiles.iter().find(|p| p.id == id).cloned() {
                self.start_backup_async(ctx, profile, String::new(), true);
            }
        }
        let is_archiving = self.backup_rx.is_some();
        if is_archiving {
            needs_continuous_repaint = true;
        }

        let backup_phase = self.backup_progress.as_ref().map(|p| p.2.load(Ordering::Relaxed)).unwrap_or(0);
        let progress_vals = self.backup_progress.as_ref().map(|p| {
            (
                p.0.load(Ordering::Relaxed),
                p.1.load(Ordering::Relaxed),
            )
        });

        let view_alpha = self.anim_factor(self.view_changed_at, 0.16);
        if view_alpha < 1.0 {
            needs_continuous_repaint = true;
        }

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
                    self.switch_view(ActiveView::AddProfile);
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
                    self.switch_view(ActiveView::Settings);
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
                                if ui.add_enabled(!is_archiving && !self.integrity.running(), egui::Button::new("X").min_size(egui::vec2(28.0, 30.0))).clicked() {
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
                    self.integrity.invalidate();
                    let removed = self.profiles.remove(i);
                    self.settings.guardian.remove(&removed.id);
                    self.save_settings();
                    let _ = fs::remove_dir_all(self.data_dir.join("backups").join(&removed.id));
                    self.save_profiles();
                    self.play_sound(SoundKind::Delete);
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
            ui.set_opacity(view_alpha);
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
                let banner_alpha = self
                    .status_shown_at
                    .map(|ts| self.anim_factor(ts, 0.18))
                    .unwrap_or(1.0);
                if banner_alpha < 1.0 {
                    needs_continuous_repaint = true;
                }

                let color = if is_err {
                    egui::Color32::from_rgb(248, 113, 113)
                } else {
                    egui::Color32::from_rgb(74, 222, 128)
                };
                ui.scope(|ui| {
                    ui.set_opacity(banner_alpha);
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
                });
                ui.add_space(8.0);
            }

            if self.guardian.has_interrupted() && self.active_view != ActiveView::Settings {
                if ui.button(match self.settings.language {
                    Language::Ru => "Guardian: отчёт о возможном сбое",
                    Language::Uk => "Guardian: звіт про можливий збій",
                    _ => "Guardian: recovery report",
                }).clicked() { self.switch_view(ActiveView::Settings); }
            }
            if let Some((_, name, true)) = &self.backup_job {
                ui.horizontal(|ui| { ui.spinner(); ui.label(format!("Guardian · {name}")); });
            }
            self.integrity.show(ui, ctx, &self.data_dir.join("backups"), self.settings.language, !is_archiving);
            ui.add_space(8.0);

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

                                let path_text =
                                    match (&self.new_profile_path, self.new_profile_size_mb) {
                                        (Some(p), Some(mb)) => {
                                            format!("{} ({} MB)", p.display(), mb)
                                        }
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
                                            self.set_status(t.profile_created, false);
                                            self.play_sound(SoundKind::Success);
                                        } else {
                                            self.set_status(t.fill_all_fields, true);
                                        }
                                    } else {
                                        self.set_status(t.fill_all_fields, true);
                                    }
                                }

                                if ui
                                    .add_sized([100.0, 32.0], egui::Button::new(t.cancel))
                                    .clicked()
                                {
                                    self.switch_view(ActiveView::Main);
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
                                self.switch_view(ActiveView::Main);
                            }
                        });

                        ui.add_space(12.0);

                        // Экспорт и импорт профилей (JSON) и пакетов со снапшотами (.svpack)
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.profiles_io_label).strong());
                                ui.label(egui::RichText::new(t.profiles_io_hint).small().weak());
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add_enabled(
                                            !self.profiles.is_empty(),
                                            egui::Button::new(t.export_profiles_btn)
                                                .fill(egui::Color32::from_rgb(37, 99, 235))
                                                .min_size(egui::vec2(125.0, 32.0)),
                                        )
                                        .clicked()
                                    {
                                        self.export_profiles();
                                    }

                                    if ui
                                        .add_sized(
                                            [125.0, 32.0],
                                            egui::Button::new(t.import_profiles_btn),
                                        )
                                        .clicked()
                                    {
                                        self.import_profiles();
                                    }

                                    let active_prof =
                                        self.selected_idx.and_then(|i| self.profiles.get(i)).cloned();
                                    if ui
                                        .add_enabled(
                                            active_prof.is_some(),
                                            egui::Button::new(t.export_pack_btn)
                                                .fill(egui::Color32::from_rgb(22, 163, 74))
                                                .min_size(egui::vec2(135.0, 32.0)),
                                        )
                                        .clicked()
                                    {
                                        if let Some(prof) = active_prof {
                                            self.export_profile_pack(&prof);
                                        }
                                    }

                                    if ui
                                        .add_enabled(
                                            !is_archiving && !self.integrity.running(),
                                            egui::Button::new(t.import_pack_btn).min_size(egui::vec2(135.0, 32.0)),
                                        )
                                        .clicked()
                                    {
                                        self.import_profile_pack();
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Анимации и сезонный снег
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.visuals_label).strong());
                                ui.add_space(4.0);
                                if ui
                                    .checkbox(
                                        &mut self.settings.animations_enabled,
                                        t.animations_checkbox,
                                    )
                                    .changed()
                                {
                                    self.save_settings();
                                }

                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(egui::RichText::new(t.snow_label).small());
                                    let modes = [
                                        (SnowMode::Auto, t.snow_auto),
                                        (SnowMode::On, t.snow_on),
                                        (SnowMode::Off, t.snow_off),
                                    ];
                                    for (mode_val, label) in modes {
                                        let active = self.settings.snow_mode == mode_val;
                                        let fill = if active {
                                            egui::Color32::from_rgb(37, 99, 235)
                                        } else {
                                            egui::Color32::from_rgb(36, 41, 54)
                                        };
                                        if ui
                                            .add_sized(
                                                [145.0, 28.0],
                                                egui::Button::new(label).fill(fill),
                                            )
                                            .clicked()
                                        {
                                            self.settings.snow_mode = mode_val;
                                            self.save_settings();
                                        }
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Звуки и уведомления
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(t.sound_notify_label).strong());
                                ui.add_space(4.0);
                                if ui
                                    .checkbox(
                                        &mut self.settings.sound_enabled,
                                        t.sound_enabled_checkbox,
                                    )
                                    .changed()
                                {
                                    self.save_settings();
                                }

                                ui.add_space(4.0);
                                ui.add_enabled_ui(self.settings.sound_enabled, |ui| {
                                    self.render_sound_row(ui, SoundKind::Success, t.snd_success_label, &t);
                                    self.render_sound_row(ui, SoundKind::Error, t.snd_error_label, &t);
                                    self.render_sound_row(ui, SoundKind::Delete, t.snd_delete_label, &t);
                                    self.render_sound_row(ui, SoundKind::Notify, t.snd_notify_label, &t);
                                });

                                ui.add_space(6.0);
                                if ui
                                    .checkbox(
                                        &mut self.settings.notify_on_complete,
                                        t.notify_taskbar_checkbox,
                                    )
                                    .changed()
                                {
                                    self.save_settings();
                                }
                            });

                        ui.add_space(10.0);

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
                                ui.separator();
                                if ui.checkbox(&mut self.settings.smart_backup_enabled, t.smart_enabled).changed() {
                                    self.save_settings();
                                }
                                ui.label(egui::RichText::new(t.smart_hint).small().weak());
                            });

                        ui.add_space(10.0);

                        // Guardian: scheduled backups, activity and crash report.
                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(14.0)
                            .show(ui, |ui| {
                                if self.guardian.show(ui, ctx, self.settings.language, &mut self.settings.guardian,
                                    &self.profiles, is_archiving || self.integrity.running(), &self.data_dir) {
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
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.heading(&profile.name);
                                if self.settings.guardian.enabled(&profile.id) {
                                    ui.label(egui::RichText::new("Guardian ●").small().color(egui::Color32::LIGHT_GREEN));
                                }
                                ui.label(egui::RichText::new(&profile.target_path).small().weak());
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            !is_archiving && !self.integrity.running(),
                                            egui::Button::new(t.export_pack_btn)
                                                .min_size(egui::vec2(125.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        self.export_profile_pack(&profile);
                                    }
                                },
                            );
                        });
                        ui.add_space(12.0);

                        egui::Frame::group(ui.style())
                            .fill(egui::Color32::from_rgb(27, 31, 40))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_enabled(
                                        !is_archiving && !self.integrity.running(),
                                        egui::TextEdit::singleline(&mut self.comment_input)
                                            .hint_text(t.comment_hint)
                                            .desired_width(280.0),
                                    );

                                    let btn_label = if is_archiving {
                                        match progress_vals {
                                            _ if backup_phase == 1 => t.smart_comparing.to_string(),
                                            _ if backup_phase == 2 => t.smart_sealing.to_string(),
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
                                            !is_archiving && !self.integrity.running(),
                                            egui::Button::new(btn_label)
                                                .fill(egui::Color32::from_rgb(37, 99, 235))
                                                .min_size(egui::vec2(155.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        let comment = self.comment_input.clone();
                                        self.start_backup_async(ctx, profile.clone(), comment, false);
                                    }

                                    if ui
                                        .add_sized([115.0, 30.0], egui::Button::new(t.open_folder))
                                        .clicked()
                                    {
                                        Self::open_in_explorer(Path::new(&profile.target_path));
                                    }
                                });

                                if is_archiving && backup_phase != 0 {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(if backup_phase == 1 { t.smart_comparing } else { t.smart_sealing });
                                    });
                                } else if is_archiving {
                                    if let Some((done, total)) = progress_vals {
                                        if total > 0 {
                                            ui.add_space(6.0);
                                            let target_frac =
                                                (done as f32 / total as f32).clamp(0.0, 1.0);
                                            let smooth_frac = if self.settings.animations_enabled {
                                                ctx.animate_value_with_time(
                                                    egui::Id::new("backup_progress_smooth"),
                                                    target_frac,
                                                    0.18,
                                                )
                                            } else {
                                                target_frac
                                            };
                                            ui.add(
                                                egui::ProgressBar::new(smooth_frac)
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

                        let mut view_target: Option<(String, String)> = None;
                        let mut pin_target: Option<String> = None;
                        let mut restore_target: Option<String> = None;
                        let mut delete_target: Option<String> = None;

                        let flash_ratio = self
                            .last_backup_flash
                            .and_then(|ts| {
                                if !self.settings.animations_enabled {
                                    return None;
                                }
                                let el = ts.elapsed().as_secs_f32();
                                if el < 1.2 {
                                    needs_continuous_repaint = true;
                                    Some(1.0 - (el / 1.2))
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0.0);

                        let first_unpinned_idx = self.backups.iter().position(|b| !b.pinned);

                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if self.backups.is_empty() {
                                ui.add_space(20.0);
                                ui.label(egui::RichText::new(t.no_snapshots).weak());
                            } else {
                                for (idx, b) in self.backups.iter().enumerate() {
                                    ui.push_id(&b.zip_path, |ui| {
                                        let card_fill = if Some(idx) == first_unpinned_idx
                                            && flash_ratio > 0.0
                                        {
                                            egui::Color32::from_rgb(
                                                (28.0 + 18.0 * flash_ratio) as u8,
                                                (32.0 + 58.0 * flash_ratio) as u8,
                                                (42.0 + 68.0 * flash_ratio) as u8,
                                            )
                                        } else {
                                            egui::Color32::from_rgb(28, 32, 42)
                                        };

                                        egui::Frame::group(ui.style())
                                            .fill(card_fill)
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
                                                        self.integrity.badge(ui, Path::new(&b.zip_path), self.settings.language);
                                                    });

                                                    if ui
                                                        .add_enabled(
                                                            !is_archiving && !self.integrity.running(),
                                                            egui::Button::new(t.files_btn)
                                                                .fill(egui::Color32::from_rgb(
                                                                    55, 65, 81,
                                                                ))
                                                                .min_size(egui::vec2(75.0, 30.0)),
                                                        )
                                                        .clicked()
                                                    {
                                                        view_target = Some((
                                                            b.zip_path.clone(),
                                                            b.comment.clone(),
                                                        ));
                                                    }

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
                                                            !is_archiving && !self.integrity.running(),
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
                                                            !is_archiving && !self.integrity.running(),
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
                                                            !is_archiving && !self.integrity.running(),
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

                        if let Some((zp, comment)) = view_target {
                            self.open_zip_viewer(&zp, &comment);
                        }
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

        // Модальное окно «Что нового»
        if self.show_whats_new {
            let modal_alpha = self.anim_factor(self.whats_new_opened_at, 0.18);
            if modal_alpha < 1.0 {
                needs_continuous_repaint = true;
            }
            let mut close_modal = false;
            egui::Window::new(t.whats_new_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_opacity(modal_alpha);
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

        // Модальное окно просмотра содержимого ZIP
        if let Some(viewer) = &mut self.zip_viewer {
            let modal_alpha = if self.settings.animations_enabled {
                let raw = (viewer.opened_at.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0);
                raw * raw * (3.0 - 2.0 * raw)
            } else {
                1.0
            };
            if modal_alpha < 1.0 {
                needs_continuous_repaint = true;
            }

            let mut close_viewer = false;
            egui::Window::new(format!("{} — {}", t.zip_viewer_title, viewer.title))
                .collapsible(false)
                .resizable(true)
                .default_size([560.0, 420.0])
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_opacity(modal_alpha);
                    ui.horizontal_wrapped(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut viewer.search)
                                .hint_text(t.zip_search_hint)
                                .desired_width(250.0),
                        );
                        if ui.add_enabled(!viewer.search.is_empty(), egui::Button::new(t.zip_clear_search)).clicked() {
                            viewer.search.clear();
                        }
                    });

                    // Calculate after processing input so the counter and list update immediately.
                    let query = viewer.search.trim().to_lowercase();
                    let matches: Vec<_> = viewer.entries.iter()
                        .filter(|item| query.is_empty() || item.path.to_lowercase().contains(&query))
                        .collect();
                    ui.label(
                        egui::RichText::new(format!("{}/{}", matches.len(), viewer.entries.len()))
                            .small()
                            .weak(),
                    );
                    if matches.is_empty() {
                        ui.label(t.zip_empty_results);
                    }
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical()
                        .max_height(310.0)
                        .show(ui, |ui| {
                            for item in matches {
                                ui.horizontal(|ui| {
                                    if item.is_dir {
                                        ui.label(
                                            egui::RichText::new(format!("📁 {}", item.path))
                                                .weak(),
                                        );
                                    } else {
                                        ui.label(format!("📄 {}", item.path));
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} KB",
                                                        item.size_kb
                                                    ))
                                                    .small()
                                                    .weak(),
                                                );
                                            },
                                        );
                                    }
                                });
                            }
                        });

                    ui.add_space(8.0);
                    if ui.button(t.close_btn).clicked() {
                        close_viewer = true;
                    }
                });

            if close_viewer {
                self.zip_viewer = None;
            }
        }

        // Сезонный эффект снега (не перекрывает клики)
        if self.is_snow_active() {
            needs_continuous_repaint = true;
            let screen = ctx.screen_rect();
            let width = screen.width().max(400.0);
            let height = screen.height().max(300.0);
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("snow_overlay"),
            ));

            for flake in &mut self.snow_flakes {
                flake.y += flake.speed_y * dt;
                let sway = (self.elapsed_time * flake.sway_freq + flake.phase).sin()
                    * flake.sway_amp
                    * dt;
                flake.x += sway;

                if flake.y > height + 8.0 {
                    flake.y = -6.0;
                }
                if flake.x > width + 8.0 {
                    flake.x -= width + 16.0;
                } else if flake.x < -8.0 {
                    flake.x += width + 16.0;
                }

                let color = egui::Color32::from_rgba_unmultiplied(226, 240, 255, flake.alpha);
                painter.circle_filled(egui::pos2(flake.x, flake.y), flake.radius, color);
            }
        }

        if needs_continuous_repaint {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.settings.snow_mode == SnowMode::Auto {
            ctx.request_repaint_after(Duration::from_secs(60));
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
