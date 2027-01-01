export type Account = {
  id: string;
  name: string;
  kind: string;
  currency: string;
  color: string;
  ink: string;
  sortOrder: number;
  hidden: boolean;
  updatedAt: string;
  deleted: boolean;
};

export type Category = {
  id: string;
  name: string;
  kind: string;
  grp: string;
  emoji: string;
  color: string;
  sortOrder: number;
  hidden: boolean;
  updatedAt: string;
  deleted: boolean;
};

export type Entry = {
  id: string;
  date: string;
  accountId: string;
  categoryId: string;
  content: string;
  amount: number;
  currency: string;
  remark: string;
  kind: string;
  confirmedBalance: number | null;
  importKey: string | null;
  sortOrder: number;
  updatedAt: string;
  deleted: boolean;
};

export type Rate = {
  id: string;
  year: number;
  month: number;
  currency: string;
  krw: number;
  updatedAt: string;
  deleted: boolean;
};

export type Settings = {
  driveFolder: string;
  backupFolder: string;
  dataFolder: string;
  deviceId: string;
  lastAccountId: string;
  startupMs: number;
};

export type AccountMonth = {
  accountId: string;
  opening: number;
  openingManual: boolean;
  closing: number;
  usage: number;
  budget: number | null;
};

export type MonthView = {
  year: number;
  month: number;
  accounts: AccountMonth[];
  entries: Entry[];
};

export type NamedAmount = { name: string; amount: number };

export type MonthStat = {
  month: number;
  living: NamedAmount[];
  livingTotal: number;
  food: number;
  engel: number | null;
  hobby: NamedAmount[];
  utility: NamedAmount[];
  savings: number;
  savingsChange: number | null;
  missingRate: boolean;
};

export type YearView = {
  year: number;
  months: MonthStat[];
  missingRateMonths: number[];
};

export type Bootstrap = {
  settings: Settings;
  accounts: Account[];
  categories: Category[];
  rates: Rate[];
  currencies: string[];
  groups: string[];
  years: number[];
  today: string;
};

export type EntryInput = {
  id: string | null;
  date: string;
  accountId: string;
  categoryId: string;
  content: string;
  amountText: string;
  currency: string;
  remark: string;
  kind: string;
  confirmedText: string | null;
};

export type ImportPreview = {
  files: string[];
  entryCount: number;
  skippedExisting: number;
  accounts: string[];
  issues: { file: string; sheet: string; row: number; message: string }[];
  diffs: { file: string; sheet: string; account: string; currency: string; computed: number; excel: number }[];
};

export type BackupInfo = { name: string; path: string; monthly: boolean };
export type SyncResult = { merged: number; wrote: boolean; message: string };
