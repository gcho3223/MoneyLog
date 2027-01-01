const NAMES: Record<string, string> = {
  "식비": "Food",
  "담배": "Tobacco",
  "기타": "Other",
  "교통비": "Transport",
  "주유비": "Fuel",
  "통신비": "Phone",
  "공과금": "Utilities",
  "월세": "Rent",
  "바이크": "Bike",
  "뷰티/패션": "Beauty",
  "뷰티/헬스": "Fitness",
  "엔터테인먼트": "Entertainment",
  "도서": "Books",
  "레고": "LEGO",
  "여행": "Travel",
  "위스키": "Whisky",
  "급여": "Salary",
  "입금": "Deposit",
  "이체": "Transfer",
  "저금": "Savings",
  "환전": "FX",
  "카드값": "Card bill",
  "생활비": "Living cost",
  "지원": "Support",
  "확인": "Check",
  "잔고확인": "Balance check",
  "술": "Alcohol",
  "집": "Home"
};

const EMOJIS: Record<string, string> = {
  "식비": "🍚",
  "담배": "🚬",
  "기타": "📦",
  "교통비": "🚌",
  "주유비": "⛽",
  "통신비": "📱",
  "공과금": "💡",
  "월세": "🏠",
  "바이크": "🏍️",
  "뷰티/패션": "👗",
  "뷰티/헬스": "💪",
  "엔터테인먼트": "🎬",
  "도서": "📚",
  "레고": "🧱",
  "여행": "✈️",
  "위스키": "🥃",
  "급여": "💼",
  "입금": "💵",
  "이체": "🔁",
  "저금": "🏦",
  "환전": "💱",
  "카드값": "💳",
  "생활비": "🧺",
  "지원": "🤝",
  "확인": "✅",
  "잔고확인": "✅",
  "술": "🍺",
  "집": "🏡"
};

export const EMOJI_CHOICES = ["🍚", "🚬", "📦", "🚌", "⛽", "📱", "💡", "🏠", "🏍️", "👗", "💪", "🎬", "📚", "🧱", "✈️", "🥃", "💼", "💵", "🔁", "🏦", "💱", "💳", "🧺", "🤝", "✅", "🍺", "🏡", "🐱", "🐶", "🛒", "🎁", "💊", "🧾", "☕", "🎵", "📷", "🧴", "🧹", "🧸", "🏷️"];

export const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
export const MONTH_NAMES = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

export function label(name: string): string {
  return NAMES[name] ?? name;
}

export function emoji(name: string, stored = ""): string {
  return stored.trim() || EMOJIS[name] || "🏷️";
}

export const GROUPS = [
  { id: "living", label: "Living" },
  { id: "hobby", label: "Hobby" },
  { id: "utility", label: "Utility" },
  { id: "income", label: "Income" },
  { id: "transfer", label: "Transfer" }
];

export function grpLabel(grp: string): string {
  return GROUPS.find((item) => item.id === grp)?.label ?? grp;
}

export function kindForGroup(grp: string): string {
  const key = grp.trim().toLowerCase();
  if (key === "income" || grp.trim() === "수입") return "income";
  if (key === "transfer" || grp.trim() === "이체") return "transfer";
  return "expense";
}
