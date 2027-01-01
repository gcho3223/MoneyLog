use crate::db::{category_group, color_for, new_id, normalize_category, now, Ledger};
use crate::money::parse_amount;
use crate::types::*;
use rusqlite::params;
use std::collections::HashMap;

pub fn save_entry(ledger: &Ledger, input: EntryInput) -> Result<Entry, String> {
    let account = ledger.accounts(true)?.into_iter().find(|a| a.id == input.account_id).ok_or("Choose an account.")?;
    let category = ledger.categories(true)?.into_iter().find(|c| c.id == input.category_id).ok_or("Choose a category.")?;
    let currency = if input.currency.is_empty() { account.currency.clone() } else { input.currency.clone() };
    let kind = if input.kind == "balance_check" || category.name == "확인" || category.name == "잔고확인" { "balance_check" } else { "normal" };
    let (amount, confirmed) = if kind == "balance_check" {
        let text = input.confirmed_text.clone().unwrap_or(input.amount_text.clone());
        let value = parse_amount(&text, &currency).or_else(|_| {
            let cleaned = text.trim().replace(',', "");
            if cleaned == "0" { Ok(0) } else { parse_amount(&text, &currency) }
        })?;
        (0, Some(value))
    } else {
        (parse_amount(&input.amount_text, &currency)?, None)
    };
    if !valid_date(&input.date) {
        return Err("Date must be yyyy mm dd.".into());
    }
    let stamp = now();
    let content = if input.content.trim().is_empty() { category.name.clone() } else { input.content.trim().to_string() };
    if let Some(id) = input.id.filter(|id| !id.is_empty()) {
        ledger.conn.execute(
            "UPDATE entries SET date = ?2, account_id = ?3, category_id = ?4, content = ?5, amount = ?6, currency = ?7, remark = ?8, kind = ?9, confirmed_balance = ?10, updated_at = ?11 WHERE id = ?1 AND deleted = 0",
            params![id, input.date, account.id, category.id, content, amount, currency, input.remark.trim(), kind, confirmed, stamp],
        ).map_err(|e| e.to_string())?;
        load_entry(ledger, &id)
    } else {
        let id = new_id();
        let sort: i64 = ledger.conn.query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM entries", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        ledger.conn.execute(
            "INSERT INTO entries (id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, ?11, ?12, 0)",
            params![id, input.date, account.id, category.id, content, amount, currency, input.remark.trim(), kind, confirmed, sort, stamp],
        ).map_err(|e| e.to_string())?;
        ledger.set_meta("last_account_id", &account.id)?;
        load_entry(ledger, &id)
    }
}

pub fn delete_entry(ledger: &Ledger, id: &str) -> Result<(), String> {
    ledger.conn.execute("UPDATE entries SET deleted = 1, updated_at = ?2 WHERE id = ?1", params![id, now()]).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn note_contents(ledger: &Ledger) -> Result<Vec<String>, String> {
    let mut stmt = ledger.conn.prepare(
        "SELECT e.content, COALESCE(c.name, ''), e.date, e.updated_at
         FROM entries e
         LEFT JOIN categories c ON c.id = e.category_id
         WHERE e.deleted = 0",
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    }).map_err(|e| e.to_string())?;
    let mut notes: HashMap<String, (i64, String, String)> = HashMap::new();
    for row in rows {
        let (content, category_name, date, updated_at) = row.map_err(|e| e.to_string())?;
        let text = content.trim();
        if text.is_empty() || text == category_name.trim() {
            continue;
        }
        let key = text.to_string();
        let stamp = format!("{date} {updated_at}");
        match notes.get_mut(&key) {
            Some((count, last, _)) => {
                *count += 1;
                if stamp > *last {
                    *last = stamp;
                }
            }
            None => {
                notes.insert(key, (1, stamp, text.to_string()));
            }
        }
    }
    let mut items: Vec<_> = notes.into_values().collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)).then(a.2.cmp(&b.2)));
    Ok(items.into_iter().map(|item| item.2).collect())
}

pub fn save_account(ledger: &Ledger, mut account: Account) -> Result<Account, String> {
    if account.name.trim().is_empty() { return Err("Enter an account name.".into()); }
    account.name = account.name.trim().to_string();
    account.updated_at = now();
    if account.id.is_empty() {
        account.id = new_id();
        let index = ledger.accounts(true)?.len();
        let used: Vec<String> = ledger.accounts(true)?.into_iter().map(|item| item.color).collect();
        let (color, ink) = (0..8).map(color_for).find(|(color, _)| !used.iter().any(|item| item == color)).unwrap_or_else(|| color_for(index));
        if account.color.is_empty() { account.color = color.into(); account.ink = ink.into(); }
        if account.kind.is_empty() { account.kind = crate::db::account_kind(&account.name).into(); }
        if account.currency.is_empty() { account.currency = "KRW".into(); }
        account.sort_order = index as i64;
        ledger.conn.execute(
            "INSERT INTO accounts (id, name, kind, currency, color, ink, sort_order, hidden, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, 0)",
            params![account.id, account.name, account.kind, account.currency, account.color, account.ink, account.sort_order, account.updated_at],
        ).map_err(|e| e.to_string())?;
    } else {
        ledger.conn.execute(
            "UPDATE accounts SET name = ?2, kind = ?3, currency = ?4, color = ?5, ink = ?6, hidden = ?7, updated_at = ?8 WHERE id = ?1",
            params![account.id, account.name, account.kind, account.currency, account.color, account.ink, account.hidden as i64, account.updated_at],
        ).map_err(|e| e.to_string())?;
    }
    Ok(account)
}

pub fn hide_or_delete_account(ledger: &Ledger, id: &str) -> Result<String, String> {
    let stamp = now();
    ledger.conn.execute("UPDATE entries SET deleted = 1, updated_at = ?2 WHERE account_id = ?1 AND deleted = 0", params![id, stamp]).map_err(|e| e.to_string())?;
    ledger.conn.execute("UPDATE accounts SET deleted = 1, hidden = 0, updated_at = ?2 WHERE id = ?1", params![id, stamp]).map_err(|e| e.to_string())?;
    Ok("Account deleted.".into())
}

pub fn save_category(ledger: &Ledger, mut category: Category) -> Result<Category, String> {
    category.name = normalize_category(&category.name);
    if category.name.is_empty() { return Err("Enter a category name.".into()); }
    if category.grp.trim().is_empty() {
        let (kind, grp) = category_group(&category.name);
        if category.kind.is_empty() { category.kind = kind.into(); }
        category.grp = grp.into();
    } else {
        category.grp = normalize_group(&category.grp);
        category.kind = kind_for_group(&category.grp).into();
    }
    category.emoji = category.emoji.trim().to_string();
    if category.color.is_empty() { category.color = "#0c5c46".into(); }
    category.updated_at = now();
    if category.id.is_empty() {
        category.id = new_id();
        category.sort_order = ledger.categories(true)?.len() as i64;
        ledger.conn.execute(
            "INSERT INTO categories (id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, 0)",
            params![category.id, category.name, category.kind, category.grp, category.emoji, category.color, category.sort_order, category.updated_at],
        ).map_err(|e| e.to_string())?;
    } else {
        ledger.conn.execute(
            "UPDATE categories SET name = ?2, kind = ?3, grp = ?4, emoji = ?5, color = ?6, hidden = ?7, updated_at = ?8 WHERE id = ?1",
            params![category.id, category.name, category.kind, category.grp, category.emoji, category.color, category.hidden as i64, category.updated_at],
        ).map_err(|e| e.to_string())?;
    }
    Ok(category)
}

pub fn hide_or_delete_category(ledger: &Ledger, id: &str) -> Result<String, String> {
    ledger.conn.execute("UPDATE categories SET deleted = 1, hidden = 0, updated_at = ?2 WHERE id = ?1", params![id, now()]).map_err(|e| e.to_string())?;
    Ok("Category deleted.".into())
}

fn normalize_group(grp: &str) -> String {
    match grp.trim() {
        "living" | "Living" | "생활" => "living".into(),
        "hobby" | "Hobby" | "취미" => "hobby".into(),
        "utility" | "Utility" | "Utilities" | "공과금" => "utility".into(),
        "income" | "Income" | "수입" => "income".into(),
        "transfer" | "Transfer" | "이체" => "transfer".into(),
        other => other.to_string(),
    }
}

fn kind_for_group(grp: &str) -> &'static str {
    match grp {
        "income" => "income",
        "transfer" => "transfer",
        _ => "expense",
    }
}

pub fn set_opening(ledger: &Ledger, account_id: &str, year: i64, month: i64, amount_text: &str, currency: &str) -> Result<(), String> {
    let cleaned = amount_text.trim().replace(',', "");
    let amount = if cleaned.is_empty() || cleaned == "0" || cleaned == "0.0" || cleaned == "0.00" || cleaned == "-0" || cleaned == "-0.00" {
        0
    } else {
        parse_amount(amount_text, currency).or_else(|_| parse_signed_zero(amount_text, currency))?
    };
    let stamp = now();
    ledger.conn.execute(
        "INSERT INTO month_openings (id, account_id, year, month, amount, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
         ON CONFLICT(account_id, year, month) DO UPDATE SET amount = excluded.amount, updated_at = excluded.updated_at, deleted = 0",
        params![new_id(), account_id, year, month, amount, stamp],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clear_opening(ledger: &Ledger, account_id: &str, year: i64, month: i64) -> Result<(), String> {
    ledger.conn.execute(
        "UPDATE month_openings SET deleted = 1, updated_at = ?4 WHERE account_id = ?1 AND year = ?2 AND month = ?3",
        params![account_id, year, month, now()],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_budget(ledger: &Ledger, account_id: &str, year: i64, month: i64, amount: i64) -> Result<(), String> {
    ledger.conn.execute(
        "INSERT INTO budgets (id, account_id, year, month, amount, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
         ON CONFLICT(account_id, year, month) DO UPDATE SET amount = excluded.amount, updated_at = excluded.updated_at, deleted = 0",
        params![new_id(), account_id, year, month, amount, now()],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_rate(ledger: &Ledger, year: i64, month: i64, currency: &str, krw: i64) -> Result<(), String> {
    if krw <= 0 { return Err("Rate must be at least 1.".into()); }
    ledger.conn.execute(
        "INSERT INTO rates (id, year, month, currency, krw, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
         ON CONFLICT(year, month, currency) DO UPDATE SET krw = excluded.krw, updated_at = excluded.updated_at, deleted = 0",
        params![new_id(), year, month, currency, krw, now()],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

fn parse_signed_zero(text: &str, currency: &str) -> Result<i64, String> {
    let cleaned = text.trim().replace(',', "");
    if cleaned.starts_with('-') {
        let positive = parse_amount(&cleaned[1..], currency)?;
        Ok(-positive)
    } else {
        parse_amount(text, currency)
    }
}

fn valid_date(date: &str) -> bool {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
}

fn load_entry(ledger: &Ledger, id: &str) -> Result<Entry, String> {
    ledger.conn.query_row(
        "SELECT id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted FROM entries WHERE id = ?1",
        [id],
        crate::db::map_entry,
    ).map_err(|e| e.to_string())
}

pub fn ensure_category(ledger: &Ledger, name: &str) -> Result<String, String> {
    let name = normalize_category(name);
    if let Ok(id) = ledger.conn.query_row("SELECT id FROM categories WHERE name = ?1 AND deleted = 0", [&name], |r| r.get::<_, String>(0)) {
        return Ok(id);
    }
    let (kind, grp) = category_group(&name);
    let saved = save_category(ledger, Category {
        id: String::new(), name, kind: kind.into(), grp: grp.into(), emoji: String::new(), color: color_for(ledger.categories(true)?.len()).0.into(),
        sort_order: 0, hidden: false, updated_at: String::new(), deleted: false,
    })?;
    Ok(saved.id)
}

pub fn ensure_account(ledger: &Ledger, name: &str, currency: &str) -> Result<String, String> {
    if let Ok(id) = ledger.conn.query_row(
        "SELECT id FROM accounts WHERE name = ?1 AND currency = ?2 AND deleted = 0",
        params![name, currency],
        |r| r.get::<_, String>(0),
    ) {
        return Ok(id);
    }
    let saved = save_account(ledger, Account {
        id: String::new(), name: name.into(), kind: crate::db::account_kind(name).into(), currency: currency.into(),
        color: String::new(), ink: String::new(), sort_order: 0, hidden: false, updated_at: String::new(), deleted: false,
    })?;
    Ok(saved.id)
}
