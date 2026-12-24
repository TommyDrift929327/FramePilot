use crate::state::{
    emit_status, now_iso, state, AppError, AppResult, ReleaseInfo, UpdateCache, UpdateProgress,
    UpdateState, UPDATE_CHECK_INTERVAL_SECS, EVENT_UPDATE_AVAILABLE, EVENT_UPDATE_PROGRESS,
    EVENT_UPDATE_STATUS,
};
use reqwest::header::{ACCEPT, ETAG, IF_NONE_MATCH, USER_AGENT};
use semver::Version;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn start_background_monitor(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Fixed 5-second check interval, not configurable.
        loop {
            let _ = check_for_updates(&app, false).await;
            tokio::time::sleep(std::time::Duration::from_secs(UPDATE_CHECK_INTERVAL_SECS)).await;
        }
    });
}

pub async fn check_for_updates(app: &AppHandle, force: bool) -> UpdateState {
    let Ok(st) = state(app) else {
        return error_state("État de l'application indisponible");
    };
    let Ok(settings) = st.settings() else {
        return error_state("Configuration illisible");
    };
    if settings.github_repo.trim().is_empty() {
        return UpdateState {
            status: "disabled".into(),
            current_version: CURRENT_VERSION.into(),
            release: None,
            message: Some("Dépôt GitHub non configuré".into()),
            checked_at: Some(now_iso()),
        };
    }

    if !force {
        let now = epoch_secs();
        if st.next_check_epoch.load(Ordering::Relaxed) > now {
            let cache = st.update_cache().unwrap_or_default();
            return state_from_cache(&cache);
        }
    }

    if st
        .checking
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return st.update_cache().unwrap_or_default().into_state();
    }

    let result = fetch_and_evaluate(app, &settings.github_repo, force).await;
    st.checking.store(false, Ordering::SeqCst);
    match result {
        Ok(s) => {
            // Fixed 5-second cadence in every case: no backoff, no user-configurable interval.
            st.next_check_epoch.store(0, Ordering::Relaxed);
            if let Ok(mut last) = st.last_status_message.lock() {
                *last = None;
            }
            let _ = app.emit(EVENT_UPDATE_STATUS, &s);
            s
        }
        Err(e) => {
            // Emit the same warning only once instead of spamming every cycle.
            let message = e.to_string();
            let fresh = st
                .last_status_message
                .lock()
                .map(|mut last| {
                    let changed = last.as_deref() != Some(message.as_str());
                    *last = Some(message.clone());
                    changed
                })
                .unwrap_or(true);
            if fresh {
                emit_status(app, "warning", format!("Vérification silencieuse : {}", message));
            }
            let s = error_state(&message);
            let _ = app.emit(EVENT_UPDATE_STATUS, &s);
            s
        }
    }
}

async fn fetch_and_evaluate(
    app: &AppHandle,
    repo: &str,
    force: bool,
) -> AppResult<UpdateState> {
    let st = state(app)?;
    let mut cache = st.update_cache().unwrap_or_default();
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo.trim_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()?;

    let mut request = client
        .get(&url)
        .header(USER_AGENT, format!("FramePilot/{}", CURRENT_VERSION))
        .header(ACCEPT, "application/vnd.github+json");
    if !force {
        if let Some(etag) = &cache.etag {
            request = request.header(IF_NONE_MATCH, etag.clone());
        }
    }

    let response = request.send().await?;
    let status = response.status();
    cache.last_check_epoch = epoch_secs();

    if status.as_u16() == 304 {
        cache.last_status = "up_to_date_or_cached".into();
        st.save_update_cache(&cache)?;
        return Ok(evaluate_release(app, &mut cache, None));
    }
    if status.as_u16() == 404 {
        cache.last_status = "no_release".into();
        cache.release = None;
        st.save_update_cache(&cache)?;
        return Ok(UpdateState {
            status: "up_to_date".into(),
            current_version: CURRENT_VERSION.into(),
            release: None,
            message: Some("Aucune release GitHub publiée".into()),
            checked_at: Some(now_iso()),
        });
    }
    if status.as_u16() == 403 || status.as_u16() == 429 {
        // Respect the rate-limit reset: later cycles read the cache instead of hammering GitHub.
        if let Some(reset) = response
            .headers()
            .get("x-ratelimit-reset")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
        {
            st.next_check_epoch.store(reset.saturating_add(5), Ordering::Relaxed);
        }
        return Err(AppError(format!("Limite GitHub atteinte (HTTP {})", status)));
    }
    if !status.is_success() {
        return Err(AppError(format!("GitHub a répondu HTTP {}", status)));
    }

    if let Some(etag) = response.headers().get(ETAG).and_then(|v| v.to_str().ok()) {
        cache.etag = Some(etag.to_string());
    }
    let body: serde_json::Value = response.json().await?;
    let release = ReleaseInfo {
        tag: body.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        name: body
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                body.get("tag_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Release")
                    .to_string()
            }),
        body: body.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        url: body.get("html_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        version: parse_version(
            body.get("tag_name").and_then(|v| v.as_str()).unwrap_or(""),
            body.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        )
        .unwrap_or_default(),
        published_at: body.get("published_at").and_then(|v| v.as_str()).map(|s| s.to_string()),
    };
    cache.release = Some(release.clone());
    cache.last_status = "fetched".into();
    st.save_update_cache(&cache)?;
    Ok(evaluate_release(app, &mut cache, Some(release)))
}

fn evaluate_release(
    app: &AppHandle,
    cache: &mut UpdateCache,
    fresh: Option<ReleaseInfo>,
) -> UpdateState {
    let current = Version::parse(CURRENT_VERSION).unwrap_or(Version::new(0, 1, 0));
    let release = fresh.or_else(|| cache.release.clone());

    let available = release.as_ref().and_then(|r| Version::parse(&r.version).ok())
        .map(|v| v > current)
        .unwrap_or(false);

    if available {
        let r = release.clone().unwrap();
        cache.last_status = "available".into();
        let _ = state(app).and_then(|st| st.save_update_cache(cache));
        if cache.notified_version.as_deref() != Some(r.version.as_str()) {
            cache.notified_version = Some(r.version.clone());
            let _ = state(app).and_then(|st| st.save_update_cache(cache));
            notify_and_announce(app, &r);
        }
        UpdateState {
            status: "available".into(),
            current_version: CURRENT_VERSION.into(),
            release: Some(r),
            message: None,
            checked_at: Some(now_iso()),
        }
    } else {
        cache.last_status = "up_to_date".into();
        cache.release = None;
        let _ = state(app).and_then(|st| st.save_update_cache(cache));
        UpdateState {
            status: "up_to_date".into(),
            current_version: CURRENT_VERSION.into(),
            release: None,
            message: None,
            checked_at: Some(now_iso()),
        }
    }
}

fn notify_and_announce(app: &AppHandle, release: &ReleaseInfo) {
    let title = format!("FramePilot {} disponible", release.version);
    let body = format!(
        "{} — cliquez pour consulter la release et installer",
        release.name
    );
    if let Err(e) = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show()
    {
        emit_status(app, "warning", format!("Notification Windows impossible : {}", e));
    }
    let _ = app.emit(EVENT_UPDATE_AVAILABLE, release);
}

pub fn register_notification_click(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.notification().on_action(move |_action| {
        let handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            show_update_window(&handle);
        });
    });
}

pub fn show_update_window(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(window) = app.get_webview_window("update") {
            let _ = window.show();
            let _ = window.set_focus();
            return;
        }
        let _ = WebviewWindowBuilder::new(
            &app,
            "update",
            WebviewUrl::App("#/update".into()),
        )
        .title("FramePilot — Mise à jour")
        .inner_size(860.0, 760.0)
        .min_inner_size(640.0, 520.0)
        .center()
        .resizable(true)
        .build();
    });
}

pub async fn install_update(app: &AppHandle) -> AppResult<String> {
    let st = state(app)?;
    let _guard = st.update_lock.lock().await;
    let settings = st.settings()?;
    if settings.github_repo.trim().is_empty() {
        return Err(AppError("Dépôt GitHub non configuré".into()));
    }

    let release = st.update_cache().unwrap_or_default().release;
    if release.as_ref().and_then(|r| Version::parse(&r.version).ok())
        .map(|v| v <= Version::parse(CURRENT_VERSION).unwrap_or(Version::new(0, 1, 0)))
        .unwrap_or(true)
    {
        return Err(AppError("Aucune mise à jour disponible à installer".into()));
    }

    // Build the endpoint from the detected release tag instead of a hardcoded version,
    // so every release can install the next one.
    let tag = release
        .as_ref()
        .map(|r| {
            let t = r.tag.trim();
            if t.is_empty() {
                format!("FP-{}", r.version)
            } else {
                t.to_string()
            }
        })
        .unwrap_or_else(|| format!("FP-{}", CURRENT_VERSION));
    let endpoint = format!(
        "https://github.com/{}/releases/download/{}/latest.json",
        settings.github_repo.trim_matches('/'),
        tag
    );
    let url = reqwest::Url::parse(&endpoint)
        .map_err(|e| AppError(format!("URL de mise à jour invalide : {}", e)))?;
    let updater = app
        .updater_builder()
        .endpoints(vec![url])?
        .build()?;

    emit_status(app, "info", "Téléchargement de la mise à jour…");
    let update = updater
        .check()
        .await?
        .ok_or_else(|| AppError("Manifest latest.json introuvable dans la release GitHub".into()))?;

    if let Some(expected) = release.as_ref() {
        if update.version.to_string() != expected.version {
            return Err(AppError(format!(
                "Version du paquet ({}) différente de la release affichée ({})",
                update.version, expected.version
            )));
        }
    }

    let handle = app.clone();
    let result = update
        .download_and_install(
            |chunk, total| {
                let _ = handle.emit(
                    EVENT_UPDATE_PROGRESS,
                    UpdateProgress {
                        stage: "download".into(),
                        chunk,
                        total,
                    },
                );
            },
            || {
                let _ = handle.emit(
                    EVENT_UPDATE_PROGRESS,
                    UpdateProgress {
                        stage: "verify".into(),
                        chunk: 0,
                        total: None,
                    },
                );
            },
        )
        .await;

    match result {
        Ok(()) => Ok("Mise à jour installée, redémarrage en cours".into()),
        Err(e) => {
            emit_status(app, "error", format!("Échec de la mise à jour : {}", e));
            Err(AppError(format!("Installation impossible : {}", e)))
        }
    }
}

pub fn latest_release(app: &AppHandle) -> Option<ReleaseInfo> {
    state(app)
        .ok()
        .and_then(|st| st.update_cache().ok())
        .and_then(|c| c.release)
}

fn state_from_cache(cache: &UpdateCache) -> UpdateState {
    let current = Version::parse(CURRENT_VERSION).unwrap_or(Version::new(0, 1, 0));
    let available = cache
        .release
        .as_ref()
        .and_then(|r| Version::parse(&r.version).ok())
        .map(|v| v > current)
        .unwrap_or(false);
    UpdateState {
        status: if available { "available" } else { "up_to_date" }.into(),
        current_version: CURRENT_VERSION.into(),
        release: if available { cache.release.clone() } else { None },
        message: None,
        checked_at: epoch_to_iso(cache.last_check_epoch),
    }
}

impl UpdateCache {
    pub fn into_state(self) -> UpdateState {
        state_from_cache(&self)
    }
}

fn error_state(message: &str) -> UpdateState {
    UpdateState {
        status: "error".into(),
        current_version: CURRENT_VERSION.into(),
        release: None,
        message: Some(message.to_string()),
        checked_at: Some(now_iso()),
    }
}

fn parse_version(tag: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(r"(\d+)\.(\d+)\.(\d+)").ok()?;
    re.captures(tag)
        .or_else(|| re.captures(name))
        .map(|c| format!("{}.{}.{}", &c[1], &c[2], &c[3]))
}

fn epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn epoch_to_iso(secs: u64) -> Option<String> {
    if secs == 0 {
        return None;
    }
    let days = secs / 86400;
    let rem = secs % 86400;
    // Reuse civil date conversion via a lightweight local copy.
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        m,
        d,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    ))
}
