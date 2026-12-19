import type { Metadata, Viewport } from "next";
import Link from "next/link";
import "./globals.css";

export const metadata: Metadata = {
  title: "Kaffekart Trondheim – finn billigst kaffe i byen",
  description: "Finn byens beste kaffepriser – uten å betale mer enn nødvendig. Sammenlign priser på kaffe hos kaféer i Trondheim.",
  applicationName: "Kaffekart Trondheim",
};

export const viewport: Viewport = {
  themeColor: "#5a3419",
  width: "device-width",
  initialScale: 1,
};

function Logo() {
  return (
    <svg viewBox="0 0 32 32" className="h-8 w-8" aria-hidden>
      <circle cx="16" cy="16" r="15" fill="#5a3419" />
      <path d="M9 13h11v5a5 5 0 0 1-5 5h-1a5 5 0 0 1-5-5v-5Z" fill="#fdfbf7" />
      <path d="M20 14.5h1.5a2 2 0 0 1 0 4H20" stroke="#fdfbf7" strokeWidth="1.6" fill="none" />
      <path d="M13 8.5c0 1 1 1.3 1 2.3M16.5 8.5c0 1 1 1.3 1 2.3" stroke="#c9a27e" strokeWidth="1.4" strokeLinecap="round" fill="none" />
    </svg>
  );
}

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="nb">
      <body className="min-h-screen antialiased">
        <header className="sticky top-0 z-[1100] border-b border-cream-200/80 bg-cream-50/90 backdrop-blur">
          <div className="mx-auto flex h-14 max-w-7xl items-center justify-between px-4 sm:px-6">
            <Link href="/" className="flex items-center gap-2.5" aria-label="Kaffekart Trondheim – til forsiden">
              <Logo />
              <span className="font-display text-lg font-semibold tracking-tight text-roast-800">
                Kaffekart <span className="text-roast-500">Trondheim</span>
              </span>
            </Link>
            <nav className="flex items-center gap-1 text-sm font-medium">
              <Link href="/om" className="hidden rounded-full px-3 py-1.5 text-roast-700 hover:bg-cream-100 sm:block">
                Om dataene
              </Link>
              <Link
                href="/registrer"
                className="rounded-full bg-roast-700 px-3.5 py-1.5 text-cream-50 shadow-sm transition hover:bg-roast-800"
              >
                + Registrer pris
              </Link>
            </nav>
          </div>
        </header>
        <main>{children}</main>
        <footer className="mt-16 border-t border-cream-200 bg-cream-100/60">
          <div className="mx-auto flex max-w-7xl flex-col gap-2 px-4 py-8 text-sm text-roast-600 sm:flex-row sm:justify-between sm:px-6">
            <p>
              Kaffekart Trondheim · Kartdata ©{" "}
              <a className="underline" href="https://www.openstreetmap.org/copyright" target="_blank" rel="noreferrer">
                OpenStreetMap-bidragsytere
              </a>
            </p>
            <p>
              Priser kan ha endret seg. <Link href="/om" className="underline">Slik samler vi inn data</Link>
            </p>
          </div>
        </footer>
      </body>
    </html>
  );
}
