import type { AvProduct, SecurityStatus } from "./api.ts";

/** "today", "yesterday", "9 days ago"; null when Defender says never. */
export function ago(days: number | null): string {
  if (days === null) return "never";
  if (days === 0) return "today";
  if (days === 1) return "yesterday";
  return `${days} days ago`;
}

/** The product protecting the PC: the first one Security Center reports on. */
export function protector(s: SecurityStatus): AvProduct | null {
  return s.products.find((p) => p.state === "on") ?? null;
}

export const stateLabel: Record<AvProduct["state"], string> = {
  on: "On",
  off: "Off",
  snoozed: "Paused",
  expired: "Subscription expired",
  unknown: "Unknown",
};

/** "3 min", "1 h 12 min" for a running or finished scan. */
export function elapsed(s: number | null): string {
  if (s === null) return "";
  const m = Math.floor(s / 60);
  if (m < 1) return "under a minute";
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

// "Bitdefender" also contains "defender", so match the Microsoft names only.
const isDefender = (p: AvProduct) => /^(microsoft|windows) defender/i.test(p.name);

/** Another product is on, so Defender steps aside and Verity offers no Defender scans. */
export function otherProduct(s: SecurityStatus): AvProduct | null {
  const p = protector(s);
  return p && !isDefender(p) ? p : null;
}
