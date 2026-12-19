# Kaffekart Trondheim – API

Base-URL: `http://localhost:8080/api` (via frontend: `http://localhost:3000/api`).

Alle svar er JSON. Lister returneres som `{"data": [...], "meta": {...}}`, enkeltobjekter som `{"data": {...}}`.

## Feilformat

```json
{ "error": { "code": "validation_error", "message": "Ugyldig forespørsel",
             "details": [{ "field": "price_nok", "message": "Prisen må være mellom 5 og 200 kr" }] } }
```

| HTTP | `code` | Når |
|---|---|---|
| 400 | `bad_request` | Ugyldig JSON, query eller sti |
| 401 | `unauthorized` | Manglende/feil admin-token |
| 404 | `not_found` | Ressursen finnes ikke |
| 409 | `conflict` | Duplikat (samme innsending/rapport fra samme person) |
| 422 | `validation_error` | Feltvalidering feilet (`details` lister feltene) |
| 429 | `rate_limited` | For mange forespørsler (se `Retry-After`) |
| 500 | `internal_error` | Serverfeil (detaljer logges, sendes ikke ut) |

## Rate limiting

Per IP: 120 lesinger/min og 20 innsendinger+rapporter/time (konfigurerbart).

## Felles verdier

- `coffee_type`: `svart_kaffe`, `filterkaffe`, `espresso`, `americano`, `cappuccino`, `caffe_latte`
- `neighborhood`: `midtbyen`, `solsiden`, `bakklandet`, `ila`, `lademoen`, `gloshaugen`, `byasen`, `andre` (`sentrum` = hele byen)
- `verification_status`:
  - `verified` – kontrollert av moderator
  - `source` – hentet fra kaféens egen nettside/meny (`source_url` peker dit)
  - `community` – minst to uavhengige brukere har sendt inn samme pris (±0,50 kr)
  - `unverified` – én brukerinnsending
  - `disputed` – rapportert som feil; utelates fra rangeringer som standard

## Endepunkter

### `GET /api/cafes`
| Param | Beskrivelse |
|---|---|
| `q` | Søk i navn/adresse |
| `neighborhood` | Bydel |
| `coffee_type` | Begrens «billigste pris» til én type |
| `with_prices` | `true` = kun kaféer med pris |
| `limit` (1–200, std. 100), `offset` | Paginering |

Hvert element: `id, name, address, latitude, longitude, website, neighborhood, price_count, cheapest_price_nok, cheapest_coffee_type, distance_m`.

### `GET /api/cafes/nearby?lat=63.43&lng=10.395&radius_m=1500`
Kaféer innen radius (50–20000 m, std. 1500), sortert etter avstand. Støtter `coffee_type`, `with_prices`, `limit`.

### `GET /api/cafes/:id`
`{"data": {"cafe": {...}, "prices": [Price...]}}` – inkluderer omstridte priser.

### `GET /api/prices`
| Param | Beskrivelse |
|---|---|
| `coffee_type`, `size_ml`, `neighborhood`, `cafe_id` | Filtre |
| `status` | Kommaseparert, eller `all`. Standard: alt unntatt `disputed` |
| `lat`, `lng`, `max_distance_m` | Avstandsfilter |
| `max_price` | Maks pris |
| `sort` | `price` (std.), `price_per_100ml`, `distance` (krever lat/lng), `updated` |
| `limit` (1–200, std. 50), `offset` | Paginering |

**Price-objekt:**
```json
{ "id": 12, "cafe_id": 3, "cafe_name": "…", "cafe_address": "…", "neighborhood": "Bakklandet",
  "latitude": 63.429, "longitude": 10.404, "coffee_type": "cappuccino", "coffee_type_name": "Cappuccino",
  "price_nok": 48.0, "size_ml": 250, "price_per_100ml": 19.2, "source": "website",
  "source_url": "https://…/meny", "verification_status": "source", "report_count": 0,
  "last_updated": "2026-12-19T10:05:46Z", "distance_m": null }
```
`source`: `website`, `menu`, `user`, `moderator`.

### `GET /api/prices/cheapest`
Med `coffee_type`: topplisten (std. 10) for typen, én rad per kafé. Uten: de billigste (std. 3) for hver av de seks typene:
`{"data": [{"coffee_type": "...", "coffee_type_name": "...", "results": [Price...]}]}`.
Støtter samme filtre som `/api/prices`.

### `GET /api/prices/history`
- `cafe_id` (+ valgfri `coffee_type`): alle prisendringer for kaféen.
- Kun `coffee_type`: byomfattende snitt og laveste pris per dag (`day, avg_price_nok, min_price_nok, samples`).
- `days` (1–3650, std. 365).

Historikk skrives automatisk av en databasetrigger hver gang en pris endres.

### `GET /api/coffee-types`
Typene med `price_count`, `min_price_nok`, `avg_price_nok`.

### `GET /api/neighborhoods`, `GET /api/status`, `GET /api/health`
Bydeler med koordinater/antall kaféer; datastatus og siste kjøring per collector; helsesjekk.

### `POST /api/prices/submit`
```json
{ "cafe_id": 3, "coffee_type": "cappuccino", "price_nok": 48, "size_ml": 250,
  "source_url": "https://…", "note": "valgfritt, maks 500 tegn" }
```
Svar `201`:
```json
{ "data": { "submission_id": 7, "status": "accepted", "outcome": "published_unverified",
            "message": "…", "price_id": 12 } }
```
`outcome`:
- `published_unverified` – publisert som ubekreftet
- `published_community` – matchet en annen persons innsending → bekreftet av brukere
- `confirmed` – samme pris som en mer pålitelig kilde allerede har
- `pending_review` – avviker fra en pris med høyere tillit (`source`/`verified`); venter på moderator

En brukerinnsending overskriver aldri en pris med høyere tillit, med mindre den er over 180 dager gammel. Samme person kan sende inn samme vare én gang per døgn (409 ellers). IP lagres aldri – bare en saltet SHA-256-hash.

### `POST /api/prices/report`
```json
{ "price_id": 12, "reason": "wrong_price", "comment": "valgfritt", "suggested_price_nok": 52 }
```
`reason`: `wrong_price`, `wrong_size`, `not_available`, `cafe_closed`, `other`.
Prisen blir `disputed` etter 1 rapport (ubekreftet), 2 (community) eller 3 (source/verified) fra ulike personer.

### Moderator (krever `Authorization: Bearer $ADMIN_TOKEN`)
- `GET /api/admin/submissions?status=pending`
- `POST /api/admin/submissions/:id/approve` – publiserer som `verified`
- `POST /api/admin/submissions/:id/reject`
- `POST /api/admin/collect/:name` – start `osm`, `google`, `website` eller `submissions` nå

Eksempel:
```bash
curl -X POST -H "Authorization: Bearer $ADMIN_TOKEN" localhost:8080/api/admin/collect/osm
```
