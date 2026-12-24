use crate::apply::{apply_settings, restore_game};
use crate::compatibility::analyze;
use crate::engine::scan_engines;
use crate::games::{add_manual_game, cached_games, detect_games, find_game, remove_manual_game};
use crate::state::{
    set_autostart, state, AppResult, CompatibilityReport, DataPaths, GpuInfo, Settings, UpdateState,
};
use tauri::AppHandle;
use crate::updater::{check_for_updates, install_update, latest_release, show_update_window};
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub fn get_games(app: AppHandle) -> AppResult<Vec<crate::state::GameInfo>> {
    cached_games(&app)
}

#[tauri::command]
pub fn refresh_games(app: AppHandle) -> AppResult<Vec<crate::state::GameInfo>> {
    detect_games(&app)
}

#[tauri::command]
pub fn add_game_folder(app: AppHandle, path: String) -> AppResult<crate::state::GameInfo> {
    add_manual_game(&app, &path)
}

#[tauri::command]
pub fn remove_game_folder(app: AppHandle, game_id: String) -> AppResult<()> {
    remove_manual_game(&app, &game_id)
}

#[tauri::command]
pub async fn pick_game_folder(app: AppHandle) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |path| {
        let _ = tx.send(path.map(|p| p.to_string()));
    });
    rx.await.ok().flatten()
}

#[tauri::command]
pub fn get_gpu() -> AppResult<GpuInfo> {
    crate::gpu::detect_gpu()
}

#[tauri::command]
pub fn get_compatibility(app: AppHandle, game_id: String) -> AppResult<CompatibilityReport> {
    let game = find_game(&app, &game_id)?;
    let gpu = crate::gpu::detect_gpu()?;
    let index = scan_engines(&app)?;
    Ok(analyze(&game, &gpu, &index))
}

#[tauri::command]
pub fn get_engine_inventory(app: AppHandle) -> AppResult<crate::state::EngineInventory> {
    Ok(scan_engines(&app)?.inventory)
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> AppResult<Settings> {
    state(&app)?.settings()
}

#[tauri::command]
pub fn update_settings(app: AppHandle, settings: Settings) -> AppResult<Settings> {
    let st = state(&app)?;
    let old = st.settings()?;
    let mut next = settings;
    next.github_repo = next.github_repo.trim().trim_matches('/').to_string();
    if old.autostart != next.autostart {
        set_autostart(&next.autostart)?;
    }
    st.save_settings(&next)?;
    if old.github_repo != next.github_repo {
        let _ = app.emit(crate::state::EVENT_UPDATE_STATUS, &UpdateState {
            status: "checking".into(),
            current_version: env!("CARGO_PKG_VERSION").into(),
            release: None,
            message: None,
            checked_at: Some(crate::state::now_iso()),
        });
    }
    Ok(next)
}

#[tauri::command]
pub fn get_data_paths(app: AppHandle) -> AppResult<DataPaths> {
    Ok(state(&app)?.paths.clone())
}

/// Prompt copied to the clipboard so the user can paste it into Tim's OpenCode,
/// which populates the persistent dll/ and engines/ folders from official sources.
/// FramePilot itself never bundles or downloads any DLL or engine.
#[tauri::command]
pub fn get_opencode_prompt(app: AppHandle) -> AppResult<String> {
    let root = state(&app)?.paths.root.clone();
    Ok(format!(
        "Prépare les fichiers d'exécution de FramePilot sur ce PC. FramePilot ne fournit lui-même aucun DLL ni moteur : ils vivent dans son dossier de données, que tu dois remplir une seule fois.\n\
         \n\
         Dossier de données : {root}\n\
         Structure attendue :\n\
         - dll\\DLSS\\ : nvngx_dlss.dll (bibliothèque DLSS officielle)\n\
         - dll\\FSR\\ : amd_fidelityfx_dx12.dll, amd_fidelityfx_vk.dll, amd_fidelityfx_loader_dx12.dll, amd_fidelityfx_scaler.dll\n\
         - dll\\XeSS\\ : libxess.dll, libxess_dx11.dll\n\
         - dll\\FrameGeneration\\ : nvngx_dlssg.dll, dlss-enabler-headless.dll, libxess_fg.dll, libxell.dll, amd_fidelityfx_framegeneration_dx12.dll, dlssg_to_fsr3_amd_is_better.dll\n\
         - engines\\OptiScaler\\ : OptiScaler.dll accompagné de son OptiScaler.ini officiel\n\
         - engines\\DLSS-Enabler\\ : dlss-enabler.asi (ou dlss-enabler.dll ou nvngx-wrapper.dll) accompagné de son nvngx.ini officiel\n\
         - engines\\autres\\ : composants annexes éventuels\n\
         \n\
         Règles :\n\
         1. Télécharge chaque fichier depuis la source officielle du projet correspondant (dépôt GitHub officiel d'OptiScaler, etc.). Ne fabrique, ne modifie et ne compile aucun fichier toi-même.\n\
         2. Place chaque fichier exactement dans le dossier indiqué, en conservant son nom d'origine.\n\
         3. Ne supprime et ne vide jamais dll\\, engines\\ ni config\\ : ces dossiers sont persistants et contiennent la configuration personnelle.\n\
         4. À la fin, vérifie que chaque fichier demandé est bien présent à l'emplacement exact et liste ce qui manque éventuellement.",
        root = root
    ))
}

#[tauri::command]
pub fn get_applied_settings(
    app: AppHandle,
    game_id: String,
) -> AppResult<Option<crate::state::AppliedSettings>> {
    Ok(find_game(&app, &game_id)?.applied)
}

#[tauri::command]
pub fn apply_game_settings(
    app: AppHandle,
    game_id: String,
    upscaling: String,
    frame_generation: String,
) -> AppResult<crate::state::ApplyResult> {
    apply_settings(&app, &game_id, upscaling, frame_generation)
}

#[tauri::command]
pub fn restore_game_files(app: AppHandle, game_id: String) -> AppResult<crate::state::RestoreResult> {
    restore_game(&app, &game_id)
}

#[tauri::command]
pub async fn get_update_status(app: AppHandle) -> UpdateState {
    check_for_updates(&app, false).await
}

#[tauri::command]
pub async fn check_updates_now(app: AppHandle, force: bool) -> UpdateState {
    check_for_updates(&app, force).await
}

#[tauri::command]
pub fn get_latest_release(app: AppHandle) -> Option<crate::state::ReleaseInfo> {
    latest_release(&app)
}

#[tauri::command]
pub fn open_update_window(app: AppHandle) -> AppResult<()> {
    show_update_window(&app);
    Ok(())
}

#[tauri::command]
pub async fn install_latest_update(app: AppHandle) -> AppResult<String> {
    install_update(&app).await
}

