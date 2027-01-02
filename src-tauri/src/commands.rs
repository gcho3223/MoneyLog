use crate::calc;
use crate::db::Ledger;
use crate::import;
use crate::store;
use crate::sync;
use crate::types::*;
use crate::update::{self, UpdateInfo};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

pub struct AppState {
    pub ledger: Mutex<Ledger>,
}

fn with_ledger<T>(state: &State<AppState>, f: impl FnOnce(&Ledger) -> Result<T, String>) -> Result<T, String> {
    let ledger = state.ledger.lock().map_err(|_| "Could not open the ledger.".to_string())?;
    f(&ledger)
}

fn touch(ledger: &Ledger) -> Result<(), String> {
    ledger.set_meta("dirty", "1")
}

#[tauri::command]
pub fn bootstrap(state: State<AppState>) -> Result<Bootstrap, String> {
    with_ledger(&state, |ledger| {
        Ok(Bootstrap {
            settings: ledger.settings()?,
            accounts: ledger.accounts(true)?,
            categories: ledger.categories(true)?,
            rates: ledger.rates()?,
            currencies: ledger.currencies()?,
            groups: ledger.groups()?,
            years: ledger.years()?,
            today: Ledger::today(),
        })
    })
}

#[tauri::command]
pub fn get_month(state: State<AppState>, year: i64, month: i64) -> Result<MonthView, String> {
    with_ledger(&state, |ledger| calc::month_view(ledger, year, month))
}

#[tauri::command]
pub fn list_notes(state: State<AppState>) -> Result<Vec<String>, String> {
    with_ledger(&state, store::note_contents)
}

#[tauri::command]
pub fn get_year(state: State<AppState>, year: i64) -> Result<YearView, String> {
    with_ledger(&state, |ledger| calc::year_view(ledger, year))
}

#[tauri::command]
pub fn save_entry(state: State<AppState>, input: EntryInput) -> Result<Entry, String> {
    with_ledger(&state, |ledger| {
        let entry = store::save_entry(ledger, input)?;
        touch(ledger)?;
        Ok(entry)
    })
}

#[tauri::command]
pub fn delete_entry(state: State<AppState>, id: String) -> Result<(), String> {
    with_ledger(&state, |ledger| {
        store::delete_entry(ledger, &id)?;
        touch(ledger)
    })
}

#[tauri::command]
pub fn save_account(state: State<AppState>, account: Account) -> Result<Account, String> {
    with_ledger(&state, |ledger| {
        let saved = store::save_account(ledger, account)?;
        touch(ledger)?;
        Ok(saved)
    })
}

#[tauri::command]
pub fn remove_account(state: State<AppState>, id: String) -> Result<String, String> {
    with_ledger(&state, |ledger| {
        let message = store::hide_or_delete_account(ledger, &id)?;
        touch(ledger)?;
        Ok(message)
    })
}

#[tauri::command]
pub fn save_category(state: State<AppState>, category: Category) -> Result<Category, String> {
    with_ledger(&state, |ledger| {
        let saved = store::save_category(ledger, category)?;
        touch(ledger)?;
        Ok(saved)
    })
}

#[tauri::command]
pub fn remove_category(state: State<AppState>, id: String) -> Result<String, String> {
    with_ledger(&state, |ledger| {
        let message = store::hide_or_delete_category(ledger, &id)?;
        touch(ledger)?;
        Ok(message)
    })
}

#[tauri::command]
pub fn set_opening(state: State<AppState>, account_id: String, year: i64, month: i64, amount_text: String, currency: String) -> Result<(), String> {
    with_ledger(&state, |ledger| {
        store::set_opening(ledger, &account_id, year, month, &amount_text, &currency)?;
        touch(ledger)
    })
}

#[tauri::command]
pub fn clear_opening(state: State<AppState>, account_id: String, year: i64, month: i64) -> Result<(), String> {
    with_ledger(&state, |ledger| {
        store::clear_opening(ledger, &account_id, year, month)?;
        touch(ledger)
    })
}

#[tauri::command]
pub fn set_rate(state: State<AppState>, year: i64, month: i64, currency: String, krw: i64) -> Result<(), String> {
    with_ledger(&state, |ledger| {
        store::set_rate(ledger, year, month, &currency, krw)?;
        touch(ledger)
    })
}

#[tauri::command]
pub fn add_currency(state: State<AppState>, currency: String) -> Result<Vec<String>, String> {
    with_ledger(&state, |ledger| {
        let code = currency.trim().to_uppercase();
        if code.len() != 3 || !code.chars().all(|c| c.is_ascii_alphabetic()) || code == "KRW" {
            return Err("Use a 3-letter currency code other than KRW.".into());
        }
        let mut currencies = ledger.currencies()?;
        if !currencies.iter().any(|item| item == &code) { currencies.push(code); }
        ledger.set_currencies(&currencies)?;
        touch(ledger)?;
        Ok(currencies)
    })
}

#[tauri::command]
pub fn remove_currency(state: State<AppState>, currency: String) -> Result<Vec<String>, String> {
    with_ledger(&state, |ledger| {
        let code = currency.trim().to_uppercase();
        let currencies: Vec<String> = ledger.currencies()?.into_iter().filter(|item| item != &code).collect();
        ledger.set_currencies(&currencies)?;
        ledger.conn.execute(
            "UPDATE rates SET deleted = 1, updated_at = ?2 WHERE currency = ?1",
            rusqlite::params![code, crate::db::now()],
        ).map_err(|e| e.to_string())?;
        touch(ledger)?;
        Ok(currencies)
    })
}

#[tauri::command]
pub fn add_group(state: State<AppState>, group: String) -> Result<Vec<String>, String> {
    with_ledger(&state, |ledger| {
        let name = match group.trim() {
            "" => return Err("Enter a group name.".into()),
            "living" | "Living" | "생활" => "living".into(),
            "hobby" | "Hobby" | "취미" => "hobby".into(),
            "utility" | "Utility" | "Utilities" | "공과금" => "utility".into(),
            "income" | "Income" | "수입" => "income".into(),
            "transfer" | "Transfer" | "이체" => "transfer".into(),
            other if other.contains(',') => return Err("Group names cannot contain a comma.".into()),
            other => other.to_string(),
        };
        let mut groups = ledger.groups()?;
        if !groups.iter().any(|item| item.eq_ignore_ascii_case(&name)) {
            groups.push(name);
        }
        ledger.set_groups(&groups)?;
        touch(ledger)?;
        Ok(groups)
    })
}

#[tauri::command]
pub fn set_drive_folder(state: State<AppState>, folder: String) -> Result<(), String> {
    with_ledger(&state, |ledger| ledger.set_meta("drive_folder", &folder))
}

#[tauri::command]
pub fn set_backup_folder(state: State<AppState>, folder: String) -> Result<(), String> {
    with_ledger(&state, |ledger| ledger.set_meta("backup_folder", &folder))
}

#[tauri::command]
pub fn preview_import(state: State<AppState>, folder: String) -> Result<ImportPreview, String> {
    with_ledger(&state, |ledger| import::preview_only(ledger, &PathBuf::from(folder)))
}

#[tauri::command]
pub fn commit_import(state: State<AppState>, folder: String) -> Result<ImportPreview, String> {
    with_ledger(&state, |ledger| {
        let preview = import::import_folder(ledger, &PathBuf::from(folder))?;
        touch(ledger)?;
        Ok(preview)
    })
}

#[tauri::command]
pub fn export_file(state: State<AppState>, path: String) -> Result<(), String> {
    with_ledger(&state, |ledger| sync::write_snapshot_file(ledger, &PathBuf::from(path)))
}

#[tauri::command]
pub fn import_file(state: State<AppState>, path: String) -> Result<i64, String> {
    with_ledger(&state, |ledger| {
        let merged = sync::read_snapshot_file(ledger, &PathBuf::from(path))?;
        touch(ledger)?;
        Ok(merged)
    })
}

#[tauri::command]
pub fn save_now(state: State<AppState>) -> Result<SyncResult, String> {
    let mut ledger = state.ledger.lock().map_err(|_| "Could not open the ledger.".to_string())?;
    let dirty = ledger.meta("dirty")?.unwrap_or_default() == "1";
    if !dirty {
        let _ = sync::adopt_newer_snapshot(&mut ledger);
    }
    sync::write_snapshot_backup(&ledger)?;
    let wrote = sync::write_device_file(&ledger)?;
    Ok(SyncResult {
        merged: 0,
        wrote,
        message: if wrote { "Saved to the Drive folder.".into() } else { "No Drive folder yet. Saved on this computer.".into() },
    })
}

#[tauri::command]
pub fn refresh_sync(state: State<AppState>) -> Result<SyncResult, String> {
    let mut ledger = state.ledger.lock().map_err(|_| "Could not open the ledger.".to_string())?;
    let adopted = sync::adopt_newer_snapshot(&mut ledger)?;
    let merged = sync::merge_folder(&ledger)?;
    sync::write_snapshot_backup(&ledger)?;
    let message = if adopted {
        "Loaded the newest Drive backup.".into()
    } else {
        format!("Applied {merged} rows from other devices.")
    };
    Ok(SyncResult { merged, wrote: false, message })
}

#[tauri::command]
pub fn startup_sync(state: State<AppState>) -> Result<SyncResult, String> {
    let mut ledger = state.ledger.lock().map_err(|_| "Could not open the ledger.".to_string())?;
    let _ = sync::adopt_newer_snapshot(&mut ledger);
    let merged = sync::merge_folder(&ledger).unwrap_or(0);
    sync::backup_if_needed(&ledger)?;
    Ok(SyncResult { merged, wrote: false, message: String::new() })
}

#[tauri::command]
pub fn list_backups(state: State<AppState>) -> Result<Vec<BackupInfo>, String> {
    with_ledger(&state, sync::list_backups)
}

#[tauri::command]
pub fn restore_backup(state: State<AppState>, path: String) -> Result<(), String> {
    let mut ledger = state.ledger.lock().map_err(|_| "Could not open the ledger.".to_string())?;
    sync::restore_backup(&mut ledger, &PathBuf::from(path))
}

#[tauri::command]
pub fn mark_startup(state: State<AppState>, ms: i64) -> Result<(), String> {
    with_ledger(&state, |ledger| ledger.set_meta("startup_ms", &ms.to_string()))
}

#[tauri::command]
pub fn day_balance(state: State<AppState>, account_id: String, year: i64, month: i64, day: i64) -> Result<i64, String> {
    with_ledger(&state, |ledger| calc::day_balance(ledger, &account_id, year, month, day))
}

#[tauri::command]
pub fn app_version() -> String {
    update::current_version()
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(update::check_update)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle, state: State<'_, AppState>, download_url: String, file_name: String) -> Result<(), String> {
    {
        let ledger = state.ledger.lock().map_err(|_| "Could not open the ledger.".to_string())?;
        let _ = sync::write_snapshot_backup(&ledger);
        let _ = sync::write_device_file(&ledger);
    }
    tauri::async_runtime::spawn_blocking(move || update::install_update(&download_url, &file_name))
        .await
        .map_err(|error| error.to_string())??;
    app.exit(0);
    Ok(())
}
