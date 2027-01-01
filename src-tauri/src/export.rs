use crate::db::Ledger;
use crate::money::scale;
use rust_xlsxwriter::Workbook;
use std::path::Path;

pub fn export_xlsx(ledger: &Ledger, path: &Path) -> Result<(), String> {
    let accounts = ledger.accounts(true)?;
    let categories = ledger.categories(true)?;
    let mut stmt = ledger.conn.prepare(
        "SELECT date, account_id, category_id, content, amount, currency, remark, kind, confirmed_balance FROM entries WHERE deleted = 0 ORDER BY date, sort_order",
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, String>(7)?,
            r.get::<_, Option<i64>>(8)?,
        ))
    }).map_err(|e| e.to_string())?;
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("내역").map_err(|e| e.to_string())?;
    for (col, title) in ["날짜", "통장", "통화", "카테고리", "내용", "금액", "비고", "종류", "확인잔액"].iter().enumerate() {
        sheet.write_string(0, col as u16, *title).map_err(|e| e.to_string())?;
    }
    let mut index = 1u32;
    for row in rows {
        let (date, account_id, category_id, content, amount, currency, remark, kind, confirmed) = row.map_err(|e| e.to_string())?;
        let account = accounts.iter().find(|a| a.id == account_id).map(|a| a.name.as_str()).unwrap_or("");
        let category = categories.iter().find(|c| c.id == category_id).map(|c| c.name.as_str()).unwrap_or("");
        let major = amount as f64 / scale(&currency) as f64;
        sheet.write_string(index, 0, &date).map_err(|e| e.to_string())?;
        sheet.write_string(index, 1, account).map_err(|e| e.to_string())?;
        sheet.write_string(index, 2, &currency).map_err(|e| e.to_string())?;
        sheet.write_string(index, 3, category).map_err(|e| e.to_string())?;
        sheet.write_string(index, 4, &content).map_err(|e| e.to_string())?;
        sheet.write_number(index, 5, major).map_err(|e| e.to_string())?;
        sheet.write_string(index, 6, &remark).map_err(|e| e.to_string())?;
        sheet.write_string(index, 7, &kind).map_err(|e| e.to_string())?;
        if let Some(value) = confirmed {
            sheet.write_number(index, 8, value as f64 / scale(&currency) as f64).map_err(|e| e.to_string())?;
        }
        index += 1;
    }
    book.save(path).map_err(|e| e.to_string())?;
    Ok(())
}
