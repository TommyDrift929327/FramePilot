use crate::state::{
    hidden_command, safe_id, state, AppError, AppResult, AppliedSettings, GameInfo, GameSource,
    State,
};
use tauri::{AppHandle, Emitter};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const KNOWN_FILES: &[&str] = &[
    "nvngx_dlss.dll",
    "nvngx_dlssg.dll",
    "nvngx.ini",
    "libxess.dll",
    "libxess_dx11.dll",
    "libxess_fg.dll",
    "libxell.dll",
    "amd_fidelityfx_dx12.dll",
    "amd_fidelityfx_vk.dll",
    "amd_fidelityfx_loader_dx12.dll",
    "amd_fidelityfx_framegeneration_dx12.dll",
    "amd_fidelityfx_scaler.dll",
    "dlssg_to_fsr3_amd_is_better.dll",
    "dlss-enabler-headless.dll",
    "sl.interposer.dll",
    "sl.dlss_g.dll",
    "OptiScaler.ini",
    "dxgi.dll",
    "d3d12.dll",
    "d3d11.dll",
    "winmm.dll",
    "version.dll",
    "dbghelp.dll",
    "wininet.dll",
    "winhttp.dll",
    "EasyAntiCheat",
    "BattlEye",
    "vanguard",
    "RICOCHET",
];

pub const PROXY_NAMES: &[&str] = &[
    "dxgi.dll",
    "winmm.dll",
    "version.dll",
    "d3d12.dll",
    "dbghelp.dll",
    "wininet.dll",
    "winhttp.dll",
];

pub const ANTICHEAT_MARKERS: &[&str] = &[
    "easyanticheat",
    "battleye",
    "vanguard",
    "ricochet",
    "faceit",
    "anticheat",
];

pub fn detect_games(app: &AppHandle) -> AppResult<Vec<GameInfo>> {
    let st = state(app)?;
    let mut store = st.games_store()?;
    let mut found: Vec<GameInfo> = Vec::new();
    let mut seen = BTreeSet::new();

    for game in detect_steam() {
        if seen.insert(normalize_path(&game.path)) {
            found.push(game);
        }
    }
    for game in detect_epic() {
        if seen.insert(normalize_path(&game.path)) {
            found.push(game);
        }
    }
    for game in detect_xbox() {
        if seen.insert(normalize_path(&game.path)) {
            found.push(game);
        }
    }
    for manual in &store.manual_paths {
        let path = PathBuf::from(manual);
        if path.is_dir() && seen.insert(normalize_path(&path)) {
            found.push(build_game_info(
                path.clone(),
                path.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| manual.clone()),
                GameSource::Manual,
                &st,
            ));
        }
    }

    found = found
        .into_iter()
        .map(|g| enrich_game(g, &st))
        .collect();
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

    store.last_detected = found.clone();
    st.save_games_store(&store)?;
    let _ = app.emit(crate::state::EVENT_GAMES, &found);
    Ok(found)
}

pub fn cached_games(app: &AppHandle) -> AppResult<Vec<GameInfo>> {
    let st = state(app)?;
    let store = st.games_store()?;
    let games: Vec<GameInfo> = store
        .last_detected
        .into_iter()
        .map(|g| enrich_game(g, &st))
        .collect();
    Ok(games)
}

pub fn find_game(app: &AppHandle, game_id: &str) -> AppResult<GameInfo> {
    let games = cached_games(app)?;
    games
        .into_iter()
        .find(|g| g.id == game_id)
        .ok_or_else(|| AppError(format!("Jeu introuvable : {}", game_id)))
}

pub fn add_manual_game(app: &AppHandle, path: &str) -> AppResult<GameInfo> {
    let dir = PathBuf::from(path);
    if !dir.is_dir() {
        return Err(AppError(format!("Dossier de jeu introuvable : {}", path)));
    }
    let st = state(app)?;
    let mut store = st.games_store()?;
    let normalized = normalize_path(&dir);
    if !store.manual_paths.iter().any(|p| normalize_path(Path::new(p)) == normalized) {
        store.manual_paths.push(dir.to_string_lossy().into_owned());
        st.save_games_store(&store)?;
    }
    let name = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| normalized.clone());
    let game = enrich_game(build_game_info(dir, name, GameSource::Manual, &st), &st);
    let mut games = cached_games(app)?;
    if !games.iter().any(|g| g.id == game.id) {
        games.push(game.clone());
        games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        store.last_detected = games.clone();
        st.save_games_store(&store)?;
        let _ = app.emit(crate::state::EVENT_GAMES, &games);
    }
    Ok(game)
}

pub fn remove_manual_game(app: &AppHandle, game_id: &str) -> AppResult<()> {
    let game = find_game(app, game_id)?;
    if game.source != GameSource::Manual {
        return Err(AppError("Seuls les jeux ajoutés manuellement peuvent être retirés".into()));
    }
    let st = state(app)?;
    let mut store = st.games_store()?;
    let normalized = normalize_path(Path::new(&game.path));
    store.manual_paths.retain(|p| normalize_path(Path::new(p)) != normalized);
    store.last_detected.retain(|g| g.id != game_id);
    st.save_games_store(&store)?;
    let _ = app.emit(crate::state::EVENT_GAMES, &store.last_detected);
    Ok(())
}

pub fn game_id_for(path: &Path) -> String {
    let normalized = normalize_path(path);
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in normalized.to_lowercase().bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let leaf = path
        .file_name()
        .map(|s| safe_id(&s.to_string_lossy()))
        .unwrap_or_else(|| "game".to_string());
    let leaf: String = leaf.chars().take(32).collect();
    format!("{}-{:016x}", leaf, hash)
}

fn build_game_info(path: PathBuf, name: String, source: GameSource, st: &State) -> GameInfo {
    let id = game_id_for(&path);
    let info = scan_game_dir(&path);
    let applied = st
        .read_manifest(&id)
        .filter(|m| normalize_path(Path::new(&m.game_path)) == normalize_path(&path))
        .map(|m| AppliedSettings {
            upscaling: m.upscaling,
            frame_generation: m.frame_generation,
            engine: m.engine,
            proxy_dll: m.files
                .iter()
                .find(|f| PROXY_NAMES.contains(&f.relative_path.to_lowercase().as_str()))
                .map(|f| f.relative_path.clone())
                .unwrap_or_default(),
            applied_at: m.applied_at,
        });
    let proxy_dll = applied
        .as_ref()
        .map(|a| a.proxy_dll.clone())
        .filter(|s| !s.is_empty());

    let mut issues = Vec::new();
    if info.anticheat {
        issues.push("Anti-triche détecté : modification bloquée pour éviter tout bannissement".into());
    }
    if proxy_dll.is_none() {
        for p in PROXY_NAMES {
            let full = path.join(p);
            if full.is_file() {
                issues.push(format!(
                    "{} est présent sans sauvegarde FramePilot : restauration automatique impossible",
                    p
                ));
                break;
            }
        }
    }

    let is_ue5 = is_unreal_engine(&path, &name);
    GameInfo {
        id,
        name,
        path: path.to_string_lossy().into_owned(),
        source,
        executable: info.executable,
        detected_files: info.detected_files,
        api: info.api,
        proxy_dll,
        applied,
        issues,
        is_unreal_engine: is_ue5,
    }
}

/// Unreal Engine games need Engine.ini hotfixes (motion vectors, FSR native DX12, DLSSG enable)
/// and must not use in-game XeSS as a Frame Generation input (no depth provided by UE's plugin).
pub fn is_unreal_engine(root: &Path, name: &str) -> bool {
    if root.join("Engine").join("Binaries").join("Win64").is_dir()
        || root.join("Binaries").join("Win64").is_dir()
        || root.join("Engine").join("Config").join("BaseEngine.ini").is_file()
    {
        return true;
    }
    unreal_engine_ini_path(root, name).is_some()
}

/// Locate the UE5 per-game Engine.ini under %LOCALAPPDATA%/<game>/Saved/Config/...
pub fn unreal_engine_ini_path(root: &Path, name: &str) -> Option<PathBuf> {
    let local = crate::state::persistent_root()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()));
    let leaf = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .to_string();
    let mut candidates = vec![leaf.clone(), name.to_string()];
    if let Some(pos) = leaf.find('_') {
        candidates.push(leaf[..pos].to_string());
    }
    candidates.dedup();
    for folder in candidates {
        if folder.is_empty() {
            continue;
        }
        for sub in ["Windows", "WindowsNoEditor", "Win64", "WindowsEditor"] {
            let path = local.join(&folder).join("Saved").join("Config").join(sub).join("Engine.ini");
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

pub fn enrich_game_for_refresh(game: GameInfo) -> GameInfo {
    let st = state_silent();
    enrich_game(game, &st)
}

fn enrich_game(mut game: GameInfo, st: &State) -> GameInfo {
    let path = PathBuf::from(&game.path);
    if !path.is_dir() {
        return game;
    }
    let scanned = scan_game_dir(&path);
    game.executable = scanned.executable;
    game.detected_files = scanned.detected_files;
    game.api = scanned.api;
    game.is_unreal_engine = is_unreal_engine(&path, &game.name);
    let manifest = st.read_manifest(&game.id);
    if let Some(m) = &manifest {
        if normalize_path(Path::new(&m.game_path)) == normalize_path(&path) {
            game.applied = Some(AppliedSettings {
                upscaling: m.upscaling.clone(),
                frame_generation: m.frame_generation.clone(),
                engine: m.engine.clone(),
                proxy_dll: m
                    .files
                    .iter()
                    .find(|f| PROXY_NAMES.contains(&f.relative_path.to_lowercase().as_str()))
                    .map(|f| f.relative_path.clone())
                    .unwrap_or_default(),
                applied_at: m.applied_at.clone(),
            });
            game.proxy_dll = game.applied.as_ref().and_then(|a| {
                if a.proxy_dll.is_empty() {
                    None
                } else {
                    Some(a.proxy_dll.clone())
                }
            });
        } else {
            game.applied = None;
            game.proxy_dll = None;
        }
    } else {
        game.applied = None;
        game.proxy_dll = None;
    }
    game.issues.clear();
    if scanned.anticheat {
        game.issues.push("Anti-triche détecté : modification bloquée pour éviter tout bannissement".into());
    }
    if game.proxy_dll.is_none() {
        for p in PROXY_NAMES {
            if path.join(p).is_file() {
                game.issues.push(format!(
                    "{} est présent sans sauvegarde FramePilot : restauration automatique impossible",
                    p
                ));
                break;
            }
        }
    }
    game
}

pub struct GameScan {
    pub detected_files: Vec<String>,
    pub executable: Option<String>,
    pub api: Option<String>,
    pub anticheat: bool,
}

pub fn scan_game_dir(root: &Path) -> GameScan {
    let mut files = Vec::new();
    let mut executables: Vec<(u64, String)> = Vec::new();
    let mut anticheat = false;
    let mut visited = 0usize;
    walk_dir(root, root, 0, &mut visited, &mut files, &mut executables, &mut anticheat);
    files.sort();
    files.dedup();

    let executable = executables
        .into_iter()
        .max_by_key(|(size, _)| *size)
        .map(|(_, rel)| rel);

    // Match on file names regardless of folder depth, so bundled DLLs are always seen.
    let bases: Vec<String> = files
        .iter()
        .map(|s| s.rsplit('/').next().unwrap_or(s).to_lowercase())
        .collect();
    let has = |name: &str| bases.iter().any(|f| f == name);
    let api = detect_api(&has);

    GameScan {
        detected_files: files,
        executable,
        api,
        anticheat,
    }
}

/// Graphics API detection with an explicit certainty level.
/// "confirmé" = the game ships the rendering DLL itself; "déduit" = inferred from bundled libraries.
fn detect_api(has: &dyn Fn(&str) -> bool) -> Option<String> {
    if has("sl.interposer.dll") || has("sl.dlss_g.dll") || has("nvngx_dlss.dll") {
        return Some(
            "Streamline/DLSS (confirmé : DLL embarquées dans le jeu) — rendu DX11 ou DX12".into(),
        );
    }
    if has("d3d12.dll") {
        return Some("DX12 (confirmé : d3d12.dll embarqué dans le jeu)".into());
    }
    if has("d3d11.dll") {
        return Some("DX11 (confirmé : d3d11.dll embarqué dans le jeu)".into());
    }
    if has("vulkan-1.dll") || has("amd_fidelityfx_vk.dll") {
        return Some("Vulkan (confirmé : DLL embarquée dans le jeu)".into());
    }
    if has("libxess.dll")
        || has("libxess_dx11.dll")
        || has("amd_fidelityfx_dx12.dll")
        || has("amd_fidelityfx_loader_dx12.dll")
        || has("amd_fidelityfx_scaler.dll")
    {
        return Some(
            "DX12 (déduit : bibliothèque d'upscaling embarquée, DLL de rendu non embarquée)".into(),
        );
    }
    if has("dxgi.dll") {
        return Some("DX11 ou DX12 (probable : dxgi.dll seul)".into());
    }
    None
}

fn walk_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    visited: &mut usize,
    files: &mut Vec<String>,
    executables: &mut Vec<(u64, String)>,
    anticheat: &mut bool,
) {
    if depth > 4 || *visited > 12000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        *visited += 1;
        if *visited > 12000 {
            return;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_lowercase();
        if path.is_dir() {
            if ANTICHEAT_MARKERS.iter().any(|m| lower.contains(m)) {
                *anticheat = true;
            }
            if depth >= 1
                && (lower == "node_modules" || lower == ".git" || lower == "__pycache__")
            {
                continue;
            }
            // Only explore game-relevant subfolders beyond depth 1.
            if depth >= 1 {
                let interesting = lower.contains("binar")
                    || lower.contains("win64")
                    || lower.contains("win32")
                    || lower.contains("engine")
                    || lower.contains("plugin")
                    || lower.contains("redist")
                    || lower.contains("easyanticheat")
                    || lower.contains("battleye")
                    || lower.contains("vanguard")
                    || lower.contains("anticheat");
                if !interesting && depth > 1 {
                    continue;
                }
            }
            walk_dir(root, &path, depth + 1, visited, files, executables, anticheat);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if KNOWN_FILES.iter().any(|k| lower == *k || lower.starts_with(&format!("{}", k))) {
                files.push(rel.clone());
            }
            if ANTICHEAT_MARKERS.iter().any(|m| lower.contains(m)) {
                *anticheat = true;
            }
            if lower.ends_with(".exe") && !is_setup_exe(&lower) {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if size > 1_000_000 {
                    executables.push((size, rel));
                }
            }
        }
    }
}

fn is_setup_exe(name: &str) -> bool {
    ["unins", "setup", "install", "launcher", "updater", "redist", "crash", "dxwebsetup", "vc_redist"]
        .iter()
        .any(|m| name.contains(m))
}

fn normalize_path(path: impl AsRef<Path>) -> String {
    let path = path.as_ref();
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn detect_steam() -> Vec<GameInfo> {
    let mut roots = Vec::new();
    let script = r#"
$paths = @()
foreach ($key in @('HKCU:\Software\Valve\Steam','HKLM:\SOFTWARE\WOW6432Node\Valve\Steam')) {
  try {
    $p = (Get-ItemProperty -Path $key -Name InstallPath -ErrorAction Stop).InstallPath
    if ($p) { $paths += $p }
  } catch {}
}
$paths | ConvertTo-Json -Compress
"#;
    if let Some(paths) = run_ps_json(script) {
        if let Some(arr) = paths.as_array() {
            for v in arr {
                if let Some(s) = v.as_str() {
                    roots.push(PathBuf::from(s));
                }
            }
        } else if let Some(s) = paths.as_str() {
            roots.push(PathBuf::from(s));
        }
    }

    let mut libraries = Vec::new();
    for steam in &roots {
        let vdf = steam.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf) {
            let re = regex::Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
            for cap in re.captures_iter(&content) {
                let raw = cap.get(1).unwrap().as_str().replace("\\\\", "\\");
                let p = PathBuf::from(raw);
                if p.is_dir() {
                    libraries.push(p);
                }
            }
        }
        let default_lib = steam.join("steamapps");
        if default_lib.is_dir() && !libraries.contains(&steam.clone()) {
            libraries.push(steam.clone());
        }
    }

    let mut games = Vec::new();
    let acf_re = regex::Regex::new(r#""(appid|name|installdir)"\s+"([^"]+)""#).unwrap();
    for lib in libraries {
        let steamapps = if lib.file_name().map(|s| s.eq_ignore_ascii_case("steamapps")).unwrap_or(false) {
            lib.clone()
        } else {
            lib.join("steamapps")
        };
        let Ok(entries) = fs::read_dir(steamapps.join("common")) else {
            continue;
        };
        let mut manifests: Vec<PathBuf> = fs::read_dir(&steamapps)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|s| s.to_str())
                            .map(|s| s.starts_with("appmanifest_") && s.ends_with(".acf"))
                            .unwrap_or(false)
                    })
                    .collect()
            })
            .unwrap_or_default();
        manifests.sort();

        // Build map of installdir -> name from ACF files.
        let mut names = std::collections::HashMap::new();
        for manifest in manifests {
            if let Ok(content) = fs::read_to_string(manifest) {
                let mut app_name = None;
                let mut install_dir = None;
                for cap in acf_re.captures_iter(&content) {
                    let key = cap.get(1).unwrap().as_str();
                    let val = cap.get(2).unwrap().as_str().to_string();
                    match key {
                        "name" => app_name = Some(val),
                        "installdir" => install_dir = Some(val),
                        _ => {}
                    }
                }
                if let (Some(name), Some(dir)) = (app_name, install_dir) {
                    names.insert(dir.to_lowercase(), name);
                }
            }
        }
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().into_owned();
            let name = names
                .get(&folder.to_lowercase())
                .cloned()
                .unwrap_or_else(|| folder.clone());
            let st = state_silent();
            games.push(build_game_info(entry.path(), name, GameSource::Steam, &st));
        }
    }
    games
}

fn state_silent() -> State {
    // Used only for initial game construction before enrichment.
    State::for_root(crate::state::persistent_root())
}

fn detect_epic() -> Vec<GameInfo> {
    let mut games = Vec::new();
    let manifest_dir = PathBuf::from(
        std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string()),
    )
    .join("EpicGamesLauncher")
    .join("Data")
    .join("Manifests");
    let Ok(entries) = fs::read_dir(manifest_dir) else {
        return games;
    };
    let st = state_silent();
    for entry in entries.flatten() {
        if entry.path().extension().and_then(|s| s.to_str()) != Some("item") {
            continue;
        }
        let Ok(content) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(&content) else {
            continue;
        };
        let Some(install) = json.get("InstallLocation").and_then(|v| v.as_str()) else {
            continue;
        };
        let path = PathBuf::from(install);
        if !path.is_dir() {
            continue;
        }
        let name = json
            .get("DisplayName")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                path.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| install.to_string())
            });
        games.push(build_game_info(path, name, GameSource::Epic, &st));
    }
    games
}

fn detect_xbox() -> Vec<GameInfo> {
    // Xbox / Microsoft Store games are only detectable when AppxManifest.xml is readable.
    let script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$result = @()
try {
  Get-AppxPackage -ErrorAction SilentlyContinue | ForEach-Object {
    $loc = $_.InstallLocation
    if (-not $loc -or -not (Test-Path $loc)) { return }
    $manifest = Join-Path $loc 'AppxManifest.xml'
    if (-not (Test-Path $manifest)) { return }
    try {
      [xml]$xml = Get-Content -LiteralPath $manifest -Raw -ErrorAction Stop
      $cats = @($xml.Package.Properties.Categories.Category)
      $display = $xml.Package.Properties.DisplayName
      $isGame = ($cats -contains 'Games') -or ($_.Name -match 'Xbox' -and $display)
      if ($isGame -and $display) {
        $result += [PSCustomObject]@{ Name = [string]$display; Location = $loc }
      }
    } catch {}
  }
} catch {}
$result | ConvertTo-Json -Compress
"#;
    let mut games = Vec::new();
    let Some(json) = run_ps_json(script) else {
        return games;
    };
    let entries: Vec<&Value> = match &json {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(_) => vec![&json],
        _ => Vec::new(),
    };
    let st = state_silent();
    for entry in entries {
        let Some(loc) = entry.get("Location").and_then(|v| v.as_str()) else {
            continue;
        };
        let path = PathBuf::from(loc);
        if !path.is_dir() {
            continue;
        }
        let name = entry
            .get("Name")
            .and_then(|v| v.as_str())
            .unwrap_or("Jeu Xbox")
            .to_string();
        games.push(build_game_info(path, name, GameSource::Xbox, &st));
    }
    games
}

fn run_ps_json(script: &str) -> Option<Value> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    hidden_command(&mut cmd);
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return None;
    }
    serde_json::from_str(trimmed).ok()
}
