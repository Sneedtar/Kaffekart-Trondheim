// Formatering for norsk visning.

import type { VerificationStatus } from "./api.ts";

export function formatNok(value: number): string {
  const hasDecimals = Math.round(value * 100) % 100 !== 0;
  return `${value.toLocaleString("nb-NO", {
    minimumFractionDigits: hasDecimals ? 2 : 0,
    maximumFractionDigits: 2,
  })} kr`;
}

export function formatDistance(m: number | null | undefined): string | null {
  if (m === null || m === undefined || !Number.isFinite(m)) return null;
  if (m < 1000) return `${Math.round(m / 10) * 10} m`;
  return `${(m / 1000).toLocaleString("nb-NO", { maximumFractionDigits: 1 })} km`;
}

export function formatSize(ml: number | null | undefined): string | null {
  if (!ml) return null;
  return ml >= 1000 ? `${(ml / 1000).toLocaleString("nb-NO")} l` : `${ml} ml`;
}

/** «i dag», «i går», «for 3 dager siden», «for 2 mnd. siden» … */
export function relativeTime(iso: string, now: Date = new Date()): string {
  const then = new Date(iso);
  const diffMs = now.getTime() - then.getTime();
  const min = Math.floor(diffMs / 60000);
  if (min < 1) return "akkurat nå";
  if (min < 60) return `for ${min} min siden`;
  const hours = Math.floor(min / 60);
  if (hours < 24 && then.getDate() === now.getDate()) return `for ${hours} t siden`;
  const days = Math.floor(diffMs / 86400000);
  if (days <= 1) return "i går";
  if (days < 30) return `for ${days} dager siden`;
  const months = Math.floor(days / 30);
  if (months < 12) return `for ${months} mnd. siden`;
  const years = Math.floor(days / 365);
  return years === 1 ? "for over ett år siden" : `for ${years} år siden`;
}

export function ageInDays(iso: string, now: Date = new Date()): number {
  return Math.floor((now.getTime() - new Date(iso).getTime()) / 86400000);
}

export function formatDate(iso: string): string {
  return new Date(iso).toLocaleDateString("nb-NO", { day: "numeric", month: "short", year: "numeric" });
}

export const STATUS_INFO: Record<VerificationStatus, { label: string; description: string; tone: string }> = {
  verified: {
    label: "Verifisert",
    description: "Kontrollert manuelt av en moderator.",
    tone: "bg-emerald-50 text-emerald-800 ring-emerald-200",
  },
  source: {
    label: "Fra kaféens nettside",
    description: "Hentet automatisk fra kaféens egen nettside eller meny. Se kildelenken.",
    tone: "bg-sky-50 text-sky-800 ring-sky-200",
  },
  community: {
    label: "Bekreftet av brukere",
    description: "Minst to uavhengige brukere har rapportert samme pris.",
    tone: "bg-amber-50 text-amber-900 ring-amber-200",
  },
  unverified: {
    label: "Ubekreftet",
    description: "Sendt inn av én bruker og ikke bekreftet ennå.",
    tone: "bg-stone-100 text-stone-700 ring-stone-200",
  },
  disputed: {
    label: "Omstridt",
    description: "Rapportert som feil. Vises ikke i rangeringen.",
    tone: "bg-rose-50 text-rose-800 ring-rose-200",
  },
};

export const SOURCE_LABEL: Record<string, string> = {
  website: "Kaféens nettside",
  menu: "Offentlig meny",
  user: "Brukerinnsendt",
  moderator: "Moderator",
};

export const REPORT_REASONS: { value: string; label: string }[] = [
  { value: "wrong_price", label: "Feil pris" },
  { value: "wrong_size", label: "Feil størrelse" },
  { value: "not_available", label: "Selges ikke her" },
  { value: "cafe_closed", label: "Kaféen er stengt / nedlagt" },
  { value: "other", label: "Annet" },
];
