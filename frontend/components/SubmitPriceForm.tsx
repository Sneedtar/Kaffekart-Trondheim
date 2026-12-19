"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { api, ApiError, type CafeSummary, type CoffeeTypeCode, type SubmitResult } from "@/lib/api";

const TYPES: { code: CoffeeTypeCode; name: string }[] = [
  { code: "svart_kaffe", name: "Svart kaffe" },
  { code: "filterkaffe", name: "Filterkaffe" },
  { code: "espresso", name: "Espresso" },
  { code: "americano", name: "Americano" },
  { code: "cappuccino", name: "Cappuccino" },
  { code: "caffe_latte", name: "Caffè latte" },
];
const SIZES = [30, 60, 200, 250, 300, 350, 400, 500];

function CafePicker({ value, onChange }: { value: CafeSummary | null; onChange: (c: CafeSummary | null) => void }) {
  const [q, setQ] = useState("");
  const [results, setResults] = useState<CafeSummary[]>([]);
  const [open, setOpen] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (timer.current) clearTimeout(timer.current);
    if (q.trim().length < 2) {
      setResults([]);
      return;
    }
    timer.current = setTimeout(() => {
      api.cafes({ q: q.trim(), limit: 8 }).then(setResults).catch(() => setResults([]));
    }, 200);
  }, [q]);

  if (value) {
    return (
      <div className="flex items-center justify-between rounded-xl border border-roast-300 bg-cream-50 px-3 py-2.5">
        <div>
          <p className="font-medium text-roast-900">{value.name}</p>
          <p className="text-xs text-roast-600">{value.address ?? value.neighborhood}</p>
        </div>
        <button type="button" onClick={() => onChange(null)} className="text-sm text-roast-600 underline">
          Bytt
        </button>
      </div>
    );
  }
  return (
    <div className="relative">
      <input
        value={q}
        onChange={(e) => {
          setQ(e.target.value);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        placeholder="Søk etter kafé, f.eks. «Dromedar»"
        className="w-full rounded-xl border border-cream-200 bg-white px-3 py-2.5 outline-none focus:border-roast-400"
        aria-label="Kafé"
        autoComplete="off"
      />
      {open && results.length > 0 && (
        <ul className="absolute z-20 mt-1 max-h-72 w-full overflow-auto rounded-xl border border-cream-200 bg-white shadow-lg">
          {results.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => {
                  onChange(c);
                  setOpen(false);
                }}
                className="block w-full px-3 py-2 text-left hover:bg-cream-100"
              >
                <span className="font-medium text-roast-900">{c.name}</span>
                <span className="block text-xs text-roast-600">{c.address ?? c.neighborhood}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {open && q.trim().length >= 2 && results.length === 0 && (
        <p className="mt-1 text-xs text-roast-500">Ingen treff. Kaféer hentes fra OpenStreetMap og oppdateres daglig.</p>
      )}
    </div>
  );
}

export function SubmitPriceForm({ initialCafe, onSubmitted }: { initialCafe?: CafeSummary | null; onSubmitted?: () => void }) {
  const [cafe, setCafe] = useState<CafeSummary | null>(initialCafe ?? null);
  const [type, setType] = useState<CoffeeTypeCode>("svart_kaffe");
  const [price, setPrice] = useState("");
  const [size, setSize] = useState<string>("");
  const [sourceUrl, setSourceUrl] = useState("");
  const [note, setNote] = useState("");
  const [honeypot, setHoneypot] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
  const [result, setResult] = useState<SubmitResult | null>(null);

  useEffect(() => {
    if (initialCafe) setCafe(initialCafe);
  }, [initialCafe]);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setFieldErrors({});
    if (!cafe) return setError("Velg en kafé.");
    const p = Number(price.replace(",", "."));
    if (!Number.isFinite(p) || p <= 0) return setFieldErrors({ price_nok: "Skriv inn en gyldig pris." });
    setBusy(true);
    try {
      const res = await api.submitPrice({
        cafe_id: cafe.id,
        coffee_type: type,
        price_nok: p,
        size_ml: size ? Number(size) : null,
        source_url: sourceUrl.trim() || null,
        note: note.trim() || null,
        website: honeypot,
      });
      setResult(res);
      onSubmitted?.();
    } catch (err) {
      if (err instanceof ApiError) {
        setError(err.message);
        if (err.details) setFieldErrors(Object.fromEntries(err.details.map((d) => [d.field, d.message])));
      } else {
        setError("Noe gikk galt. Prøv igjen.");
      }
    } finally {
      setBusy(false);
    }
  }

  if (result) {
    const published = result.outcome.startsWith("published") || result.outcome === "confirmed";
    return (
      <div className="rounded-2xl border border-cream-200 bg-white p-6 text-center shadow-sm">
        <p className="text-4xl" aria-hidden>
          {published ? "☕" : "🕵️"}
        </p>
        <p className="mt-2 font-display text-xl font-semibold text-roast-800">{published ? "Takk!" : "Mottatt"}</p>
        <p className="mt-1 text-sm text-roast-600">{result.message}</p>
        <div className="mt-5 flex justify-center gap-2">
          {cafe && (
            <Link href={`/kafe/${cafe.id}`} className="rounded-full bg-roast-700 px-4 py-2 text-sm font-medium text-white">
              Se kaféen
            </Link>
          )}
          <button
            onClick={() => {
              setResult(null);
              setPrice("");
              setNote("");
            }}
            className="rounded-full px-4 py-2 text-sm font-medium text-roast-700 ring-1 ring-cream-200 hover:bg-cream-100"
          >
            Registrer en til
          </button>
        </div>
      </div>
    );
  }

  const input = "w-full rounded-xl border border-cream-200 bg-white px-3 py-2.5 outline-none focus:border-roast-400";
  const fe = (f: string) => fieldErrors[f] && <p className="mt-1 text-xs text-rose-700">{fieldErrors[f]}</p>;

  return (
    <form onSubmit={submit} className="space-y-5 rounded-2xl border border-cream-200 bg-white p-5 shadow-sm sm:p-6" noValidate>
      {!initialCafe && (
        <div>
          <label className="mb-1 block text-sm font-medium text-roast-800">Kafé</label>
          <CafePicker value={cafe} onChange={setCafe} />
          {fe("cafe_id")}
        </div>
      )}

      <div>
        <span className="mb-1.5 block text-sm font-medium text-roast-800">Kaffetype</span>
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
          {TYPES.map((t) => (
            <button
              type="button"
              key={t.code}
              onClick={() => setType(t.code)}
              aria-pressed={type === t.code}
              className={`rounded-xl px-3 py-2 text-sm font-medium ring-1 ring-inset transition ${
                type === t.code ? "bg-roast-700 text-white ring-roast-700" : "bg-white text-roast-700 ring-cream-200 hover:ring-roast-300"
              }`}
            >
              {t.name}
            </button>
          ))}
        </div>
        {fe("coffee_type")}
      </div>

      <div className="grid grid-cols-2 gap-3">
        <label className="block">
          <span className="mb-1 block text-sm font-medium text-roast-800">Pris (kr)</span>
          <input inputMode="decimal" value={price} onChange={(e) => setPrice(e.target.value)} placeholder="45" className={input} required />
          {fe("price_nok")}
        </label>
        <label className="block">
          <span className="mb-1 block text-sm font-medium text-roast-800">Størrelse</span>
          <select value={size} onChange={(e) => setSize(e.target.value)} className={input}>
            <option value="">Vet ikke</option>
            {SIZES.map((s) => (
              <option key={s} value={s}>
                {s} ml
              </option>
            ))}
          </select>
          {fe("size_ml")}
        </label>
      </div>

      <label className="block">
        <span className="mb-1 block text-sm font-medium text-roast-800">Lenke til meny (valgfritt)</span>
        <input type="url" value={sourceUrl} onChange={(e) => setSourceUrl(e.target.value)} placeholder="https://…" className={input} />
        {fe("source_url")}
      </label>

      <label className="block">
        <span className="mb-1 block text-sm font-medium text-roast-800">Kommentar (valgfritt)</span>
        <textarea value={note} onChange={(e) => setNote(e.target.value)} maxLength={500} rows={2} placeholder="F.eks. «studentpris» eller «inkl. påfyll»" className={input} />
        {fe("note")}
      </label>

      {/* Honeypot – skjult for mennesker */}
      <div aria-hidden className="absolute -left-[9999px] h-0 w-0 overflow-hidden">
        <label>
          Nettsted
          <input tabIndex={-1} autoComplete="off" value={honeypot} onChange={(e) => setHoneypot(e.target.value)} />
        </label>
      </div>

      {error && <p className="rounded-xl bg-rose-50 p-3 text-sm text-rose-900">{error}</p>}

      <button
        disabled={busy}
        className="w-full rounded-full bg-roast-700 px-4 py-3 font-medium text-white shadow-sm transition hover:bg-roast-800 disabled:opacity-50"
      >
        {busy ? "Sender …" : "Send inn pris"}
      </button>
      <p className="text-center text-xs text-roast-500">
        Nye priser merkes som ubekreftet til en annen bruker bekrefter dem. Vi lagrer ikke IP-adressen din, bare en anonym hash
        for å hindre misbruk.
      </p>
    </form>
  );
}
