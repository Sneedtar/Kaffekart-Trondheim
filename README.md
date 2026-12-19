# ☕ Kaffekart Trondheim

**Hvor finner du billigst kaffe i Trondheim?** Finn byens beste kaffepriser – uten å betale mer enn nødvendig.

Rust-backend (Axum, Tokio, SQLx, PostgreSQL) som henter kaféer fra OpenStreetMap, leser priser fra kaféenes egne nettsider og tar imot brukerinnsendte priser. Next.js-frontend med Leaflet-kart, prisrangering, filtrering, nærhetssøk og prisutvikling.

> **Ingen oppdiktede priser.** Databasen starter tom for priser. Hver pris har kilde, dato og verifiseringsstatus, og usikre priser merkes tydelig.

## Struktur

```
kaffekart/
├── backend/            Rust (Axum) – API, collectors, scheduler
│   ├── src/
│   │   ├── main.rs, lib.rs, config.rs
│   │   ├── api/         REST-endepunkter + feilformat-extractors
│   │   ├── collectors/  osm.rs, google.rs, website.rs, http.rs (rate limit/retry/robots/cache)
│   │   ├── database/    SQLx-spørringer
│   │   ├── models/      Domene- og API-typer
│   │   ├── services/    prislogikk, normalisering, geo, robots.txt, cache
│   │   ├── scheduler/   planlagte oppdateringer
│   │   ├── middleware/  rate limiting, klient-IP
│   │   └── errors/      AppError → JSON
│   ├── tests/           integrasjonstester mot ekte PostgreSQL
│   └── API.md           API-dokumentasjon
├── frontend/           Next.js 16, React 19, TypeScript, Tailwind 4, Leaflet
├── database/migrations SQL-migreringer (kjøres automatisk ved oppstart)
├── docker-compose.yml
└── .env.example
```

## Kom i gang (Docker)

```bash
cp .env.example .env        # sett SUBMISSION_SALT og gjerne ADMIN_TOKEN
docker compose up --build
```

- Frontend: http://localhost:3000
- API: http://localhost:8080/api/health

Ved første oppstart henter backenden kaféer fra OpenStreetMap og leser deretter nettsidene deres. Følg med i `docker compose logs -f backend`, eller se `GET /api/status`.

## Kom i gang (uten Docker)

Krever Rust ≥ 1.80, Node 22 og PostgreSQL ≥ 15.

```bash
createdb kaffekart
export DATABASE_URL=postgres://postgres:postgres@localhost:5432/kaffekart
export SUBMISSION_SALT=$(openssl rand -hex 32)

cd backend && cargo run --release          # migrerer databasen og starter på :8080
cd frontend && npm install && npm run dev  # :3000, videresender /api til :8080
```

`BACKEND_URL` styrer hvor frontenden videresender `/api` (standard `http://localhost:8080`).

### Supabase
Sett `DATABASE_URL` til Supabase-tilkoblingsstrengen (session pooler, port 5432). Migreringene er ren PostgreSQL 15 og kjøres automatisk. Ingen PostGIS kreves.

## Datakilder

| Collector | Kilde | Lagrer | Intervall |
|---|---|---|---|
| `osm` | OpenStreetMap / Overpass (`amenity=cafe` m.fl. i Trondheim) | Kaféer: navn, adresse, posisjon, nettside, åpningstider | 24 t |
| `google` | Google Places API (kun med `GOOGLE_PLACES_API_KEY`) | Kun `place_id` (i tråd med Googles lagringsvilkår) | 24 t |
| `website` | Kaféenes egne nettsider + menysider på samme domene | Priser med status `source` og lenke til siden | 24 t |
| brukere | `POST /api/prices/submit` | Priser med status `unverified` → `community` | – |
| `submissions` | Vedlikehold | Avviser ventende innsendinger > 60 dager | 10 min |

**God skikk innebygd:** robots.txt følges (inkl. `Crawl-delay`; utilgjengelig robots.txt ⇒ verten hoppes over), maks 4 sider per nettsted, min. 2 s mellom forespørsler til samme vert, kontrollert parallellitet (4), retry med exponential backoff + jitter som respekterer `Retry-After`, 1 times cache av sider, og sosiale medier/leveringsapper leses ikke. Sett en kontaktadresse i `COLLECTOR_USER_AGENT`.

**Prisnormalisering:** parseren gjenkjenner de seks kaffetypene og formater som `52,-`, `kr 52`, `52 kr`, `52 NOK`, `Cappuccino ...... 52`, størrelser i ml/cl/dl/l/oz og pris på linjen under varenavnet. Den forkaster tvetydige linjer (`45/55` uten størrelser), tillegg (`+5 kr havremelk`), kalde/smaksatte varianter, kaffebønner, klippekort og motstridende priser på samme nettsted. Heller ingen pris enn en feil pris.

**Tillitsregler:** `verified` > `source` > `community` > `unverified` > `disputed`. En kilde med lavere tillit overskriver aldri en med høyere, med mindre den eksisterende prisen er eldre enn 180 dager.

## Tester

```bash
cd backend
cargo test --lib                                   # 37 enhetstester (parser, robots, geo, rate limit …)
DATABASE_URL=postgres://… cargo test --test api     # 10 integrasjonstester (oppretter egne testdatabaser)
cargo clippy --all-targets                          # 0 advarsler

cd frontend
npm test            # formatering og query-bygging
npm run typecheck && npm run build
```

## Konfigurasjon

Se `.env.example`. Viktigste variabler:

| Variabel | Standard | Beskrivelse |
|---|---|---|
| `DATABASE_URL` | – (påkrevd) | PostgreSQL-tilkobling |
| `SUBMISSION_SALT` | tilfeldig ved oppstart | Salt for IP-hashing (sett fast verdi!) |
| `ADMIN_TOKEN` | av | Aktiverer `/api/admin/*` |
| `GOOGLE_PLACES_API_KEY` | av | Aktiverer Google-collector |
| `COLLECTORS_ENABLED` | `true` | Slå av all automatisk innhenting |
| `COLLECTOR_BBOX` | `63.38,10.30,63.45,10.48` | Område (sør,vest,nord,øst) |
| `TRUST_PROXY` | `false` | Bruk `X-Forwarded-For` (sett `true` bak Next.js/proxy) |
| `NEXT_PUBLIC_TILE_URL` | OSM-fliser | Kartfliser (bruk egen leverandør i produksjon) |
| `LOG_FORMAT` | tekst | `json` for strukturert logging |

## Moderering

```bash
curl -H "Authorization: Bearer $ADMIN_TOKEN" localhost:8080/api/admin/submissions
curl -X POST -H "Authorization: Bearer $ADMIN_TOKEN" localhost:8080/api/admin/submissions/7/approve
```

## Kjente begrensninger

- PDF- og bildemenyer tolkes ikke ennå (lenker til `.pdf` hoppes over).
- Mange kaféer publiserer ikke priser på nett – brukerinnsendinger er derfor en viktig kilde.
- OpenStreetMaps offentlige kartfliser og Overpass er ment for moderat bruk. Bruk egen flisleverandør ved mer trafikk.
