import { notifications } from "@mantine/notifications";
import type { Bucket, Perms } from "./types";

export const errMsg = (e: unknown) => (e instanceof Error ? e.message : String(e));
export const notifyError = (e: unknown, title = "Something went wrong") =>
  notifications.show({ color: "red", title, message: errMsg(e) });
export const notifyOk = (message: string, title?: string) => notifications.show({ color: "teal", title, message });

/** Same wildcard rule as the backend: a list covers x if it holds "*" or x. */
export const covers = (list: string[] | undefined, x: string) => !!list && list.some((v) => v === "*" || v === x);

export const fmtTime = (iso?: string | null) => (iso ? new Date(iso).toLocaleString() : "");

const p2 = (n: number) => String(n).padStart(2, "0");
/** RFC3339 -> value for <input type="datetime-local"> in the viewer's time zone. */
export const toLocalInput = (iso: string) => {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "";
  return `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}T${p2(d.getHours())}:${p2(d.getMinutes())}`;
};
export const fromLocalInput = (s: string) => {
  const d = new Date(s);
  return isNaN(d.getTime()) ? s : d.toISOString();
};

/** Variant values may be JSON (true, 42, {"a":1}) or plain text. */
export const parseValue = (t: string): unknown => {
  try {
    return JSON.parse(t);
  } catch {
    return t;
  }
};
export const showValue = (v: unknown) => (typeof v === "string" ? v : JSON.stringify(v));

export const round2 = (n: number) => Math.round(n * 100) / 100;

export function evenSplit(keys: string[]): Bucket[] {
  const n = keys.length;
  const base = Math.floor(10000 / n) / 100;
  const out = keys.map((k) => ({ variant: k, weight: base }));
  out[0].weight = round2(100 - base * (n - 1));
  return out;
}

export function describeScope(list: string[]) {
  return list.length === 0 ? "none" : list.includes("*") ? "all" : list.join(", ");
}

export const canManageUsers = (p: Perms, admin: boolean) => admin || p.add_users || p.delete_users;

export const randomPassword = () => {
  const a = new Uint8Array(12);
  crypto.getRandomValues(a);
  return Array.from(a, (b) => "abcdefghjkmnpqrstuvwxyz23456789"[b % 31]).join("") + "-A1";
};

/** WCAG relative luminance of a '#rrggbb' colour (0 = black, 1 = white). */
export function luminance(hex: string) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
/** Text colour for a background: whichever of white or black has the higher WCAG contrast ratio (the switch is at luminance ~0.179). */
export const readableText = (bg: string) => ((1.05) / (luminance(bg) + 0.05) >= (luminance(bg) + 0.05) / 0.05 ? "#fff" : "#000");
/** Stable colour for a tag nobody coloured: hue from the name hash, as '#rrggbb'. */
export function autoTagColor(name: string) {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const [s, l] = [0.55, 0.45];
  const f = (n: number) => {
    const k = (n + (h % 360) / 30) % 12;
    const v = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(v * 255).toString(16).padStart(2, "0");
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}
