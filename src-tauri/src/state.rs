use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
pub use tauri::AppHandle;
use tauri::{Emitter, Manager};

pub const APP_IDENTIFIER: &str = "FramePilot";
pub const DEFAULT_REPO: &str = "TommyDrift929327/FramePilot";
pub const EVENT_STATUS: &str = "framepilot://status";
pub const EVENT_GAMES: &str = "framepilot://games-updated";
pub const EVENT_APPLIED: &str = "framepilot://applied";
pub const EVENT_RESTORED: &str = "framepilot://restored";
pub const EVENT_UPDATE_STATUS: &str = "framepilot://update-status";
pub const EVENT_UPDATE_AVAILABLE: &str = "framepilot://update-available";
pub const EVENT_UPDATE_PROGRESS: &str = "framepilot://update-progress";

#[derive(Debug, Clone)]
pub struct AppError(pub String);

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AppError {}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self(e.to_string())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        Self(e.to_string())
    }
}

impl From<tauri_plugin_updater::Error> for AppError {
    fn from(e: tauri_plugin_updater::Error) -> Self {
        Self(e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// Fréquence fixe et non configurable des vérifications de mise à jour.
pub const UPDATE_CHECK_INTERVAL_SECS: u64 = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub github_repo: String,
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            github_repo: DEFAULT_REPO.to_string(),
            autostart: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPaths {
    pub root: String,
    pub engines: String,
    pub dll: String,
    pub config: String,
    pub backups: String,
    pub settings_json: String,
    pub games_json: String,
    pub update_cache_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    pub driver_version: String,
    pub vram_mb: Option<u64>,
    pub is_rtx: bool,
    pub is_rdna3_or_4: bool,
    pub is_arc: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "PascalCase")]
pub enum GameSource {
    Steam,
    Epic,
    Xbox,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedSettings {
    pub upscaling: String,
    pub frame_generation: String,
    pub engine: String,
    pub proxy_dll: String,
    pub applied_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: GameSource,
    pub executable: Option<String>,
    pub detected_files: Vec<String>,
    pub api: Option<String>,
    pub proxy_dll: Option<String>,
    pub applied: Option<AppliedSettings>,
    pub issues: Vec<String>,
    #[serde(default)]
    pub is_unreal_engine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GamesStore {
    pub version: u32,
    #[serde(default)]
    pub manual_paths: Vec<String>,
    #[serde(default)]
    pub last_detected: Vec<GameInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionStatus {
    pub available: bool,
    pub reason: String,
    pub missing: Vec<String>,
    /// Concrete next step the user can take when this option is unavailable.
    pub fix: Option<String>,
    pub engine: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineComponent {
    pub name: String,
    pub path: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EngineInventory {
    pub engines: Vec<EngineComponent>,
    pub dlls: BTreeMap<String, Vec<String>>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityReport {
    pub game_id: String,
    pub gpu: GpuInfo,
    pub upscaling: BTreeMap<String, OptionStatus>,
    pub frame_generation: BTreeMap<String, OptionStatus>,
    pub engine_files: EngineInventory,
    pub warnings: Vec<String>,
    /// Single global blocker (anti-cheat, no engine, unknown GPU) with its solution.
    pub blocker: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChange {
    pub relative_path: String,
    pub action: String, // "added" | "replaced"
    pub sha256: String,
    pub original_sha256: Option<String>,
    pub backup_path: Option<String>,
    /// Absolute target when the file lives outside the game folder (e.g. UE5 Engine.ini).
    #[serde(default)]
    pub absolute_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyManifest {
    pub game_id: String,
    pub game_path: String,
    pub engine: String,
    pub upscaling: String,
    pub frame_generation: String,
    pub applied_at: String,
    pub files: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub game: GameInfo,
    pub manifest: ApplyManifest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreResult {
    pub game_id: String,
    pub restored_files: Vec<String>,
    pub had_backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub name: String,
    pub body: String,
    pub url: String,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateCache {
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_check_epoch: u64,
    #[serde(default)]
    pub last_status: String,
    #[serde(default)]
    pub release: Option<ReleaseInfo>,
    #[serde(default)]
    pub notified_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateState {
    pub status: String,
    pub current_version: String,
    pub release: Option<ReleaseInfo>,
    pub message: Option<String>,
    pub checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusMessage {
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub stage: String,
    pub chunk: usize,
    pub total: Option<u64>,
}

pub struct State {
    pub paths: DataPaths,
    pub checking: std::sync::atomic::AtomicBool,
    pub next_check_epoch: std::sync::atomic::AtomicU64,
    /// Last status message emitted, so identical warnings are not spammed.
    pub last_status_message: std::sync::Mutex<Option<String>>,
    pub update_lock: tokio::sync::Mutex<()>,
}

impl State {
    pub fn for_root(root: PathBuf) -> Self {
        let paths = DataPaths {
            backups: root.join("config").join("backups").to_string_lossy().into_owned(),
            root: root.to_string_lossy().into_owned(),
            engines: root.join("engines").to_string_lossy().into_owned(),
            dll: root.join("dll").to_string_lossy().into_owned(),
            config: root.join("config").to_string_lossy().into_owned(),
            settings_json: root.join("config").join("settings.json").to_string_lossy().into_owned(),
            games_json: root.join("config").join("games.json").to_string_lossy().into_owned(),
            update_cache_json: root.join("config").join("update_cache.json").to_string_lossy().into_owned(),
        };
        Self {
            paths,
            checking: std::sync::atomic::AtomicBool::new(false),
            next_check_epoch: std::sync::atomic::AtomicU64::new(0),
            last_status_message: std::sync::Mutex::new(None),
            update_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn init(app: &AppHandle) -> AppResult<Self> {
        let root = persistent_root();
        let s = Self::for_root(root.clone());
        let paths = &s.paths;

        // Never delete or clean any persistent directory (dll/, engines/, config/).
        for dir in [
            root.clone(),
            root.join("engines"),
            root.join("engines").join("DLSS-Enabler"),
            root.join("engines").join("OptiScaler"),
            root.join("engines").join("autres"),
            root.join("dll"),
            root.join("dll").join("DLSS"),
            root.join("dll").join("FSR"),
            root.join("dll").join("XeSS"),
            root.join("dll").join("FrameGeneration"),
            root.join("config"),
            root.join("config").join("backups"),
        ] {
            fs::create_dir_all(&dir)?;
        }

        let settings_existed = Path::new(&paths.settings_json).exists();
        if !settings_existed {
            write_json(Path::new(&paths.settings_json), &Settings::default())?;
        }
        let current_settings = read_json::<Settings>(Path::new(&paths.settings_json))
            .unwrap_or_default();
        if current_settings.autostart {
            ensure_autostart();
        }
        if !Path::new(&paths.games_json).exists() {
            write_json(Path::new(&paths.games_json), &GamesStore::default())?;
        }
        if !Path::new(&paths.update_cache_json).exists() {
            write_json(Path::new(&paths.update_cache_json), &UpdateCache::default())?;
        }

        let _ = app;
        Ok(s)
    }

    pub fn settings(&self) -> AppResult<Settings> {
        read_json::<Settings>(Path::new(&self.paths.settings_json)).or_else(|_| {
            let s = Settings::default();
            write_json(Path::new(&self.paths.settings_json), &s)?;
            Ok(s)
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> AppResult<()> {
        write_json(Path::new(&self.paths.settings_json), settings)
    }

    pub fn games_store(&self) -> AppResult<GamesStore> {
        read_json::<GamesStore>(Path::new(&self.paths.games_json)).or_else(|_| {
            let g = GamesStore::default();
            write_json(Path::new(&self.paths.games_json), &g)?;
            Ok(g)
        })
    }

    pub fn save_games_store(&self, store: &GamesStore) -> AppResult<()> {
        write_json(Path::new(&self.paths.games_json), store)
    }

    pub fn update_cache(&self) -> AppResult<UpdateCache> {
        Ok(read_json::<UpdateCache>(Path::new(&self.paths.update_cache_json))
            .unwrap_or_default())
    }

    pub fn save_update_cache(&self, cache: &UpdateCache) -> AppResult<()> {
        write_json(Path::new(&self.paths.update_cache_json), cache)
    }

    pub fn manifest_path(&self, game_id: &str) -> PathBuf {
        Path::new(&self.paths.backups)
            .join(safe_id(game_id))
            .join("manifest.json")
    }

    pub fn backup_dir(&self, game_id: &str) -> PathBuf {
        Path::new(&self.paths.backups).join(safe_id(game_id))
    }

    pub fn read_manifest(&self, game_id: &str) -> Option<ApplyManifest> {
        read_json::<ApplyManifest>(&self.manifest_path(game_id)).ok()
    }

    pub fn save_manifest(&self, manifest: &ApplyManifest) -> AppResult<()> {
        let path = self.manifest_path(&manifest.game_id);
        fs::create_dir_all(path.parent().unwrap())?;
        write_json(&path, manifest)
    }

    pub fn delete_manifest(&self, game_id: &str) {
        let _ = fs::remove_file(self.manifest_path(game_id));
    }
}

pub fn persistent_root() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.is_empty() {
            return PathBuf::from(local).join(APP_IDENTIFIER);
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Local")
            .join(APP_IDENTIFIER);
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> AppResult<T> {
    let content = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content)?)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_string_pretty(value)?;
    fs::write(path, data)?;
    Ok(())
}

pub fn safe_id(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn emit_status(app: &AppHandle, level: &str, message: impl Into<String>) {
    let _ = app.emit(
        EVENT_STATUS,
        StatusMessage {
            level: level.to_string(),
            message: message.into(),
        },
    );
}

pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Simple UTC date-time without extra dependencies.
    let days = secs / 86400;
    let rem = secs % 86400;
    let (year, month, day) = civil_from_days(days as i64);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", year, month, day, hh, mm, ss)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

#[cfg(windows)]
pub fn hidden_command(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
pub fn hidden_command(_cmd: &mut std::process::Command) {}

pub fn current_exe_path() -> AppResult<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe)
}

#[cfg(windows)]
fn run_key() -> AppResult<winreg::RegKey> {
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    Ok(key)
}

fn ensure_autostart() {
    // Best effort: a failed registration must never prevent FramePilot from starting.
    let _ = set_autostart(&true);
}

pub fn set_autostart(enabled: &bool) -> AppResult<()> {
    #[cfg(windows)]
    {
        let exe = current_exe_path()?;
        let key = run_key()?;
        if *enabled {
            let command = format!("\"{}\" --background", exe.to_string_lossy());
            let current: Option<String> = key.get_value("FramePilot").ok();
            if current.as_deref() != Some(&command) {
                key.set_value("FramePilot", &command)?;
            }
        } else {
            let _ = key.delete_value("FramePilot");
        }
    }
    #[cfg(not(windows))]
    let _ = enabled;
    Ok(())
}

pub fn tray_menu(app: &AppHandle) -> AppResult<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let open = MenuItem::with_id(app, "open", "Ouvrir FramePilot", true, None::<&str>)
        .map_err(|e| AppError(e.to_string()))?;
    let check = MenuItem::with_id(app, "check", "Vérifier les mises à jour", true, None::<&str>)
        .map_err(|e| AppError(e.to_string()))?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)
        .map_err(|e| AppError(e.to_string()))?;
    Menu::with_items(app, &[&open, &check, &quit]).map_err(|e| AppError(e.to_string()))
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn state(app: &AppHandle) -> AppResult<std::sync::Arc<State>> {
    Ok(app.state::<std::sync::Arc<State>>().inner().clone())
}

#[allow(dead_code)]
pub fn check_interval_secs(_settings: &Settings) -> u64 {
    UPDATE_CHECK_INTERVAL_SECS
}
