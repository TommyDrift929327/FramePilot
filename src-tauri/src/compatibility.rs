use crate::engine::{DllIndex, ENGINE_DLSS_ENABLER, ENGINE_OPTISCALER};
use crate::state::{CompatibilityReport, GameInfo, GpuInfo, GpuVendor, OptionStatus};
use std::collections::{BTreeMap, BTreeSet};

const UPSCALER_INPUTS: &[&str] = &[
    "nvngx_dlss.dll",
    "libxess.dll",
    "libxess_dx11.dll",
    "amd_fidelityfx_dx12.dll",
    "amd_fidelityfx_loader_dx12.dll",
    "sl.interposer.dll",
];

/// Native DLSS-FG evidence. `sl.interposer.dll` alone only proves Streamline, not DLSSG.
const DLSSG_EVIDENCE: &[&str] = &["nvngx_dlssg.dll", "sl.dlss_g.dll"];

const FSR_BACKENDS: &[&str] = &[
    "amd_fidelityfx_dx12.dll",
    "amd_fidelityfx_vk.dll",
    "amd_fidelityfx_loader_dx12.dll",
    "amd_fidelityfx_scaler.dll",
];

/// The universal remedy: Tim's OpenCode prompt fills engines/ and dll/ from official sources.
const ENGINE_FIX: &str =
    "Solution : ouvre Paramètres, clique « Coller le prompt » (l'OpenCode de Tim remplit engines/ et dll/ depuis les sources officielles), puis clique « Actualiser ».";

pub fn analyze(game: &GameInfo, gpu: &GpuInfo, index: &DllIndex) -> CompatibilityReport {
    let mut upscaling = BTreeMap::new();
    let mut frame_generation = BTreeMap::new();
    let mut warnings = Vec::new();
    let mut blocker: Option<String> = None;

    if let Some(note) = &gpu.note {
        warnings.push(format!(
            "{} Solution : mets à jour le pilote GPU, puis relance une analyse.",
            note
        ));
    }
    if game.api.is_none() {
        warnings.push(
            "API graphique du jeu non confirmée : la compatibilité repose uniquement sur les DLL réellement détectées dans le dossier du jeu. Solution : lance une partie une fois pour vérifier que le jeu fonctionne, puis relance une analyse."
                .into(),
        );
    }

    let anticheat = game.issues.iter().any(|i| i.contains("Anti-triche"));
    if anticheat {
        warnings.push("Jeu protégé par un anti-triche : aucune modification n'est autorisée".into());
        blocker = Some(
            "Anti-triche détecté : FramePilot n'applique aucune modification, pour éviter tout bannissement. Solution : joue en vanilla, ou retire ce jeu de la bibliothèque."
                .into(),
        );
    }

    let has_engine = index.has_optiscaler() || index.has_dlss_enabler();
    if !has_engine && !anticheat {
        blocker = Some(format!(
            "Aucun moteur installé dans engines/ : aucune technologie ne peut être injectée. {}",
            ENGINE_FIX
        ));
    }

    let preferred_engine = preferred_engine(index);
    let game_files: BTreeSet<String> = game
        .detected_files
        .iter()
        .map(|f| f.rsplit('/').next().unwrap_or(f).to_lowercase())
        .collect();
    let has_input = UPSCALER_INPUTS.iter().any(|f| game_files.contains(*f));
    let has_dlssg_game = DLSSG_EVIDENCE.iter().any(|f| game_files.contains(*f));
    let has_fsrfg_game = game_files.contains("amd_fidelityfx_framegeneration_dx12.dll");
    let ue5 = game.is_unreal_engine;
    // OptiScaler docs: in-game XeSS on Unreal Engine provides no depth, so it is not
    // a valid input for Frame Generation / OptiFG.
    let has_ue_valid_fg_input = !ue5
        || game_files.contains("nvngx_dlss.dll")
        || game_files.contains("amd_fidelityfx_dx12.dll")
        || game_files.contains("amd_fidelityfx_loader_dx12.dll")
        || game_files.contains("sl.interposer.dll");
    // Arturs needs nvngx_dlssg.dll and dlss-enabler-headless.dll from the same package.
    let arturs_coherent = match (
        index.path("dlss-enabler-headless.dll"),
        index.path("nvngx_dlssg.dll"),
    ) {
        (Some(a), Some(d)) => a.parent() == d.parent(),
        _ => false,
    };
    if ue5 {
        warnings.push(
            "Jeu Unreal Engine détecté : les réglages Engine.ini (motion vectors, DX12 natif, DLSS-G) sont appliqués automatiquement et sauvegardés. Le FG expérimental (OptiFG) reste sensible au titre : vérifie l'overlay OptiScaler (touche Insert) au premier lancement."
                .into(),
        );
    }
    let no_input_fix: String =
        "Solution : ce jeu n'embarque aucune DLL d'upscaling native, rien n'est injectable. Choisis « Désactivé », ou vérifie un autre jeu.".into();

    upscaling.insert(
        "Disabled".into(),
        OptionStatus {
            available: true,
            reason: "Aucune technologie d'upscaling appliquée".into(),
            missing: vec![],
            fix: None,
            engine: None,
        },
    );

    // --- DLSS ---
    let dlss_status = if anticheat {
        blocked_anticheat()
    } else if gpu.vendor != GpuVendor::Nvidia || !gpu.is_rtx {
        unavailable(
            "DLSS nécessite un GPU NVIDIA RTX (Tensor Cores). Aucune compatibilité garantie sur ce GPU.",
            vec![],
            Some("Solution : choisis FSR ou XeSS, qui fonctionnent sans Tensor Cores.".into()),
        )
    } else if !has_engine {
        unavailable(
            "Aucun moteur installé dans engines/ (OptiScaler ou DLSS Enabler).",
            vec!["engines/OptiScaler/OptiScaler.dll ou engines/DLSS-Enabler/dlss-enabler.asi".into()],
            Some(ENGINE_FIX.into()),
        )
    } else if !has_input && !index.has("nvngx_dlss.dll") {
        unavailable(
            "Le jeu ne présente aucune API d'upscaling exploitable (DLSS2+/FSR2+/XeSS).",
            vec!["DLL d'upscaling native dans le dossier du jeu".into()],
            Some(no_input_fix.clone()),
        )
    } else if !has_input {
        unavailable(
            "OptiScaler / DLSS Enabler nécessitent une API d'upscaling native dans le jeu (DLSS2+, FSR2+ ou XeSS).",
            vec!["nvngx_dlss.dll ou amd_fidelityfx_dx12.dll ou libxess.dll dans le jeu".into()],
            Some(no_input_fix.clone()),
        )
    } else if !index.has("nvngx_dlss.dll") && !game_files.contains("nvngx_dlss.dll") {
        unavailable(
            "Bibliothèque DLSS absente.",
            vec!["nvngx_dlss.dll dans dll/DLSS/".into()],
            Some(format!("Solution : copie nvngx_dlss.dll dans dll/DLSS/, ou {}. ", ENGINE_FIX)),
        )
    } else {
        available(
            format!(
                "DLSS vérifié : GPU {} + API d'upscaling détectée + moteur {}.",
                gpu.name,
                preferred_engine.clone().unwrap_or_default()
            ),
            preferred_engine.clone(),
        )
    };
    upscaling.insert("DLSS".into(), dlss_status);

    // --- FSR ---
    let fsr_status = if anticheat {
        blocked_anticheat()
    } else if !has_engine {
        unavailable(
            "Aucun moteur installé dans engines/ (OptiScaler ou DLSS Enabler).",
            vec!["engines/OptiScaler/OptiScaler.dll ou engines/DLSS-Enabler/dlss-enabler.asi".into()],
            Some(ENGINE_FIX.into()),
        )
    } else {
        let mut missing = Vec::new();
        if !has_input {
            missing.push("DLL d'upscaling native dans le jeu (nvngx_dlss.dll, amd_fidelityfx_dx12.dll ou libxess.dll)".into());
        }
        let backend = FSR_BACKENDS.iter().find(|f| index.has(f));
        if backend.is_none() {
            missing.push("amd_fidelityfx_dx12.dll ou amd_fidelityfx_vk.dll dans dll/FSR/".into());
        }
        if missing.is_empty() {
            available(
                format!(
                    "FSR vérifié : moteur {} + backend {} + API d'upscaling détectée.",
                    preferred_engine.clone().unwrap_or_default(),
                    backend.unwrap()
                ),
                preferred_engine.clone(),
            )
        } else {
            unavailable(
                "Conditions FSR non réunies.",
                missing,
                Some(format!("Solution : complète les fichiers manquants ci-dessous, ou {}. ", ENGINE_FIX)),
            )
        }
    };
    upscaling.insert("FSR".into(), fsr_status);

    // --- XeSS ---
    let xess_status = if anticheat {
        blocked_anticheat()
    } else if !has_engine {
        unavailable(
            "Aucun moteur installé dans engines/ (OptiScaler ou DLSS Enabler).",
            vec!["engines/OptiScaler/OptiScaler.dll ou engines/DLSS-Enabler/dlss-enabler.asi".into()],
            Some(ENGINE_FIX.into()),
        )
    } else {
        let mut missing = Vec::new();
        if !has_input {
            missing.push("DLL d'upscaling native dans le jeu (nvngx_dlss.dll, amd_fidelityfx_dx12.dll ou libxess.dll)".into());
        }
        if !index.has("libxess.dll") {
            missing.push("libxess.dll dans dll/XeSS/".into());
        }
        if missing.is_empty() {
            let mut reason = format!(
                "XeSS vérifié : moteur {} + libxess.dll + API d'upscaling détectée.",
                preferred_engine.clone().unwrap_or_default()
            );
            if !gpu.is_arc {
                reason.push_str(" Sur ce GPU non-Intel, XeSS utilise DP4a : performances variables selon le pilote.");
            }
            available(reason, preferred_engine.clone())
        } else {
            unavailable(
                "Conditions XeSS non réunies.",
                missing,
                Some(format!("Solution : complète les fichiers manquants ci-dessous, ou {}. ", ENGINE_FIX)),
            )
        }
    };
    upscaling.insert("XeSS".into(), xess_status);

    frame_generation.insert(
        "Off".into(),
        OptionStatus {
            available: true,
            reason: "Aucune génération de frames appliquée".into(),
            missing: vec![],
            fix: None,
            engine: None,
        },
    );

    // --- Frame Generation x2..x6 ---
    // Only OptiScaler exposes verified per-multiplier controls in OptiScaler.ini.
    for mult in 2..=6u8 {
        let key = format!("x{}", mult);
        let status = if anticheat {
            blocked_anticheat()
        } else if !index.has_optiscaler() {
            unavailable(
                "Le contrôle du multiplicateur de Frame Generation nécessite OptiScaler (dlss-enabler ne fournit pas ce réglage vérifiable).",
                vec!["engines/OptiScaler/OptiScaler.dll".into()],
                Some(format!("Solution : installe OptiScaler. {}", ENGINE_FIX)),
            )
        } else if !has_input || !has_ue_valid_fg_input {
            unavailable(
                if ue5 {
                    "Sur Unreal Engine, l'entrée XeSS du jeu ne fournit pas la profondeur : la Frame Generation ne peut pas être injectée depuis une entrée XeSS."
                } else {
                    "Aucune API d'upscaling native détectée dans le jeu : OptiScaler ne peut pas injecter la génération de frames."
                },
                vec!["nvngx_dlss.dll ou amd_fidelityfx_dx12.dll dans le jeu".into()],
                Some(no_input_fix.clone()),
            )
        } else {
            let arturs_ok = has_dlssg_game
                && index.has("dlss-enabler-headless.dll")
                && arturs_coherent
                && (index.has("nvngx_dlssg.dll") || game_files.contains("nvngx_dlssg.dll"));
            let xefg_ok = mult <= 4
                && index.has("libxess_fg.dll")
                && index.has("libxell.dll")
                && (has_dlssg_game || has_fsrfg_game || index.has("amd_fidelityfx_framegeneration_dx12.dll"));
            let fsrfg_ok = mult == 2
                && (has_fsrfg_game || index.has("amd_fidelityfx_framegeneration_dx12.dll"))
                && (index.has("amd_fidelityfx_dx12.dll")
                    || index.has("amd_fidelityfx_loader_dx12.dll")
                    || game_files.contains("amd_fidelityfx_dx12.dll"));
            let nukems_ok = mult == 2
                && has_dlssg_game
                && (index.has("dlssg_to_fsr3_amd_is_better.dll")
                    || game_files.contains("dlssg_to_fsr3_amd_is_better.dll"));

            if arturs_ok {
                available(
                    format!(
                        "Frame Generation x{} via OptiScaler + DLSS Enabler headless (FGInput=nvngxfg, FGOutput=auto, FGNvngxReplacement=Arturs, [DLSSG] InterpolationCount={}).",
                        mult, mult - 1
                    ),
                    Some(ENGINE_OPTISCALER.into()),
                )
            } else if xefg_ok {
                available(
                    format!(
                        "Frame Generation x{} via XeFG (FGInput=xefg, FGOutput=xefg, bordeless forcé, HUDFix activé).",
                        mult
                    ),
                    Some(ENGINE_OPTISCALER.into()),
                )
            } else if fsrfg_ok {
                available(
                    "Frame Generation x2 via OptiFG + FSR-FG (FGInput=upscaler, FGOutput=fsrfg, HUDFix activé).".into(),
                    Some(ENGINE_OPTISCALER.into()),
                )
            } else if nukems_ok {
                available(
                    "Frame Generation x2 via dlssg-to-fsr3 (Nukem's, DLSSG natif requis dans le jeu).".into(),
                    Some(ENGINE_OPTISCALER.into()),
                )
            } else {
                // Report concrete missing requirements for the most capable path available.
                let mut missing = Vec::new();
                if !has_dlssg_game {
                    missing.push("DLSSG/Streamline natif dans le jeu (sl.interposer.dll ou nvngx_dlssg.dll)".into());
                }
                if !index.has("dlss-enabler-headless.dll") {
                    missing.push("dlss-enabler-headless.dll dans dll/FrameGeneration/".into());
                }
                if !arturs_coherent {
                    missing.push("dlss-enabler-headless.dll et nvngx_dlssg.dll doivent provenir du même dossier (versions cohérentes)".into());
                }
                if !index.has("nvngx_dlssg.dll") && !game_files.contains("nvngx_dlssg.dll") {
                    missing.push("nvngx_dlssg.dll dans dll/FrameGeneration/".into());
                }
                if mult <= 4 && (!index.has("libxess_fg.dll") || !index.has("libxell.dll")) {
                    missing.push("libxess_fg.dll + libxell.dll dans dll/FrameGeneration/".into());
                }
                if mult == 2 && !index.has("amd_fidelityfx_framegeneration_dx12.dll") && !has_fsrfg_game {
                    missing.push("amd_fidelityfx_framegeneration_dx12.dll dans dll/FrameGeneration/".into());
                }
                unavailable(
                    format!("Frame Generation x{} non vérifiable avec les fichiers présents.", mult),
                    missing,
                    Some(format!(
                        "Solution : complète les fichiers manquants ci-dessous (dll/FrameGeneration/), ou {}. ",
                        ENGINE_FIX
                    )),
                )
            }
        };
        frame_generation.insert(key, status);
    }

    CompatibilityReport {
        game_id: game.id.clone(),
        gpu: gpu.clone(),
        upscaling,
        frame_generation,
        engine_files: index.inventory.clone(),
        warnings,
        blocker,
    }
}

fn available(reason: String, engine: Option<String>) -> OptionStatus {
    OptionStatus {
        available: true,
        reason,
        missing: vec![],
        fix: None,
        engine,
    }
}

fn unavailable(reason: impl Into<String>, missing: Vec<String>, fix: Option<String>) -> OptionStatus {
    OptionStatus {
        available: false,
        reason: reason.into(),
        missing,
        fix,
        engine: None,
    }
}

fn blocked_anticheat() -> OptionStatus {
    unavailable(
        "Anti-triche détecté dans ce jeu : FramePilot refuse d'y appliquer des modifications.",
        vec![],
        Some("Solution : joue en vanilla, ou retire ce jeu de la bibliothèque.".into()),
    )
}

pub fn preferred_engine(index: &DllIndex) -> Option<String> {
    if index.has_optiscaler() {
        Some(ENGINE_OPTISCALER.into())
    } else if index.has_dlss_enabler() {
        Some(ENGINE_DLSS_ENABLER.into())
    } else {
        None
    }
}