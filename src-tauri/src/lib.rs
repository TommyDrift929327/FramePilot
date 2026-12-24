#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apply;
mod commands;
mod compatibility;
mod engine;
mod games;
mod gpu;
mod state;
mod updater;

use state::{show_main_window, tray_menu, State};
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--background") {
                return;
            }
            if updater::latest_release(app).is_some() {
                updater::show_update_window(app);
            } else {
                show_main_window(app);
            }
        }))
        .setup(|app| {
            let st = std::sync::Arc::new(State::init(app.handle())?);
            app.manage(st);
            let handle = app.handle().clone();

            let menu = tray_menu(&handle)?;
            let icon = app.default_window_icon().cloned();
            let mut tray = tauri::tray::TrayIconBuilder::with_id("framepilot-tray")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .title("FramePilot")
                .tooltip("FramePilot");
            if let Some(image) = icon {
                tray = tray.icon(image);
            }
            tray.build(&handle).map_err(|e| state::AppError(e.to_string()))?;

            updater::register_notification_click(&handle);

            if std::env::args_os().any(|a| a == "--background") {
                if let Some(window) = handle.get_webview_window("main") {
                    window.hide()?;
                }
            }

            updater::start_background_monitor(handle.clone());
            let game_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let _ = games::detect_games(&game_handle);
            });

            Ok(())
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window(app),
            "check" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    updater::check_for_updates(&handle, true).await;
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_games,
            commands::refresh_games,
            commands::add_game_folder,
            commands::remove_game_folder,
            commands::pick_game_folder,
            commands::get_gpu,
            commands::get_compatibility,
            commands::get_engine_inventory,
            commands::get_settings,
            commands::update_settings,
            commands::get_data_paths,
            commands::get_applied_settings,
            commands::apply_game_settings,
            commands::restore_game_files,
            commands::get_update_status,
            commands::check_updates_now,
            commands::get_latest_release,
            commands::open_update_window,
            commands::install_latest_update
        ])
        .build(tauri::generate_context!())
        .expect("FramePilot : erreur de construction")
        .run(|_app, _event| {});
}
