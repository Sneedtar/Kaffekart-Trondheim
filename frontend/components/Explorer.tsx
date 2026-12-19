"use client";

import Link from "next/link";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  api,
  ApiError,
  type CafeSummary,
  type CheapestGroup,
  type CoffeeType,
  type CoffeeTypeCode,
  type Neighborhood,
  type Price,
} from "@/lib/api";
import { formatNok, formatSize } from "@/lib/format";
import { useGeolocation } from "@/lib/useGeolocation";
import { CafeMap, type MapView } from "./MapLoader";
import { PriceCard } from "./PriceCard";

type Mode = "by" | "naer";
type Sort = "price" | "price_per_100ml" | "distance" | "updated";

const RADII = [500, 1000, 2000, 5000];
const FALLBACK_TYPES: { code: CoffeeTypeCode; name: string }[] = [
  { code: "svart_kaffe", name: "Svart kaffe" },
  { code: "filterkaffe", name: "Filterkaffe" },
  { code: "espresso", name: "Espresso" },
  { code: "americano", name: "Americano" },
  { code: "cappuccino", name: "Cappuccino" },
  { code: "caffe_latte", name: "Caffè latte" },
];

function Chip({ active, onClick, children }: { active: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      onClick={onClick}
      aria-pressed={active}
      className={`shrink-0 rounded-full px-3.5 py-1.5 text-sm font-medium transition ${
        active
          ? "bg-roast-700 text-cream-50 shadow-sm"
          : "bg-white text-roast-700 ring-1 ring-inset ring-cream-200 hover:ring-roast-300"
      }`}
    >
      {children}
    </button>
  );
}

function CheapestStrip({ groups, onPick }: { groups: CheapestGroup[] | null; onPick: (t: CoffeeTypeCode) => void }) {
  return (
    <div className="scrollbar-none -mx-4 flex snap-x gap-3 overflow-x-auto px-4 pb-1 sm:mx-0 sm:grid sm:grid-cols-3 sm:px-0 lg:grid-cols-6">
      {(groups ?? FALLBACK_TYPES.map((t) => ({ coffee_type: t.code, coffee_type_name: t.name, results: [] }))).map((g) => {
        const best = g.results[0];
        return (
          <button
            key={g.coffee_type}
            onClick={() => onPick(g.coffee_type)}
            className="min-w-[150px] snap-start rounded-2xl border border-cream-200 bg-white p-3.5 text-left shadow-sm transition hover:border-roast-300 hover:shadow-md"
          >
            <p className="text-xs font-medium uppercase tracking-wide text-roast-500">{g.coffee_type_name}</p>
            {groups === null ? (
              <div className="mt-2 h-7 w-16 animate-pulse rounded bg-cream-100" />
            ) : best ? (
              <>
                <p className="mt-1 font-display text-2xl font-semibold text-roast-800">{formatNok(best.price_nok)}</p>
                <p className="truncate text-xs text-roast-600">
                  {best.cafe_name}
                  {best.size_ml ? ` · ${formatSize(best.size_ml)}` : ""}
                </p>
              </>
            ) : (
              <>
                <p className="mt-1 font-display text-2xl font-semibold text-roast-300">–</p>
                <p className="text-xs text-roast-500">Ingen pris ennå</p>
              </>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function Explorer() {
  const [types, setTypes] = useState<CoffeeType[] | null>(null);
  const [neighborhoods, setNeighborhoods] = useState<Neighborhood[]>([]);
  const [cheapest, setCheapest] = useState<CheapestGroup[] | null>(null);

  const [coffeeType, setCoffeeType] = useState<CoffeeTypeCode | "alle">("alle");
  const [mode, setMode] = useState<Mode>("by");
  const [radius, setRadius] = useState(1000);
  const [neighborhood, setNeighborhood] = useState("sentrum");
  const [sort, setSort] = useState<Sort>("price");
  const [onlyConfirmed, setOnlyConfirmed] = useState(false);

  const [prices, setPrices] = useState<Price[]>([]);
  const [cafes, setCafes] = useState<CafeSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [activeCafe, setActiveCafe] = useState<number | null>(null);
  const [view, setView] = useState<MapView | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  const geo = useGeolocation();

  useEffect(() => {
    api.coffeeTypes().then(setTypes).catch(() => setTypes([]));
    api.neighborhoods().then(setNeighborhoods).catch(() => {});
  }, []);

  useEffect(() => {
    api.cheapest({ limit: 1 }).then(setCheapest).catch(() => setCheapest([]));
  }, [reloadKey]);

  // Hopp til brukerens posisjon når den blir kjent.
  useEffect(() => {
    if (mode === "naer" && geo.position) {
      setView({ lat: geo.position.lat, lng: geo.position.lng, zoom: radius <= 500 ? 16 : radius <= 1000 ? 15 : 14 });
    }
  }, [mode, geo.position, radius]);

  const near = mode === "naer" && geo.position;

  useEffect(() => {
    if (mode === "by" && sort === "distance") setSort("price");
  }, [mode, sort]);

  useEffect(() => {
    if (mode === "naer" && !geo.position) {
      setPrices([]);
      setCafes([]);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    const common = {
      coffee_type: coffeeType === "alle" ? undefined : coffeeType,
      status: onlyConfirmed ? "verified,source,community" : undefined,
    };
    const pricesReq = near
      ? api.prices({
          ...common,
          lat: geo.position!.lat,
          lng: geo.position!.lng,
          max_distance_m: radius,
          sort,
          limit: 150,
        })
      : api.prices({ ...common, neighborhood, sort: sort === "distance" ? "price" : sort, limit: 150 });
    const cafesReq = near
      ? api.nearbyCafes({ lat: geo.position!.lat, lng: geo.position!.lng, radius_m: radius, limit: 200 })
      : api.cafes({ neighborhood, limit: 200 });

    Promise.all([pricesReq, cafesReq])
      .then(([p, c]) => {
        if (cancelled) return;
        setPrices(p);
        setCafes(c);
      })
      .catch((e) => !cancelled && setError(e instanceof ApiError ? e.message : "Kunne ikke hente priser."))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [coffeeType, mode, radius, neighborhood, sort, onlyConfirmed, geo.position, near, reloadKey]);

  const pickNeighborhood = useCallback(
    (slug: string) => {
      setNeighborhood(slug);
      const n = neighborhoods.find((x) => x.slug === slug);
      if (n) setView({ lat: n.latitude, lng: n.longitude, zoom: n.zoom });
    },
    [neighborhoods],
  );

  const typeList = types && types.length ? types : FALLBACK_TYPES;
  const typeName = coffeeType === "alle" ? "kaffe" : typeList.find((t) => t.code === coffeeType)?.name.toLowerCase();
  const sortOptions: { value: Sort; label: string }[] = useMemo(
    () => [
      { value: "price", label: "Lavest pris" },
      { value: "price_per_100ml", label: "Pris per 100 ml" },
      ...(mode === "naer" ? [{ value: "distance" as Sort, label: "Nærmest" }] : []),
      { value: "updated", label: "Sist oppdatert" },
    ],
    [mode],
  );

  return (
    <div className="space-y-8">
      <section aria-labelledby="billigst">
        <div className="mb-3 flex items-baseline justify-between">
          <h2 id="billigst" className="font-display text-xl font-semibold text-roast-800">
            Billigst i byen akkurat nå
          </h2>
          <span className="text-xs text-roast-500">per kaffetype</span>
        </div>
        <CheapestStrip
          groups={cheapest}
          onPick={(t) => {
            setCoffeeType(t);
            document.getElementById("utforsk")?.scrollIntoView({ behavior: "smooth" });
          }}
        />
      </section>

      <section id="utforsk" aria-label="Utforsk priser" className="scroll-mt-20 space-y-4">
        {/* Kaffetype */}
        <div className="scrollbar-none -mx-4 flex gap-2 overflow-x-auto px-4 sm:mx-0 sm:flex-wrap sm:px-0">
          <Chip active={coffeeType === "alle"} onClick={() => setCoffeeType("alle")}>
            Alle
          </Chip>
          {typeList.map((t) => (
            <Chip key={t.code} active={coffeeType === t.code} onClick={() => setCoffeeType(t.code)}>
              {t.name}
            </Chip>
          ))}
        </div>

        {/* Modus + filtre */}
        <div className="flex flex-wrap items-center gap-2">
          <div className="inline-flex rounded-full bg-cream-100 p-1 text-sm font-medium">
            <button
              onClick={() => setMode("by")}
              className={`rounded-full px-3.5 py-1.5 transition ${mode === "by" ? "bg-white text-roast-800 shadow-sm" : "text-roast-600"}`}
            >
              Hele byen
            </button>
            <button
              onClick={() => {
                setMode("naer");
                if (!geo.position) geo.locate();
              }}
              className={`rounded-full px-3.5 py-1.5 transition ${mode === "naer" ? "bg-white text-roast-800 shadow-sm" : "text-roast-600"}`}
            >
              📍 I nærheten
            </button>
          </div>

          {mode === "by" ? (
            <select
              value={neighborhood}
              onChange={(e) => pickNeighborhood(e.target.value)}
              className="rounded-full border border-cream-200 bg-white px-3 py-1.5 text-sm text-roast-800"
              aria-label="Bydel"
            >
              {(neighborhoods.length ? neighborhoods : [{ slug: "sentrum", name: "Trondheim sentrum", cafe_count: 0 }]).map((n) => (
                <option key={n.slug} value={n.slug}>
                  {n.slug === "sentrum" ? "Hele Trondheim" : n.name}
                  {n.cafe_count ? ` (${n.cafe_count})` : ""}
                </option>
              ))}
            </select>
          ) : (
            <select
              value={radius}
              onChange={(e) => setRadius(Number(e.target.value))}
              className="rounded-full border border-cream-200 bg-white px-3 py-1.5 text-sm text-roast-800"
              aria-label="Avstand"
            >
              {RADII.map((r) => (
                <option key={r} value={r}>
                  Innen {r < 1000 ? `${r} m` : `${r / 1000} km`}
                </option>
              ))}
            </select>
          )}

          <select
            value={sort}
            onChange={(e) => setSort(e.target.value as Sort)}
            className="rounded-full border border-cream-200 bg-white px-3 py-1.5 text-sm text-roast-800"
            aria-label="Sortering"
          >
            {sortOptions.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>

          <label className="ml-auto flex cursor-pointer items-center gap-2 text-sm text-roast-700">
            <input
              type="checkbox"
              checked={onlyConfirmed}
              onChange={(e) => setOnlyConfirmed(e.target.checked)}
              className="h-4 w-4 accent-roast-600"
            />
            Kun bekreftede priser
          </label>
        </div>

        {mode === "naer" && (geo.loading || geo.error) && (
          <div className={`rounded-xl p-3 text-sm ${geo.error ? "bg-amber-50 text-amber-900" : "bg-cream-100 text-roast-700"}`}>
            {geo.loading ? "Finner posisjonen din …" : geo.error}
            {geo.error && (
              <button onClick={geo.locate} className="ml-2 font-medium underline">
                Prøv igjen
              </button>
            )}
          </div>
        )}

        <div className="grid gap-4 lg:grid-cols-[minmax(0,440px)_minmax(0,1fr)]">
          <div className="order-1 h-[44vh] min-h-[300px] overflow-hidden rounded-2xl border border-cream-200 shadow-sm lg:order-2 lg:sticky lg:top-20 lg:h-[calc(100vh-7rem)]">
            <CafeMap
              prices={prices}
              cafes={cafes}
              view={view}
              user={geo.position}
              radiusM={mode === "naer" ? radius : null}
              activeCafeId={activeCafe}
              onHover={setActiveCafe}
            />
          </div>

          <div className="order-2 space-y-3 lg:order-1">
            <div className="flex items-baseline justify-between text-sm text-roast-600">
              <p>
                {loading ? (
                  "Henter priser …"
                ) : (
                  <>
                    <span className="font-semibold text-roast-800">{prices.length}</span> priser på {typeName}
                    {mode === "naer" && geo.position ? ` innen ${radius < 1000 ? `${radius} m` : `${radius / 1000} km`}` : ""}
                  </>
                )}
              </p>
              {!loading && cafes.length > 0 && <p className="text-xs">{cafes.length} kaféer i kartet</p>}
            </div>

            {error && (
              <div className="rounded-xl bg-rose-50 p-4 text-sm text-rose-900">
                {error}{" "}
                <button onClick={() => setReloadKey((k) => k + 1)} className="font-medium underline">
                  Prøv igjen
                </button>
              </div>
            )}

            {loading && prices.length === 0
              ? Array.from({ length: 4 }).map((_, i) => <div key={i} className="h-28 animate-pulse rounded-2xl bg-cream-100" />)
              : prices.map((p, i) => (
                  <PriceCard
                    key={p.id}
                    price={p}
                    rank={sort === "price" || sort === "price_per_100ml" ? i + 1 : undefined}
                    active={activeCafe === p.cafe_id}
                    onHover={setActiveCafe}
                    onReported={() => setReloadKey((k) => k + 1)}
                  />
                ))}

            {!loading && !error && prices.length === 0 && (mode === "by" || geo.position) && (
              <div className="rounded-2xl border border-dashed border-roast-300 bg-white p-6 text-center">
                <p className="font-display text-lg font-semibold text-roast-800">Ingen priser her ennå</p>
                <p className="mt-1 text-sm text-roast-600">
                  Vi viser bare priser vi har en kilde for. Har du kjøpt {typeName} nylig? Hjelp andre ved å registrere prisen.
                </p>
                <Link
                  href="/registrer"
                  className="mt-4 inline-block rounded-full bg-roast-700 px-4 py-2 text-sm font-medium text-white hover:bg-roast-800"
                >
                  Registrer en pris
                </Link>
              </div>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
