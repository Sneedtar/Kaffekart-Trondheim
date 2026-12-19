"use client";

import { useEffect, useRef, useState } from "react";
import { api, ApiError, type Price } from "@/lib/api";
import { formatNok, REPORT_REASONS } from "@/lib/format";

export function ReportDialog({ price, onClose, onDone }: { price: Price; onClose: () => void; onDone?: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [reason, setReason] = useState("wrong_price");
  const [suggested, setSuggested] = useState("");
  const [comment, setComment] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; message: string } | null>(null);

  useEffect(() => {
    ref.current?.showModal();
  }, []);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    try {
      const s = suggested.trim() ? Number(suggested.replace(",", ".")) : null;
      const res = await api.reportPrice({
        price_id: price.id,
        reason,
        comment: comment.trim() || null,
        suggested_price_nok: s !== null && Number.isFinite(s) ? s : null,
      });
      setResult({ ok: true, message: res.message });
      onDone?.();
    } catch (err) {
      setResult({ ok: false, message: err instanceof ApiError ? err.message : "Noe gikk galt." });
    } finally {
      setBusy(false);
    }
  }

  return (
    <dialog
      ref={ref}
      onClose={onClose}
      onClick={(e) => e.target === ref.current && ref.current?.close()}
      className="m-auto w-[min(92vw,420px)] rounded-2xl bg-white p-0 shadow-2xl backdrop:bg-roast-900/40"
    >
      <form onSubmit={submit} className="space-y-4 p-5">
        <div>
          <h2 className="font-display text-xl font-semibold text-roast-800">Rapporter feil pris</h2>
          <p className="mt-1 text-sm text-roast-600">
            {price.coffee_type_name} hos {price.cafe_name} · {formatNok(price.price_nok)}
          </p>
        </div>

        {result ? (
          <p className={`rounded-xl p-3 text-sm ${result.ok ? "bg-emerald-50 text-emerald-900" : "bg-rose-50 text-rose-900"}`}>
            {result.message}
          </p>
        ) : (
          <>
            <fieldset className="space-y-1.5">
              <legend className="mb-1 text-sm font-medium text-roast-800">Hva er feil?</legend>
              {REPORT_REASONS.map((r) => (
                <label key={r.value} className="flex cursor-pointer items-center gap-2 text-sm text-roast-700">
                  <input
                    type="radio"
                    name="reason"
                    value={r.value}
                    checked={reason === r.value}
                    onChange={() => setReason(r.value)}
                    className="accent-roast-600"
                  />
                  {r.label}
                </label>
              ))}
            </fieldset>
            {reason === "wrong_price" && (
              <label className="block text-sm">
                <span className="font-medium text-roast-800">Riktig pris (valgfritt)</span>
                <input
                  inputMode="decimal"
                  value={suggested}
                  onChange={(e) => setSuggested(e.target.value)}
                  placeholder="f.eks. 49"
                  className="mt-1 w-full rounded-xl border border-cream-200 px-3 py-2 outline-none focus:border-roast-400"
                />
              </label>
            )}
            <label className="block text-sm">
              <span className="font-medium text-roast-800">Kommentar (valgfritt)</span>
              <textarea
                value={comment}
                maxLength={500}
                onChange={(e) => setComment(e.target.value)}
                rows={2}
                className="mt-1 w-full rounded-xl border border-cream-200 px-3 py-2 outline-none focus:border-roast-400"
              />
            </label>
          </>
        )}

        <div className="flex justify-end gap-2">
          <button type="button" onClick={() => ref.current?.close()} className="rounded-full px-4 py-2 text-sm text-roast-700 hover:bg-cream-100">
            {result ? "Lukk" : "Avbryt"}
          </button>
          {!result && (
            <button disabled={busy} className="rounded-full bg-roast-700 px-4 py-2 text-sm font-medium text-white disabled:opacity-50">
              {busy ? "Sender …" : "Send rapport"}
            </button>
          )}
        </div>
      </form>
    </dialog>
  );
}
