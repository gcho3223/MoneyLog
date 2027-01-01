use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub currency: String,
    pub color: String,
    pub ink: String,
    pub sort_order: i64,
    pub hidden: bool,
    pub updated_at: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub grp: String,
    #[serde(default)]
    pub emoji: String,
    pub color: String,
    pub sort_order: i64,
    pub hidden: bool,
    pub updated_at: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub date: String,
    pub account_id: String,
    pub category_id: String,
    pub content: String,
    pub amount: i64,
    pub currency: String,
    pub remark: String,
    pub kind: String,
    pub confirmed_balance: Option<i64>,
    pub import_key: Option<String>,
    pub sort_order: i64,
    pub updated_at: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthOpening {
    pub id: String,
    pub account_id: String,
    pub year: i64,
    pub month: i64,
    pub amount: i64,
    pub updated_at: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub id: String,
    pub account_id: String,
    pub year: i64,
    pub month: i64,
    pub amount: i64,
    pub updated_at: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rate {
    pub id: String,
    pub year: i64,
    pub month: i64,
    pub currency: String,
    pub krw: i64,
    pub updated_at: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub drive_folder: String,
    pub backup_folder: String,
    pub data_folder: String,
    pub device_id: String,
    pub last_account_id: String,
    pub startup_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountMonth {
    pub account_id: String,
    pub opening: i64,
    pub opening_manual: bool,
    pub closing: i64,
    pub usage: i64,
    pub budget: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthView {
    pub year: i64,
    pub month: i64,
    pub accounts: Vec<AccountMonth>,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedAmount {
    pub name: String,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthStat {
    pub month: i64,
    pub living: Vec<NamedAmount>,
    pub living_total: i64,
    pub food: i64,
    pub engel: Option<f64>,
    pub hobby: Vec<NamedAmount>,
    pub utility: Vec<NamedAmount>,
    pub savings: i64,
    pub savings_change: Option<f64>,
    pub missing_rate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YearView {
    pub year: i64,
    pub months: Vec<MonthStat>,
    pub missing_rate_months: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub accounts: Vec<Account>,
    pub categories: Vec<Category>,
    pub rates: Vec<Rate>,
    pub currencies: Vec<String>,
    pub groups: Vec<String>,
    pub years: Vec<i64>,
    pub today: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryInput {
    pub id: Option<String>,
    pub date: String,
    pub account_id: String,
    pub category_id: String,
    pub content: String,
    pub amount_text: String,
    pub currency: String,
    pub remark: String,
    pub kind: String,
    pub confirmed_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportIssue {
    pub file: String,
    pub sheet: String,
    pub row: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceDiff {
    pub file: String,
    pub sheet: String,
    pub account: String,
    pub currency: String,
    pub computed: i64,
    pub excel: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub files: Vec<String>,
    pub entry_count: i64,
    pub skipped_existing: i64,
    pub accounts: Vec<String>,
    pub issues: Vec<ImportIssue>,
    pub diffs: Vec<BalanceDiff>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub name: String,
    pub path: String,
    pub monthly: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub merged: i64,
    pub wrote: bool,
    pub message: String,
}
