use crate::compatibility::{analyze, preferred_engine};
use crate::engine::{scan_engines, DllIndex, ENGINE_DLSS_ENABLER, ENGINE_OPTISCALER};
use crate::games::{find_game, scan_game_dir, PROXY_NAMES};
use crate::state::{
    emit_status, now_iso, safe_id, state, AppError, AppResult, ApplyManifest, ApplyResult,
    CompatibilityReport, FileChange, RestoreResult,
};
use tauri::{AppHandle, Emitter};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const VALID_UPSCALING: &[&str] = &["Disabled", "DLSS", "FSR", "XeSS"];
const VALID_FG: &[&str] = &["Off", "x2", "x3", "x4", "x5", "x6"];

pub fn apply_settings(
    app: &AppHandle,
    game_id: &str,
    upscaling: String,
    frame_generation: String,
) -> AppResult<ApplyResult> {
    if !VALID_UPSCALING.contains(&upscaling.as_str()) {
        return Err(AppError(format!("Technologie d'upscaling invalide : {}", upscaling)));
    }
    if !VALID_FG.contains(&frame_generation.as_str()) {
        return Err(AppError(format!("Multiplicateur invalide : {}", frame_generation)));
    }
    if upscaling == "Disabled" && frame_generation != "Off" {
        return Err(AppError(
            "La génération de frames nécessite un upscaling activé (DLSS, FSR ou XeSS).".into(),
        ));
    }

    let st = state(app)?;
    let game = find_game(app, game_id)?;
    let root = PathBuf::from(&game.path);
    if !root.is_dir() {
        return Err(AppError(format!("Dossier du jeu introuvable : {}", game.path)));
    }
    if game.issues.iter().any(|i| i.contains("Anti-triche")) {
        return Err(AppError(
            "Anti-triche détecté : FramePilot refuse de modifier ce jeu.".into(),
        ));
    }

    // Always restore previous FramePilot patch before applying a new one.
    if st.read_manifest(&game.id).is_some() {
        restore_internal(&st.backup_dir(&game.id), &st.manifest_path(&game.id))?;
        st.delete_manifest(&game.id);
    }

    if upscaling == "Disabled" && frame_generation == "Off" {
        let fresh = refresh_game(app, &game.id)?;
        return Ok(ApplyResult {
            game: fresh,
            manifest: ApplyManifest {
                game_id: game.id,
                game_path: game.path,
                engine: "Aucun".into(),
                upscaling,
                frame_generation,
                applied_at: now_iso(),
                files: vec![],
            },
        });
    }

    let gpu = crate::gpu::detect_gpu()?;
    let index = scan_engines(app)?;
    let report = analyze(&game, &gpu, &index);

    if !report.upscaling.get(&upscaling).map(|s| s.available).unwrap_or(false) {
        let s = &report.upscaling[&upscaling];
        return Err(AppError(format!("Upscaling {} indisponible : {}", upscaling, s.reason)));
    }
    if !report
        .frame_generation
        .get(&frame_generation)
        .map(|s| s.available)
        .unwrap_or(false)
    {
        let s = &report.frame_generation[&frame_generation];
        return Err(AppError(format!(
            "Frame Generation {} indisponible : {}",
            frame_generation, s.reason
        )));
    }

    let engine_name = report
        .frame_generation
        .get(&frame_generation)
        .and_then(|s| s.engine.clone())
        .or_else(|| report.upscaling.get(&upscaling).and_then(|s| s.engine.clone()))
        .or_else(|| preferred_engine(&index))
        .ok_or_else(|| AppError("Aucun moteur utilisable trouvé dans engines/".into()))?;

    let (plan, ue5_ini) =
        build_plan(&game, &index, &engine_name, &upscaling, &frame_generation, &report)?;
    let mut changes: Vec<FileChange> = Vec::new();
    let backup_dir = st.backup_dir(&game.id);
    fs::create_dir_all(&backup_dir)?;

    for (rel, bytes, absolute) in &plan {
        if let Err(err) = write_tracked(&root, &backup_dir, rel, bytes, absolute.as_deref(), &mut changes) {
            let _ = restore_changes(&root, &changes);
            return Err(err);
        }
    }
    if let Some((ini_path, ini_bytes)) = ue5_ini {
        let label = format!("UE5/Engine.ini ({})", ini_path.display());
        if let Err(err) = write_tracked(
            &root,
            &backup_dir,
            &label,
            &ini_bytes,
            Some(ini_path.as_path()),
            &mut changes,
        ) {
            let _ = restore_changes(&root, &changes);
            return Err(err);
        }
    }

    let manifest = ApplyManifest {
        game_id: game.id.clone(),
        game_path: game.path.clone(),
        engine: engine_name,
        upscaling: upscaling.clone(),
        frame_generation: frame_generation.clone(),
        applied_at: now_iso(),
        files: changes,
    };
    st.save_manifest(&manifest)?;
    emit_status(
        app,
        "info",
        format!(
            "Appliqué sur {} : {} / FG {}",
            game.name, upscaling, frame_generation
        ),
    );
    let _ = app.emit(
        crate::state::EVENT_APPLIED,
        serde_json::json!({ "game_id": game.id, "manifest": manifest }),
    );
    let fresh = refresh_game(app, &game.id)?;
    Ok(ApplyResult {
        game: fresh,
        manifest,
    })
}

pub fn restore_game(app: &AppHandle, game_id: &str) -> AppResult<RestoreResult> {
    let st = state(app)?;
    let game = find_game(app, game_id)?;
    let manifest_path = st.manifest_path(&game.id);
    let backup_dir = st.backup_dir(&game.id);
    let restored = restore_internal(&backup_dir, &manifest_path)?;
    let had_backup = restored.is_some();
    st.delete_manifest(&game.id);
    emit_status(app, "info", format!("Fichiers restaurés pour {}", game.name));
    let _ = app.emit(
        crate::state::EVENT_RESTORED,
        serde_json::json!({ "game_id": game.id, "restored_files": restored.clone().unwrap_or_default() }),
    );
    let _ = refresh_game(app, &game.id);
    Ok(RestoreResult {
        game_id: game_id.to_string(),
        restored_files: restored.unwrap_or_default(),
        had_backup,
    })
}

fn restore_internal(backup_dir: &Path, manifest_path: &Path) -> AppResult<Option<Vec<String>>> {
    let Ok(content) = fs::read_to_string(manifest_path) else {
        return Ok(None);
    };
    let Ok(manifest) = serde_json::from_str::<ApplyManifest>(&content) else {
        return Ok(None);
    };
    let root = PathBuf::from(&manifest.game_path);
    let restored = restore_changes(&root, &manifest.files)?;
    let _ = backup_dir;
    Ok(Some(restored))
}

fn restore_changes(root: &Path, files: &[FileChange]) -> AppResult<Vec<String>> {
    let mut restored = Vec::new();
    for change in files.iter().rev() {
        let dest = change
            .absolute_path
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join(&change.relative_path));
        match change.action.as_str() {
            "added" => {
                if dest.is_file() {
                    let current = fs::read(&dest)?;
                    if sha256_hex(&current) != change.sha256 {
                        return Err(AppError(format!(
                            "Restauration refusée : {} a été modifié depuis son installation par FramePilot",
                            change.relative_path
                        )));
                    }
                    fs::remove_file(&dest)?;
                    restored.push(change.relative_path.clone());
                }
            }
            "replaced" => {
                let backup = change
                    .backup_path
                    .as_ref()
                    .map(PathBuf::from)
                    .ok_or_else(|| AppError(format!("Sauvegarde absente pour {}", change.relative_path)))?;
                if !backup.is_file() {
                    return Err(AppError(format!(
                        "Sauvegarde introuvable : {}",
                        backup.display()
                    )));
                }
                if dest.is_file() {
                    let current = fs::read(&dest)?;
                    if sha256_hex(&current) != change.sha256 {
                        return Err(AppError(format!(
                            "Restauration refusée : {} a été modifié depuis son installation par FramePilot",
                            change.relative_path
                        )));
                    }
                }
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&backup, &dest)?;
                restored.push(change.relative_path.clone());
            }
            _ => {}
        }
    }
    Ok(restored)
}

/// Writes one file, always backing up the original first, and records it in the manifest.
fn write_tracked(
    root: &Path,
    backup_dir: &Path,
    label: &str,
    bytes: &[u8],
    absolute: Option<&Path>,
    changes: &mut Vec<FileChange>,
) -> AppResult<()> {
    let dest = absolute.map(Path::to_path_buf).unwrap_or_else(|| root.join(label));
    let hash = sha256_hex(bytes);
    let original = if dest.is_file() {
        let orig_bytes = fs::read(&dest)?;
        let orig_hash = sha256_hex(&orig_bytes);
        let backup_path = backup_dir.join(safe_id_path(label));
        if let Some(parent) = backup_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&backup_path, &orig_bytes)?;
        Some((orig_hash, backup_path))
    } else {
        None
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&dest, bytes).map_err(|err| AppError(format!("Écriture impossible ({}): {}", label, err)))?;
    changes.push(FileChange {
        relative_path: label.to_string(),
        action: if original.is_some() { "replaced" } else { "added" }.into(),
        sha256: hash,
        original_sha256: original.as_ref().map(|(h, _)| h.clone()),
        backup_path: original.as_ref().map(|(_, p)| p.to_string_lossy().into_owned()),
        absolute_path: absolute.map(|p| p.to_string_lossy().into_owned()),
    });
    Ok(())
}

type FilePlan = Vec<(String, Vec<u8>, Option<PathBuf>)>;

fn build_plan(
    game: &crate::state::GameInfo,
    index: &DllIndex,
    engine: &str,
    upscaling: &str,
    fg: &str,
    report: &CompatibilityReport,
) -> AppResult<(FilePlan, Option<(PathBuf, Vec<u8>)>)> {
    let root = PathBuf::from(&game.path);
    let mut plan: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    let game_scan = scan_game_dir(&root);
    let game_names: std::collections::BTreeSet<String> = game_scan
        .detected_files
        .iter()
        .map(|f| f.rsplit('/').next().unwrap_or(f).to_lowercase())
        .collect();

    let proxy_name = choose_proxy(&root, engine, game.is_unreal_engine)?;
    let engine_source = match engine {
        ENGINE_OPTISCALER => index
            .path("optiscaler.dll")
            .cloned()
            .ok_or_else(|| AppError("OptiScaler.dll absent de engines/".into()))?,
        ENGINE_DLSS_ENABLER => index
            .path("dlss-enabler.asi")
            .or_else(|| index.path("dlss-enabler.dll"))
            .or_else(|| index.path("nvngx-wrapper.dll"))
            .cloned()
            .ok_or_else(|| AppError("DLL DLSS Enabler absente de engines/".into()))?,
        _ => return Err(AppError(format!("Moteur inconnu : {}", engine))),
    };
    plan.insert(proxy_name.clone(), fs::read(&engine_source)?);

    // Copy backend DLLs only if the game does not already provide them.
    let add_from_index = |plan: &mut BTreeMap<String, Vec<u8>>,
                          names: &[&str],
                          index: &DllIndex,
                          game_names: &std::collections::BTreeSet<String>|
     -> AppResult<()> {
        for name in names {
            if game_names.contains(*name) || plan.contains_key(*name) {
                continue;
            }
            if let Some(path) = index.path(name) {
                plan.insert((*name).to_string(), fs::read(path)?);
            }
        }
        Ok(())
    };

    match upscaling {
        "DLSS" => add_from_index(&mut plan, &["nvngx_dlss.dll"], index, &game_names)?,
        "FSR" => add_from_index(
            &mut plan,
            &[
                "amd_fidelityfx_dx12.dll",
                "amd_fidelityfx_vk.dll",
                "amd_fidelityfx_loader_dx12.dll",
                "amd_fidelityfx_scaler.dll",
            ],
            index,
            &game_names,
        )?,
        "XeSS" => add_from_index(
            &mut plan,
            &["libxess.dll", "libxess_dx11.dll"],
            index,
            &game_names,
        )?,
        _ => {}
    }

    let mult: Option<u8> = fg.strip_prefix('x').and_then(|s| s.parse().ok());
    let mut fg_input = "nofg";
    let mut fg_output = "nofg";
    let mut fg_replacement = "None";
    let mut interpolation_section: Option<(&str, u8)> = None;
    let mut optifg_hudfix = false;

    if let Some(n) = mult {
        if engine != ENGINE_OPTISCALER {
            return Err(AppError(
                "Le contrôle du multiplicateur de Frame Generation nécessite OptiScaler.".into(),
            ));
        }
        let arturs_ok = index.has("dlss-enabler-headless.dll")
            && (index.has("nvngx_dlssg.dll") || game_names.contains("nvngx_dlssg.dll"))
            && report
                .frame_generation
                .get(fg)
                .map(|s| s.reason.contains("Arturs"))
                .unwrap_or(false);
        let xefg_ok = n <= 4
            && index.has("libxess_fg.dll")
            && index.has("libxell.dll")
            && report
                .frame_generation
                .get(fg)
                .map(|s| s.reason.contains("XeFG"))
                .unwrap_or(false);
        let fsrfg_ok = n == 2
            && (index.has("amd_fidelityfx_framegeneration_dx12.dll")
                || game_names.contains("amd_fidelityfx_framegeneration_dx12.dll"))
            && (index.has("amd_fidelityfx_dx12.dll")
                || index.has("amd_fidelityfx_loader_dx12.dll")
                || game_names.contains("amd_fidelityfx_dx12.dll"))
            && report
                .frame_generation
                .get(fg)
                .map(|s| s.reason.contains("FSR-FG"))
                .unwrap_or(false);
        let nukems_ok = n == 2
            && (index.has("dlssg_to_fsr3_amd_is_better.dll")
                || game_names.contains("dlssg_to_fsr3_amd_is_better.dll"))
            && report
                .frame_generation
                .get(fg)
                .map(|s| s.reason.contains("Nukem"))
                .unwrap_or(false);

        if arturs_ok {
            // OptiScaler 0.9: Arturs with FGInput=nvngxfg uses FGOutput=auto (dlssg output
            // requires Streamline DLLs under OptiScaler/streamline, which we do not ship).
            fg_input = "nvngxfg";
            fg_output = "auto";
            fg_replacement = "Arturs";
            interpolation_section = Some(("DLSSG", n - 1));
            add_from_index(
                &mut plan,
                &["dlss-enabler-headless.dll", "nvngx_dlssg.dll"],
                index,
                &game_names,
            )?;
        } else if xefg_ok {
            fg_input = "xefg";
            fg_output = "xefg";
            fg_replacement = "None";
            interpolation_section = Some(("XeFG", n - 1));
            optifg_hudfix = true;
            add_from_index(
                &mut plan,
                &["libxess_fg.dll", "libxell.dll", "libxess.dll"],
                index,
                &game_names,
            )?;
        } else if fsrfg_ok {
            // OptiFG requires HUDFix for FSR-FG (HUD ghosting otherwise), Limit 1 on UE.
            fg_input = "upscaler";
            fg_output = "fsrfg";
            fg_replacement = "None";
            optifg_hudfix = true;
            add_from_index(
                &mut plan,
                &["amd_fidelityfx_framegeneration_dx12.dll"],
                index,
                &game_names,
            )?;
            add_from_index(
                &mut plan,
                &["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_dx12.dll"],
                index,
                &game_names,
            )?;
        } else if nukems_ok {
            fg_input = "dlssg";
            fg_output = "dlssg";
            fg_replacement = "Nukems";
            interpolation_section = Some(("DLSSG", 1));
            add_from_index(
                &mut plan,
                &["dlssg_to_fsr3_amd_is_better.dll"],
                index,
                &game_names,
            )?;
        } else {
            return Err(AppError(format!(
                "Aucune chaîne de Frame Generation vérifiée pour {}.",
                fg
            )));
        }
    }

    let ini_name = if engine == ENGINE_OPTISCALER {
        "OptiScaler.ini"
    } else {
        "nvngx.ini"
    };
    let template = index
        .path(ini_name)
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    let ini = generate_ini(
        engine,
        &template,
        upscaling,
        mult,
        fg_input,
        fg_output,
        fg_replacement,
        interpolation_section,
        optifg_hudfix,
        game.is_unreal_engine,
        index,
    );
    plan.insert(ini_name.to_string(), ini.into_bytes());

    // Documented Unreal Engine hotfixes for crashes / inactive FG. Only written when a
    // per-game Engine.ini is found; still backed up and reverted by the manifest.
    let ue5_ini = if game.is_unreal_engine && mult.is_some() {
        crate::games::unreal_engine_ini_path(&root, &game.name).map(|ini_path| {
            let current = fs::read_to_string(&ini_path).unwrap_or_default();
            let updated = patch_engine_ini(&current, fg_input);
            (ini_path, updated.into_bytes())
        })
    } else {
        None
    };

    let files: FilePlan = plan
        .into_iter()
        .map(|(rel, bytes)| (rel, bytes, None))
        .collect();
    Ok((files, ue5_ini))
}

fn choose_proxy(root: &Path, engine: &str, is_ue5: bool) -> AppResult<String> {
    // On UE5, prefer version.dll/winmm.dll over dxgi.dll to avoid DXGI/Streamline hook conflicts.
    let candidates: &[&str] = if engine == ENGINE_OPTISCALER && is_ue5 {
        &[
            "version.dll", "winmm.dll", "dxgi.dll", "d3d12.dll", "dbghelp.dll", "wininet.dll",
            "winhttp.dll",
        ]
    } else if engine == ENGINE_OPTISCALER {
        PROXY_NAMES
    } else {
        &["dxgi.dll", "version.dll", "winmm.dll"]
    };
    for name in candidates {
        if !root.join(name).exists() {
            return Ok((*name).to_string());
        }
    }
    Err(AppError(
        "Tous les noms de DLL proxy sont déjà occupés dans le dossier du jeu.".into(),
    ))
}

#[allow(clippy::too_many_arguments)]
fn generate_ini(
    engine: &str,
    template: &str,
    upscaling: &str,
    mult: Option<u8>,
    fg_input: &str,
    fg_output: &str,
    fg_replacement: &str,
    interpolation: Option<(&str, u8)>,
    optifg_hudfix: bool,
    is_ue5: bool,
    index: &DllIndex,
) -> String {
    let mut changes: Vec<(&str, &str, String)> = Vec::new();

    let (dx12, dx11, vulkan) = match upscaling {
        "DLSS" => ("dlss", "dlss", "dlss"),
        "FSR" => {
            let dx12 = if index.has("amd_fidelityfx_scaler.dll")
                || index.has("amd_fidelityfx_loader_dx12.dll")
            {
                "ffx"
            } else if index.has("amd_fidelityfx_vk.dll") {
                "fsr22"
            } else {
                "fsr22"
            };
            (dx12, "fsr22", "fsr22")
        }
        "XeSS" => ("xess", "xess_12", "xess"),
        _ => ("auto", "auto", "auto"),
    };
    changes.push(("Upscalers", "Dx12Upscaler", dx12.to_string()));
    if engine == ENGINE_OPTISCALER {
        changes.push(("Upscalers", "Dx11Upscaler", dx11.to_string()));
        changes.push(("Upscalers", "VulkanUpscaler", vulkan.to_string()));
    }

    if engine == ENGINE_OPTISCALER {
        changes.push(("FrameGen", "Enabled", if mult.is_some() { "true" } else { "false" }.into()));
        changes.push(("FrameGen", "FGInput", fg_input.into()));
        changes.push(("FrameGen", "FGOutput", fg_output.into()));
        changes.push(("FrameGen", "FGNvngxReplacement", fg_replacement.into()));
        if let Some((section, count)) = interpolation {
            changes.push((section, "InterpolationCount", count.to_string()));
        }
        if optifg_hudfix {
            changes.push(("[OptiFG]", "HUDFix", "true".into()));
            if is_ue5 {
                changes.push(("[OptiFG]", "HUDLimit", "1".into()));
            }
            // Async FSR-FG is crash-prone on UE5.
            changes.push(("[FSRFG]", "AllowAsync", "false".into()));
        }
        if fg_input == "xefg" || fg_output == "xefg" {
            // XeFG requires borderless; exclusive fullscreen breaks it.
            changes.push(("[XeFG]", "ForceBorderless", "true".into()));
        }
    }

    patch_ini(template, &changes)
}

/// Documented UE5 Engine.ini fixes (OptiScaler Wiki: Unreal Engine Tweaks).
/// Only the hotfixes matching the selected FG input are written; all other settings stay intact.
fn patch_engine_ini(content: &str, fg_input: &str) -> String {
    let mut changes: Vec<(&str, &str, String)> = Vec::new();
    let section = "SystemSettings";

    // Disable dilated motion vectors for OptiFG / XeFG with DLSS inputs and Streamline.
    if fg_input == "upscaler" || fg_input == "xefg" || fg_input == "nvngxfg" || fg_input == "dlssg" {
        changes.push((section, "r.NGX.DLSS.DilateMotionVectors", "0".into()));
        changes.push((section, "r.Streamline.DilateMotionVectors", "0".into()));
    }
    // FSR2/FSR3 native DX12 prevents crashes on UE5.
    changes.push((section, "r.FidelityFX.FSR2.UseNativeDX12", "1".into()));
    changes.push((section, "r.FidelityFX.FSR3.UseNativeDX12", "1".into()));
    changes.push((section, "r.FidelityFX.FSR3.UseRHI", "0".into()));
    // Force FSR-FG / DLSSG availability when using FG paths that need them.
    if fg_input == "upscaler" || fg_input == "nvngxfg" || fg_input == "dlssg" {
        changes.push((section, "r.FidelityFX.FI.Enabled", "1".into()));
        changes.push((section, "r.ngx.dlss.enable", "1".into()));
        changes.push((section, "r.Streamline.InitializePlugin", "1".into()));
        changes.push((section, "r.Streamline.DLSSG.Enable", "1".into()));
    }
    // Upscaler plugin enabled (TSR).
    changes.push((section, "r.AntiAliasingMethod", "4".into()));
    changes.push((section, "r.TemporalAA.Upscaler", "1".into()));

    patch_ini(content, &changes)
}

fn patch_ini(content: &str, changes: &[(&str, &str, String)]) -> String {
    let mut lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
    let mut section = String::new();
    let mut found: Vec<(usize, usize)> = Vec::new(); // (change index, line index)

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
        } else if let Some((key, _)) = trimmed.split_once('=') {
            let key = key.trim().to_lowercase();
            for (ci, (sec, k, _)) in changes.iter().enumerate() {
                if sec.eq_ignore_ascii_case(&section) && k.eq_ignore_ascii_case(&key) {
                    found.push((ci, idx));
                }
            }
        }
    }

    let mut patched = vec![false; changes.len()];
    for (ci, li) in found {
        let (_, key, val) = &changes[ci];
        lines[li] = format!("{}={}", key, val);
        patched[ci] = true;
    }

    for (ci, (sec, key, val)) in changes.iter().enumerate() {
        if patched[ci] {
            continue;
        }
        // Append under existing matching section, or create it at the end.
        let section_header = format!("[{}]", sec);
        let mut insert_at = None;
        for (i, line) in lines.iter().enumerate() {
            if line.trim().eq_ignore_ascii_case(&section_header) {
                let mut end = i + 1;
                while end < lines.len() {
                    let t = lines[end].trim();
                    if t.starts_with('[') && t.ends_with(']') {
                        break;
                    }
                    end += 1;
                }
                insert_at = Some(end);
                break;
            }
        }
        match insert_at {
            Some(at) => lines.insert(at, format!("{}={}", key, val)),
            None => {
                if !lines.is_empty() && !lines.last().unwrap().trim().is_empty() {
                    lines.push(String::new());
                }
                lines.push(section_header);
                lines.push(format!("{}={}", key, val));
            }
        }
    }
    format!("{}\n", lines.join("\r\n"))
}

fn refresh_game(app: &AppHandle, game_id: &str) -> AppResult<crate::state::GameInfo> {
    let st = state(app)?;
    let mut store = st.games_store()?;
    let game = store
        .last_detected
        .iter()
        .find(|g| g.id == game_id)
        .cloned()
        .ok_or_else(|| AppError(format!("Jeu introuvable : {}", game_id)))?;
    let refreshed = crate::games::enrich_game_for_refresh(game);
    if let Some(slot) = store.last_detected.iter_mut().find(|g| g.id == game_id) {
        *slot = refreshed.clone();
    }
    st.save_games_store(&store)?;
    let _ = app.emit(crate::state::EVENT_GAMES, &store.last_detected);
    Ok(refreshed)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn safe_id_path(rel: &str) -> String {
    rel.replace('\\', "/")
        .split('/')
        .map(safe_id)
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_ini_updates_existing_and_appends_new_keys() {
        let original = "[Upscalers]\r\nDx12Upscaler=auto\r\n\r\n[FrameGen]\r\nEnabled=false\r\n";
        let result = patch_ini(
            original,
            &[
                ("Upscalers", "Dx12Upscaler", "dlss".into()),
                ("FrameGen", "Enabled", "true".into()),
                ("DLSSG", "InterpolationCount", "2".into()),
            ],
        );
        assert!(result.contains("Dx12Upscaler=dlss"));
        assert!(result.contains("Enabled=true"));
        assert!(result.contains("[DLSSG]\r\nInterpolationCount=2"));
    }

    #[test]
    fn restore_changes_round_trip() {
        let dir = std::env::temp_dir().join(format!("framepilot_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let original = dir.join("dxgi.dll");
        let added = dir.join("OptiScaler.ini");
        fs::write(&original, b"ORIGINAL").unwrap();
        let orig_hash = sha256_hex(b"ORIGINAL");
        let added_hash = sha256_hex(b"CONFIG");

        let changes = vec![
            FileChange {
                relative_path: "dxgi.dll".into(),
                action: "replaced".into(),
                sha256: sha256_hex(b"PROXY"),
                original_sha256: Some(orig_hash),
                backup_path: Some(dir.join("backup_dxgi.dll").to_string_lossy().into_owned()),
                absolute_path: None,
            },
            FileChange {
                relative_path: "OptiScaler.ini".into(),
                action: "added".into(),
                sha256: added_hash,
                original_sha256: None,
                backup_path: None,
                absolute_path: None,
            },
        ];
        fs::write(dir.join("backup_dxgi.dll"), b"ORIGINAL").unwrap();
        fs::write(&original, b"PROXY").unwrap();
        fs::write(&added, b"CONFIG").unwrap();

        let restored = restore_changes(&dir, &changes).unwrap();
        assert_eq!(restored.len(), 2);
        assert_eq!(fs::read(&original).unwrap(), b"ORIGINAL");
        assert!(!added.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ue5_engine_ini_hotfixes_are_idempotent() {
        let base = "[SystemSettings]\r\nr.Shadow.Virtual.Enable=1\r\n";
        let once = patch_engine_ini(base, "upscaler");
        let twice = patch_engine_ini(&once, "upscaler");
        assert_eq!(once, twice);
        assert!(once.contains("r.NGX.DLSS.DilateMotionVectors=0"));
        assert!(once.contains("r.FidelityFX.FSR2.UseNativeDX12=1"));
        assert!(once.contains("r.FidelityFX.FI.Enabled=1"));
        assert!(once.contains("r.Shadow.Virtual.Enable=1"));
    }

    #[test]
    fn restore_changes_honors_absolute_path() {
        let dir = std::env::temp_dir().join(format!("framepilot_abs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let outside = dir.join("Engine.ini");
        fs::write(&outside, b"MODIFIED").unwrap();
        let changes = vec![FileChange {
            relative_path: "UE5/Engine.ini".into(),
            action: "replaced".into(),
            sha256: sha256_hex(b"MODIFIED"),
            original_sha256: Some(sha256_hex(b"ORIGINAL")),
            backup_path: Some(dir.join("backup_engine.ini").to_string_lossy().into_owned()),
            absolute_path: Some(outside.to_string_lossy().into_owned()),
        }];
        fs::write(dir.join("backup_engine.ini"), b"ORIGINAL").unwrap();
        let restored = restore_changes(&dir, &changes).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(fs::read(&outside).unwrap(), b"ORIGINAL");
        let _ = fs::remove_dir_all(&dir);
    }
}
