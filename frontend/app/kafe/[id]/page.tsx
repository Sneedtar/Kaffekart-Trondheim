"use client";

import Link from "next/link";
import { use, useCallback, useEffect, useMemo, useState } from "react";
import { api, ApiError, type Cafe, type CoffeeTypeCode, type HistoryPoint, type Price } from "@/lib/api";
import { formatSize } from "@/lib/format";
import { PriceCard } from "@/components/PriceCard";
import { PriceHistoryChart } from "@/components/PriceHistoryChart";
import { SubmitPriceForm } from "@/components/SubmitPriceForm";
import { CafeMap } from "@/components/MapLoader";

export default function CafePage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = use(params);
  const cafeId = Number(id);
  const [cafe, setCafe] = useState<Cafe | null>(null);
  const [prices, setPrices] = useState<Price[]>([]);
  const [history, setHistory] = useState<HistoryPoint[]>([]);
  const [historyType, setHistoryType] = useState<CoffeeTypeCode | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showForm, setShowForm] = useState(false);

  const load = useCallback(() => {
    api
      .cafe(cafeId)
      .then((d) => {
        setCafe(d.cafe);
        setPrices(d.prices);
        setHistoryType((t) => t ?? d.prices[0]?.coffee_type ?? null);
      })
      .catch((e) => setError(e instanceof ApiError && e.status === 404 ? "Fant ikke kaféen." : "Kunne ikke laste kaféen."));
    api.cafeHistory(cafeId).then(setHistory).catch(() => setHistory([]));
  }, [cafeId]);

  useEffect(() => {
    if (Number.isFinite(cafeId) && cafeId > 0) load();
    else setError("Ugyldig kafé.");
  }, [cafeId, load]);

  const typesWithHistory = useMemo(() => [...new Set(history.map((h) => h.coffee_type))], [history]);
  const chartPoints = useMemo(
    () =>
      history
        .filter((h) => h.coffee_type === historyType)
        .map((h) => ({ t: h.recorded_at, value: h.price_nok, label: formatSize(h.size_ml) ?? undefined })),
    [history, historyType],
  );
  const view = useMemo(() => (cafe ? { lat: cafe.latitude, lng: cafe.longitude, zoom: 17 } : null), [cafe]);
  const summary = cafe
    ? { ...cafe, price_count: prices.length, cheapest_price_nok: null, cheapest_coffee_type: null, distance_m: null }
    : null;

  if (error) {
    return (
      <div className="mx-auto max-w-3xl px-4 py-16 text-center">
        <p className="font-display text-2xl text-roast-800">{error}</p>
        <Link href="/" className="mt-4 inline-block underline">
          Tilbake til kartet
        </Link>
      </div>
    );
  }
  if (!cafe) {
    return <div className="mx-auto mt-10 h-64 max-w-5xl animate-pulse rounded-2xl bg-cream-100" />;
  }

  return (
    <div className="mx-auto max-w-5xl px-4 py-8 sm:px-6">
      <Link href="/" className="text-sm text-roast-600 hover:underline">
        ← Alle kaféer
      </Link>
      <div className="mt-4 grid gap-6 md:grid-cols-[1fr_320px]">
        <div>
          <p className="text-sm font-medium uppercase tracking-[0.16em] text-roast-500">{cafe.neighborhood}</p>
          <h1 className="mt-1 font-display text-4xl font-semibold tracking-tight text-roast-900">{cafe.name}</h1>
          <div className="mt-3 space-y-1 text-sm text-roast-700">
            {cafe.address && <p>{cafe.address}</p>}
            {cafe.opening_hours && <p className="text-roast-600">Åpningstider (OSM): {cafe.opening_hours}</p>}
            <p className="flex flex-wrap gap-x-4">
              {cafe.website && (
                <a href={cafe.website} target="_blank" rel="noopener noreferrer" className="underline">
                  Nettside
                </a>
              )}
              <a
                href={`https://www.openstreetmap.org/?mlat=${cafe.latitude}&mlon=${cafe.longitude}#map=18/${cafe.latitude}/${cafe.longitude}`}
                target="_blank"
                rel="noopener noreferrer"
                className="underline"
              >
                Vis i OpenStreetMap
              </a>
            </p>
          </div>
        </div>
        <div className="h-48 overflow-hidden rounded-2xl border border-cream-200">
          <CafeMap prices={prices} cafes={[]} view={view} />
        </div>
      </div>

      <section className="mt-10">
        <div className="mb-3 flex items-center justify-between">
          <h2 className="font-display text-2xl font-semibold text-roast-800">Kaffepriser</h2>
          <button
            onClick={() => setShowForm((s) => !s)}
            className="rounded-full bg-roast-700 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-roast-800"
          >
            {showForm ? "Lukk" : "+ Registrer pris"}
          </button>
        </div>
        {showForm && (
          <div className="mb-4">
            <SubmitPriceForm initialCafe={summary} onSubmitted={load} />
          </div>
        )}
        {prices.length === 0 ? (
          <p className="rounded-2xl border border-dashed border-roast-300 bg-white p-6 text-center text-sm text-roast-600">
            Ingen priser registrert for {cafe.name} ennå. Vet du hva kaffen koster?{" "}
            <button onClick={() => setShowForm(true)} className="font-medium underline">
              Registrer den
            </button>
            .
          </p>
        ) : (
          <div className="grid gap-3 sm:grid-cols-2">
            {prices.map((p) => (
              <PriceCard key={p.id} price={p} showCafe={false} onReported={load} />
            ))}
          </div>
        )}
      </section>

      <section className="mt-10">
        <h2 className="mb-3 font-display text-2xl font-semibold text-roast-800">Prisutvikling</h2>
        {typesWithHistory.length > 1 && (
          <div className="mb-3 flex flex-wrap gap-2">
            {typesWithHistory.map((t) => (
              <button
                key={t}
                onClick={() => setHistoryType(t)}
                className={`rounded-full px-3 py-1 text-sm ${historyType === t ? "bg-roast-700 text-white" : "bg-white ring-1 ring-cream-200"}`}
              >
                {prices.find((p) => p.coffee_type === t)?.coffee_type_name ?? t}
              </button>
            ))}
          </div>
        )}
        <div className="rounded-2xl border border-cream-200 bg-white p-4">
          <PriceHistoryChart points={chartPoints} />
        </div>
      </section>
    </div>
  );
}
