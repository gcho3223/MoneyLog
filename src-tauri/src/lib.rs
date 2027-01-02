mod calc;
mod commands;
mod db;
mod import;
mod money;
mod store;
mod sync;
mod types;
mod update;

use commands::AppState;
use db::Ledger;
use std::sync::Mutex;
use std::time::Instant;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let started = Instant::now();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let dir = ledger_dir(&app)?;
            let mut ledger = Ledger::open(&dir.join("ledger.sqlite"))?;
            let backup_dir = dir.join("backups");
            let current_backup = ledger.settings()?.backup_folder;
            if current_backup.trim().is_empty() || current_backup.contains("com.moneyplanner.app") {
                ledger.set_meta("backup_folder", &backup_dir.to_string_lossy())?;
            }
            let _ = sync::adopt_newer_snapshot(&mut ledger);
            let _ = sync::merge_folder(&ledger);
            let _ = sync::backup_if_needed(&ledger);
            ledger.set_meta("startup_ms", &started.elapsed().as_millis().to_string())?;
            app.manage(AppState { ledger: Mutex::new(ledger) });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if let Some(state) = window.try_state::<AppState>() {
                    if let Ok(ledger) = state.ledger.lock() {
                        let _ = sync::write_snapshot_backup(&ledger);
                        let _ = sync::write_device_file(&ledger);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::get_month,
            commands::list_notes,
            commands::get_year,
            commands::save_entry,
            commands::delete_entry,
            commands::save_account,
            commands::remove_account,
            commands::save_category,
            commands::remove_category,
            commands::set_opening,
            commands::clear_opening,
            commands::set_rate,
            commands::add_currency,
            commands::remove_currency,
            commands::add_group,
            commands::set_drive_folder,
            commands::set_backup_folder,
            commands::preview_import,
            commands::commit_import,
            commands::export_file,
            commands::import_file,
            commands::save_now,
            commands::refresh_sync,
            commands::startup_sync,
            commands::list_backups,
            commands::restore_backup,
            commands::mark_startup,
            commands::day_balance,
            commands::app_version,
            commands::check_update,
            commands::install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn ledger_dir(app: &tauri::App) -> Result<std::path::PathBuf, String> {
    let desktop = app.path().desktop_dir().map_err(|e| e.to_string())?;
    let dir = desktop.join("가계부").join("MoneyLog");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join("ledger.sqlite");
    if !dest.exists() {
        let old_planner = desktop.join("가계부").join("MoneyPlanner");
        let old_planner_ledger = old_planner.join("ledger.sqlite");
        if old_planner_ledger.exists() {
            copy_ledger_files(&old_planner, &dir)?;
        } else {
            let old_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            let old = old_dir.join("ledger.sqlite");
            if old.exists() {
                copy_ledger_files(&old_dir, &dir)?;
            }
        }
    }
    Ok(dir)
}

fn copy_ledger_files(from_dir: &std::path::Path, to_dir: &std::path::Path) -> Result<(), String> {
    for name in ["ledger.sqlite", "ledger.sqlite-wal", "ledger.sqlite-shm"] {
        let from = from_dir.join(name);
        if from.exists() {
            std::fs::copy(&from, to_dir.join(name)).map_err(|e| e.to_string())?;
        }
    }
    let old_backups = from_dir.join("backups");
    let new_backups = to_dir.join("backups");
    if old_backups.exists() && !new_backups.exists() {
        std::fs::create_dir_all(&new_backups).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(&old_backups).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_file() {
                if let Some(name) = path.file_name() {
                    std::fs::copy(&path, new_backups.join(name)).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(())
}
