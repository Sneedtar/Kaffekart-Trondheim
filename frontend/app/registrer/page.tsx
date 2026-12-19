"use client";

import { Suspense, useEffect, useState } from "react";
import { useSearchParams } from "next/navigation";
import { api, type CafeSummary } from "@/lib/api";
import { SubmitPriceForm } from "@/components/SubmitPriceForm";

function RegisterInner() {
  const params = useSearchParams();
  const cafeId = Number(params.get("cafe"));
  const [cafe, setCafe] = useState<CafeSummary | null>(null);

  useEffect(() => {
    if (!cafeId) return;
    api
      .cafe(cafeId)
      .then(({ cafe: c }) =>
        setCafe({ ...c, price_count: 0, cheapest_price_nok: null, cheapest_coffee_type: null, distance_m: null }),
      )
      .catch(() => {});
  }, [cafeId]);

  return (
    <>
      {cafe && <p className="mb-3 text-sm text-roast-600">Registrerer pris for <strong>{cafe.name}</strong></p>}
      <SubmitPriceForm initialCafe={cafe} />
    </>
  );
}

export default function RegisterPage() {
  return (
    <div className="mx-auto max-w-xl px-4 py-10 sm:px-6">
      <h1 className="font-display text-3xl font-semibold tracking-tight text-roast-900 sm:text-4xl">Registrer en kaffepris</h1>
      <p className="mt-2 text-roast-600">
        Har du nettopp kjøpt kaffe? Del prisen, så blir kartet bedre for alle. Tar 20 sekunder.
      </p>
      <div className="mt-6">
        <Suspense fallback={<div className="h-96 animate-pulse rounded-2xl bg-cream-100" />}>
          <RegisterInner />
        </Suspense>
      </div>
    </div>
  );
}
