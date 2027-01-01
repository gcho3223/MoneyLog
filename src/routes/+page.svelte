<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { amountText, daysIn, iso, signed, won } from "$lib/format";
  import { emoji, EMOJI_CHOICES, GROUPS, grpLabel, kindForGroup, label, MONTH_NAMES, MONTHS } from "$lib/labels";
  import type { AccountMonth, Bootstrap, Category, Entry, MonthView, YearView } from "$lib/types";

  const started = performance.now();
  let boot = $state<Bootstrap | null>(null);
  let monthView = $state<MonthView | null>(null);
  let yearView = $state<YearView | null>(null);
  let screen = $state<"month" | "year" | "hobby" | "utility" | "accounts" | "categories" | "rates" | "import" | "backup" | "update">("month");
  let view = $state<"single" | "side-by-side">("single");
  let year = $state(new Date().getFullYear());
  let month = $state(new Date().getMonth() + 1);
  let day = $state(new Date().getDate());
  let accountId = $state("");
  let hint = $state("");
  let status = $state("");
  let editing = $state<string | null>(null);
  let formAccount = $state("");
  let formCategory = $state("");
  let formContent = $state("");
  let formAmount = $state("");
  let formCurrency = $state("KRW");
  let formRemark = $state("");
  let noteCatalog = $state<string[]>([]);
  let noteOpen = $state(false);
  let noteIndex = $state(-1);
  let noteInput = $state<HTMLInputElement | null>(null);
  let noteBox = $state({ left: 0, top: 0, width: 180 });
  let openingText = $state("");
  let preview = $state<import("$lib/types").ImportPreview | null>(null);
  let importFolder = $state("");
  let backups = $state<import("$lib/types").BackupInfo[]>([]);
  let tip = $state<{ x: number; y: number; text: string } | null>(null);
  let newAccount = $state("");
  let newCategory = $state("");
  let newCategoryGrp = $state("living");
  let newCategoryEmoji = $state("");
  let newGroup = $state("");
  let emojiPick = $state<string | null>(null);
  let openingEdit = $state(false);
  let newCurrency = $state("");
  let livingPieFocus = $state<string | null>(null);
  let hobbyPieFocus = $state<string | null>(null);
  let livingStackFocus = $state<string | null>(null);
  let livingLineFocus = $state<string | null>(null);
  let engelFocus = $state<string | null>(null);
  let savingsFocus = $state<string | null>(null);
  let hobbyStackFocus = $state<string | null>(null);
  let hobbyLineFocus = $state<string | null>(null);
  let hobbyTableFocus = $state<string | null>(null);
  let utilityFocus = $state<string | null>(null);
  let appVersion = $state("");
  let updateBusy = $state(false);
  let updateInfo = $state<{ current: string; latest: string; available: boolean; notes: string; downloadUrl: string; fileName: string } | null>(null);

  const accounts = $derived((boot?.accounts ?? []).filter((a) => !a.hidden && !a.deleted));
  const categories = $derived((boot?.categories ?? []).filter((c) => !c.hidden && !c.deleted));
  const account = $derived(accounts.find((a) => a.id === accountId) ?? accounts[0]);
  const monthInfo = $derived(monthView?.accounts.find((a) => a.accountId === account?.id));
  const currencies = $derived.by(() => {
    const list = ["KRW", ...(boot?.currencies ?? [])];
    for (const item of boot?.accounts ?? []) {
      if (item.currency && !list.includes(item.currency)) list.push(item.currency);
    }
    return list;
  });
  const groupChoices = $derived.by(() => {
    const names = [...(boot?.groups ?? GROUPS.map((group) => group.id))];
    for (const item of boot?.categories ?? []) {
      if (item.grp && !names.includes(item.grp)) names.push(item.grp);
    }
    return names;
  });
  const yearOptions = $derived.by(() => {
    const years = [...(boot?.years ?? [])];
    if (!years.includes(year)) years.push(year);
    return years.sort((a, b) => a - b);
  });
  const LIVING_BUCKETS = ["식비", "담배", "교통비", "주유비", "통신비", "공과금", "기타"];
  const CHART_PALETTE = ["#0c5c46", "#e2682c", "#2f62e0", "#8c4a63", "#5b7fa6", "#d9a928", "#6d685e", "#c45c26", "#3d8b7a"];
  const livingSeries = $derived(livingChartSeries());
  const livingStackMax = $derived(stackMax(livingSeries));
  const livingLineMax = $derived(seriesMax(livingSeries));
  const saveMax = $derived(Math.max(1, ...(yearView?.months ?? []).map((m) => m.missingRate ? 0 : Math.abs(m.savings))));
  const engelMax = $derived(Math.max(1, ...(yearView?.months ?? []).map((m) => m.engel === null ? 0 : m.engel * 100)));
  const savePts = $derived(linePoints((yearView?.months ?? []).map((m) => m.missingRate ? null : m.savings), 180, saveMax));
  const engelPts = $derived(linePoints((yearView?.months ?? []).map((m) => m.engel === null ? null : m.engel * 100), 180, engelMax));
  const hobbySeries = $derived(namedSeries("hobby"));
  const hobbyChartSeries = $derived(hobbySeries.length ? hobbySeries : hobbyFallbackSeries());
  const utilitySeries = $derived(namedSeries("utility"));
  const hobbyStackMax = $derived(stackMax(hobbyChartSeries));
  const hobbyLineMax = $derived(seriesMax(hobbyChartSeries));
  const utilityMax = $derived(seriesMax(utilitySeries));
  const yearKind = $derived("utility");
  const yearSeries = $derived(utilitySeries);
  const yearMax = $derived(utilityMax);
  const noteSuggestions = $derived.by(() => {
    const query = formContent.trim().toLowerCase();
    if (!query) return [];
    return noteCatalog
      .filter((note) => {
        const value = note.toLowerCase();
        return value.startsWith(query) && value !== query;
      })
      .slice(0, 8);
  });

  onMount(() => { void start(); });
  $effect(() => { screen; view; tip = null; });

  async function start() {
    try {
      boot = await invoke<Bootstrap>("bootstrap");
      await invoke("startup_sync");
      boot = await invoke<Bootstrap>("bootstrap");
      const today = boot.today;
      year = Number(today.slice(0, 4));
      month = Number(today.slice(5, 7));
      day = Number(today.slice(8, 10));
      accountId = boot.settings.lastAccountId || boot.accounts.find((a) => !a.hidden)?.id || "";
      formCategory = categories[0]?.id ?? "";
      await reloadNotes();
      await reloadMonth();
      await invoke("mark_startup", { ms: Math.round(performance.now() - started) });
      boot = await invoke<Bootstrap>("bootstrap");
      appVersion = await invoke<string>("app_version");
    } catch (error) {
      hint = String(error);
    }
    setInterval(() => { void invoke("save_now").catch(() => undefined); }, 30000);
  }

  async function reloadMonth() {
    if (!boot) return;
    monthView = await invoke<MonthView>("get_month", { year, month });
    if (!accounts.some((a) => a.id === accountId)) accountId = accounts[0]?.id ?? "";
    formAccount = accountId;
    const current = accounts.find((a) => a.id === accountId);
    if (current) formCurrency = current.currency;
    const info = monthView.accounts.find((a) => a.accountId === accountId);
    openingText = info ? amountText(info.opening, current?.currency ?? "KRW") : "";
    if (screen === "year" || screen === "hobby" || screen === "utility") {
      yearView = await invoke<YearView>("get_year", { year });
    }
  }

  async function refreshBoot() {
    boot = await invoke<Bootstrap>("bootstrap");
    await reloadNotes();
    await reloadMonth();
  }

  async function reloadNotes() {
    try {
      noteCatalog = await invoke<string[]>("list_notes");
    } catch {
      noteCatalog = [];
    }
  }

  function placeNoteSuggest() {
    if (!noteInput) return;
    const box = noteInput.getBoundingClientRect();
    noteBox = { left: box.left, top: box.bottom + 2, width: Math.max(box.width, 160) };
  }

  function showNoteSuggest() {
    placeNoteSuggest();
    noteOpen = noteSuggestions.length > 0;
    if (!noteOpen) noteIndex = -1;
    else if (noteIndex >= noteSuggestions.length) noteIndex = noteSuggestions.length - 1;
  }

  function hideNoteSuggest() {
    noteOpen = false;
    noteIndex = -1;
  }

  function pickNote(note: string) {
    formContent = note;
    hideNoteSuggest();
    noteInput?.focus();
  }

  function applySingleNote() {
    if (noteSuggestions.length === 1) formContent = noteSuggestions[0];
  }

  function onNoteKey(event: KeyboardEvent) {
    if (!noteOpen || noteSuggestions.length === 0) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      noteIndex = noteIndex < noteSuggestions.length - 1 ? noteIndex + 1 : 0;
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      noteIndex = noteIndex > 0 ? noteIndex - 1 : noteSuggestions.length - 1;
    } else if (event.key === "Tab") {
      formContent = noteSuggestions[noteIndex >= 0 ? noteIndex : 0];
      hideNoteSuggest();
    } else if (event.key === "Enter" && (noteIndex >= 0 || noteSuggestions.length === 1)) {
      event.preventDefault();
      formContent = noteSuggestions[noteIndex >= 0 ? noteIndex : 0];
      hideNoteSuggest();
    } else if (event.key === "Escape") {
      hideNoteSuggest();
    }
  }

  function cat(id: string) { return boot?.categories.find((c) => c.id === id); }
  function mark(name: string) { return emoji(name, boot?.categories.find((c) => c.name === name)?.emoji); }
  function catByName(name: string) { return boot?.categories.find((c) => c.name === name); }

  function spent(entry: Entry) {
    const category = cat(entry.categoryId);
    return entry.kind === "normal" && entry.amount < 0 && category?.kind !== "transfer" && category?.kind !== "income";
  }

  function livingBucket(category: Category) {
    return category.grp === "hobby" ? "기타" : category.name;
  }

  function matchesFocus(entry: Entry) {
    if (!livingPieFocus && !hobbyPieFocus) return true;
    const category = cat(entry.categoryId);
    if (!category || !spent(entry)) return false;
    if (livingPieFocus && hobbyPieFocus) {
      if (category.grp === "hobby") return category.name === hobbyPieFocus;
      return livingBucket(category) === livingPieFocus;
    }
    if (livingPieFocus) return livingBucket(category) === livingPieFocus;
    return category.grp === "hobby" && category.name === hobbyPieFocus;
  }

  function pieFocusOf(kind: "living" | "hobby") {
    return kind === "living" ? livingPieFocus : hobbyPieFocus;
  }

  function togglePieFocus(kind: "living" | "hobby", name: string, event?: Event) {
    if (kind === "living") livingPieFocus = livingPieFocus === name ? null : name;
    else hobbyPieFocus = hobbyPieFocus === name ? null : name;
    const target = event?.currentTarget;
    if (target instanceof HTMLElement || target instanceof SVGElement) target.blur();
  }

  function clearPieFocus() {
    livingPieFocus = null;
    hobbyPieFocus = null;
  }

  function toggleChartFocus(current: string | null, key: string) {
    return current === key ? null : key;
  }

  function clearChartFocus() {
    livingStackFocus = null;
    livingLineFocus = null;
    engelFocus = null;
    savingsFocus = null;
    hobbyStackFocus = null;
    hobbyLineFocus = null;
    hobbyTableFocus = null;
    utilityFocus = null;
  }

  function showTip(event: MouseEvent, text: string) {
    tip = { x: event.clientX + 10, y: event.clientY + 10, text };
  }

  function daySpend(d: number, ids: string[]) {
    return (monthView?.entries ?? [])
      .filter((e) => ids.includes(e.accountId) && Number(e.date.slice(8, 10)) === d && spent(e) && matchesFocus(e))
      .reduce((s, e) => s + -e.amount, 0);
  }

  function monthSpend(id: string) {
    return (monthView?.entries ?? [])
      .filter((e) => e.accountId === id && spent(e))
      .reduce((s, e) => s + -e.amount, 0);
  }

  const dayTotals = $derived(Array.from({ length: 31 }, (_, i) => {
    const parts = accounts.map((a) => daySpend(i + 1, [a.id]));
    return { parts, total: parts.reduce((s, n) => s + n, 0) };
  }));
  const maxSpend = $derived(Math.max(1, ...dayTotals.map((d) => d.total)));

  function pieSlices(kind: "living" | "hobby") {
    const map = new Map<string, { amount: number; color: string }>();
    for (const entry of monthView?.entries ?? []) {
      if (!spent(entry)) continue;
      const category = cat(entry.categoryId);
      if (!category) continue;
      if (kind === "hobby" && category.grp !== "hobby") continue;
      const name = kind === "living" ? livingBucket(category) : category.name;
      const color = kind === "living" && category.grp === "hobby" ? (catByName("기타")?.color ?? "#0c5c46") : category.color;
      const prev = map.get(name) ?? { amount: 0, color };
      prev.amount += -entry.amount;
      map.set(name, prev);
    }
    return [...map.entries()].map(([name, value]) => ({ name, ...value })).sort((a, b) => b.amount - a.amount);
  }

  function piePath(slices: { amount: number }[]) {
    const all = slices.reduce((s, x) => s + x.amount, 0) || 1;
    let t = 0;
    return slices.map((slice) => {
      const a = t;
      t = Math.min(t + slice.amount / all, a + 0.9999);
      const big = t - a > 0.5 ? 1 : 0;
      const p = (r: number, turn: number) => `${(Math.sin(turn * 2 * Math.PI) * r).toFixed(2)} ${(-Math.cos(turn * 2 * Math.PI) * r).toFixed(2)}`;
      return `M ${p(78, a)} A 78 78 0 ${big} 1 ${p(78, t)} L ${p(46, t)} A 46 46 0 ${big} 0 ${p(46, a)} Z`;
    });
  }

  async function submit(event: Event) {
    event.preventDefault();
    if (!account && view === "single") { hint = "Add an account or import Excel first."; return; }
    const target = view === "single" ? accountId : formAccount;
    applySingleNote();
    hideNoteSuggest();
    try {
      await invoke("save_entry", { input: {
        id: editing, date: iso(year, month, day), accountId: target, categoryId: formCategory,
        content: formContent, amountText: formAmount, currency: formCurrency, remark: formRemark,
        kind: "normal", confirmedText: null
      }});
      editing = null; formContent = ""; formAmount = ""; formRemark = ""; hint = "";
      accountId = target;
      await refreshBoot();
    } catch (error) { hint = String(error); }
  }

  function edit(entry: Entry) {
    editing = entry.id;
    accountId = entry.accountId;
    formAccount = entry.accountId;
    formCategory = entry.categoryId;
    formContent = entry.content;
    formRemark = entry.remark;
    formCurrency = entry.currency;
    formAmount = entry.kind === "balance_check" ? amountText(entry.confirmedBalance ?? 0, entry.currency) : amountText(entry.amount, entry.currency);
    day = Number(entry.date.slice(8, 10));
    view = "single";
  }

  async function removeEditing() {
    if (!editing) return;
    await invoke("delete_entry", { id: editing });
    editing = null; formContent = ""; formAmount = ""; formRemark = "";
    await refreshBoot();
  }

  async function pickDay(next: number) {
    day = next;
    document.querySelector(`[data-list-day="${next}"]`)?.scrollIntoView({ block: "nearest" });
  }

  async function pickDate(value: string) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return;
    const nextYear = Number(value.slice(0, 4));
    const nextMonth = Number(value.slice(5, 7));
    const nextDay = Number(value.slice(8, 10));
    const moved = nextYear !== year || nextMonth !== month;
    year = nextYear;
    month = nextMonth;
    day = nextDay;
    screen = "month";
    if (moved) await reloadMonth();
    else document.querySelector(`[data-list-day="${nextDay}"]`)?.scrollIntoView({ block: "nearest" });
  }

  async function shiftDay(delta: number) {
    const next = new Date(year, month - 1, day + delta);
    await pickDate(iso(next.getFullYear(), next.getMonth() + 1, next.getDate()));
  }

  async function changeMonth(next: number) {
    month = next;
    day = Math.min(day, daysIn(year, month));
    await reloadMonth();
  }

  async function saveOpening() {
    if (!account) return;
    await invoke("set_opening", { accountId: account.id, year, month, amountText: openingText, currency: account.currency });
    await reloadMonth();
  }

  async function doRefresh() {
    const keep = { formContent, formAmount, formRemark, formCategory, formCurrency };
    const result = await invoke<{ message: string }>("refresh_sync");
    await refreshBoot();
    formContent = keep.formContent; formAmount = keep.formAmount; formRemark = keep.formRemark;
    formCategory = keep.formCategory; formCurrency = keep.formCurrency;
    status = result.message;
  }

  async function doSave() {
    const result = await invoke<{ message: string }>("save_now");
    status = result.message;
  }

  async function chooseImport() {
    const path = await open({ multiple: false, title: "Ledger file", filters: [{ name: "Ledger", extensions: ["json"] }] });
    if (!path || Array.isArray(path)) return;
    const merged = await invoke<number>("import_file", { path });
    await refreshBoot();
    status = `Imported ${merged} rows from the file.`;
  }

  async function chooseExcelImport() {
    const folder = await open({ directory: true, title: "Folder with ledger Excel files" });
    if (!folder || Array.isArray(folder)) return;
    importFolder = folder;
    preview = await invoke("preview_import", { folder });
    screen = "import";
  }

  async function confirmImport() {
    if (!importFolder) return;
    preview = await invoke("commit_import", { folder: importFolder });
    await refreshBoot();
    status = `Imported ${preview?.entryCount ?? 0} rows.`;
  }

  async function chooseExport() {
    const path = await save({ defaultPath: `ledger-${year}.json`, filters: [{ name: "Ledger", extensions: ["json"] }] });
    if (!path) return;
    await invoke("export_file", { path });
    status = "Exported the ledger file.";
  }

  async function chooseDrive() {
    const folder = await open({ directory: true, title: "Google Drive sync folder" });
    if (!folder || Array.isArray(folder)) return;
    await invoke("set_drive_folder", { folder });
    await refreshBoot();
  }

  async function chooseBackupFolder() {
    const folder = await open({ directory: true, title: "Local backup folder" });
    if (!folder || Array.isArray(folder)) return;
    await invoke("set_backup_folder", { folder });
    await invoke("save_now");
    backups = await invoke("list_backups");
    await refreshBoot();
  }

  async function chooseEmoji(categoryId: string, choice: string) {
    const item = boot?.categories.find((category) => category.id === categoryId);
    const markText = choice.trim();
    if (!item || !markText) return;
    item.emoji = markText;
    emojiPick = null;
    await invoke("save_category", { category: item });
    await refreshBoot();
  }

  async function addCategory() {
    try {
      const saved = await invoke<{ id: string }>("save_category", { category: { id: "", name: newCategory, kind: kindForGroup(newCategoryGrp), grp: newCategoryGrp, emoji: newCategoryEmoji, color: "", sortOrder: 0, hidden: false, updatedAt: "", deleted: false } });
      newCategory = "";
      newCategoryEmoji = "";
      hint = "";
      await refreshBoot();
      formCategory = saved.id;
    } catch (error) { hint = String(error); }
  }

  async function openBackup() {
    backups = await invoke("list_backups");
    screen = "backup";
  }

  function infoOf(id: string): AccountMonth | undefined {
    return monthView?.accounts.find((a) => a.accountId === id);
  }

  function balanceOn(accountId: string, day: number) {
    const info = infoOf(accountId);
    let balance = info?.opening ?? 0;
    const rows = (monthView?.entries ?? []).filter((e) => e.accountId === accountId).sort((a, b) => a.date.localeCompare(b.date) || a.sortOrder - b.sortOrder);
    for (const entry of rows) {
      if (Number(entry.date.slice(8, 10)) > day) break;
      if (entry.kind === "balance_check") balance = entry.confirmedBalance ?? balance;
      else balance += entry.amount;
    }
    return balance;
  }

  function linePoints(values: (number | null)[], height = 220, maxOverride?: number) {
    const nums = values.filter((v): v is number => v !== null);
    const max = maxOverride ?? Math.max(1, ...nums.map((v) => Math.abs(v)));
    return values.map((value, i) => {
      const x = 86 + i * 48;
      const y = value === null ? null : height - 24 - (Math.abs(value) / max) * (height - 48);
      return { x, y, value };
    });
  }

  function yTicks(max: number, height: number) {
    return [0, 0.5, 1].map((part) => ({
      value: max * part,
      y: height - 24 - part * (height - 48)
    }));
  }

  function seriesMax(series: { values: (number | null)[] }[]) {
    return Math.max(1, ...series.flatMap((item) => item.values.filter((v): v is number => v !== null).map((v) => Math.abs(v))));
  }

  function stackMax(series: { values: (number | null)[] }[]) {
    const count = series[0]?.values.length ?? 0;
    let max = 1;
    for (let i = 0; i < count; i++) {
      const total = series.reduce((sum, item) => sum + (item.values[i] ?? 0), 0);
      if (total > max) max = total;
    }
    return max;
  }

  function seriesColor(name: string, index: number) {
    return catByName(name)?.color || CHART_PALETTE[index % CHART_PALETTE.length];
  }

  function livingBucketAmount(month: YearView["months"][number], bucket: string) {
    if (month.missingRate) return null;
    if (bucket === "공과금") {
      return month.living
        .filter((item) => item.name === "공과금" || item.name === "월세" || item.name === "집")
        .reduce((sum, item) => sum + item.amount, 0);
    }
    return month.living.find((item) => item.name === bucket)?.amount ?? 0;
  }

  function livingChartSeries() {
    return LIVING_BUCKETS.map((name, index) => ({
      name,
      color: seriesColor(name, index),
      values: (yearView?.months ?? []).map((month) => livingBucketAmount(month, name))
    }));
  }

  function namedSeries(kind: "hobby" | "utility") {
    const names = [...new Set((yearView?.months ?? []).flatMap((m) => (kind === "hobby" ? m.hobby : m.utility).map((x) => x.name)))];
    return names.map((name, index) => ({
      name,
      color: seriesColor(name, index),
      values: (yearView?.months ?? []).map((m) => (kind === "hobby" ? m.hobby : m.utility).find((x) => x.name === name)?.amount ?? 0)
    }));
  }

  function hobbyFallbackSeries() {
    return (boot?.categories ?? [])
      .filter((item) => !item.deleted && item.grp === "hobby")
      .map((item, index) => ({
        name: item.name,
        color: item.color || CHART_PALETTE[index % CHART_PALETTE.length],
        values: Array.from({ length: 12 }, () => 0)
      }));
  }

  function stackedMonthBars(series: { name: string; color: string; values: (number | null)[] }[], height: number, max: number) {
    const count = series[0]?.values.length ?? 12;
    return Array.from({ length: count }, (_, i) => {
      const cx = 86 + i * 48;
      let stacked = 0;
      const segs: { name: string; color: string; value: number; x: number; y: number; h: number }[] = [];
      for (const item of series) {
        const value = item.values[i];
        if (value === null || value <= 0) continue;
        const h = (value / max) * (height - 48);
        stacked += h;
        segs.push({ name: item.name, color: item.color, value, x: cx - 14, y: height - 24 - stacked, h });
      }
      return { cx, segs };
    });
  }

  function rateOf(currency: string, m: number) {
    return boot?.rates.find((r) => r.year === year && r.month === m && r.currency === currency)?.krw ?? "";
  }

  async function saveRate(currency: string, m: number, value: string) {
    const krw = Number(value);
    if (!value.trim() || !Number.isFinite(krw) || krw <= 0) return;
    await invoke("set_rate", { year, month: m, currency, krw });
    await refreshBoot();
  }

  async function addCurrency() {
    try {
      await invoke("add_currency", { currency: newCurrency });
      newCurrency = "";
      await refreshBoot();
    } catch (error) { hint = String(error); }
  }

  async function deleteCurrency(currency: string) {
    await invoke("remove_currency", { currency });
    await refreshBoot();
  }

  async function openUpdate() {
    screen = "update";
    hint = "";
    status = "";
    await checkForUpdate(true);
  }

  async function checkForUpdate(installIfAvailable = false) {
    updateBusy = true;
    hint = "";
    try {
      if (!appVersion) appVersion = await invoke<string>("app_version");
      const latest = await invoke<{ current: string; latest: string; available: boolean; notes: string; downloadUrl: string; fileName: string }>("check_update");
      updateInfo = latest;
      if (latest.available) {
        status = `Version ${latest.latest} is available.`;
        if (installIfAvailable) {
          await installLatest();
          return;
        }
      } else {
        status = `MoneyLog ${latest.current} is up to date.`;
      }
    } catch (error) {
      updateInfo = null;
      hint = String(error);
    } finally {
      updateBusy = false;
    }
  }

  async function installLatest() {
    if (!updateInfo?.available) return;
    updateBusy = true;
    hint = "";
    status = `Downloading MoneyLog ${updateInfo.latest}…`;
    try {
      await invoke("install_update", { downloadUrl: updateInfo.downloadUrl, fileName: updateInfo.fileName });
    } catch (error) {
      hint = String(error);
      status = "";
      updateBusy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") { editing = null; hideNoteSuggest(); clearPieFocus(); clearChartFocus(); } }} />

{#if !boot}
  <p class="empty">Opening the ledger.</p>
{:else}
<div class="app {view}" >
  <div class="shell">
    <aside>
      <p class="cap">Year</p>
      <button aria-pressed={screen === "year"} onclick={async () => { screen = "year"; clearChartFocus(); yearView = await invoke("get_year", { year }); }}>Year analysis</button>
      <button aria-pressed={screen === "hobby"} onclick={async () => { screen = "hobby"; clearChartFocus(); yearView = await invoke("get_year", { year }); }}>Hobby</button>
      <button aria-pressed={screen === "utility"} onclick={async () => { screen = "utility"; clearChartFocus(); yearView = await invoke("get_year", { year }); }}>Utilities</button>
      <p class="cap">Cards and Accounts : {MONTHS[month - 1]}</p>
      {#each accounts as item}
        <button aria-pressed={screen === "month" && view === "single" && item.id === account?.id} onclick={async () => { accountId = item.id; formAccount = item.id; view = "single"; screen = "month"; await reloadMonth(); }}>
          <span>{item.name}{item.currency !== "KRW" ? ` · ${item.currency}` : ""}</span>
          <span>{won(monthSpend(item.id), item.currency)}</span>
        </button>
      {/each}
      <p class="cap">Manage</p>
      <button aria-pressed={screen === "accounts"} onclick={() => screen = "accounts"}>Card settings</button>
      <button aria-pressed={screen === "categories"} onclick={() => screen = "categories"}>Category settings</button>
      <button aria-pressed={screen === "rates"} onclick={() => screen = "rates"}>Currency</button>
      <button onclick={chooseImport}>Import ledger</button>
      <button onclick={chooseExcelImport}>Import Excel</button>
      <button onclick={chooseExport}>Export</button>
      <button aria-pressed={screen === "backup"} onclick={openBackup}>Backup</button>
      <button aria-pressed={screen === "update"} onclick={openUpdate}>Update</button>
    </aside>
  {#if screen === "month"}
  <div class="work">
    <div class="mid">
      <div class="head">
        <div>
          <h1>{MONTH_NAMES[month - 1]} {view === "side-by-side" ? "all accounts" : (account?.name ?? "No account")}</h1>
          {#if account && view === "single" && account.kind === "credit"}
            <div class="openline">
              <span>This month {won(monthInfo?.usage ?? 0, account.currency)}{#if monthInfo?.budget} / budget {won(monthInfo.budget, account.currency)}{/if}</span>
            </div>
          {/if}
        </div>
        <div class="tools">
          <div class="view">
            <button aria-pressed={view === "single"} onclick={() => view = "single"}>One account</button>
            <button aria-pressed={view === "side-by-side"} onclick={() => view = "side-by-side"}>Side by side</button>
          </div>
          <button class="datebtn" onclick={() => shiftDay(-1)}>Prev</button>
          <input class="datebtn" type="date" aria-label="Date" value={iso(year, month, day)} onchange={async (e) => { await pickDate(e.currentTarget.value); }} />
          <button class="datebtn" onclick={() => shiftDay(1)}>Next</button>
          <button class="datebtn" onclick={doRefresh}>Refresh</button>
          <button class="datebtn" onclick={doSave}>Save</button>
        </div>
      </div>
      <div class="bars">
        {#each Array.from({ length: 31 }, (_, i) => i + 1) as d}
          {#if d > daysIn(year, month)}<span></span>
          {:else}
            <button class:now={d === day} aria-label={`${MONTHS[month - 1]} ${d}`} onclick={() => pickDay(d)}>
              {#if dayTotals[d - 1].total > 0}
                <span class="barstack" style={`height:${dayTotals[d - 1].total / maxSpend * 100}%`}>
                  {#each accounts as item, k}
                    {#if dayTotals[d - 1].parts[k] > 0}
                      <i
                        role="img"
                        aria-label={`${item.name} ${won(dayTotals[d - 1].parts[k], item.currency)}`}
                        style={`flex:${dayTotals[d - 1].parts[k]} 1 0;background:${item.color}`}
                        onmouseenter={(e) => showTip(e, `${item.name} ${won(dayTotals[d - 1].parts[k], item.currency)}`)}
                        onmouseleave={() => tip = null}
                      ></i>
                    {/if}
                  {/each}
                </span>
              {/if}
            </button>
          {/if}
        {/each}
      </div>
      <ul class="barlegend">
        {#each accounts as item}
          <li><i style={`background:${item.color}`}></i>{item.name}</li>
        {/each}
      </ul>
      <div class="axis">
        {#each Array.from({ length: 31 }, (_, i) => i + 1) as d}
          <span class:now={d === day}>{d <= daysIn(year, month) && (d === day || ((d === 1 || d % 5 === 0) && Math.abs(d - day) > 1)) ? d : ""}</span>
        {/each}
      </div>
      <form class="entry" onsubmit={submit}>
        {#if view === "side-by-side"}
          <select bind:value={formAccount} aria-label="Account">{#each accounts as item}<option value={item.id}>{item.name}</option>{/each}</select>
        {/if}
        <select bind:value={formCategory} aria-label="Category" onchange={() => { if (formCategory === "__add__") { formCategory = categories[0]?.id ?? ""; screen = "categories"; } }}>{#each categories as item}<option value={item.id}>{mark(item.name)} {label(item.name)}</option>{/each}<option value="__add__">Add category…</option></select>
        <div class="note-field">
          <input
            bind:this={noteInput}
            bind:value={formContent}
            placeholder="Note"
            aria-label="Note"
            aria-autocomplete="list"
            aria-expanded={noteOpen}
            autocomplete="off"
            onfocus={showNoteSuggest}
            oninput={showNoteSuggest}
            oncompositionend={showNoteSuggest}
            onkeydown={onNoteKey}
            onblur={() => setTimeout(hideNoteSuggest, 120)}
          />
        </div>
        <input class="num" bind:value={formAmount} placeholder="Spend as -12000" aria-label="Amount" />
        <select bind:value={formCurrency} aria-label="Currency">{#each currencies as code}<option>{code}</option>{/each}</select>
        <input bind:value={formRemark} placeholder="Remark" aria-label="Remark" />
        <button>{editing ? "Update" : "Add"}</button>
        {#if editing}<button type="button" onclick={removeEditing}>Delete</button>{/if}
      </form>
      <p class="hint">{hint || status}</p>
      <div class="list">
        {#if accounts.length === 0}
          <p class="empty">No accounts yet. Add one in Card settings, or import the 2018-2026 Excel files.</p>
        {:else if view === "side-by-side"}
          <div class="cols">
            {#each accounts as item}
              {@const mine = (monthView?.entries ?? []).filter((e) => e.accountId === item.id)}
              <div class="col">
                <button class="headbtn" style={`background:${item.color};color:${item.ink}`} onclick={async () => { accountId = item.id; view = "single"; await reloadMonth(); }}>
                  {item.name}, {item.kind === "credit" ? "this month" : "balance"}
                  <b>{won(item.kind === "credit" ? (infoOf(item.id)?.usage ?? 0) : (infoOf(item.id)?.closing ?? 0), item.currency)}</b>
                </button>
                {#each [...new Set(mine.map((e) => e.date))].reverse() as date}
                  {@const rows = mine.filter((e) => e.date === date)}
                  <section data-list-day={Number(date.slice(8, 10))}>
                    <p class="dayhead">
                      <span>{Number(date.slice(8, 10))}<small>{signed(rows.filter((e) => e.kind === "normal").reduce((s, e) => s + e.amount, 0), item.currency)}</small></span>
                    </p>
                    {#each rows as entry}
                      <div class="r" class:now={Number(entry.date.slice(8, 10)) === day} class:editing={editing === entry.id}>
                        <span>
                          <button type="button" class="mark" aria-label={`${label(cat(entry.categoryId)?.name ?? "")} emoji`} onclick={() => emojiPick = emojiPick === entry.id ? null : entry.id}>{mark(cat(entry.categoryId)?.name ?? "")}</button>
                          {label(cat(entry.categoryId)?.name ?? "")}
                        </span>
                        <button type="button" class="rowhit" title={entry.remark} onclick={() => edit(entry)}>{entry.content}</button>
                        <span class="num" class:in={entry.amount > 0}>{entry.kind === "balance_check" ? won(entry.confirmedBalance ?? 0, entry.currency) : signed(entry.amount, entry.currency)}</span>
                      </div>
                      {#if emojiPick === entry.id}
                        <div class="emojis">
                          {#each EMOJI_CHOICES as choice}
                            <button type="button" onclick={() => chooseEmoji(entry.categoryId, choice)}>{choice}</button>
                          {/each}
                          <input class="emoji" placeholder="+" aria-label="Other emoji" onchange={(e) => chooseEmoji(entry.categoryId, e.currentTarget.value)} />
                        </div>
                      {/if}
                    {/each}
                  </section>
                {/each}
              </div>
            {/each}
          </div>
        {:else}
          {@const mine = (monthView?.entries ?? []).filter((e) => e.accountId === account?.id)}
          {#each [...new Set(mine.map((e) => e.date))].reverse() as date}
            {@const rows = mine.filter((e) => e.date === date)}
            <section data-list-day={Number(date.slice(8, 10))}>
              <p class="dayhead">
                <span>{Number(date.slice(8, 10))}<small>total {signed(rows.filter((e) => e.kind === "normal").reduce((s, e) => s + e.amount, 0), account?.currency)}</small></span>
                <span>{account?.kind === "credit" ? "used" : "balance"} {account ? won(balanceOn(account.id, Number(date.slice(8, 10))), account.currency) : ""}</span>
              </p>
              {#each rows as entry}
                <div class="row" class:editing={editing === entry.id}>
                  <button type="button" class="mark" aria-label={`${label(cat(entry.categoryId)?.name ?? "")} emoji`} onclick={() => emojiPick = emojiPick === entry.id ? null : entry.id}>{mark(cat(entry.categoryId)?.name ?? "")}</button>
                  <button type="button" class="rowhit" onclick={() => edit(entry)}>{entry.content}<small>{label(cat(entry.categoryId)?.name ?? "")}</small></button>
                  <span>{entry.remark}</span>
                  <span class="num" class:in={entry.amount > 0}>{entry.kind === "balance_check" ? won(entry.confirmedBalance ?? 0, entry.currency) : signed(entry.amount, entry.currency)}</span>
                </div>
                {#if emojiPick === entry.id}
                  <div class="emojis">
                    {#each EMOJI_CHOICES as choice}
                      <button type="button" onclick={() => chooseEmoji(entry.categoryId, choice)}>{choice}</button>
                    {/each}
                    <input class="emoji" placeholder="+" aria-label="Other emoji" onchange={(e) => chooseEmoji(entry.categoryId, e.currentTarget.value)} />
                  </div>
                {/if}
              {/each}
            </section>
          {/each}
        {/if}
      </div>
      {#if account && view === "single" && account.kind !== "credit"}
        <div class="openline openfoot">
          {#if openingEdit}
            <span>Opening balance</span>
            <input bind:value={openingText} aria-label="Opening balance" />
            <button class="datebtn" onclick={async () => { await saveOpening(); openingEdit = false; }}>Save balance</button>
            {#if monthInfo?.openingManual}<button class="datebtn" onclick={async () => { await invoke("clear_opening", { accountId: account.id, year, month }); await reloadMonth(); }}>Use automatic</button>{/if}
            <button class="datebtn" onclick={() => openingEdit = false}>Close</button>
          {:else}
            <button class="datebtn" onclick={() => openingEdit = true}>Opening balance {monthInfo ? won(monthInfo.opening, account.currency) : ""}</button>
          {/if}
        </div>
      {/if}
    </div>
    <div class="pies">
      {#each [{ kind: "living" as const, title: `${MONTHS[month - 1]} spending`, slices: pieSlices("living") }, { kind: "hobby" as const, title: "Hobby", slices: pieSlices("hobby") }] as chart}
        <section>
          <h2>{chart.title} {won(chart.slices.reduce((s, x) => s + x.amount, 0))}</h2>
          <svg viewBox="-80 -80 160 160" role="img" aria-label={chart.title}>
            {#each piePath(chart.slices) as d, i}
              {@const name = chart.slices[i].name}
              {@const selected = pieFocusOf(chart.kind)}
              <path
                {d}
                fill={chart.slices[i].color}
                stroke="#fff"
                stroke-width="2"
                tabindex="0"
                role="button"
                class:dim={!!selected && selected !== name}
                class:on={selected === name}
                aria-pressed={selected === name}
                aria-label={`${label(chart.slices[i].name)} ${won(chart.slices[i].amount)}`}
                onmouseenter={(e) => showTip(e, `${label(chart.slices[i].name)} ${won(chart.slices[i].amount)}`)}
                onmouseleave={() => tip = null}
                onclick={(e) => togglePieFocus(chart.kind, name, e)}
                onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); togglePieFocus(chart.kind, name, e); } }}
              ></path>
            {/each}
          </svg>
          <ul>
            {#each chart.slices as slice}
              {@const selected = pieFocusOf(chart.kind)}
              <li>
                <button class="legend" class:on={selected === slice.name} class:dim={!!selected && selected !== slice.name} aria-pressed={selected === slice.name} onclick={(e) => togglePieFocus(chart.kind, slice.name, e)}>
                  <i style={`background:${slice.color}`}></i><span>{mark(slice.name)} {label(slice.name)}</span><span>{won(slice.amount)}</span>
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
    </div>
  </div>
  {:else}
    <div class="panel">
      {#if screen === "year" || screen === "hobby" || screen === "utility"}
        <h1>{year} {screen === "year" ? "year analysis" : screen === "hobby" ? "hobby" : "utilities"}</h1>
        {#if yearView?.missingRateMonths.length}
          <p>Months without a rate: {yearView.missingRateMonths.map((m) => MONTHS[m - 1]).join(", ")}. Foreign amounts in those months are left out of the KRW totals.</p>
        {/if}
        {#if screen === "year"}
          <div class="yeargrid">
            <section>
              <h2>Monthly consumption</h2>
              <svg class="chart" viewBox="0 0 680 200" role="img" aria-label="Monthly consumption">
                {#each yTicks(livingStackMax, 180) as tick}
                  <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
                  <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{won(tick.value)}</text>
                {/each}
                {#each stackedMonthBars(livingSeries, 180, livingStackMax) as bar, i}
                  {#each bar.segs as seg}
                    <rect
                      class:dim={!!livingStackFocus && livingStackFocus !== seg.name}
                      class:on={livingStackFocus === seg.name}
                      x={seg.x}
                      y={seg.y}
                      width="28"
                      height={Math.max(seg.h, 0.5)}
                      fill={seg.color}
                      tabindex="0"
                      role="button"
                      aria-label={`${MONTHS[i]} ${label(seg.name)} ${won(seg.value)}`}
                      onmouseenter={(e) => showTip(e, `${MONTHS[i]} ${label(seg.name)} ${won(seg.value)}`)}
                      onmouseleave={() => tip = null}
                      onclick={() => livingStackFocus = toggleChartFocus(livingStackFocus, seg.name)}
                      onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); livingStackFocus = toggleChartFocus(livingStackFocus, seg.name); } }}
                    ></rect>
                  {/each}
                  <text x={bar.cx} y="194" text-anchor="middle" font-size="11">{i + 1}</text>
                {/each}
              </svg>
              <ul class="chartlegend">
                {#each livingSeries as series}
                  <li><button class:on={livingStackFocus === series.name} class:dim={!!livingStackFocus && livingStackFocus !== series.name} aria-pressed={livingStackFocus === series.name} onclick={() => livingStackFocus = toggleChartFocus(livingStackFocus, series.name)}><i style={`background:${series.color}`}></i>{mark(series.name)} {label(series.name)}</button></li>
                {/each}
              </ul>
            </section>
            <section>
              <h2>Monthly consumption by category</h2>
              <svg class="chart" viewBox="0 0 680 200" role="img" aria-label="Monthly consumption by category">
                {#each yTicks(livingLineMax, 180) as tick}
                  <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
                  <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{won(tick.value)}</text>
                {/each}
                {#each livingSeries as series}
                  {@const pts = linePoints(series.values, 180, livingLineMax)}
                  <polyline class:dim={!!livingLineFocus && livingLineFocus !== series.name} fill="none" stroke={series.color} stroke-width={livingLineFocus === series.name ? 3 : 2} points={pts.filter((p) => p.y !== null).map((p) => `${p.x},${p.y}`).join(" ")} />
                  {#each pts as p, i}
                    {#if p.y !== null && (p.value ?? 0) !== 0}
                      <circle class:on={livingLineFocus === series.name} class:dim={!!livingLineFocus && livingLineFocus !== series.name} cx={p.x} cy={p.y} r={livingLineFocus === series.name ? 7 : 4} fill={series.color} tabindex="0" role="button" onmouseenter={(e) => showTip(e, `${MONTHS[i]} ${label(series.name)} ${won(p.value ?? 0)}`)} onmouseleave={() => tip = null} onclick={() => livingLineFocus = toggleChartFocus(livingLineFocus, series.name)} onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); livingLineFocus = toggleChartFocus(livingLineFocus, series.name); } }}></circle>
                    {/if}
                  {/each}
                {/each}
                {#each Array.from({ length: 12 }, (_, n) => n) as n}
                  <text x={86 + n * 48} y="194" text-anchor="middle" font-size="11">{n + 1}</text>
                {/each}
              </svg>
              <ul class="chartlegend">
                {#each livingSeries as series}
                  <li><button class:on={livingLineFocus === series.name} class:dim={!!livingLineFocus && livingLineFocus !== series.name} aria-pressed={livingLineFocus === series.name} onclick={() => livingLineFocus = toggleChartFocus(livingLineFocus, series.name)}><i style={`background:${series.color}`}></i>{mark(series.name)} {label(series.name)}</button></li>
                {/each}
              </ul>
            </section>
            <section>
              <h2>Engel index</h2>
              <svg class="chart" viewBox="0 0 680 200" role="img" aria-label="Engel index">
                {#each yTicks(engelMax, 180) as tick}
                  <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
                  <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{tick.value.toFixed(0)}%</text>
                {/each}
                <polyline fill="none" stroke="#e2682c" stroke-width="2" points={engelPts.filter((p) => p.y !== null).map((p) => `${p.x},${p.y}`).join(" ")} />
                {#each engelPts as p, i}
                  {#if p.y !== null}
                    <circle class:on={engelFocus === `${i + 1}`} cx={p.x} cy={p.y} r={engelFocus === `${i + 1}` ? 7 : 4} fill="#e2682c" tabindex="0" role="button" onmouseenter={(e) => showTip(e, `Engel index ${MONTHS[i]} ${(p.value ?? 0).toFixed(1)}%`)} onmouseleave={() => tip = null} onclick={() => engelFocus = toggleChartFocus(engelFocus, `${i + 1}`)} onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); engelFocus = toggleChartFocus(engelFocus, `${i + 1}`); } }}></circle>
                  {/if}
                  <text x={p.x} y="194" text-anchor="middle" font-size="11">{i + 1}</text>
                {/each}
              </svg>
              <ul class="chartlegend">
                <li><span><i style="background:#e2682c"></i>Food share of living spend</span></li>
              </ul>
            </section>
            <section>
              <h2>Savings and investments</h2>
              <svg class="chart" viewBox="0 0 680 200" role="img" aria-label="Savings and investments">
                {#each yTicks(saveMax, 180) as tick}
                  <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
                  <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{won(tick.value)}</text>
                {/each}
                <polyline fill="none" stroke="#2f62e0" stroke-width="2" points={savePts.filter((p) => p.y !== null).map((p) => `${p.x},${p.y}`).join(" ")} />
                {#each savePts as p, i}
                  {#if p.y !== null}
                    <circle class:on={savingsFocus === `${i + 1}`} cx={p.x} cy={p.y} r={savingsFocus === `${i + 1}` ? 7 : 4} fill="#2f62e0" tabindex="0" role="button" onmouseenter={(e) => showTip(e, `Savings ${MONTHS[i]} ${won(p.value ?? 0)}`)} onmouseleave={() => tip = null} onclick={() => savingsFocus = toggleChartFocus(savingsFocus, `${i + 1}`)} onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); savingsFocus = toggleChartFocus(savingsFocus, `${i + 1}`); } }}></circle>
                  {/if}
                  <text x={p.x} y="194" text-anchor="middle" font-size="11">{i + 1}</text>
                {/each}
              </svg>
              <ul class="chartlegend">
                <li><span><i style="background:#2f62e0"></i>Savings and investment balance</span></li>
              </ul>
            </section>
          </div>
          <table class="table">
            <thead><tr><th>Month</th><th>Living</th><th>Food</th><th>Engel</th></tr></thead>
            <tbody>
              {#each yearView?.months ?? [] as item}
                <tr><td>{MONTHS[item.month - 1]}</td><td>{item.missingRate ? "Rate needed" : won(item.livingTotal)}</td><td>{won(item.food)}</td><td>{item.engel === null ? "—" : (item.engel * 100).toFixed(1) + "%"}</td></tr>
              {/each}
            </tbody>
          </table>
        {:else if screen === "hobby"}
          <div class="yeargrid">
            <section>
              <h2>Monthly hobby consumption</h2>
              <svg class="chart" viewBox="0 0 680 200" role="img" aria-label="Monthly hobby consumption">
                {#each yTicks(hobbyStackMax, 180) as tick}
                  <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
                  <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{won(tick.value)}</text>
                {/each}
                {#each stackedMonthBars(hobbyChartSeries, 180, hobbyStackMax) as bar, i}
                  {#each bar.segs as seg}
                    <rect
                      class:dim={!!hobbyStackFocus && hobbyStackFocus !== seg.name}
                      class:on={hobbyStackFocus === seg.name}
                      x={seg.x}
                      y={seg.y}
                      width="28"
                      height={Math.max(seg.h, 0.5)}
                      fill={seg.color}
                      tabindex="0"
                      role="button"
                      aria-label={`${MONTHS[i]} ${label(seg.name)} ${won(seg.value)}`}
                      onmouseenter={(e) => showTip(e, `${MONTHS[i]} ${label(seg.name)} ${won(seg.value)}`)}
                      onmouseleave={() => tip = null}
                      onclick={() => hobbyStackFocus = toggleChartFocus(hobbyStackFocus, seg.name)}
                      onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); hobbyStackFocus = toggleChartFocus(hobbyStackFocus, seg.name); } }}
                    ></rect>
                  {/each}
                  <text x={bar.cx} y="194" text-anchor="middle" font-size="11">{i + 1}</text>
                {/each}
              </svg>
              <ul class="chartlegend">
                {#each hobbyChartSeries as series}
                  <li><button class:on={hobbyStackFocus === series.name} class:dim={!!hobbyStackFocus && hobbyStackFocus !== series.name} aria-pressed={hobbyStackFocus === series.name} onclick={() => hobbyStackFocus = toggleChartFocus(hobbyStackFocus, series.name)}><i style={`background:${series.color}`}></i>{mark(series.name)} {label(series.name)}</button></li>
                {/each}
              </ul>
            </section>
            <section>
              <h2>Hobby by category</h2>
              <svg class="chart" viewBox="0 0 680 200" role="img" aria-label="Hobby by category">
                {#each yTicks(hobbyLineMax, 180) as tick}
                  <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
                  <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{won(tick.value)}</text>
                {/each}
                {#each hobbyChartSeries as series}
                  {@const pts = linePoints(series.values, 180, hobbyLineMax)}
                  <polyline class:dim={!!hobbyLineFocus && hobbyLineFocus !== series.name} fill="none" stroke={series.color} stroke-width={hobbyLineFocus === series.name ? 3 : 2} points={pts.filter((p) => p.y !== null).map((p) => `${p.x},${p.y}`).join(" ")} />
                  {#each pts as p, i}
                    {#if p.y !== null && (p.value ?? 0) !== 0}
                      <circle class:on={hobbyLineFocus === series.name} class:dim={!!hobbyLineFocus && hobbyLineFocus !== series.name} cx={p.x} cy={p.y} r={hobbyLineFocus === series.name ? 7 : 4} fill={series.color} tabindex="0" role="button" onmouseenter={(e) => showTip(e, `${MONTHS[i]} ${label(series.name)} ${won(p.value ?? 0)}`)} onmouseleave={() => tip = null} onclick={() => hobbyLineFocus = toggleChartFocus(hobbyLineFocus, series.name)} onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); hobbyLineFocus = toggleChartFocus(hobbyLineFocus, series.name); } }}></circle>
                    {/if}
                  {/each}
                {/each}
                {#each Array.from({ length: 12 }, (_, n) => n) as n}
                  <text x={86 + n * 48} y="194" text-anchor="middle" font-size="11">{n + 1}</text>
                {/each}
              </svg>
              <ul class="chartlegend">
                {#each hobbyChartSeries as series}
                  <li><button class:on={hobbyLineFocus === series.name} class:dim={!!hobbyLineFocus && hobbyLineFocus !== series.name} aria-pressed={hobbyLineFocus === series.name} onclick={() => hobbyLineFocus = toggleChartFocus(hobbyLineFocus, series.name)}><i style={`background:${series.color}`}></i>{mark(series.name)} {label(series.name)}</button></li>
                {/each}
              </ul>
            </section>
          </div>
          <table class="table">
            <thead><tr><th>Item</th>{#each Array.from({ length: 12 }, (_, i) => i + 1) as m}<th>{MONTHS[m - 1]}</th>{/each}</tr></thead>
            <tbody>
              {#each [...new Set((yearView?.months ?? []).flatMap((m) => m.hobby.map((x) => x.name)))] as name}
                <tr class:on={hobbyTableFocus === name}>
                  <td><button class="legend" class:on={hobbyTableFocus === name} onclick={() => hobbyTableFocus = toggleChartFocus(hobbyTableFocus, name)}>{mark(name)} {label(name)}</button></td>
                  {#each yearView?.months ?? [] as item}
                    <td>{won(item.hobby.find((x) => x.name === name)?.amount ?? 0)}</td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <svg class="chart" viewBox="0 0 680 240" role="img" aria-label="Utilities">
            {#each yTicks(yearMax, 220) as tick}
              <line x1="82" x2="668" y1={tick.y} y2={tick.y} stroke="#eeebe4" />
              <text x="78" y={tick.y + 3} text-anchor="end" font-size="9" fill="#6d685e">{won(tick.value)}</text>
            {/each}
            {#each yearSeries as series}
              {@const pts = linePoints(series.values, 220, yearMax)}
              <polyline class:dim={!!utilityFocus && utilityFocus !== series.name} fill="none" stroke={series.color} stroke-width={utilityFocus === series.name ? 3 : 2} points={pts.filter((p) => p.y !== null).map((p) => `${p.x},${p.y}`).join(" ")} />
              {#each pts as p, i}
                {#if p.y !== null && (p.value ?? 0) !== 0}
                  <circle class:on={utilityFocus === series.name} class:dim={!!utilityFocus && utilityFocus !== series.name} cx={p.x} cy={p.y} r={utilityFocus === series.name ? 7 : 4} fill={series.color} tabindex="0" role="button" onmouseenter={(e) => showTip(e, `${label(series.name)} ${MONTHS[i]} ${won(p.value ?? 0)}`)} onmouseleave={() => tip = null} onclick={() => utilityFocus = toggleChartFocus(utilityFocus, series.name)} onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); utilityFocus = toggleChartFocus(utilityFocus, series.name); } }}></circle>
                {/if}
              {/each}
            {/each}
            {#each Array.from({ length: 12 }, (_, n) => n) as n}
              <text x={86 + n * 48} y="232" text-anchor="middle" font-size="11">{n + 1}</text>
            {/each}
          </svg>
          <ul class="chartlegend">
            {#each yearSeries.length ? yearSeries : boot.categories.filter((item) => !item.deleted && item.grp === yearKind).map((item) => ({ name: item.name, color: item.color })) as series}
              <li><button class:on={utilityFocus === series.name} class:dim={!!utilityFocus && utilityFocus !== series.name} aria-pressed={utilityFocus === series.name} onclick={() => utilityFocus = toggleChartFocus(utilityFocus, series.name)}><i style={`background:${series.color}`}></i>{mark(series.name)} {label(series.name)}</button></li>
            {/each}
          </ul>
          <table class="table">
            <thead><tr><th>Item</th>{#each Array.from({ length: 12 }, (_, i) => i + 1) as m}<th>{MONTHS[m - 1]}</th>{/each}</tr></thead>
            <tbody>
              {#each [...new Set((yearView?.months ?? []).flatMap((m) => m.utility.map((x) => x.name)))] as name}
                <tr class:on={utilityFocus === name}>
                  <td><button class="legend" class:on={utilityFocus === name} onclick={() => utilityFocus = toggleChartFocus(utilityFocus, name)}>{mark(name)} {label(name)}</button></td>
                  {#each yearView?.months ?? [] as item}
                    <td>{won(item.utility.find((x) => x.name === name)?.amount ?? 0)}</td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      {:else if screen === "accounts"}
        <h1>Cards and accounts</h1>
        <div class="stack">
          <input bind:value={newAccount} placeholder="Name" />
          <button class="primary" onclick={async () => { await invoke("save_account", { account: { id: "", name: newAccount, kind: "", currency: "KRW", color: "", ink: "", sortOrder: 0, hidden: false, updatedAt: "", deleted: false } }); newAccount = ""; await refreshBoot(); }}>Add</button>
        </div>
        <table class="table">
          {#each boot.accounts.filter((a) => !a.deleted) as item}
            <tr>
              <td><input value={item.name} onchange={async (e) => { item.name = e.currentTarget.value; await invoke("save_account", { account: item }); await refreshBoot(); }} /></td>
              <td><select value={item.kind} onchange={async (e) => { item.kind = e.currentTarget.value; await invoke("save_account", { account: item }); await refreshBoot(); }}><option value="bank">Bank</option><option value="credit">Credit card</option><option value="investment">Investment</option></select></td>
              <td><select value={item.currency} onchange={async (e) => { item.currency = e.currentTarget.value; await invoke("save_account", { account: item }); await refreshBoot(); }}>{#each currencies as code}<option>{code}</option>{/each}</select></td>
              <td><button class="danger" onclick={async () => { status = await invoke("remove_account", { id: item.id }); await refreshBoot(); }}>Delete</button></td>
            </tr>
          {/each}
        </table>
      {:else if screen === "categories"}
        <h1>Categories</h1>
        <div class="stack">
          <button type="button" class="emoji" aria-label="Choose emoji" onclick={() => emojiPick = emojiPick === "new" ? null : "new"}>{newCategoryEmoji || "Emoji"}</button>
          <input bind:value={newCategory} placeholder="Name" />
          <select bind:value={newCategoryGrp} aria-label="Group">
            {#each groupChoices as group}<option value={group}>{grpLabel(group)}</option>{/each}
          </select>
          <button class="primary" onclick={addCategory}>Add</button>
        </div>
        {#if emojiPick === "new"}
          <div class="emojis">
            {#each EMOJI_CHOICES as mark}
              <button type="button" onclick={() => { newCategoryEmoji = mark; emojiPick = null; }}>{mark}</button>
            {/each}
            <input class="emoji" placeholder="+" aria-label="Other emoji" onchange={(e) => { newCategoryEmoji = e.currentTarget.value.trim(); emojiPick = null; }} />
          </div>
        {/if}
        <div class="stack">
          <input bind:value={newGroup} placeholder="New group" aria-label="New group" />
          <button class="primary" onclick={async () => { try { await invoke("add_group", { group: newGroup }); newCategoryGrp = newGroup.trim(); newGroup = ""; hint = ""; await refreshBoot(); } catch (error) { hint = String(error); } }}>Add group</button>
        </div>
        {#if hint}<p class="hint">{hint}</p>{/if}
        <p>식비, 담배, 교통비 are category names. Living, Hobby, Utility, Income, and Transfer are chart groups assigned from the old workbook. Living is ordinary spending such as food and transport. Hobby is shown on the Hobby page and counted as Other on the monthly chart. Utility is shown on the Utilities page. Income and Transfer are left out of spending. Add group creates another spending group, and that group can be chosen for a category.</p>
        <table class="table">
          {#each boot.categories.filter((c) => !c.deleted) as item}
            <tr>
              <td>
                <button type="button" class="emoji" aria-label={`${item.name} emoji`} onclick={() => emojiPick = emojiPick === item.id ? null : item.id}>{item.emoji || mark(item.name)}</button>
                {#if emojiPick === item.id}
                  <div class="emojis">
                    {#each EMOJI_CHOICES as choice}
                      <button type="button" onclick={() => chooseEmoji(item.id, choice)}>{choice}</button>
                    {/each}
                    <input class="emoji" placeholder="+" aria-label="Other emoji" onchange={(e) => chooseEmoji(item.id, e.currentTarget.value)} />
                  </div>
                {/if}
              </td>
              <td><input value={item.name} onchange={async (e) => { item.name = e.currentTarget.value; await invoke("save_category", { category: item }); await refreshBoot(); }} /></td>
              <td>
                <select value={item.grp} aria-label={`${item.name} group`} onchange={async (e) => { item.grp = e.currentTarget.value; item.kind = kindForGroup(item.grp); await invoke("save_category", { category: item }); await refreshBoot(); }}>
                  {#each groupChoices as group}<option value={group}>{grpLabel(group)}</option>{/each}
                </select>
              </td>
              <td><input type="color" value={item.color} onchange={async (e) => { item.color = e.currentTarget.value; await invoke("save_category", { category: item }); await refreshBoot(); }} /></td>
              <td><button class="danger" onclick={async () => { status = await invoke("remove_category", { id: item.id }); await refreshBoot(); }}>Delete</button></td>
            </tr>
          {/each}
        </table>
      {:else if screen === "rates"}
        <h1>Currency</h1>
        <p>Enter how many won equal 1 unit of each currency. Months without a rate stay out of the yearly KRW totals.</p>
        <div class="stack">
          <input bind:value={newCurrency} placeholder="USD" aria-label="Currency code" maxlength="3" />
          <button class="primary" onclick={addCurrency}>Add currency</button>
        </div>
        {#if hint}<p class="hint">{hint}</p>{/if}
        {#each boot.currencies as code}
          <section class="ratecard">
            <div class="ratehead">
              <h2>{code}</h2>
              <button class="danger" onclick={() => deleteCurrency(code)}>Delete</button>
            </div>
            <div class="rategrid">
              {#each Array.from({ length: 12 }, (_, i) => i + 1) as m}
                <label>
                  <span>{MONTHS[m - 1]}</span>
                  <input value={rateOf(code, m)} aria-label={`${code} ${MONTHS[m - 1]}`} onchange={async (e) => { await saveRate(code, m, e.currentTarget.value); }} />
                </label>
              {/each}
            </div>
          </section>
        {/each}
      {:else if screen === "import"}
        <h1>Import Excel</h1>
        <p>{preview?.files.join(", ")}</p>
        <p>{preview?.entryCount ?? 0} new rows, {preview?.skippedExisting ?? 0} already imported.</p>
        {#if preview?.issues.length}
          <h2>Unread rows</h2>
          <ul>{#each preview.issues as issue}<li>{issue.file} {issue.sheet} {issue.row} {issue.message}</li>{/each}</ul>
        {/if}
        {#if preview?.diffs.length}
          <h2>Accounts that differ from the Excel balance</h2>
          <table class="table">
            <thead><tr><th>File</th><th>Month</th><th>Account</th><th>Calculated</th><th>Excel</th></tr></thead>
            <tbody>{#each preview.diffs as diff}<tr><td>{diff.file}</td><td>{diff.sheet}</td><td>{diff.account}</td><td>{diff.computed}</td><td>{diff.excel}</td></tr>{/each}</tbody>
          </table>
        {/if}
        <button class="primary" onclick={confirmImport}>Import these rows</button>
      {:else if screen === "backup"}
        <h1>Backup and sync</h1>
        <p>The ledger is saved on this computer as soon as you add or edit a row. Save writes a copy to the Drive folder when one is chosen. Refresh reads the other computers' files from that folder.</p>
        <p>Drive folder: {boot.settings.driveFolder || "Not chosen yet"}</p>
        <p>Ledger folder: {boot.settings.dataFolder}</p>
        <p>Local backup: {boot.settings.backupFolder}</p>
        <p>A local copy is kept once a day for 30 days, plus one copy on the first day of each month. Restore replaces the current ledger with that copy.</p>
        <div class="stack">
          <button class="primary" onclick={chooseDrive}>Choose Drive folder</button>
          <button class="primary" onclick={chooseBackupFolder}>Choose backup folder</button>
        </div>
        <table class="table">
          {#each backups as item}
            <tr><td>{item.name}</td><td><button onclick={async () => { await invoke("restore_backup", { path: item.path }); await refreshBoot(); status = "Restored the backup."; }}>Restore</button></td></tr>
          {/each}
        </table>
      {:else if screen === "update"}
        <h1>Update</h1>
        <p>Current version: {appVersion || updateInfo?.current || "…"}</p>
        {#if updateInfo}
          <p>Latest version: {updateInfo.latest}</p>
          {#if updateInfo.notes}<p>{updateInfo.notes}</p>{/if}
        {/if}
        <p>The ledger stays in the same folder. The app closes while the installer replaces the program files, then opens again.</p>
        {#if hint}<p class="hint">{hint}</p>{:else if status}<p>{status}</p>{/if}
        <div class="stack">
          <button class="primary" disabled={updateBusy} onclick={() => checkForUpdate(true)}>{updateBusy ? "Updating…" : "Update"}</button>
        </div>
      {/if}
    </div>
  {/if}
  </div>
  <nav class="months" aria-label="Month">
    <select value={year} onchange={async (e) => { year = Number(e.currentTarget.value); clearChartFocus(); await reloadMonth(); }}>
      {#each yearOptions as y}<option value={y}>{y}</option>{/each}
    </select>
    {#each Array.from({ length: 12 }, (_, i) => i + 1) as m}
      <button aria-pressed={m === month && screen === "month"} onclick={async () => { screen = "month"; await changeMonth(m); }}>{MONTHS[m - 1]}</button>
    {/each}
  </nav>
</div>
{/if}
{#if tip}<div class="tip" style={`left:${tip.x}px;top:${tip.y}px`}>{tip.text}</div>{/if}
{#if noteOpen && noteSuggestions.length}
  <ul class="note-suggest" role="listbox" aria-label="Note suggestions" style={`left:${noteBox.left}px;top:${noteBox.top}px;width:${noteBox.width}px`}>
    {#each noteSuggestions as note, index}
      <li>
        <button
          type="button"
          role="option"
          aria-selected={index === noteIndex}
          onmousedown={(event) => { event.preventDefault(); pickNote(note); }}
        >{note}</button>
      </li>
    {/each}
  </ul>
{/if}
