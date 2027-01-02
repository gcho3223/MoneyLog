use crate::db::{now, seed_id_for_name, Ledger};
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: i64,
    device_id: String,
    saved_at: String,
    accounts: Vec<Account>,
    categories: Vec<Category>,
    entries: Vec<Entry>,
    openings: Vec<MonthOpening>,
    budgets: Vec<Budget>,
    rates: Vec<Rate>,
    #[serde(default)]
    currencies: Vec<String>,
}

pub fn write_snapshot_file(ledger: &Ledger, path: &Path) -> Result<(), String> {
    let device_id = ledger.settings()?.device_id;
    let text = serde_json::to_string_pretty(&snapshot(ledger, &device_id)?).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn read_snapshot_file(ledger: &Ledger, path: &Path) -> Result<i64, String> {
    let text = fs::read_to_string(path).map_err(|_| "Could not read the file.".to_string())?;
    let mut snap: Snapshot = serde_json::from_str(&text).map_err(|_| "This is not a ledger file.".to_string())?;
    canonicalize_seed_categories(&mut snap);
    let merged = apply(ledger, &snap)?;
    ledger.align_seed_categories()?;
    Ok(merged)
}

pub fn write_device_file(ledger: &Ledger) -> Result<bool, String> {
    let settings = ledger.settings()?;
    if settings.drive_folder.trim().is_empty() {
        return Ok(false);
    }
    let folder = PathBuf::from(&settings.drive_folder);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let snapshot = snapshot(ledger, &settings.device_id)?;
    let path = folder.join(format!("ledger-{}.json", settings.device_id));
    let tmp = folder.join(format!("ledger-{}.json.tmp", settings.device_id));
    let text = serde_json::to_string_pretty(&snapshot).map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    ledger.set_meta("dirty", "0")?;
    ledger.set_meta("last_sync", &now())?;
    Ok(true)
}

pub fn merge_folder(ledger: &Ledger) -> Result<i64, String> {
    let settings = ledger.settings()?;
    if settings.drive_folder.trim().is_empty() {
        return Ok(0);
    }
    let folder = PathBuf::from(settings.drive_folder);
    if !folder.exists() {
        return Err("Drive folder was not found. Check that the Drive app is running.".into());
    }
    let mut merged = 0;
    for entry in fs::read_dir(&folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("ledger-") || !name.ends_with(".json") { continue; }
        if name == format!("ledger-{}.json", settings.device_id) { continue; }
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut snap: Snapshot = serde_json::from_str(&text).map_err(|e| format!("Could not read {name}: {e}"))?;
        canonicalize_seed_categories(&mut snap);
        merged += apply(ledger, &snap)?;
    }
    ledger.align_seed_categories()?;
    Ok(merged)
}

pub fn backup_if_needed(ledger: &Ledger) -> Result<(), String> {
    write_snapshot_backup(ledger)?;
    Ok(())
}

pub fn write_snapshot_backup(ledger: &Ledger) -> Result<String, String> {
    let settings = ledger.settings()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let file_name = format!("ledger-{stamp}-{}.sqlite", os_tag());
    ledger.set_meta("last_snapshot", &stamp)?;
    ledger.conn.execute_batch("PRAGMA wal_checkpoint(FULL);").ok();
    let local = PathBuf::from(&settings.backup_folder);
    write_backup_copy(ledger, &local, &file_name)?;
    if !settings.drive_folder.trim().is_empty() {
        let drive = PathBuf::from(&settings.drive_folder);
        write_backup_copy(ledger, &drive, &file_name)?;
    }
    if chrono::Local::now().format("%d").to_string() == "01" {
        let monthly = format!("ledger-month-{}-{}.sqlite", chrono::Local::now().format("%Y-%m"), os_tag());
        let monthly_path = local.join(&monthly);
        if !monthly_path.exists() {
            fs::copy(&ledger.path, &monthly_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(stamp)
}

pub fn adopt_newer_snapshot(ledger: &mut Ledger) -> Result<bool, String> {
    let settings = ledger.settings()?;
    if settings.drive_folder.trim().is_empty() {
        return Ok(false);
    }
    let folder = PathBuf::from(&settings.drive_folder);
    if !folder.exists() {
        return Err("Drive folder was not found. Check that the Drive app is running.".into());
    }
    let Some((stamp, path)) = newest_snapshot(&folder)? else {
        return Ok(false);
    };
    let local = ledger.meta("last_snapshot")?.unwrap_or_default();
    if !local.is_empty() && stamp <= local {
        return Ok(false);
    }
    let device_id = settings.device_id;
    let drive_folder = settings.drive_folder;
    let backup_folder = settings.backup_folder;
    restore_backup(ledger, &path)?;
    ledger.set_meta("device_id", &device_id)?;
    ledger.set_meta("drive_folder", &drive_folder)?;
    ledger.set_meta("backup_folder", &backup_folder)?;
    ledger.set_meta("last_snapshot", &stamp)?;
    ledger.align_seed_categories()?;
    Ok(true)
}

fn write_backup_copy(ledger: &Ledger, folder: &Path, file_name: &str) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    fs::copy(&ledger.path, folder.join(file_name)).map_err(|e| e.to_string())?;
    keep_latest_daily(folder)?;
    prune(folder)?;
    Ok(())
}

fn newest_snapshot(folder: &Path) -> Result<Option<(String, PathBuf)>, String> {
    let mut newest: Option<(String, PathBuf)> = None;
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(stamp) = snapshot_stamp(name) else { continue };
        if newest.as_ref().map(|(current, _)| stamp.as_str() > current.as_str()).unwrap_or(true) {
            newest = Some((stamp, path));
        }
    }
    Ok(newest)
}

fn snapshot_stamp(name: &str) -> Option<String> {
    let rest = name.strip_prefix("ledger-")?.strip_suffix(".sqlite")?;
    let mut parts = rest.split('-');
    let date = parts.next()?;
    let time = parts.next()?;
    let os = parts.next()?;
    if parts.next().is_some() || date.len() != 8 || time.len() != 6 {
        return None;
    }
    if !date.chars().all(|ch| ch.is_ascii_digit()) || !time.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    if os != "windows" && os != "mac" {
        return None;
    }
    Some(format!("{date}-{time}"))
}

fn os_tag() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "other"
    }
}

fn keep_latest_daily(folder: &Path) -> Result<(), String> {
    let mut newest: HashMap<String, (String, PathBuf)> = HashMap::new();
    let mut dated = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let Some(stamp) = snapshot_stamp(&name) else { continue };
        let day = stamp[..8].to_string();
        let os = name.rsplit('-').next().unwrap_or("").trim_end_matches(".sqlite").to_string();
        let key = format!("{day}-{os}");
        dated.push((key.clone(), stamp.clone(), path.clone()));
        match newest.get(&key) {
            Some((current, _)) if current.as_str() >= stamp.as_str() => {}
            _ => {
                newest.insert(key, (stamp, path));
            }
        }
    }
    for (key, stamp, path) in dated {
        if newest.get(&key).map(|(keep, _)| keep != &stamp).unwrap_or(false) {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}

fn canonicalize_seed_categories(snap: &mut Snapshot) {
    let mut mapped = HashMap::new();
    for category in &mut snap.categories {
        if let Some(seed_id) = seed_id_for_name(&category.name) {
            if category.id != seed_id {
                mapped.insert(category.id.clone(), seed_id.to_string());
                category.id = seed_id.to_string();
            }
        }
    }
    let mut kept: HashMap<String, Category> = HashMap::new();
    for category in snap.categories.drain(..) {
        match kept.get(&category.id) {
            Some(existing) if existing.updated_at >= category.updated_at => {}
            _ => {
                kept.insert(category.id.clone(), category);
            }
        }
    }
    snap.categories = kept.into_values().collect();
    for entry in &mut snap.entries {
        if let Some(seed_id) = mapped.get(&entry.category_id) {
            entry.category_id = seed_id.clone();
        }
    }
}

pub fn list_backups(ledger: &Ledger) -> Result<Vec<BackupInfo>, String> {
    let folder = PathBuf::from(ledger.settings()?.backup_folder);
    if !folder.exists() { return Ok(Vec::new()); }
    let mut items = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        if name.starts_with("ledger-") && name.ends_with(".sqlite") {
            items.push(BackupInfo { monthly: name.contains("month"), name, path: path.to_string_lossy().into() });
        }
    }
    items.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(items)
}

pub fn restore_backup(ledger: &mut Ledger, path: &Path) -> Result<(), String> {
    if !path.exists() { return Err("Backup file was not found.".into()); }
    let settings = ledger.settings()?;
    ledger.conn.execute_batch("PRAGMA wal_checkpoint(FULL);").ok();
    let db_path = ledger.path.clone();
    // The connection must be dropped before the file can be replaced on Windows.
    let placeholder = rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?;
    let old = std::mem::replace(&mut ledger.conn, placeholder);
    drop(old);
    fs::copy(path, &db_path).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(db_path.with_extension("sqlite-wal"));
    let _ = fs::remove_file(db_path.with_extension("sqlite-shm"));
    let reopened = Ledger::open(&db_path)?;
    ledger.conn = reopened.conn;
    ledger.set_meta("device_id", &settings.device_id)?;
    ledger.set_meta("drive_folder", &settings.drive_folder)?;
    ledger.set_meta("backup_folder", &settings.backup_folder)?;
    ledger.align_seed_categories()?;
    Ok(())
}

fn prune(folder: &Path) -> Result<(), String> {
    let cutoff = chrono::Local::now().date_naive() - chrono::Duration::days(30);
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.contains("month") || !name.starts_with("ledger-") || !name.ends_with(".sqlite") { continue; }
        let date = if let Some(stamp) = snapshot_stamp(name) {
            chrono::NaiveDate::parse_from_str(&stamp[..8], "%Y%m%d").ok()
        } else {
            let stamp = name.trim_start_matches("ledger-").trim_end_matches(".sqlite");
            chrono::NaiveDate::parse_from_str(stamp, "%Y-%m-%d").ok()
        };
        if let Some(date) = date {
            if date < cutoff { let _ = fs::remove_file(path); }
        }
    }
    Ok(())
}

fn snapshot(ledger: &Ledger, device_id: &str) -> Result<Snapshot, String> {
    Ok(Snapshot {
        version: 1,
        device_id: device_id.into(),
        saved_at: now(),
        accounts: all_accounts(ledger)?,
        categories: all_categories(ledger)?,
        entries: all_entries(ledger)?,
        openings: all_openings(ledger)?,
        budgets: all_budgets(ledger)?,
        rates: all_rates(ledger)?,
        currencies: ledger.currencies()?,
    })
}

fn apply(ledger: &Ledger, snap: &Snapshot) -> Result<i64, String> {
    let mut merged = 0;
    for row in &snap.accounts { merged += upsert_account(ledger, row)?; }
    for row in &snap.categories { merged += upsert_category(ledger, row)?; }
    for row in &snap.entries { merged += upsert_entry(ledger, row)?; }
    for row in &snap.openings { merged += upsert_opening(ledger, row)?; }
    for row in &snap.budgets { merged += upsert_budget(ledger, row)?; }
    for row in &snap.rates { merged += upsert_rate(ledger, row)?; }
    if !snap.currencies.is_empty() {
        let mut currencies = ledger.currencies()?;
        for code in &snap.currencies {
            let code = code.trim().to_uppercase();
            if code.len() == 3 && code != "KRW" && !currencies.iter().any(|item| item == &code) {
                currencies.push(code);
                merged += 1;
            }
        }
        ledger.set_currencies(&currencies)?;
    }
    Ok(merged)
}

fn newer(local: Option<String>, incoming: &str) -> bool {
    match local {
        Some(stamp) => incoming > stamp.as_str(),
        None => true,
    }
}

fn upsert_account(ledger: &Ledger, row: &Account) -> Result<i64, String> {
    let local: Option<String> = ledger.conn.query_row("SELECT updated_at FROM accounts WHERE id = ?1", [&row.id], |r| r.get(0)).ok();
    if !newer(local, &row.updated_at) { return Ok(0); }
    ledger.conn.execute(
        "INSERT INTO accounts (id, name, kind, currency, color, ink, sort_order, hidden, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind, currency=excluded.currency, color=excluded.color, ink=excluded.ink, sort_order=excluded.sort_order, hidden=excluded.hidden, updated_at=excluded.updated_at, deleted=excluded.deleted",
        rusqlite::params![row.id, row.name, row.kind, row.currency, row.color, row.ink, row.sort_order, row.hidden as i64, row.updated_at, row.deleted as i64],
    ).map_err(|e| e.to_string())?;
    Ok(1)
}

fn upsert_category(ledger: &Ledger, row: &Category) -> Result<i64, String> {
    let local: Option<String> = ledger.conn.query_row("SELECT updated_at FROM categories WHERE id = ?1", [&row.id], |r| r.get(0)).ok();
    if !newer(local, &row.updated_at) { return Ok(0); }
    ledger.conn.execute(
        "INSERT INTO categories (id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name, kind=excluded.kind, grp=excluded.grp, emoji=excluded.emoji, color=excluded.color, sort_order=excluded.sort_order, hidden=excluded.hidden, updated_at=excluded.updated_at, deleted=excluded.deleted",
        rusqlite::params![row.id, row.name, row.kind, row.grp, row.emoji, row.color, row.sort_order, row.hidden as i64, row.updated_at, row.deleted as i64],
    ).map_err(|e| e.to_string())?;
    Ok(1)
}

fn upsert_entry(ledger: &Ledger, row: &Entry) -> Result<i64, String> {
    let local: Option<String> = ledger.conn.query_row("SELECT updated_at FROM entries WHERE id = ?1", [&row.id], |r| r.get(0)).ok();
    if !newer(local, &row.updated_at) { return Ok(0); }
    ledger.conn.execute(
        "INSERT INTO entries (id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT(id) DO UPDATE SET date=excluded.date, account_id=excluded.account_id, category_id=excluded.category_id, content=excluded.content, amount=excluded.amount, currency=excluded.currency, remark=excluded.remark, kind=excluded.kind, confirmed_balance=excluded.confirmed_balance, import_key=excluded.import_key, sort_order=excluded.sort_order, updated_at=excluded.updated_at, deleted=excluded.deleted",
        rusqlite::params![row.id, row.date, row.account_id, row.category_id, row.content, row.amount, row.currency, row.remark, row.kind, row.confirmed_balance, row.import_key, row.sort_order, row.updated_at, row.deleted as i64],
    ).map_err(|e| e.to_string())?;
    Ok(1)
}

fn upsert_opening(ledger: &Ledger, row: &MonthOpening) -> Result<i64, String> {
    let local: Option<String> = ledger.conn.query_row("SELECT updated_at FROM month_openings WHERE id = ?1", [&row.id], |r| r.get(0)).ok();
    if !newer(local, &row.updated_at) { return Ok(0); }
    ledger.conn.execute(
        "INSERT INTO month_openings (id, account_id, year, month, amount, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET amount=excluded.amount, updated_at=excluded.updated_at, deleted=excluded.deleted",
        rusqlite::params![row.id, row.account_id, row.year, row.month, row.amount, row.updated_at, row.deleted as i64],
    ).map_err(|e| e.to_string())?;
    Ok(1)
}

fn upsert_budget(ledger: &Ledger, row: &Budget) -> Result<i64, String> {
    let local: Option<String> = ledger.conn.query_row("SELECT updated_at FROM budgets WHERE id = ?1", [&row.id], |r| r.get(0)).ok();
    if !newer(local, &row.updated_at) { return Ok(0); }
    ledger.conn.execute(
        "INSERT INTO budgets (id, account_id, year, month, amount, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET amount=excluded.amount, updated_at=excluded.updated_at, deleted=excluded.deleted",
        rusqlite::params![row.id, row.account_id, row.year, row.month, row.amount, row.updated_at, row.deleted as i64],
    ).map_err(|e| e.to_string())?;
    Ok(1)
}

fn upsert_rate(ledger: &Ledger, row: &Rate) -> Result<i64, String> {
    let local: Option<String> = ledger.conn.query_row("SELECT updated_at FROM rates WHERE id = ?1", [&row.id], |r| r.get(0)).ok();
    if !newer(local, &row.updated_at) { return Ok(0); }
    ledger.conn.execute(
        "INSERT INTO rates (id, year, month, currency, krw, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET krw=excluded.krw, updated_at=excluded.updated_at, deleted=excluded.deleted",
        rusqlite::params![row.id, row.year, row.month, row.currency, row.krw, row.updated_at, row.deleted as i64],
    ).map_err(|e| e.to_string())?;
    Ok(1)
}

fn all_accounts(ledger: &Ledger) -> Result<Vec<Account>, String> {
    let mut stmt = ledger.conn.prepare("SELECT id, name, kind, currency, color, ink, sort_order, hidden, updated_at, deleted FROM accounts").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(Account { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, currency: r.get(3)?, color: r.get(4)?, ink: r.get(5)?, sort_order: r.get(6)?, hidden: r.get::<_, i64>(7)? != 0, updated_at: r.get(8)?, deleted: r.get::<_, i64>(9)? != 0 })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
fn all_categories(ledger: &Ledger) -> Result<Vec<Category>, String> {
    let mut stmt = ledger.conn.prepare("SELECT id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted FROM categories").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(Category { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, grp: r.get(3)?, emoji: r.get(4)?, color: r.get(5)?, sort_order: r.get(6)?, hidden: r.get::<_, i64>(7)? != 0, updated_at: r.get(8)?, deleted: r.get::<_, i64>(9)? != 0 })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
fn all_entries(ledger: &Ledger) -> Result<Vec<Entry>, String> {
    let mut stmt = ledger.conn.prepare("SELECT id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted FROM entries").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], crate::db::map_entry).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
fn all_openings(ledger: &Ledger) -> Result<Vec<MonthOpening>, String> {
    let mut stmt = ledger.conn.prepare("SELECT id, account_id, year, month, amount, updated_at, deleted FROM month_openings").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(MonthOpening { id: r.get(0)?, account_id: r.get(1)?, year: r.get(2)?, month: r.get(3)?, amount: r.get(4)?, updated_at: r.get(5)?, deleted: r.get::<_, i64>(6)? != 0 })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
fn all_budgets(ledger: &Ledger) -> Result<Vec<Budget>, String> {
    let mut stmt = ledger.conn.prepare("SELECT id, account_id, year, month, amount, updated_at, deleted FROM budgets").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(Budget { id: r.get(0)?, account_id: r.get(1)?, year: r.get(2)?, month: r.get(3)?, amount: r.get(4)?, updated_at: r.get(5)?, deleted: r.get::<_, i64>(6)? != 0 })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
fn all_rates(ledger: &Ledger) -> Result<Vec<Rate>, String> {
    let mut stmt = ledger.conn.prepare("SELECT id, year, month, currency, krw, updated_at, deleted FROM rates").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| Ok(Rate { id: r.get(0)?, year: r.get(1)?, month: r.get(2)?, currency: r.get(3)?, krw: r.get(4)?, updated_at: r.get(5)?, deleted: r.get::<_, i64>(6)? != 0 })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Ledger;

    #[test]
    fn json_file_roundtrip_keeps_categories() {
        let source_path = std::env::temp_dir().join("moneyplanner-json-source.sqlite");
        let target_path = std::env::temp_dir().join("moneyplanner-json-target.sqlite");
        let file = std::env::temp_dir().join("moneyplanner-json-roundtrip.json");
        let _ = std::fs::remove_file(&source_path);
        let _ = std::fs::remove_file(&target_path);
        let source = Ledger::open(&source_path).unwrap();
        let before = source.categories(true).unwrap().len();
        write_snapshot_file(&source, &file).unwrap();
        let target = Ledger::open(&target_path).unwrap();
        target.conn.execute("DELETE FROM categories", []).unwrap();
        let merged = read_snapshot_file(&target, &file).unwrap();
        assert!(merged > 0);
        assert_eq!(target.categories(true).unwrap().len(), before);
        assert!(read_snapshot_file(&target, Path::new("missing.json")).is_err());
    }

    #[test]
    fn snapshot_names_keep_the_newest_file() {
        assert_eq!(snapshot_stamp("ledger-20270102-181500-mac.sqlite").as_deref(), Some("20270102-181500"));
        assert_eq!(snapshot_stamp("ledger-20270103-090000-windows.sqlite").as_deref(), Some("20270103-090000"));
        assert!(snapshot_stamp("ledger-2027-01-02.sqlite").is_none());
        assert!(snapshot_stamp("ledger-20270102-181500-mac.sqlite").unwrap() < snapshot_stamp("ledger-20270103-090000-windows.sqlite").unwrap());
    }

    #[test]
    fn default_categories_keep_one_fixed_id() {
        let path = std::env::temp_dir().join("moneylog-seed-align.sqlite");
        let _ = std::fs::remove_file(&path);
        let ledger = Ledger::open(&path).unwrap();
        let food = ledger.categories(true).unwrap().into_iter().find(|row| row.name == "식비").unwrap();
        assert_eq!(food.id, "seed-food");
        ledger.conn.execute(
            "INSERT INTO categories (id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted) VALUES ('old-food', '식비', 'expense', 'living', '', '#e2682c', 0, 0, '2027-01-02T18:00:00.000', 0)",
            [],
        ).unwrap();
        ledger.conn.execute(
            "INSERT INTO entries (id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted)
             VALUES ('entry-1', '2027-01-02', 'account-1', 'old-food', 'lunch', 1000, 'KRW', '', 'normal', NULL, NULL, 1, '2027-01-02T18:00:00.000', 0)",
            [],
        ).unwrap();
        ledger.align_seed_categories().unwrap();
        let foods: Vec<_> = ledger.categories(true).unwrap().into_iter().filter(|row| row.name == "식비").collect();
        assert_eq!(foods.len(), 1);
        assert_eq!(foods[0].id, "seed-food");
        let category_id: String = ledger.conn.query_row("SELECT category_id FROM entries WHERE id = 'entry-1'", [], |r| r.get(0)).unwrap();
        assert_eq!(category_id, "seed-food");
        ledger.conn.execute("UPDATE categories SET name = '밥', updated_at = '2027-01-02T19:00:00.000' WHERE id = 'seed-food'", []).unwrap();
        ledger.align_seed_categories().unwrap();
        let renamed: String = ledger.conn.query_row("SELECT name FROM categories WHERE id = 'seed-food'", [], |r| r.get(0)).unwrap();
        assert_eq!(renamed, "밥");
        ledger.conn.execute("UPDATE categories SET deleted = 1, updated_at = '2027-01-02T20:00:00.000' WHERE id = 'seed-food'", []).unwrap();
        ledger.align_seed_categories().unwrap();
        let deleted: i64 = ledger.conn.query_row("SELECT deleted FROM categories WHERE id = 'seed-food'", [], |r| r.get(0)).unwrap();
        assert_eq!(deleted, 1);
        assert!(ledger.categories(true).unwrap().into_iter().all(|row| row.id != "seed-food"));
    }
}
