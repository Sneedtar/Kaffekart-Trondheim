"use client";

import dynamic from "next/dynamic";

// Leaflet bruker `window`, så kartet lastes bare i nettleseren.
export const CafeMap = dynamic(() => import("./CafeMap"), {
  ssr: false,
  loading: () => (
    <div className="flex h-full w-full items-center justify-center bg-cream-100 text-sm text-roast-500">Laster kart …</div>
  ),
});

export type { MapView } from "./CafeMap";
