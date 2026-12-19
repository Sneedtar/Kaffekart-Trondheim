"use client";

import Link from "next/link";
import { useState } from "react";
import type { Price } from "@/lib/api";
import { ageInDays, formatDistance, formatNok, formatSize, relativeTime, SOURCE_LABEL } from "@/lib/format";
import { StatusBadge } from "./StatusBadge";
import { ReportDialog } from "./ReportDialog";

export function PriceCard({
  price,
  rank,
  active,
  onHover,
  onReported,
  showCafe = true,
}: {
  price: Price;
  rank?: number;
  active?: boolean;
  onHover?: (id: number | null) => void;
  onReported?: () => void;
  showCafe?: boolean;
}) {
  const [reporting, setReporting] = useState(false);
  const stale = ageInDays(price.last_updated) > 180;
  const size = formatSize(price.size_ml);
  const dist = formatDistance(price.distance_m);

  return (
    <article
      onMouseEnter={() => onHover?.(price.cafe_id)}
      onMouseLeave={() => onHover?.(null)}
      className={`group relative rounded-2xl border bg-white p-4 transition ${
        active ? "border-roast-300 shadow-md" : "border-cream-200 shadow-sm hover:border-roast-300/70 hover:shadow-md"
      }`}
    >
      <div className="flex items-start gap-3">
        {rank !== undefined && (
          <div
            className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-sm font-semibold ${
              rank === 1 ? "bg-amber-600 text-white" : "bg-cream-100 text-roast-600"
            }`}
            aria-label={`Plass ${rank}`}
          >
            {rank}
          </div>
        )}
        <div className="min-w-0 flex-1">
          {showCafe ? (
            <Link href={`/kafe/${price.cafe_id}`} className="block truncate font-semibold text-roast-900 hover:underline">
              {price.cafe_name}
            </Link>
          ) : (
            <p className="font-semibold text-roast-900">{price.coffee_type_name}</p>
          )}
          <p className="mt-0.5 truncate text-sm text-roast-600">
            {[showCafe ? price.coffee_type_name : null, size ?? (showCafe ? null : "Størrelse ikke oppgitt"), showCafe ? price.neighborhood : null, dist]
              .filter(Boolean)
              .join(" · ")}
          </p>
        </div>
        <div className="text-right">
          <p className="font-display text-2xl font-semibold leading-none text-roast-800">{formatNok(price.price_nok)}</p>
          <p className="mt-1 text-xs text-roast-500">
            {price.price_per_100ml !== null ? `${formatNok(price.price_per_100ml)} / 100 ml` : "Størrelse ukjent"}
          </p>
        </div>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-xs text-roast-500">
        <StatusBadge status={price.verification_status} />
        <span className={stale ? "font-medium text-amber-700" : ""} title={new Date(price.last_updated).toLocaleString("nb-NO")}>
          {stale ? "⚠ " : ""}Oppdatert {relativeTime(price.last_updated)}
        </span>
        <span>
          Kilde:{" "}
          {price.source_url ? (
            <a href={price.source_url} target="_blank" rel="noopener noreferrer nofollow" className="underline hover:text-roast-700">
              {SOURCE_LABEL[price.source] ?? price.source}
            </a>
          ) : (
            SOURCE_LABEL[price.source] ?? price.source
          )}
        </span>
        <button
          onClick={() => setReporting(true)}
          className="ml-auto rounded-full px-2 py-0.5 text-roast-500 underline-offset-2 hover:bg-cream-100 hover:text-roast-700 hover:underline"
        >
          Feil pris?
        </button>
      </div>

      {reporting && <ReportDialog price={price} onClose={() => setReporting(false)} onDone={onReported} />}
    </article>
  );
}
