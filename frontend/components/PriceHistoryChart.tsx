"use client";

import { formatDate, formatNok } from "@/lib/format";

export interface ChartPoint {
  t: string; // ISO-dato
  value: number;
  label?: string;
}

/**
 * Enkel trappediagram for prisutvikling (prisen gjelder til neste endring).
 * Ren SVG – ingen tunge avhengigheter.
 */
export function PriceHistoryChart({ points, height = 160 }: { points: ChartPoint[]; height?: number }) {
  if (points.length === 0) {
    return <p className="rounded-xl bg-cream-100 p-4 text-sm text-roast-600">Ingen prishistorikk ennå.</p>;
  }
  const W = 600;
  const H = height;
  const pad = { l: 44, r: 16, t: 14, b: 26 };
  const now = Date.now();
  const times = points.map((p) => new Date(p.t).getTime());
  const t0 = Math.min(...times);
  const t1 = Math.max(now, ...times);
  const vals = points.map((p) => p.value);
  let vmin = Math.min(...vals);
  let vmax = Math.max(...vals);
  if (vmax - vmin < 4) {
    vmin -= 2;
    vmax += 2;
  }
  const x = (t: number) => pad.l + ((t - t0) / Math.max(1, t1 - t0)) * (W - pad.l - pad.r);
  const y = (v: number) => pad.t + (1 - (v - vmin) / (vmax - vmin)) * (H - pad.t - pad.b);

  let d = "";
  points.forEach((p, i) => {
    const px = x(times[i]);
    const py = y(p.value);
    d += i === 0 ? `M${px},${py}` : `H${px}V${py}`;
  });
  d += `H${x(t1)}`;

  const ticks = [vmin, (vmin + vmax) / 2, vmax];

  return (
    <figure>
      <svg viewBox={`0 0 ${W} ${H}`} className="h-auto max-h-56 w-full" role="img" aria-label="Prisutvikling">
        {ticks.map((v) => (
          <g key={v}>
            <line x1={pad.l} x2={W - pad.r} y1={y(v)} y2={y(v)} stroke="#efe5d3" />
            <text x={pad.l - 6} y={y(v) + 4} textAnchor="end" fontSize="10" fill="#8f5b34">
              {Math.round(v)}
            </text>
          </g>
        ))}
        <path d={d} fill="none" stroke="#744522" strokeWidth="2.5" strokeLinejoin="round" />
        {points.map((p, i) => (
          <circle key={i} cx={x(times[i])} cy={y(p.value)} r="4" fill="#fff" stroke="#744522" strokeWidth="2">
            <title>{`${formatDate(p.t)}: ${formatNok(p.value)}${p.label ? ` (${p.label})` : ""}`}</title>
          </circle>
        ))}
        <text x={pad.l} y={H - 6} fontSize="10" fill="#8f5b34">
          {formatDate(new Date(t0).toISOString())}
        </text>
        <text x={W - pad.r} y={H - 6} fontSize="10" fill="#8f5b34" textAnchor="end">
          I dag
        </text>
      </svg>
    </figure>
  );
}
