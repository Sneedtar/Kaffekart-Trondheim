// Typer og klient for Kaffekart-API-et (Rust-backend).

export type CoffeeTypeCode =
  | "svart_kaffe"
  | "filterkaffe"
  | "espresso"
  | "americano"
  | "cappuccino"
  | "caffe_latte";

export type VerificationStatus = "verified" | "source" | "community" | "unverified" | "disputed";

export interface CoffeeType {
  code: CoffeeTypeCode;
  name: string;
  description: string;
  typical_size_ml: number | null;
  price_count: number;
  min_price_nok: number | null;
  avg_price_nok: number | null;
}

export interface Price {
  id: number;
  cafe_id: number;
  cafe_name: string;
  cafe_address: string | null;
  neighborhood: string | null;
  latitude: number;
  longitude: number;
  coffee_type: CoffeeTypeCode;
  coffee_type_name: string;
  price_nok: number;
  size_ml: number | null;
  price_per_100ml: number | null;
  source: "website" | "menu" | "user" | "moderator";
  source_url: string | null;
  verification_status: VerificationStatus;
  report_count: number;
  last_updated: string;
  distance_m: number | null;
}

export interface CafeSummary {
  id: number;
  name: string;
  address: string | null;
  latitude: number;
  longitude: number;
  website: string | null;
  neighborhood: string | null;
  price_count: number;
  cheapest_price_nok: number | null;
  cheapest_coffee_type: CoffeeTypeCode | null;
  distance_m: number | null;
}

export interface Cafe {
  id: number;
  name: string;
  address: string | null;
  latitude: number;
  longitude: number;
  website: string | null;
  neighborhood: string | null;
  opening_hours: string | null;
  osm_id: string | null;
  created_at: string;
  updated_at: string;
}

export interface Neighborhood {
  slug: string;
  name: string;
  latitude: number;
  longitude: number;
  zoom: number;
  overview: boolean;
  cafe_count: number;
}

export interface CheapestGroup {
  coffee_type: CoffeeTypeCode;
  coffee_type_name: string;
  results: Price[];
}

export interface HistoryPoint {
  cafe_id: number;
  coffee_type: CoffeeTypeCode;
  price_nok: number;
  size_ml: number | null;
  source: string;
  recorded_at: string;
}

export interface CityHistoryPoint {
  day: string;
  avg_price_nok: number;
  min_price_nok: number;
  samples: number;
}

export interface Status {
  cafes: number;
  prices: number;
  prices_by_status: Record<string, number>;
  pending_submissions: number;
  collectors: {
    collector: string;
    started_at: string;
    finished_at: string | null;
    status: string;
    items_found: number;
    items_saved: number;
    message: string | null;
  }[];
  collectors_enabled: boolean;
  google_places_enabled: boolean;
}

export interface SubmitResult {
  submission_id: number;
  status: string;
  outcome: "published_unverified" | "published_community" | "pending_review" | "confirmed";
  message: string;
  price_id: number | null;
}

export interface ReportResult {
  report_id: number;
  price_status: VerificationStatus;
  message: string;
}

export class ApiError extends Error {
  status: number;
  code: string;
  details: { field: string; message: string }[] | null;

  constructor(status: number, code: string, message: string, details: { field: string; message: string }[] | null = null) {
    super(message);
    this.status = status;
    this.code = code;
    this.details = details;
  }
}

const BASE = process.env.NEXT_PUBLIC_API_BASE ?? "";

type Query = Record<string, string | number | boolean | null | undefined>;

export function buildQuery(params: Query): string {
  const sp = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v === undefined || v === null || v === "" || v === false) continue;
    sp.set(k, String(v));
  }
  const s = sp.toString();
  return s ? `?${s}` : "";
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`${BASE}${path}`, {
      ...init,
      headers: { Accept: "application/json", ...(init?.body ? { "Content-Type": "application/json" } : {}) },
    });
  } catch {
    throw new ApiError(0, "network", "Fikk ikke kontakt med serveren. Sjekk nettforbindelsen.");
  }
  const body = await res.json().catch(() => null);
  if (!res.ok) {
    const e = body?.error;
    throw new ApiError(res.status, e?.code ?? "unknown", e?.message ?? `Feil ${res.status}`, e?.details ?? null);
  }
  return body as T;
}

export const api = {
  coffeeTypes: () => request<{ data: CoffeeType[] }>("/api/coffee-types").then((r) => r.data),
  neighborhoods: () => request<{ data: Neighborhood[] }>("/api/neighborhoods").then((r) => r.data),
  status: () => request<{ data: Status }>("/api/status").then((r) => r.data),

  cafes: (q: Query = {}) => request<{ data: CafeSummary[] }>(`/api/cafes${buildQuery(q)}`).then((r) => r.data),
  nearbyCafes: (q: Query) => request<{ data: CafeSummary[] }>(`/api/cafes/nearby${buildQuery(q)}`).then((r) => r.data),
  cafe: (id: number) => request<{ data: { cafe: Cafe; prices: Price[] } }>(`/api/cafes/${id}`).then((r) => r.data),

  prices: (q: Query = {}) => request<{ data: Price[] }>(`/api/prices${buildQuery(q)}`).then((r) => r.data),
  cheapest: (q: Query = {}) =>
    request<{ data: CheapestGroup[] }>(`/api/prices/cheapest${buildQuery(q)}`).then((r) => r.data),
  cafeHistory: (cafeId: number, coffeeType?: string, days = 365) =>
    request<{ data: HistoryPoint[] }>(
      `/api/prices/history${buildQuery({ cafe_id: cafeId, coffee_type: coffeeType, days })}`,
    ).then((r) => r.data),
  cityHistory: (coffeeType: string, days = 365) =>
    request<{ data: CityHistoryPoint[] }>(
      `/api/prices/history${buildQuery({ coffee_type: coffeeType, days })}`,
    ).then((r) => r.data),

  submitPrice: (body: {
    cafe_id: number;
    coffee_type: string;
    price_nok: number;
    size_ml?: number | null;
    source_url?: string | null;
    note?: string | null;
    website?: string;
  }) => request<{ data: SubmitResult }>("/api/prices/submit", { method: "POST", body: JSON.stringify(body) }).then((r) => r.data),

  reportPrice: (body: { price_id: number; reason: string; comment?: string | null; suggested_price_nok?: number | null }) =>
    request<{ data: ReportResult }>("/api/prices/report", { method: "POST", body: JSON.stringify(body) }).then((r) => r.data),
};
