"use client";

import { useEffect, useMemo } from "react";
import Link from "next/link";
import L from "leaflet";
import { Circle, MapContainer, Marker, Popup, TileLayer, useMap } from "react-leaflet";
import type { CafeSummary, Price } from "@/lib/api";
import { formatNok, formatSize } from "@/lib/format";
import { StatusBadge } from "./StatusBadge";

const TILE_URL = process.env.NEXT_PUBLIC_TILE_URL ?? "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
const TRONDHEIM: [number, number] = [63.4305, 10.3951];

export interface MapView {
  lat: number;
  lng: number;
  zoom: number;
}

function FlyTo({ view }: { view: MapView | null }) {
  const map = useMap();
  useEffect(() => {
    if (view) map.flyTo([view.lat, view.lng], view.zoom, { duration: 0.8 });
  }, [map, view]);
  return null;
}

function escapeHtml(s: string) {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

function priceIcon(label: string, classes: string) {
  return L.divIcon({
    className: `price-marker ${classes}`,
    html: `<div>${escapeHtml(label)}</div>`,
    iconSize: [0, 0],
    iconAnchor: [0, 0],
    popupAnchor: [0, -28],
  });
}

const dotIcon = L.divIcon({ className: "", html: '<div class="cafe-dot"></div>', iconSize: [10, 10], iconAnchor: [5, 5] });
const userIcon = L.divIcon({ className: "", html: '<div class="user-dot"></div>', iconSize: [16, 16], iconAnchor: [8, 8] });

export default function CafeMap({
  prices,
  cafes,
  view,
  user,
  radiusM,
  activeCafeId,
  onHover,
  className = "",
}: {
  prices: Price[];
  cafes: CafeSummary[];
  view: MapView | null;
  user?: { lat: number; lng: number } | null;
  radiusM?: number | null;
  activeCafeId?: number | null;
  onHover?: (id: number | null) => void;
  className?: string;
}) {
  // Én markør per kafé: den billigste prisen i utvalget.
  const byCafe = useMemo(() => {
    const m = new Map<number, Price>();
    for (const p of prices) {
      const cur = m.get(p.cafe_id);
      if (!cur || p.price_nok < cur.price_nok) m.set(p.cafe_id, p);
    }
    return m;
  }, [prices]);

  const cheapest = useMemo(() => {
    let min: Price | null = null;
    for (const p of byCafe.values()) if (!min || p.price_nok < min.price_nok) min = p;
    return min?.cafe_id ?? null;
  }, [byCafe]);

  const withoutPrice = useMemo(() => cafes.filter((c) => !byCafe.has(c.id)), [cafes, byCafe]);

  return (
    <MapContainer
      center={TRONDHEIM}
      zoom={14}
      scrollWheelZoom
      className={`h-full w-full ${className}`}
      attributionControl
    >
      <TileLayer
        url={TILE_URL}
        attribution='&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>-bidragsytere'
        maxZoom={19}
      />
      <FlyTo view={view} />

      {user && (
        <>
          <Marker position={[user.lat, user.lng]} icon={userIcon} interactive={false} />
          {radiusM ? (
            <Circle center={[user.lat, user.lng]} radius={radiusM} pathOptions={{ color: "#2563eb", weight: 1, fillOpacity: 0.04 }} />
          ) : null}
        </>
      )}

      {withoutPrice.map((c) => (
        <Marker key={`c${c.id}`} position={[c.latitude, c.longitude]} icon={dotIcon}>
          <Popup>
            <p className="font-semibold">{c.name}</p>
            <p className="mb-1 text-xs text-stone-500">{c.address ?? c.neighborhood}</p>
            <p className="text-xs">Ingen pris registrert for valgt kaffe.</p>
            <Link href={`/registrer?cafe=${c.id}`} className="mt-1 inline-block text-xs font-medium text-amber-800 underline">
              Registrer pris
            </Link>
          </Popup>
        </Marker>
      ))}

      {[...byCafe.values()].map((p) => {
        const classes = [
          p.cafe_id === cheapest ? "is-cheapest" : "",
          p.verification_status === "unverified" ? "is-unverified" : "",
          p.cafe_id === activeCafeId ? "is-active" : "",
        ].join(" ");
        return (
          <Marker
            key={`p${p.cafe_id}`}
            position={[p.latitude, p.longitude]}
            icon={priceIcon(formatNok(p.price_nok), classes)}
            zIndexOffset={p.cafe_id === activeCafeId ? 1000 : p.cafe_id === cheapest ? 500 : 0}
            eventHandlers={{ mouseover: () => onHover?.(p.cafe_id), mouseout: () => onHover?.(null) }}
          >
            <Popup>
              <p className="font-semibold">{p.cafe_name}</p>
              <p className="text-xs text-stone-500">{p.cafe_address ?? p.neighborhood}</p>
              <p className="my-1 text-base font-semibold">
                {p.coffee_type_name} {formatNok(p.price_nok)}
                {p.size_ml ? <span className="text-xs font-normal text-stone-500"> · {formatSize(p.size_ml)}</span> : null}
              </p>
              <StatusBadge status={p.verification_status} />
              <Link href={`/kafe/${p.cafe_id}`} className="mt-2 block text-xs font-medium text-amber-800 underline">
                Se alle priser
              </Link>
            </Popup>
          </Marker>
        );
      })}
    </MapContainer>
  );
}
