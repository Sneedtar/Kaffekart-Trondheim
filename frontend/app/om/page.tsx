import Link from "next/link";
import { STATUS_INFO } from "@/lib/format";
import { StatusBadge } from "@/components/StatusBadge";
import type { VerificationStatus } from "@/lib/api";

export const metadata = { title: "Om dataene – Kaffekart Trondheim" };

const SOURCES = [
  {
    name: "OpenStreetMap",
    text: "Alle kaféer, adresser og posisjoner hentes daglig fra OpenStreetMap via Overpass API. Mangler en kafé? Legg den til i OpenStreetMap, så dukker den opp her.",
  },
  {
    name: "Kaféenes egne nettsider",
    text: "Vi leser offentlige menyer på kaféenes egne nettsider én gang i døgnet, følger robots.txt og henter bare priser som kan tolkes entydig. Sosiale medier leses ikke.",
  },
  {
    name: "Brukerinnsendte priser",
    text: "Du kan registrere priser selv. Én innsending vises som ubekreftet; når en annen bruker sender inn samme pris, regnes den som bekreftet av brukere.",
  },
  {
    name: "Google Places (valgfritt)",
    text: "Hvis aktivert brukes Google kun til å koble kaféer til Googles ID. Vi lagrer ikke innhold fra Google.",
  },
];

export default function AboutPage() {
  return (
    <div className="mx-auto max-w-3xl px-4 py-10 sm:px-6">
      <h1 className="font-display text-4xl font-semibold tracking-tight text-roast-900">Om dataene</h1>
      <p className="mt-3 text-lg text-roast-600">
        Kaffekart Trondheim finner ikke på priser. Hver pris har en kilde, en dato og en verifiseringsstatus – så du selv kan
        vurdere hvor mye du stoler på den.
      </p>

      <h2 className="mt-10 font-display text-2xl font-semibold text-roast-800">Datakilder</h2>
      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        {SOURCES.map((s) => (
          <div key={s.name} className="rounded-2xl border border-cream-200 bg-white p-4">
            <p className="font-semibold text-roast-900">{s.name}</p>
            <p className="mt-1 text-sm text-roast-600">{s.text}</p>
          </div>
        ))}
      </div>

      <h2 className="mt-10 font-display text-2xl font-semibold text-roast-800">Verifiseringsstatus</h2>
      <ul className="mt-4 space-y-3">
        {(Object.keys(STATUS_INFO) as VerificationStatus[]).map((s) => (
          <li key={s} className="flex items-start gap-3">
            <StatusBadge status={s} />
            <span className="text-sm text-roast-700">{STATUS_INFO[s].description}</span>
          </li>
        ))}
      </ul>

      <h2 className="mt-10 font-display text-2xl font-semibold text-roast-800">Sammenligning</h2>
      <p className="mt-2 text-roast-700">
        Vi sammenligner samme kaffetype, og viser pris per 100 ml når størrelsen er kjent, slik at en stor latte og en liten latte kan
        sammenlignes rettferdig. Priser eldre enn et halvt år markeres med ⚠.
      </p>

      <p className="mt-10">
        <Link href="/registrer" className="rounded-full bg-roast-700 px-4 py-2 font-medium text-white">
          Registrer en pris
        </Link>
      </p>
    </div>
  );
}
