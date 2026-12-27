#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod capslock_hook;
pub mod chart_graphics;
pub mod commands;
pub mod db_store;
pub mod host_api;
pub mod plugin_pkg;
pub mod state;
pub mod trace;
pub mod updater;
pub mod win32_anchor;
pub mod windows_mgr;
pub mod workspace;

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{Manager, WindowEvent};

use crate::state::{
    default_app_data_dir, resolve_plugins_dir, AppState, TauriDialogProvider, TauriEventEmitter,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let app_data_dir = default_app_data_dir();
    let plugins_dir = resolve_plugins_dir(&args, &app_data_dir);
    let app_state = AppState::new(plugins_dir, app_data_dir);
    let panic_tracer = app_state.shared.logger.clone();
    std::panic::set_hook(Box::new(move |info| {
        panic_tracer.write_crash_report(info);
    }));

    tauri::Builder::default()
        .register_uri_scheme_protocol("crplugin", |ctx, request| {
            use cleanreplay_core::seams::safe_join_relative;
            use tauri::http::{header, Response, StatusCode};

            let uri_path = request.uri().path().trim_start_matches('/');
            let mut parts = uri_path.splitn(2, '/');
            let plugin_id = parts.next().unwrap_or("");
            let entry = parts.next().unwrap_or("");

            let valid_id = !plugin_id.is_empty()
                && plugin_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            if !valid_id || entry.is_empty() {
                return Response::builder()
                    .status(StatusCode::BAD_REQUEST)
                    .body(b"invalid plugin iframe path".to_vec())
                    .unwrap();
            }

            let state = ctx.app_handle().state::<AppState>();
            let dir_opt = state.shared.plugin_dirs.lock().unwrap_or_else(|e| e.into_inner()).get(plugin_id).cloned();
            let Some(dir) = dir_opt else {
                state.shared.logger.warn(
                    "ui",
                    format!("crplugin 404 plugin not found: {plugin_id}/{entry}"),
                );
                return Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(b"plugin not found".to_vec())
                    .unwrap();
            };
            let Ok(safe_path) = safe_join_relative(&dir, entry) else {
                state.shared.logger.warn(
                    "ui",
                    format!("crplugin 403 forbidden path: {plugin_id}/{entry}"),
                );
                return Response::builder()
                    .status(StatusCode::FORBIDDEN)
                    .body(b"forbidden path".to_vec())
                    .unwrap();
            };
            let Ok(bytes) = std::fs::read(&safe_path) else {
                state.shared.logger.warn(
                    "ui",
                    format!("crplugin 404 asset missing: {plugin_id}/{entry}"),
                );
                return Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(b"asset not found".to_vec())
                    .unwrap();
            };
            state.shared.logger.info(
                "ui",
                format!("crplugin 200 {plugin_id}/{entry} ({} bytes)", bytes.len()),
            );

            let ext = safe_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let content_type = match ext.as_str() {
                "html" | "htm" => "text/html; charset=utf-8",
                "js" | "mjs" => "text/javascript; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "svg" => "image/svg+xml",
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "json" => "application/json; charset=utf-8",
                "wasm" => "application/wasm",
                "woff2" => "font/woff2",
                _ => "application/octet-stream",
            };

            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, content_type)
                .header(
                    "Content-Security-Policy",
                    "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none';",
                )
                .header("X-Content-Type-Options", "nosniff")
                .body(bytes)
                .unwrap()
        })
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            *state.shared.app_handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
            state
                .shared
                .set_emitter(Arc::new(TauriEventEmitter::new(handle.clone())));
            state
                .shared
                .set_dialog_provider(Arc::new(TauriDialogProvider::new(handle.clone())));

            // Startup crash recovery for interrupted plugin `.staging`/`.rollback` updates
            let rec_notes = plugin_pkg::recover_interrupted_transactions(&state.shared.plugins_dir);
            for note in rec_notes {
                state.shared.logger.warn("plugin_pkg", note);
            }
            // Clear pending_update health marker cleanly if we are running target or newer version
            if let Some(pending) = updater::read_pending_update(&state.shared.config_dir) {
                let cur_ver = env!("CARGO_PKG_VERSION");
                if !updater::is_newer_version(&pending.to_version, cur_ver) {
                    updater::clear_pending_update(&state.shared.config_dir);
                    if let Ok(updated_terms) = updater::sync_bundled_mt5_ex5(None) {
                        if !updated_terms.is_empty() {
                            state.shared.logger.info(
                                "updater",
                                format!("Synced MT5TickDesk.ex5 v{cur_ver} into {} terminal(s)", updated_terms.len()),
                            );
                        }
                    }
                }
            }

            // Spawn focus-scoped CapsLock & Journal Enter hook (swallows ONLY when armed + focused + not text input)
            let (caps_tx, caps_rx) = std::sync::mpsc::channel::<capslock_hook::HookKeyEvent>();
            capslock_hook::spawn_capslock_hook(state.shared.capslock_guard.clone(), caps_tx);
            let caps_handle = handle.clone();
            let caps_stop = state.pump_stop.clone();
            std::thread::Builder::new()
                .name("mt5tickdesk-keyboard-dispatch".to_string())
                .spawn(move || {
                    while !caps_stop.load(Ordering::Relaxed) {
                        match caps_rx.recv_timeout(Duration::from_millis(100)) {
                            Ok(capslock_hook::HookKeyEvent::CapsLock) => {
                                let st = caps_handle.state::<AppState>();
                                let cmd_opt = {
                                    let cache = st.shared.hotkeys_cache.lock().unwrap_or_else(|e| e.into_inner());
                                    cache
                                        .iter()
                                        .find(|b| {
                                            let k = b.key.trim().to_ascii_lowercase();
                                            k == "capslock" || k == "caps" || k == "capital"
                                        })
                                        .map(|b| b.command_id.clone())
                                };
                                if let Some(cmd_id) = cmd_opt {
                                    st.shared.logger.span(
                                        "INFO",
                                        "hotkey",
                                        None,
                                        "hotkey.capslockIntercept",
                                        None,
                                        None,
                                        None,
                                        Some(serde_json::json!({ "commandId": cmd_id })),
                                        None,
                                    );
                                    let _ = st.shared.dispatch_hotkey_event(
                                        &st.kernel,
                                        "CapsLock",
                                        false,
                                        false,
                                        false,
                                        &cmd_id,
                                    );
                                }
                            }
                            Ok(capslock_hook::HookKeyEvent::Enter) => {
                                let st = caps_handle.state::<AppState>();
                                st.shared.logger.span(
                                    "INFO",
                                    "hotkey",
                                    Some("quick-journal"),
                                    "hotkey.enterIntercept",
                                    None,
                                    None,
                                    None,
                                    Some(serde_json::json!({ "commandId": "journal.save" })),
                                    None,
                                );
                                let _ = st.shared.dispatch_hotkey_event(
                                    &st.kernel,
                                    "Enter",
                                    false,
                                    false,
                                    false,
                                    "journal.save",
                                );
                            }
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                })
                .ok();

            // Strict 0-plugin rule: loads ONLY from plugins_dir, never falls back to official-plugins/
            if let Err(err) = state.initialize_plugins() {
                eprintln!("[CleanReplay] plugin initialization warning: {err}");
                let _ = state.sync_hotkeys();
            }
            {
                let lang = state.shared.settings.lock().unwrap_or_else(|e| e.into_inner()).language.clone();
                let mut dir = match lang.split('-').next().unwrap_or("en") {
                    "fa" | "ar" | "he" | "ur" => "rtl",
                    _ => "ltr",
                };
                let manifests = state.shared.manifests.lock().unwrap_or_else(|e| e.into_inner());
                let disabled = state.shared.disabled_plugins.lock().unwrap_or_else(|e| e.into_inner());
                for (pid, m) in manifests.iter() {
                    if disabled.contains(pid) {
                        continue;
                    }
                    if let Some(loc) = m
                        .contributes
                        .locales
                        .iter()
                        .find(|l| l.code.eq_ignore_ascii_case(&lang))
                    {
                        dir = if loc.dir == "rtl" { "rtl" } else { "ltr" };
                        break;
                    }
                }
                drop(manifests);
                drop(disabled);
                state.kernel.set_language(&lang, dir);
            }

            // Publish desktop heartbeat for MT5TickDesk.ex5 (install_path.txt no longer used)
            state.write_desktop_heartbeat();

            // Spawn smart Win32 Z-order watcher:
            //   MT5 or MT5TickDesk focused -> on top of MT5
            //   MT5 minimized              -> stay visible
            //   Other unrelated app focused -> drop cleanly behind active window
            win32_anchor::spawn_smart_z_order_watcher(
                state.shared.smart_z_order.clone(),
                handle.clone(),
                state.pump_stop.clone(),
            );

            // Spawn background replay + mailbox + timer pump (20 ms tick)
            let pump_handle = handle.clone();
            let stop_flag = state.pump_stop.clone();
            std::thread::Builder::new()
                .name("cleanreplay-pump".to_string())
                .spawn(move || {
                    let mut last = std::time::Instant::now();
                    while !stop_flag.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(20));
                        let now = std::time::Instant::now();
                        let dt = now.duration_since(last).as_secs_f64();
                        last = now;
                        let st = pump_handle.state::<AppState>();
                        st.tick_pump_step(dt);
                    }
                })
                .ok();

            if let Some(main_win) = app.get_webview_window("main") {
                let win_clone = main_win.clone();
                let app_clone = handle.clone();
                let closing = Arc::new(AtomicBool::new(false));
                main_win.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        if !closing.swap(true, Ordering::SeqCst) {
                            api.prevent_close();
                            let app_exit = app_clone.clone();
                            std::thread::spawn(move || {
                                {
                                    let st = app_exit.state::<AppState>();
                                    st.pump_stop.store(true, Ordering::SeqCst);
                                }
                                capslock_hook::stop_capslock_hook();
                                let (tx, rx) = std::sync::mpsc::channel::<()>();
                                let app_inner = app_exit.clone();
                                std::thread::spawn(move || {
                                    let st = app_inner.state::<AppState>();
                                    st.handle_before_close();
                                    let _ = tx.send(());
                                });
                                let _ = rx.recv_timeout(std::time::Duration::from_millis(2500));
                                std::thread::sleep(std::time::Duration::from_millis(40));
                                app_exit.exit(0);
                            });
                        }
                    }
                    WindowEvent::Focused(focused) => {
                        let minimized = win_clone.is_minimized().unwrap_or(false);
                        let visible = win_clone.is_visible().unwrap_or(true);
                        let low = !*focused && (minimized || !visible);
                        win32_anchor::set_webview2_memory_level(&win_clone, low);
                    }
                    WindowEvent::Moved(_) => {
                        let st = app_clone.state::<AppState>();
                        st.shared.windows_mgr.sync_anchored_to_main(&app_clone, &win_clone);
                    }
                    WindowEvent::ScaleFactorChanged { .. } => {
                        let st = app_clone.state::<AppState>();
                        st.shared.windows_mgr.sync_anchored_to_main(&app_clone, &win_clone);
                    }
                    WindowEvent::Resized(_) => {
                        let minimized = win_clone.is_minimized().unwrap_or(false);
                        let visible = win_clone.is_visible().unwrap_or(true);
                        let st = app_clone.state::<AppState>();
                        st.shared
                            .capslock_guard
                            .app_minimized
                            .store(minimized || !visible, Ordering::Release);
                        st.shared.windows_mgr.sync_anchored_to_main(&app_clone, &win_clone);
                        win32_anchor::set_webview2_memory_level(
                            &win_clone,
                            minimized || !visible,
                        );
                    }
                    _ => {}
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::replay_scan_local_ctfs,
            commands::replay_inspect_ctf_profile,
            commands::replay_retry_failed_outbox,
            commands::replay_start_simulation,
            commands::replay_open_chart,
            commands::replay_open_ctf,
            commands::replay_play_pause,
            commands::replay_step,
            commands::replay_set_speed,
            commands::replay_set_speed_mode,
            commands::replay_seek_utc,
            commands::replay_get_cursor,
            commands::replay_restore_cursor,
            commands::replay_snapshot,
            commands::app_settings_get,
            commands::app_settings_update,
            commands::app_update_status,
            commands::app_confirm_update_healthy,
            commands::app_check_update,
            commands::app_install_update,
            commands::app_rollback_update,
            commands::plugins_check_official_updates,
            commands::plugins_update_official,
            commands::plugin_set_pinned,
            commands::ea_sync_bundled,
            commands::replay_set_timezone,
            commands::logs_list,
            commands::logs_clear,
            commands::logs_export_text,
            commands::logs_open_dir,
            commands::log_ui_event,
            commands::trace_set_full_mode,
            commands::trace_get_full_mode,
            commands::trace_export_diagnostic_zip,
            commands::memory_governor_get,
            commands::input_focus_set,
            commands::hotkey_list_dynamic,
            commands::hotkey_dispatch_local,
            commands::dock_toast_show,
            commands::dock_toast_hide,
            commands::workspace_status,
            commands::workspace_set_root,
            commands::workspace_set_auto_save,
            commands::workspace_create_save,
            commands::workspace_switch_save,
            commands::workspace_rename_save,
            commands::workspace_delete_save,
            commands::workspace_open_save_dir,
            commands::workspace_save_template,
            commands::workspace_checkpoint_now,
            commands::workspace_list_backups,
            commands::workspace_restore_backup,
            commands::workspace_list_snapshots,
            commands::save_plugins_config_get,
            commands::save_plugins_config_set,
            commands::plugin_install_mtdplug,
            commands::plugin_preview_remote,
            commands::plugin_install_remote,
            commands::plugin_icon_data_url,
            commands::plugin_asset_data_url,
            commands::journal_commit_trade_hook,
            commands::jump_emit_hook,
            commands::journal_window_toggle,
            commands::journal_window_set_topmost,
            commands::journal_window_set_compact,
            commands::window_set_mode,
            commands::window_fit_focus_size,
            commands::window_set_anchor,
            commands::window_set_topmost,
            commands::bridge_set_common_path,
            commands::bridge_status,
            commands::plugins_list,
            commands::plugin_toggle,
            commands::plugin_reload,
            commands::plugin_install,
            commands::plugin_uninstall,
            commands::plugin_inspector,
            commands::plugin_rpc,
            commands::plugin_iframe_asset,
            commands::fs_pick_open,
            commands::fs_pick_save,
            commands::fs_pick_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running CleanReplay Tauri application");
}
