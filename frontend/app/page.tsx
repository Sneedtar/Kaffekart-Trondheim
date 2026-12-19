import { Explorer } from "@/components/Explorer";
import { Stats } from "@/components/Stats";

export default function Home() {
  return (
    <div className="mx-auto max-w-7xl px-4 sm:px-6">
      <section className="relative overflow-hidden pb-8 pt-10 sm:pt-14">
        <div
          aria-hidden
          className="pointer-events-none absolute -right-24 -top-24 h-72 w-72 rounded-full bg-gradient-to-br from-roast-300/30 to-transparent blur-2xl"
        />
        <p className="text-sm font-medium uppercase tracking-[0.18em] text-roast-500">Kaffekart Trondheim</p>
        <h1 className="mt-3 max-w-3xl font-display text-4xl font-semibold leading-[1.05] tracking-tight text-roast-900 sm:text-6xl">
          Hvor finner du billigst kaffe i Trondheim?
        </h1>
        <p className="mt-4 max-w-xl text-lg text-roast-600">
          Finn byens beste kaffepriser – uten å betale mer enn nødvendig.
        </p>
        <Stats />
      </section>
      <Explorer />
    </div>
  );
}
