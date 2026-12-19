-- Kaffekart Trondheim – initialt skjema
-- Kompatibelt med PostgreSQL 15+ (inkl. Supabase).

-- ---------------------------------------------------------------------------
-- Kaffetyper (referansetabell)
-- ---------------------------------------------------------------------------
CREATE TABLE coffee_types (
    code             TEXT PRIMARY KEY,
    name             TEXT NOT NULL,
    description      TEXT NOT NULL DEFAULT '',
    typical_size_ml  INTEGER,
    sort_order       INTEGER NOT NULL DEFAULT 0
);

INSERT INTO coffee_types (code, name, description, typical_size_ml, sort_order) VALUES
    ('svart_kaffe', 'Svart kaffe',  'Husets kaffe / dagens kaffe',           250, 1),
    ('filterkaffe', 'Filterkaffe',  'Traktet eller håndbrygget filterkaffe', 250, 2),
    ('espresso',    'Espresso',     'Enkel eller dobbel espresso',            30, 3),
    ('americano',   'Americano',    'Espresso fortynnet med varmt vann',     250, 4),
    ('cappuccino',  'Cappuccino',   'Espresso med dampet melk og skum',      200, 5),
    ('caffe_latte', 'Caffè latte',  'Espresso med mye dampet melk',          300, 6);

-- ---------------------------------------------------------------------------
-- Kaféer
-- ---------------------------------------------------------------------------
CREATE TABLE cafes (
    id               BIGSERIAL PRIMARY KEY,
    name             TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    address          TEXT,
    latitude         DOUBLE PRECISION NOT NULL CHECK (latitude BETWEEN -90 AND 90),
    longitude        DOUBLE PRECISION NOT NULL CHECK (longitude BETWEEN -180 AND 180),
    website          TEXT,
    neighborhood     TEXT,
    opening_hours    TEXT,
    osm_id           TEXT UNIQUE,          -- f.eks. "node/123456"
    google_place_id  TEXT UNIQUE,
    is_active        BOOLEAN NOT NULL DEFAULT TRUE,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_cafes_lat_lng      ON cafes (latitude, longitude);
CREATE INDEX idx_cafes_neighborhood ON cafes (neighborhood);
CREATE INDEX idx_cafes_name_lower   ON cafes (lower(name));

-- ---------------------------------------------------------------------------
-- Gjeldende kaffepriser (én rad per kafé + kaffetype + størrelse)
--
-- verification_status:
--   verified   – kontrollert manuelt av moderator
--   source     – hentet automatisk fra kaféens egen nettside/meny (lenke i source_url)
--   community  – bekreftet av minst to uavhengige brukerinnsendinger
--   unverified – én enkelt brukerinnsending, ikke bekreftet
--   disputed   – rapportert som feil av flere brukere
-- ---------------------------------------------------------------------------
CREATE TABLE coffee_prices (
    id                   BIGSERIAL PRIMARY KEY,
    cafe_id              BIGINT NOT NULL REFERENCES cafes (id) ON DELETE CASCADE,
    coffee_type          TEXT   NOT NULL REFERENCES coffee_types (code),
    price_nok            NUMERIC(8, 2) NOT NULL CHECK (price_nok > 0 AND price_nok < 1000),
    size_ml              INTEGER CHECK (size_ml IS NULL OR size_ml BETWEEN 10 AND 2000),
    source               TEXT NOT NULL CHECK (source IN ('website', 'menu', 'user', 'moderator')),
    source_url           TEXT,
    verification_status  TEXT NOT NULL DEFAULT 'unverified'
                         CHECK (verification_status IN ('verified', 'source', 'community', 'unverified', 'disputed')),
    report_count         INTEGER NOT NULL DEFAULT 0,
    last_updated         TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT uq_price_per_cafe_type_size UNIQUE NULLS NOT DISTINCT (cafe_id, coffee_type, size_ml)
);

CREATE INDEX idx_prices_type_price  ON coffee_prices (coffee_type, price_nok);
CREATE INDEX idx_prices_cafe        ON coffee_prices (cafe_id);
CREATE INDEX idx_prices_status      ON coffee_prices (verification_status);
CREATE INDEX idx_prices_updated     ON coffee_prices (last_updated DESC);

-- ---------------------------------------------------------------------------
-- Prishistorikk (fylles automatisk av trigger)
-- ---------------------------------------------------------------------------
CREATE TABLE price_history (
    id           BIGSERIAL PRIMARY KEY,
    cafe_id      BIGINT NOT NULL REFERENCES cafes (id) ON DELETE CASCADE,
    coffee_type  TEXT   NOT NULL REFERENCES coffee_types (code),
    price_nok    NUMERIC(8, 2) NOT NULL,
    size_ml      INTEGER,
    source       TEXT NOT NULL,
    recorded_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_history_cafe_type_time ON price_history (cafe_id, coffee_type, recorded_at DESC);
CREATE INDEX idx_history_type_time      ON price_history (coffee_type, recorded_at DESC);

CREATE OR REPLACE FUNCTION record_price_history() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.price_nok IS DISTINCT FROM OLD.price_nok THEN
        INSERT INTO price_history (cafe_id, coffee_type, price_nok, size_ml, source, recorded_at)
        VALUES (NEW.cafe_id, NEW.coffee_type, NEW.price_nok, NEW.size_ml, NEW.source, NEW.last_updated);
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_coffee_prices_history
AFTER INSERT OR UPDATE OF price_nok ON coffee_prices
FOR EACH ROW EXECUTE FUNCTION record_price_history();

-- ---------------------------------------------------------------------------
-- Brukerinnsendte priser
-- ---------------------------------------------------------------------------
CREATE TABLE price_submissions (
    id              BIGSERIAL PRIMARY KEY,
    cafe_id         BIGINT NOT NULL REFERENCES cafes (id) ON DELETE CASCADE,
    coffee_type     TEXT   NOT NULL REFERENCES coffee_types (code),
    price_nok       NUMERIC(8, 2) NOT NULL CHECK (price_nok > 0 AND price_nok < 1000),
    size_ml         INTEGER CHECK (size_ml IS NULL OR size_ml BETWEEN 10 AND 2000),
    source          TEXT NOT NULL DEFAULT 'user',      -- 'user' eller lenke til meny/bilde
    note            TEXT CHECK (note IS NULL OR char_length(note) <= 500),
    submitter_hash  TEXT NOT NULL,                     -- SHA-256 av IP + salt (aldri rå IP)
    status          TEXT NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending', 'accepted', 'approved', 'rejected')),
    submitted_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    reviewed_at     TIMESTAMPTZ
);

CREATE INDEX idx_submissions_status ON price_submissions (status, submitted_at DESC);
CREATE INDEX idx_submissions_match  ON price_submissions (cafe_id, coffee_type, submitted_at DESC);

-- ---------------------------------------------------------------------------
-- Rapporter om feil priser
-- ---------------------------------------------------------------------------
CREATE TABLE price_reports (
    id             BIGSERIAL PRIMARY KEY,
    price_id       BIGINT NOT NULL REFERENCES coffee_prices (id) ON DELETE CASCADE,
    reason         TEXT NOT NULL CHECK (reason IN ('wrong_price', 'wrong_size', 'not_available', 'cafe_closed', 'other')),
    comment        TEXT CHECK (comment IS NULL OR char_length(comment) <= 500),
    suggested_price_nok NUMERIC(8, 2) CHECK (suggested_price_nok IS NULL OR (suggested_price_nok > 0 AND suggested_price_nok < 1000)),
    reporter_hash  TEXT NOT NULL,
    status         TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved', 'dismissed')),
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT uq_one_report_per_reporter UNIQUE (price_id, reporter_hash)
);

CREATE INDEX idx_reports_price ON price_reports (price_id);

-- ---------------------------------------------------------------------------
-- Logg over kjøringer av datainnhenting
-- ---------------------------------------------------------------------------
CREATE TABLE collector_runs (
    id           BIGSERIAL PRIMARY KEY,
    collector    TEXT NOT NULL,
    started_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at  TIMESTAMPTZ,
    status       TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'ok', 'partial', 'failed', 'skipped')),
    items_found  INTEGER NOT NULL DEFAULT 0,
    items_saved  INTEGER NOT NULL DEFAULT 0,
    message      TEXT
);

CREATE INDEX idx_collector_runs_collector ON collector_runs (collector, started_at DESC);
