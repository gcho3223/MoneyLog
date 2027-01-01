use crate::calc;
use crate::db::{new_id, now, Ledger};
use crate::money::{eval_formula, excel_serial_to_date, from_excel_number};
use crate::store::{ensure_account, ensure_category, set_budget, set_opening};
use crate::types::*;
use calamine::{Data, Reader, open_workbook_auto};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone)]
struct ParsedEntry {
    import_key: String,
    date: String,
    account_name: String,
    currency: String,
    category: String,
    content: String,
    amount: i64,
    remark: String,
    kind: String,
    confirmed: Option<i64>,
    excel_balance: Option<i64>,
    year: i64,
    month: i64,
    opening: Option<i64>,
    budget: Option<i64>,
}

pub fn preview_folder(ledger: &Ledger, folder: &Path) -> Result<(ImportPreview, Vec<ParsedBlob>), String> {
    let mut files = ledger_files(folder)?;
    files.sort();
    if files.is_empty() {
        return Err("No ledger Excel files were found in this folder.".into());
    }
    let mut parsed = Vec::new();
    let mut issues = Vec::new();
    let mut names = Vec::new();
    for file in &files {
        let file_name = file.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        names.push(file_name.clone());
        match parse_file(file, &file_name) {
            Ok((rows, mut file_issues)) => {
                parsed.extend(rows);
                issues.append(&mut file_issues);
            }
            Err(message) => issues.push(ImportIssue { file: file_name, sheet: String::new(), row: 0, message }),
        }
    }
    let mut skipped = 0;
    let mut fresh = Vec::new();
    for row in parsed {
        let exists: i64 = ledger.conn.query_row(
            "SELECT COUNT(*) FROM entries WHERE import_key = ?1",
            [&row.import_key],
            |r| r.get(0),
        ).unwrap_or(0);
        if exists > 0 { skipped += 1; } else { fresh.push(row); }
    }
    let mut accounts: Vec<String> = fresh.iter().map(|r| format!("{} · {}", r.account_name, r.currency)).collect();
    accounts.sort();
    accounts.dedup();
    let diffs = balance_diffs(ledger, &fresh)?;
    let preview = ImportPreview {
        files: names,
        entry_count: fresh.len() as i64,
        skipped_existing: skipped,
        accounts,
        issues,
        diffs,
    };
    Ok((preview, fresh.into_iter().map(ParsedBlob).collect()))
}

pub struct ParsedBlob(ParsedEntry);

pub fn commit(ledger: &Ledger, rows: &[ParsedBlob]) -> Result<i64, String> {
    let mut count = 0;
    for ParsedBlob(row) in rows {
        let account_id = ensure_account(ledger, &row.account_name, &row.currency)?;
        let category_id = ensure_category(ledger, &row.category)?;
        if let Some(opening) = row.opening {
            let exists: i64 = ledger.conn.query_row(
                "SELECT COUNT(*) FROM month_openings WHERE account_id = ?1 AND year = ?2 AND month = ?3 AND deleted = 0",
                rusqlite::params![account_id, row.year, row.month],
                |r| r.get(0),
            ).unwrap_or(0);
            if exists == 0 {
                set_opening(ledger, &account_id, row.year, row.month, &opening_text(opening, &row.currency), &row.currency)?;
            }
        }
        if let Some(budget) = row.budget {
            set_budget(ledger, &account_id, row.year, row.month, budget)?;
        }
        let sort: i64 = ledger.conn.query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM entries", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        ledger.conn.execute(
            "INSERT OR IGNORE INTO entries (id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0)",
            rusqlite::params![new_id(), row.date, account_id, category_id, row.content, row.amount, row.currency, row.remark, row.kind, row.confirmed, row.import_key, sort, now()],
        ).map_err(|e| e.to_string())?;
        count += 1;
    }
    Ok(count)
}

fn opening_text(amount: i64, currency: &str) -> String {
    if currency == "KRW" { amount.to_string() } else { format!("{:.2}", amount as f64 / 100.0) }
}

fn ledger_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("~$") || !name.ends_with(".xlsx") { continue; }
        if name.contains("가계부") { files.push(path); }
    }
    Ok(files)
}

fn parse_file(path: &Path, file_name: &str) -> Result<(Vec<ParsedEntry>, Vec<ImportIssue>), String> {
    let mut workbook = open_workbook_auto(path).map_err(|e| e.to_string())?;
    let year = file_name.chars().take(4).collect::<String>().parse::<i64>().map_err(|_| "Could not read the year from the file name.".to_string())?;
    let mut rows = Vec::new();
    let mut issues = Vec::new();
    let sheets = workbook.sheet_names().to_vec();
    for sheet in sheets {
        let Some(month) = month_of(&sheet) else { continue };
        let range = workbook.worksheet_range(&sheet).map_err(|e| e.to_string())?;
        let grid = Grid::from_range(&range);
        let Some(header_row) = grid.find_header() else {
            issues.push(ImportIssue { file: file_name.into(), sheet: sheet.clone(), row: 0, message: "Header row was not found.".into() });
            continue;
        };
        let starts = grid.block_starts(header_row);
        for (index, start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(grid.cols);
            match read_block(&grid, header_row, *start, end, year, month, file_name, &sheet) {
                Ok(mut block) => rows.append(&mut block),
                Err(message) => issues.push(ImportIssue { file: file_name.into(), sheet: sheet.clone(), row: header_row as i64 + 1, message }),
            }
        }
    }
    Ok((rows, issues))
}

fn month_of(sheet: &str) -> Option<i64> {
    let key = sheet.to_ascii_lowercase();
    const MONTHS: [(&str, i64); 12] = [
        ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4), ("may", 5), ("jun", 6),
        ("jul", 7), ("aug", 8), ("sep", 9), ("oct", 10), ("nov", 11), ("dec", 12),
    ];
    MONTHS.iter().find(|(name, _)| key.starts_with(name)).map(|(_, month)| *month)
}

struct Grid {
    cells: Vec<Vec<Data>>,
    rows: usize,
    cols: usize,
}

impl Grid {
    fn from_range(range: &calamine::Range<Data>) -> Self {
        let rows = range.height();
        let cols = range.width();
        let mut cells = vec![vec![Data::Empty; cols]; rows];
        for row in 0..rows {
            for col in 0..cols {
                if let Some(value) = range.get((row, col)) {
                    cells[row][col] = value.clone();
                }
            }
        }
        Self { cells, rows, cols }
    }
    fn text(&self, row: usize, col: usize) -> String {
        self.cells.get(row).and_then(|r| r.get(col)).map(cell_text).unwrap_or_default()
    }
    fn find_header(&self) -> Option<usize> {
        (0..self.rows.min(8)).find(|row| (0..self.cols).any(|col| is_date_header(&self.text(*row, col))))
    }
    fn block_starts(&self, header: usize) -> Vec<usize> {
        (0..self.cols).filter(|col| is_date_header(&self.text(header, *col))).collect()
    }
}

fn read_block(grid: &Grid, header: usize, start: usize, end: usize, year: i64, month: i64, file: &str, sheet: &str) -> Result<Vec<ParsedEntry>, String> {
    let mut cols = HashMap::new();
    for col in start..end {
        let label = grid.text(header, col).to_lowercase();
        if is_date_header(&label) { cols.insert("date", col); }
        else if matches_any(&label, &["category", "항목", "분류"]) { cols.insert("category", col); }
        else if matches_any(&label, &["contents", "content", "내용"]) { cols.insert("content", col); }
        else if matches_any(&label, &["expenses", "expense", "지출금액", "지출"]) { cols.insert("expense", col); }
        else if matches_any(&label, &["incomes", "income", "수입금액", "수입"]) { cols.insert("income", col); }
        else if matches_any(&label, &["cancled", "cancelled", "canceled", "취소"]) { cols.insert("cancel", col); }
        else if matches_any(&label, &["remark", "remarks", "비고"]) { cols.insert("remark", col); }
        else if label == "balance" || label == "잔고" || label == "잔액" { cols.entry("balance").or_insert(col); }
        else if label == "day total" || label == "일일합계" { cols.entry("day").or_insert(col); }
    }
    let category_col = *cols.get("category").ok_or_else(|| format!("{sheet} 통장 묶음에 카테고리 열이 없습니다."))?;
    let currency = detect_currency(grid, start);
    let account_name = detect_name(grid, start, &currency);
    let mut opening = detect_opening(grid, header, start, end, &currency);
    let budget = detect_budget(grid, header, start, end, &currency);
    let mut last_day: Option<u32> = None;
    let mut out = Vec::new();
    let mut last_balance = None;
    for row in header + 1..grid.rows {
        let marker = grid.text(row, start);
        let category_here = grid.text(row, category_col);
        if marker == "항목" || marker == "계" || category_here == "항목" || category_here == "계" || category_here == "항목합계" || category_here == "백분율" { break; }
        if grid.text(row, start.saturating_add(1)) == "계" || grid.text(row, start.saturating_add(2)) == "항목" { break; }
        let category = grid.text(row, category_col);
        let content = cols.get("content").map(|c| grid.text(row, *c)).unwrap_or_default();
        let remark = cols.get("remark").map(|c| grid.text(row, *c)).unwrap_or_default();
        let expense = cols.get("expense").and_then(|c| number_at(grid, row, *c));
        let income = cols.get("income").and_then(|c| number_at(grid, row, *c));
        let cancel = cols.get("cancel").and_then(|c| number_at(grid, row, *c));
        let balance = cols.get("balance").and_then(|c| number_at(grid, row, *c)).map(|v| from_excel_number(v, &currency));
        if let Some(value) = balance { last_balance = Some(value); }
        if category.is_empty() && content.is_empty() && expense.is_none() && income.is_none() && cancel.is_none() && balance.is_none() {
            continue;
        }
        let date_text = grid.text(row, start);
        let parsed = parse_date(&grid.cells[row][start], year, month);
        let mut remark = remark;
        let date = if let Some((y, m, d)) = parsed {
            last_day = Some(d);
            Some(format!("{y:04}-{m:02}-{d:02}"))
        } else if date_text.is_empty() || category.is_empty() && expense.is_none() && income.is_none() && cancel.is_none() {
            if date_text.is_empty() {
                last_day.map(|day| format!("{year:04}-{month:02}-{day:02}"))
            } else {
                None
            }
        } else {
            let day = last_day.unwrap_or(1);
            last_day = Some(day);
            if remark.is_empty() { remark = date_text.clone(); } else { remark = format!("{date_text} {remark}"); }
            Some(format!("{year:04}-{month:02}-{day:02}"))
        };
        let Some(date) = date else { continue; };
        let check = category == "확인" || category == "잔고확인";
        if check {
            if let Some(confirmed) = balance.or(last_balance) {
                out.push(ParsedEntry {
                    import_key: format!("{file}|{sheet}|{account_name}|{currency}|{row}"),
                    date, account_name: account_name.clone(), currency: currency.clone(), category: category.clone(),
                    content, amount: 0, remark, kind: "balance_check".into(), confirmed: Some(confirmed),
                    excel_balance: Some(confirmed), year, month, opening, budget,
                });
            }
            continue;
        }
        if category.is_empty() && expense.is_none() && income.is_none() && cancel.is_none() { continue; }
        let mut amount = 0.0;
        if let Some(value) = expense {
            // 2020년 6월 카드처럼 지출을 빼기 없이 적은 칸이 있다. 취소 열이 있는 카드에서만 지출로 돌린다.
            amount += if cols.contains_key("cancel") && value > 0.0 { -value } else { value };
        }
        if let Some(value) = income { amount += value; }
        if let Some(value) = cancel { amount += value; }
        if amount == 0.0 && category.is_empty() { continue; }
        if date_text.contains('-') && date_text.contains('/') {
            if remark.is_empty() { remark = date_text; } else { remark = format!("{date_text} {remark}"); }
        }
        out.push(ParsedEntry {
            import_key: format!("{file}|{sheet}|{account_name}|{currency}|{row}"),
            date,
            account_name: account_name.clone(),
            currency: currency.clone(),
            category: if category.is_empty() { "기타".into() } else { category },
            content,
            amount: from_excel_number(amount, &currency),
            remark,
            kind: "normal".into(),
            confirmed: None,
            excel_balance: last_balance,
            year, month, opening, budget,
        });
    }
    if let Some(last) = out.last_mut() {
        last.excel_balance = last_balance;
    }
    if opening.is_none() {
        for row in header + 1..grid.rows {
            let balance = cols.get("balance").and_then(|c| number_at(grid, row, *c));
            let day = cols.get("day").and_then(|c| number_at(grid, row, *c));
            if let (Some(balance), Some(day)) = (balance, day) {
                opening = Some(from_excel_number(balance - day, &currency));
                break;
            }
        }
        if let Some(value) = opening {
            for row in &mut out { row.opening = Some(value); }
        }
    }
    if let (Some(open), Some(excel)) = (opening, last_balance) {
        let sum: i64 = out.iter().filter(|row| row.kind == "normal").map(|row| row.amount).sum();
        let tolerance = if currency == "KRW" { 1 } else { 2 };
        if (excel - sum).abs() <= tolerance && (excel - (open + sum)).abs() > tolerance {
            for row in &mut out { row.opening = Some(0); }
        }
    }
    let _ = file;
    Ok(out)
}

fn detect_currency(grid: &Grid, start: usize) -> String {
    for col in [start, start.saturating_sub(1)] {
        if let Some(code) = currency_token(&grid.text(0, col)) { return code; }
    }
    for col in start..grid.cols.min(start + 3) {
        let text = grid.text(0, col);
        if text.contains("유로") { return "EUR".into(); }
        if text.contains("프랑") { return "CHF".into(); }
    }
    "KRW".into()
}

fn detect_name(grid: &Grid, start: usize, currency: &str) -> String {
    let here = grid.text(0, start);
    let next = grid.text(0, start + 1);
    let cern = grid.text(1, start).contains("CERN") || grid.text(1, start.saturating_sub(1)).contains("CERN");
    if cern { return format!("CERN {currency}"); }
    if currency_token(&here).is_some() {
        if !next.is_empty() && currency_token(&next).is_none() && !next.contains('~') { return next; }
        return format!("{currency} 통장");
    }
    if !here.is_empty() && !here.contains("예산") { return here; }
    if !next.is_empty() { return next; }
    format!("통장 {}", start + 1)
}

fn detect_opening(grid: &Grid, header: usize, start: usize, end: usize, currency: &str) -> Option<i64> {
    if header == 0 { return None; }
    for col in start..end {
        let label = grid.text(header - 1, col);
        if label.contains("Initial Balance") || label.contains("CERN Initial") {
            for look in col + 1..end.min(col + 3) {
                if let Some(value) = number_at(grid, header - 1, look) {
                    return Some(from_excel_number(value, currency));
                }
            }
        }
    }
    None
}

fn detect_budget(grid: &Grid, header: usize, start: usize, end: usize, currency: &str) -> Option<i64> {
    if header == 0 { return None; }
    let mut total = 0.0;
    let mut found = false;
    for col in start..end {
        if grid.text(header - 1, col).eq_ignore_ascii_case("budget") || grid.text(header - 1, col) == "Living" || grid.text(header - 1, col) == "Hobby" {
            if let Some(value) = number_at(grid, header - 1, col + 1).or_else(|| number_at(grid, header - 1, col)) {
                if grid.text(header - 1, col) != "Budget" || number_at(grid, header - 1, col + 1).is_some() || number_at(grid, header - 1, col).is_some() {
                    total += value;
                    found = true;
                }
            }
        }
    }
    if found { Some(from_excel_number(total, currency)) } else { None }
}

fn number_at(grid: &Grid, row: usize, col: usize) -> Option<f64> {
    let cell = grid.cells.get(row)?.get(col)?;
    match cell {
        Data::Int(v) => Some(*v as f64),
        Data::Float(v) => Some(*v),
        Data::String(text) => text.replace(',', "").parse().ok().or_else(|| eval_formula(text)),
        _ => cell_text(cell).parse().ok(),
    }
}

fn parse_date(cell: &Data, year: i64, month: i64) -> Option<(i32, u32, u32)> {
    match cell {
        Data::DateTime(value) => excel_serial_to_date(value.as_f64()),
        Data::DateTimeIso(text) | Data::String(text) => parse_date_text(text, year, month),
        Data::Float(value) => excel_serial_to_date(*value),
        Data::Int(value) => excel_serial_to_date(*value as f64),
        _ => None,
    }
}

fn parse_date_text(text: &str, year: i64, month: i64) -> Option<(i32, u32, u32)> {
    let text = text.trim();
    let head: String = text.chars().take(10).collect();
    if let Ok(date) = chrono::NaiveDate::parse_from_str(&head, "%Y-%m-%d") {
        use chrono::Datelike;
        return Some((date.year(), date.month(), date.day()));
    }
    let head = text.split('-').next()?.trim();
    let parts: Vec<_> = head.split('/').collect();
    if parts.len() == 2 {
        let day = parts[0].parse().ok()?;
        let mon = parts[1].parse().ok()?;
        return Some((year as i32, mon, day));
    }
    let _ = month;
    None
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::String(text) => text.trim().to_string(),
        Data::Int(v) => v.to_string(),
        Data::Float(v) => {
            if v.fract() == 0.0 { format!("{}", *v as i64) } else { v.to_string() }
        }
        Data::Bool(v) => v.to_string(),
        Data::DateTimeIso(text) => text.clone(),
        _ => String::new(),
    }
}

fn is_date_header(text: &str) -> bool {
    let label = text.trim().to_lowercase();
    label == "date" || label == "날짜" || label.starts_with("날짜")
}

fn matches_any(label: &str, names: &[&str]) -> bool {
    names.iter().any(|name| label == *name || label.contains(name))
}

fn currency_token(text: &str) -> Option<String> {
    let upper = text.trim().to_uppercase();
    if upper == "EUR" || text.trim() == "유로" { Some("EUR".into()) }
    else if upper == "CHF" || text.trim() == "프랑" { Some("CHF".into()) }
    else { None }
}

fn balance_diffs(ledger: &Ledger, rows: &[ParsedEntry]) -> Result<Vec<BalanceDiff>, String> {
    let mut last: HashMap<(String, String, i64, i64), &ParsedEntry> = HashMap::new();
    for row in rows {
        last.insert((row.account_name.clone(), row.currency.clone(), row.year, row.month), row);
    }
    let mut diffs = Vec::new();
    // Preview compares the sheet's last written balance with the sum of imported rows plus the sheet opening.
    // Existing database rows are not mixed in, so the check stays about this file.
    let mut groups: HashMap<(String, String, i64, i64), Vec<&ParsedEntry>> = HashMap::new();
    for row in rows {
        groups.entry((row.account_name.clone(), row.currency.clone(), row.year, row.month)).or_default().push(row);
    }
    for ((name, currency, year, month), items) in groups {
        let Some(excel) = items.iter().rev().find_map(|item| item.excel_balance) else { continue };
        let opening = items[0].opening.unwrap_or(0);
        let mut balance = opening;
        let mut ordered = items.clone();
        ordered.sort_by(|a, b| a.date.cmp(&b.date).then(a.import_key.cmp(&b.import_key)));
        for item in ordered {
            if item.kind == "balance_check" {
                if let Some(value) = item.confirmed { balance = value; }
            } else {
                balance += item.amount;
            }
        }
        let tolerance = if currency == "KRW" { 1 } else { 2 };
        if (balance - excel).abs() > tolerance {
            diffs.push(BalanceDiff {
                file: items[0].import_key.split('|').next().unwrap_or("").into(),
                sheet: month_name(month),
                account: name,
                currency,
                computed: balance,
                excel,
            });
        }
        let _ = (ledger, year);
    }
    diffs.sort_by(|a, b| a.file.cmp(&b.file).then(a.sheet.cmp(&b.sheet)).then(a.account.cmp(&b.account)));
    Ok(diffs)
}

fn month_name(month: i64) -> String {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].get((month - 1) as usize).unwrap_or(&"?").to_string()
}

pub fn preview_only(ledger: &Ledger, folder: &Path) -> Result<ImportPreview, String> {
    preview_folder(ledger, folder).map(|(preview, _)| preview)
}

pub fn import_folder(ledger: &Ledger, folder: &Path) -> Result<ImportPreview, String> {
    let (mut preview, rows) = preview_folder(ledger, folder)?;
    let saved = commit(ledger, &rows)?;
    align_written_balances(ledger, &rows)?;
    preview.entry_count = saved;
    let _ = calc::month_view;
    Ok(preview)
}

fn align_written_balances(ledger: &Ledger, rows: &[ParsedBlob]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for ParsedBlob(row) in rows.iter().rev() {
        let key = format!("{}|{}|{}|{}", row.account_name, row.currency, row.year, row.month);
        if !seen.insert(key) { continue; }
        let Some(excel) = row.excel_balance else { continue };
        let account_id = ledger.conn.query_row(
            "SELECT id FROM accounts WHERE name = ?1 AND currency = ?2 AND deleted = 0",
            rusqlite::params![row.account_name, row.currency],
            |r| r.get::<_, String>(0),
        ).map_err(|e| e.to_string())?;
        let computed = calc::day_balance(ledger, &account_id, row.year, row.month, 31)?;
        let tolerance = if row.currency == "KRW" { 1 } else { 2 };
        if (computed - excel).abs() <= tolerance { continue; }
        let category_id = crate::store::ensure_category(ledger, "잔고확인")?;
        let date = format!("{:04}-{:02}-{:02}", row.year, row.month, last_day(row.year, row.month));
        let sort: i64 = ledger.conn.query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM entries", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        let import_key = format!("{}|balance", row.import_key);
        ledger.conn.execute(
            "INSERT OR IGNORE INTO entries (id, date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance, import_key, sort_order, updated_at, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, 'balance_check', ?8, ?9, ?10, ?11, 0)",
            rusqlite::params![new_id(), date, account_id, category_id, "엑셀에 적힌 잔액", row.currency, "내역 합계와 달라 엑셀 잔액을 따름", excel, import_key, sort, now()],
        ).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn last_day(year: i64, month: i64) -> u32 {
    chrono::NaiveDate::from_ymd_opt(year as i32, month as u32, 1)
        .and_then(|d| d.checked_add_months(chrono::Months::new(1)))
        .and_then(|d| d.pred_opt())
        .map(|d| chrono::Datelike::day(&d))
        .unwrap_or(28)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Ledger;

    #[test]
    fn reads_real_workbooks_when_present() {
        let folder = Path::new(r"C:\Users\pengcom\Desktop\가계부");
        if !folder.exists() { return; }
        let db = std::env::temp_dir().join("moneyplanner-import-test.sqlite");
        let _ = std::fs::remove_file(&db);
        let ledger = Ledger::open(&db).unwrap();
        let preview = preview_only(&ledger, folder).unwrap();
        eprintln!("files={} entries={} issues={} diffs={}", preview.files.len(), preview.entry_count, preview.issues.len(), preview.diffs.len());
        for issue in preview.issues.iter().take(20) {
            eprintln!("ISSUE {} {} {} {}", issue.file, issue.sheet, issue.row, issue.message);
        }
        for diff in preview.diffs.iter().take(30) {
            eprintln!("DIFF {} {} {} {} computed={} excel={}", diff.file, diff.sheet, diff.account, diff.currency, diff.computed, diff.excel);
        }
        assert!(preview.files.len() >= 9, "가계부 파일 9개를 찾아야 합니다");
        assert!(preview.entry_count > 1000, "내역이 너무 적습니다: {}", preview.entry_count);
        assert_eq!(preview.issues.len(), 0, "읽지 못한 줄이 있습니다");
        let db2 = std::env::temp_dir().join("moneyplanner-import-commit.sqlite");
        let _ = std::fs::remove_file(&db2);
        let saved = Ledger::open(&db2).unwrap();
        import_folder(&saved, folder).unwrap();
        let toss = saved.accounts(true).unwrap().into_iter().find(|a| a.name == "우체국통장").unwrap();
        let balance = crate::calc::day_balance(&saved, &toss.id, 2018, 8, 31).unwrap();
        assert_eq!(balance, 5571, "2018년 8월 우체국 잔액");
        eprintln!("diffs={}", preview.diffs.len());
        for diff in &preview.diffs {
            eprintln!("DIFF {} {} {} {} computed={} excel={}", diff.file, diff.sheet, diff.account, diff.currency, diff.computed, diff.excel);
        }
    }
}
