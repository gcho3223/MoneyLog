use crate::money::scale;
use crate::types::*;
use chrono::{Datelike, Local};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct Ledger {
    pub conn: Connection,
    pub path: PathBuf,
}

#[derive(Clone)]
struct SeedRow {
    id: String,
    name: String,
    kind: String,
    grp: String,
    emoji: String,
    color: String,
    sort_order: i64,
    hidden: i64,
    updated_at: String,
    deleted: i64,
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;").map_err(|e| e.to_string())?;
        let ledger = Self { conn, path: path.to_path_buf() };
        ledger.migrate()?;
        ledger.seed()?;
        ledger.align_seed_categories()?;
        ledger.fill_default_emoji()?;
        ledger.distinguish_account_colors()?;
        Ok(ledger)
    }

    fn migrate(&self) -> Result<(), String> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS accounts (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, currency TEXT NOT NULL,
              color TEXT NOT NULL, ink TEXT NOT NULL, sort_order INTEGER NOT NULL, hidden INTEGER NOT NULL DEFAULT 0,
              updated_at TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS categories (
              id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, grp TEXT NOT NULL, color TEXT NOT NULL,
              sort_order INTEGER NOT NULL, hidden INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS entries (
              id TEXT PRIMARY KEY, date TEXT NOT NULL, account_id TEXT NOT NULL, category_id TEXT NOT NULL,
              content TEXT NOT NULL, amount INTEGER NOT NULL, currency TEXT NOT NULL, remark TEXT NOT NULL,
              kind TEXT NOT NULL, confirmed_balance INTEGER, import_key TEXT, sort_order INTEGER NOT NULL,
              updated_at TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0
            );
            CREATE UNIQUE INDEX IF NOT EXISTS entries_import_key ON entries(import_key) WHERE import_key IS NOT NULL;
            CREATE TABLE IF NOT EXISTS month_openings (
              id TEXT PRIMARY KEY, account_id TEXT NOT NULL, year INTEGER NOT NULL, month INTEGER NOT NULL,
              amount INTEGER NOT NULL, updated_at TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0,
              UNIQUE(account_id, year, month)
            );
            CREATE TABLE IF NOT EXISTS budgets (
              id TEXT PRIMARY KEY, account_id TEXT NOT NULL, year INTEGER NOT NULL, month INTEGER NOT NULL,
              amount INTEGER NOT NULL, updated_at TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0,
              UNIQUE(account_id, year, month)
            );
            CREATE TABLE IF NOT EXISTS rates (
              id TEXT PRIMARY KEY, year INTEGER NOT NULL, month INTEGER NOT NULL, currency TEXT NOT NULL,
              krw INTEGER NOT NULL, updated_at TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0,
              UNIQUE(year, month, currency)
            );
            "#,
        ).map_err(|e| e.to_string())?;
        self.conn.execute("UPDATE accounts SET hidden = 0 WHERE hidden = 1 AND deleted = 0", []).map_err(|e| e.to_string())?;
        self.conn.execute("UPDATE categories SET hidden = 0 WHERE hidden = 1 AND deleted = 0", []).map_err(|e| e.to_string())?;
        let has_emoji: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('categories') WHERE name = 'emoji'",
            [],
            |r| r.get(0),
        ).map_err(|e| e.to_string())?;
        if has_emoji == 0 {
            self.conn.execute("ALTER TABLE categories ADD COLUMN emoji TEXT NOT NULL DEFAULT ''", []).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn fill_default_emoji(&self) -> Result<(), String> {
        for (name, mark) in DEFAULT_EMOJI {
            self.conn.execute(
                "UPDATE categories SET emoji = ?2 WHERE name = ?1 AND emoji = ''",
                params![name, mark],
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn seed(&self) -> Result<(), String> {
        let count: i64 = self.conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if count == 0 {
            for (i, (id, name, kind, grp, color)) in SEED_CATEGORIES.iter().enumerate() {
                self.conn.execute(
                    "INSERT INTO categories (id, name, kind, grp, color, sort_order, hidden, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, 0)",
                    params![id, name, kind, grp, color, i as i64, now()],
                ).map_err(|e| e.to_string())?;
            }
        }
        self.align_seed_categories()?;
        if self.meta("device_id")?.is_none() {
            self.set_meta("device_id", &Uuid::new_v4().to_string())?;
        }
        if self.meta("backup_folder")?.is_none() {
            let folder = self.path.parent().unwrap_or(Path::new(".")).join("backups");
            self.set_meta("backup_folder", &folder.to_string_lossy())?;
        }
        if self.meta("currencies")?.is_none() {
            self.set_meta("currencies", "EUR,CHF")?;
        }
        if self.meta("groups")?.is_none() {
            self.set_meta("groups", "living,hobby,utility,income,transfer")?;
        }
        Ok(())
    }

    pub fn align_seed_categories(&self) -> Result<(), String> {
        for (seed_id, name, _, _, _) in SEED_CATEGORIES {
            let mut rows = self.seed_rows(seed_id, name)?;
            if let Some(seed) = rows.iter().find(|row| row.id == *seed_id) {
                if seed.name != *name {
                    rows.retain(|row| row.id == *seed_id);
                }
            }
            if rows.is_empty() {
                continue;
            }
            rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            let winner = rows[0].clone();
            let seed_exists = rows.iter().any(|row| row.id == *seed_id);
            if seed_exists {
                self.conn.execute(
                    "UPDATE categories SET name = ?2, kind = ?3, grp = ?4, emoji = ?5, color = ?6, sort_order = ?7, hidden = ?8, updated_at = ?9, deleted = ?10 WHERE id = ?1",
                    params![seed_id, winner.name, winner.kind, winner.grp, winner.emoji, winner.color, winner.sort_order, winner.hidden, winner.updated_at, winner.deleted],
                ).map_err(|e| e.to_string())?;
            } else {
                self.conn.execute(
                    "INSERT INTO categories (id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![seed_id, winner.name, winner.kind, winner.grp, winner.emoji, winner.color, winner.sort_order, winner.hidden, winner.updated_at, winner.deleted],
                ).map_err(|e| e.to_string())?;
            }
            for row in rows.iter().filter(|row| row.id != *seed_id) {
                self.conn.execute(
                    "UPDATE entries SET category_id = ?2 WHERE category_id = ?1",
                    params![row.id, seed_id],
                ).map_err(|e| e.to_string())?;
                self.conn.execute("DELETE FROM categories WHERE id = ?1", params![row.id]).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn seed_rows(&self, seed_id: &str, name: &str) -> Result<Vec<SeedRow>, String> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted FROM categories WHERE id = ?1 OR name = ?2",
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(params![seed_id, name], |r| {
            Ok(SeedRow {
                id: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                grp: r.get(3)?,
                emoji: r.get(4)?,
                color: r.get(5)?,
                sort_order: r.get(6)?,
                hidden: r.get(7)?,
                updated_at: r.get(8)?,
                deleted: r.get(9)?,
            })
        }).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn groups(&self) -> Result<Vec<String>, String> {
        let raw = self.meta("groups")?.unwrap_or_else(|| "living,hobby,utility,income,transfer".into());
        let mut groups: Vec<String> = raw.split(',').map(|item| item.trim().to_string()).filter(|item| !item.is_empty()).collect();
        for category in self.categories(true)? {
            if !category.grp.is_empty() && !groups.iter().any(|item| item == &category.grp) {
                groups.push(category.grp);
            }
        }
        Ok(groups)
    }

    pub fn set_groups(&self, groups: &[String]) -> Result<(), String> {
        self.set_meta("groups", &groups.join(","))
    }

    fn distinguish_account_colors(&self) -> Result<(), String> {
        let mut used = std::collections::HashSet::new();
        for account in self.accounts(true)? {
            if used.insert(account.color.clone()) {
                continue;
            }
            let (color, ink) = PALETTE.iter().copied().find(|(color, _)| !used.iter().any(|item| item == color)).unwrap_or_else(|| color_for(used.len()));
            used.insert(color.to_string());
            self.conn.execute(
                "UPDATE accounts SET color = ?2, ink = ?3, updated_at = ?4 WHERE id = ?1",
                params![account.id, color, ink, now()],
            ).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn currencies(&self) -> Result<Vec<String>, String> {
        let raw = self.meta("currencies")?.unwrap_or_else(|| "EUR,CHF".into());
        Ok(raw.split(',').map(|item| item.trim().to_uppercase()).filter(|item| item.len() == 3 && item != "KRW").collect())
    }

    pub fn set_currencies(&self, currencies: &[String]) -> Result<(), String> {
        self.set_meta("currencies", &currencies.join(","))
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional().map_err(|e| e.to_string())
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings, String> {
        Ok(Settings {
            drive_folder: self.meta("drive_folder")?.unwrap_or_default(),
            backup_folder: self.meta("backup_folder")?.unwrap_or_default(),
            data_folder: self.path.parent().unwrap_or(Path::new(".")).to_string_lossy().into(),
            device_id: self.meta("device_id")?.unwrap_or_default(),
            last_account_id: self.meta("last_account_id")?.unwrap_or_default(),
            startup_ms: self.meta("startup_ms")?.and_then(|v| v.parse().ok()).unwrap_or(0),
        })
    }

    pub fn accounts(&self, include_hidden: bool) -> Result<Vec<Account>, String> {
        let sql = if include_hidden {
            "SELECT id, name, kind, currency, color, ink, sort_order, hidden, updated_at, deleted FROM accounts WHERE deleted = 0 ORDER BY sort_order, name"
        } else {
            "SELECT id, name, kind, currency, color, ink, sort_order, hidden, updated_at, deleted FROM accounts WHERE deleted = 0 AND hidden = 0 ORDER BY sort_order, name"
        };
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], map_account).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn categories(&self, include_hidden: bool) -> Result<Vec<Category>, String> {
        let sql = if include_hidden {
            "SELECT id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted FROM categories WHERE deleted = 0 ORDER BY sort_order, name"
        } else {
            "SELECT id, name, kind, grp, emoji, color, sort_order, hidden, updated_at, deleted FROM categories WHERE deleted = 0 AND hidden = 0 ORDER BY sort_order, name"
        };
        let mut stmt = self.conn.prepare(sql).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], map_category).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn rates(&self) -> Result<Vec<Rate>, String> {
        let mut stmt = self.conn.prepare("SELECT id, year, month, currency, krw, updated_at, deleted FROM rates WHERE deleted = 0 ORDER BY year, month, currency").map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |r| Ok(Rate {
            id: r.get(0)?, year: r.get(1)?, month: r.get(2)?, currency: r.get(3)?, krw: r.get(4)?, updated_at: r.get(5)?, deleted: r.get::<_, i64>(6)? != 0,
        })).map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn years(&self) -> Result<Vec<i64>, String> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT CAST(substr(date, 1, 4) AS INTEGER) FROM entries WHERE deleted = 0 ORDER BY 1").map_err(|e| e.to_string())?;
        let mut years = stmt.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<Vec<i64>, _>>().map_err(|e| e.to_string())?;
        let current = Local::now().year() as i64;
        if !years.contains(&current) { years.push(current); }
        years.sort();
        Ok(years)
    }

    pub fn today() -> String {
        Local::now().format("%Y-%m-%d").to_string()
    }
}

pub fn now() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string()
}

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

pub const SEED_CATEGORIES: &[(&str, &str, &str, &str, &str)] = &[
    ("seed-food", "식비", "expense", "living", "#e2682c"),
    ("seed-cigarette", "담배", "expense", "living", "#77716a"),
    ("seed-other", "기타", "expense", "living", "#0c5c46"),
    ("seed-transit", "교통비", "expense", "living", "#8b9a5b"),
    ("seed-fuel", "주유비", "expense", "living", "#5b7fa6"),
    ("seed-phone", "통신비", "expense", "living", "#8c4a63"),
    ("seed-utility", "공과금", "expense", "utility", "#d9a928"),
    ("seed-rent", "월세", "expense", "utility", "#b0893e"),
    ("seed-bike", "바이크", "expense", "hobby", "#0c5c46"),
    ("seed-beauty-fashion", "뷰티/패션", "expense", "hobby", "#8c4a63"),
    ("seed-beauty-health", "뷰티/헬스", "expense", "hobby", "#8c4a63"),
    ("seed-entertainment", "엔터테인먼트", "expense", "hobby", "#5b7fa6"),
    ("seed-books", "도서", "expense", "hobby", "#d9a928"),
    ("seed-lego", "레고", "expense", "hobby", "#c45c26"),
    ("seed-travel", "여행", "expense", "hobby", "#3d6b8c"),
    ("seed-whisky", "위스키", "expense", "hobby", "#7a4b2a"),
    ("seed-salary", "급여", "income", "income", "#0e7a4d"),
    ("seed-deposit", "입금", "income", "income", "#0e7a4d"),
    ("seed-transfer", "이체", "transfer", "transfer", "#3b3935"),
    ("seed-savings", "저금", "transfer", "transfer", "#3b3935"),
    ("seed-exchange", "환전", "transfer", "transfer", "#3b3935"),
    ("seed-card", "카드값", "transfer", "transfer", "#3b3935"),
    ("seed-living-cost", "생활비", "transfer", "transfer", "#3b3935"),
    ("seed-check", "확인", "transfer", "transfer", "#474b55"),
    ("seed-balance-check", "잔고확인", "transfer", "transfer", "#474b55"),
];

pub fn seed_id_for_name(name: &str) -> Option<&'static str> {
    SEED_CATEGORIES.iter().find(|row| row.1 == name).map(|row| row.0)
}

fn map_account(r: &rusqlite::Row) -> rusqlite::Result<Account> {
    Ok(Account {
        id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, currency: r.get(3)?, color: r.get(4)?, ink: r.get(5)?,
        sort_order: r.get(6)?, hidden: r.get::<_, i64>(7)? != 0, updated_at: r.get(8)?, deleted: r.get::<_, i64>(9)? != 0,
    })
}

fn map_category(r: &rusqlite::Row) -> rusqlite::Result<Category> {
    Ok(Category {
        id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, grp: r.get(3)?, emoji: r.get(4)?, color: r.get(5)?,
        sort_order: r.get(6)?, hidden: r.get::<_, i64>(7)? != 0, updated_at: r.get(8)?, deleted: r.get::<_, i64>(9)? != 0,
    })
}

pub fn map_entry(r: &rusqlite::Row) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?, date: r.get(1)?, account_id: r.get(2)?, category_id: r.get(3)?, content: r.get(4)?,
        amount: r.get(5)?, currency: r.get(6)?, remark: r.get(7)?, kind: r.get(8)?, confirmed_balance: r.get(9)?,
        import_key: r.get(10)?, sort_order: r.get(11)?, updated_at: r.get(12)?, deleted: r.get::<_, i64>(13)? != 0,
    })
}

pub fn account_kind(name: &str) -> &'static str {
    if name.contains("카드") { "credit" }
    else if name.contains("금융투자") || name.contains("투자") { "investment" }
    else { "bank" }
}

pub fn category_group(name: &str) -> (&'static str, &'static str) {
    match name {
        "급여" | "입금" => ("income", "income"),
        "이체" | "저금" | "환전" | "카드값" | "카드대금" | "생활비" | "지원" | "확인" | "잔고확인" => ("transfer", "transfer"),
        "바이크" | "뷰티/패션" | "뷰티/헬스" | "엔터테인먼트" | "도서" | "레고" | "여행" | "위스키" | "술" => ("expense", "hobby"),
        "공과금" | "월세" | "집" => ("expense", "utility"),
        _ => ("expense", "living"),
    }
}

pub fn normalize_category(name: &str) -> String {
    match name.trim() {
        "통신료" => "통신비".into(),
        "카드대금" => "카드값".into(),
        other => other.to_string(),
    }
}

const DEFAULT_EMOJI: [(&str, &str); 29] = [
    ("식비", "🍚"), ("담배", "🚬"), ("기타", "📦"), ("교통비", "🚌"), ("주유비", "⛽"),
    ("통신비", "📱"), ("공과금", "💡"), ("월세", "🏠"), ("바이크", "🏍️"), ("뷰티/패션", "👗"),
    ("뷰티/헬스", "💪"), ("엔터테인먼트", "🎬"), ("도서", "📚"), ("레고", "🧱"), ("여행", "✈️"),
    ("위스키", "🥃"), ("급여", "💼"), ("입금", "💵"), ("이체", "🔁"), ("저금", "🏦"),
    ("환전", "💱"), ("카드값", "💳"), ("생활비", "🧺"), ("지원", "🤝"), ("확인", "✅"),
    ("잔고확인", "✅"), ("술", "🍺"), ("집", "🏡"), ("test", "🏷️"),
];

const PALETTE: [(&str, &str); 8] = [
    ("#2f62e0", "#ffffff"),
    ("#ffcf33", "#23211e"),
    ("#0e7a4d", "#ffffff"),
    ("#474b55", "#ffffff"),
    ("#8c4a63", "#ffffff"),
    ("#5b7fa6", "#ffffff"),
    ("#c45c26", "#ffffff"),
    ("#3d6b8c", "#ffffff"),
];

pub fn color_for(index: usize) -> (&'static str, &'static str) {
    PALETTE[index % PALETTE.len()]
}

pub fn minor_or_zero(value: Option<f64>, currency: &str) -> i64 {
    value.map(|v| crate::money::from_excel_number(v, currency)).unwrap_or(0)
}

pub fn nearly_zero(amount: i64, currency: &str) -> bool {
    amount.abs() < if scale(currency) == 1 { 1 } else { 1 }
}
