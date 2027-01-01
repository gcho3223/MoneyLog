export function scale(currency: string): number {
  return currency === "KRW" ? 1 : 100;
}

export function major(amount: number, currency: string): number {
  return amount / scale(currency);
}

export function won(amount: number, currency = "KRW"): string {
  const value = major(amount, currency);
  const digits = currency === "KRW" ? 0 : 2;
  return new Intl.NumberFormat("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(value);
}

export function signed(amount: number, currency = "KRW"): string {
  const sign = amount > 0 ? "+" : amount < 0 ? "\u2212" : "";
  return sign + won(Math.abs(amount), currency);
}

export function displayDate(iso: string): string {
  const [y, m, d] = iso.split("-");
  return `${y} ${m} ${d}`;
}

export function daysIn(year: number, month: number): number {
  return new Date(year, month, 0).getDate();
}

export function iso(year: number, month: number, day: number): string {
  return `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

export function amountText(amount: number, currency: string): string {
  const value = major(amount, currency);
  return currency === "KRW" ? String(value) : value.toFixed(2);
}
