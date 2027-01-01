use crate::db::{map_entry, Ledger};
use crate::money::scale;
use crate::types::*;
use rusqlite::params;
use std::collections::HashMap;

pub fn month_view(ledger: &Ledger, year: i64, month: i64) -> Result<MonthView, String> {
    let accounts = ledger.accounts(false)?;
    let entries = entries_in_month(ledger, year, month)?;
    let mut account_months = Vec::new();
    for account in &accounts {
        let opening_manual = manual_opening(ledger, &account.id, year, month)?;
        let opening = match opening_manual {
            Some(value) => value,
            None => balance_before(ledger, &account.id, year, month)?,
        };
        let closing = balance_on(ledger, &account.id, &format!("{year:04}-{month:02}-31"), opening_manual, year, month)?;
        let usage = -entries.iter().filter(|e| e.account_id == account.id && e.kind == "normal").map(|e| e.amount).sum::<i64>();
        let budget = budget_of(ledger, &account.id, year, month)?;
        account_months.push(AccountMonth {
            account_id: account.id.clone(),
            opening,
            opening_manual: opening_manual.is_some(),
            closing,
            usage: if account.kind == "credit" { usage } else { 0 },
            budget,
        });
    }
    Ok(MonthView { year, month, accounts: account_months, entries })
}

pub fn year_view(ledger: &Ledger, year: i64) -> Result<YearView, String> {
    let accounts = ledger.accounts(true)?;
    let categories = ledger.categories(true)?;
    let rates = ledger.rates()?;
    let cat = categories.iter().map(|c| (c.id.clone(), c)).collect::<HashMap<_, _>>();
    let acc = accounts.iter().map(|a| (a.id.clone(), a)).collect::<HashMap<_, _>>();
    let mut months = Vec::new();
    let mut missing = Vec::new();
    let mut prev_savings: Option<i64> = None;
    for month in 1..=12 {
        let entries = entries_in_month(ledger, year, month)?;
        let mut living: HashMap<String, i64> = HashMap::new();
        let mut hobby: HashMap<String, i64> = HashMap::new();
        let mut utility: HashMap<String, i64> = HashMap::new();
        let mut missing_rate = false;
        for entry in entries.iter().filter(|e| e.kind == "normal") {
            let Some(category) = cat.get(&entry.category_id) else { continue };
            if category.kind == "transfer" || category.kind == "income" { continue; }
            if entry.amount >= 0 { continue; }
            let Some(account) = acc.get(&entry.account_id) else { continue };
            let won = match to_krw(entry.amount, &account.currency, year, month, &rates) {
                Some(value) => -value,
                None => { missing_rate = true; continue; }
            };
            let bucket = if category.grp == "hobby" {
                *hobby.entry(category.name.clone()).or_insert(0) += won;
                "기타".to_string()
            } else if category.grp == "utility" {
                *utility.entry(category.name.clone()).or_insert(0) += won;
                category.name.clone()
            } else if matches!(category.name.as_str(), "식비" | "담배" | "교통비" | "주유비" | "통신비" | "공과금") {
                category.name.clone()
            } else {
                "기타".to_string()
            };
            *living.entry(bucket).or_insert(0) += won;
        }
        if missing_rate { missing.push(month); }
        let living_total: i64 = living.values().sum();
        let food = *living.get("식비").unwrap_or(&0);
        let engel = if missing_rate || living_total == 0 { None } else { Some(food as f64 / living_total as f64) };
        let savings = savings_balance(ledger, &accounts, year, month, &rates, &mut missing_rate)?;
        let savings_change = match prev_savings {
            Some(prev) if prev != 0 && !missing_rate => Some((savings - prev) as f64 / prev.abs() as f64),
            _ => None,
        };
        if !missing_rate { prev_savings = Some(savings); }
        months.push(MonthStat {
            month,
            living: named(living),
            living_total,
            food,
            engel,
            hobby: named(hobby),
            utility: named(utility),
            savings,
            savings_change,
            missing_rate,
        });
    }
    missing.sort();
    missing.dedup();
    Ok(YearView { year, months, missing_rate_months: missing })
}

fn savings_balance(ledger: &Ledger, accounts: &[Account], year: i64, month: i64, rates: &[Rate], missing: &mut bool) -> Result<i64, String> {
    let mut total = 0;
    for account in accounts.iter().filter(|a| a.kind == "investment" || a.name.contains("저금")) {
        let balance = balance_on(ledger, &account.id, &format!("{year:04}-{month:02}-31"), None, year, month)?;
        match to_krw(balance, &account.currency, year, month, rates) {
            Some(value) => total += value,
            None => *missing = true,
        }
    }
    Ok(total)
}

fn to_krw(amount: i64, currency: &str, year: i64, month: i64, rates: &[Rate]) -> Option<i64> {
    if currency == "KRW" { return Some(amount); }
    let rate = rates.iter().find(|r| r.year == year && r.month == month && r.currency == currency)?;
    let major = amount as f64 / scale(currency) as f64;
    Some((major * rate.krw as f64).round() as i64)
}

fn named(map: HashMap<String, i64>) -> Vec<NamedAmount> {
    let mut items: Vec<_> = map.into_iter().map(|(name, amount)| NamedAmount { name, amount }).collect();
    items.sort_by(|a, b| b.amount.cmp(&a.amount).then(a.name.cmp(&b.name)));
    items
}

fn entries_in_month(ledger: &Ledger, year: i64, month: i64) -> Result<Vec<Entry>, String> {
    let prefix = format!("{year:04}-{month:02}");
    let mut stmt = ledger.conn.prepare(
        "SELECT id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted
         FROM entries WHERE deleted = 0 AND substr(date, 1, 7) = ?1 ORDER BY date, sort_order, updated_at",
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([prefix], map_entry).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

fn manual_opening(ledger: &Ledger, account_id: &str, year: i64, month: i64) -> Result<Option<i64>, String> {
    ledger.conn.query_row(
        "SELECT amount FROM month_openings WHERE deleted = 0 AND account_id = ?1 AND year = ?2 AND month = ?3",
        params![account_id, year, month],
        |r| r.get(0),
    ).optional_i64()
}

trait OptionalI64 {
    fn optional_i64(self) -> Result<Option<i64>, String>;
}
impl OptionalI64 for rusqlite::Result<i64> {
    fn optional_i64(self) -> Result<Option<i64>, String> {
        match self {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(err.to_string()),
        }
    }
}

fn budget_of(ledger: &Ledger, account_id: &str, year: i64, month: i64) -> Result<Option<i64>, String> {
    ledger.conn.query_row(
        "SELECT amount FROM budgets WHERE deleted = 0 AND account_id = ?1 AND year = ?2 AND month = ?3",
        params![account_id, year, month],
        |r| r.get(0),
    ).optional_i64()
}

fn balance_before(ledger: &Ledger, account_id: &str, year: i64, month: i64) -> Result<i64, String> {
    let start = format!("{year:04}-{month:02}-01");
    walk_balance(ledger, account_id, None, Some(&start))
}

fn balance_on(ledger: &Ledger, account_id: &str, end: &str, opening_override: Option<i64>, year: i64, month: i64) -> Result<i64, String> {
    let start = format!("{year:04}-{month:02}-01");
    let opening = match opening_override.or(manual_opening(ledger, account_id, year, month)?) {
        Some(value) => value,
        None => balance_before(ledger, account_id, year, month)?,
    };
    walk_balance(ledger, account_id, Some((start.as_str(), end, opening)), None)
}

fn walk_balance(ledger: &Ledger, account_id: &str, window: Option<(&str, &str, i64)>, before: Option<&str>) -> Result<i64, String> {
    let mut stmt = ledger.conn.prepare(
        "SELECT date, amount, kind, confirmed_balance FROM entries WHERE deleted = 0 AND account_id = ?1 ORDER BY date, sort_order, updated_at",
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([account_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?))).map_err(|e| e.to_string())?;
    let mut balance = window.map(|w| w.2).unwrap_or(0);
    for row in rows {
        let (date, amount, kind, confirmed) = row.map_err(|e| e.to_string())?;
        if let Some(limit) = before {
            if date.as_str() >= limit { break; }
        }
        if let Some((start, end, _)) = window {
            if date.as_str() < start { continue; }
            if date.as_str() > end { break; }
        }
        if kind == "balance_check" {
            if let Some(value) = confirmed { balance = value; }
        } else {
            balance += amount;
        }
    }
    Ok(balance)
}

pub fn day_balance(ledger: &Ledger, account_id: &str, year: i64, month: i64, day: i64) -> Result<i64, String> {
    let end = format!("{year:04}-{month:02}-{day:02}");
    balance_on(ledger, account_id, &end, None, year, month)
}
