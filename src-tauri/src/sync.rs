use crate::db::{now, Ledger};
use crate::types::*;
use serde::{Deserialize, Serialize};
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
    let snap: Snapshot = serde_json::from_str(&text).map_err(|_| "This is not a ledger file.".to_string())?;
    apply(ledger, &snap)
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
        let snap: Snapshot = serde_json::from_str(&text).map_err(|e| format!("Could not read {name}: {e}"))?;
        merged += apply(ledger, &snap)?;
    }
    Ok(merged)
}

pub fn backup_if_needed(ledger: &Ledger) -> Result<(), String> {
    let settings = ledger.settings()?;
    let folder = PathBuf::from(settings.backup_folder);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let daily = folder.join(format!("ledger-{today}.sqlite"));
    if !daily.exists() {
        ledger.conn.execute_batch("PRAGMA wal_checkpoint(FULL);").ok();
        fs::copy(&ledger.path, &daily).map_err(|e| e.to_string())?;
    }
    if chrono::Local::now().format("%d").to_string() == "01" {
        let monthly = folder.join(format!("ledger-month-{}.sqlite", chrono::Local::now().format("%Y-%m")));
        if !monthly.exists() {
            fs::copy(&ledger.path, &monthly).map_err(|e| e.to_string())?;
        }
    }
    prune(&folder)?;
    Ok(())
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
    ledger.conn.execute_batch("PRAGMA wal_checkpoint(FULL);").ok();
    let db_path = ledger.path.clone();
    // The connection must be dropped before the file can be replaced on Windows.
    let placeholder = rusqlite::Connection::open_in_memory().map_err(|e| e.to_string())?;
    let old = std::mem::replace(&mut ledger.conn, placeholder);
    drop(old);
    fs::copy(path, &db_path).map_err(|e| e.to_string())?;
    let reopened = Ledger::open(&db_path)?;
    ledger.conn = reopened.conn;
    Ok(())
}

fn prune(folder: &Path) -> Result<(), String> {
    let cutoff = chrono::Local::now().date_naive() - chrono::Duration::days(30);
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.contains("month") || !name.starts_with("ledger-") || !name.ends_with(".sqlite") { continue; }
        let stamp = name.trim_start_matches("ledger-").trim_end_matches(".sqlite");
        if let Ok(date) = chrono::NaiveDate::parse_from_str(stamp, "%Y-%m-%d") {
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
}
