"use client";

import { useEffect, useState } from "react";
import { api, type Status } from "@/lib/api";

export function Stats() {
  const [s, setS] = useState<Status | null>(null);
  useEffect(() => {
    api.status().then(setS).catch(() => {});
  }, []);
  const items = [
    { label: "kaféer i kartet", value: s?.cafes },
    { label: "registrerte priser", value: s?.prices },
    { label: "kaffetyper", value: 6 },
  ];
  return (
    <dl className="mt-6 flex flex-wrap gap-x-8 gap-y-3">
      {items.map((i) => (
        <div key={i.label}>
          <dt className="sr-only">{i.label}</dt>
          <dd className="text-sm text-roast-600">
            <span className="font-display text-2xl font-semibold text-roast-800">{i.value ?? "–"}</span> {i.label}
          </dd>
        </div>
      ))}
    </dl>
  );
}
