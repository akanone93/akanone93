-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What a read model needs to be filled, repaired and dated (RPT-005, RPT-006, RPT-008).

ALTER TABLE report.fact
    ADD COLUMN party_id text CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    ADD COLUMN detail text CHECK (detail ~ '^[a-z0-9_]{1,64}$'),
    ADD COLUMN live boolean NOT NULL DEFAULT true,
    ADD COLUMN changed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    ALTER COLUMN currency DROP NOT NULL,
    ALTER COLUMN amount DROP NOT NULL,
    -- A count has no amount; it is never a sum of zero.
    ADD CONSTRAINT fact_amount CHECK ((currency IS NULL) = (amount IS NULL));

-- A record moves forward. Only the rebuild, which runs as the owner of the table, may set the
-- same version again.
CREATE OR REPLACE FUNCTION report.guard_fact() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR NEW.data_set <> OLD.data_set OR NEW.record_key <> OLD.record_key
        OR NEW.version < OLD.version
        OR (NEW.version = OLD.version AND current_user <> (SELECT pg_get_userbyid(c.relowner)
            FROM pg_class c WHERE c.oid = TG_RELID)) THEN
        RAISE EXCEPTION 'a record only moves forward' USING ERRCODE = 'WC003';
    END IF;
    NEW.changed_at := clock_timestamp();
    RETURN NEW;
END $$;

CREATE TABLE report.data_set (
    code text PRIMARY KEY CHECK (code ~ '^[a-z][a-z0-9_]{0,63}$'),
    as_of timestamptz NOT NULL,
    rebuilt_at timestamptz,
    cause_id uuid NOT NULL
);
CREATE TABLE report.filled (
    data_set text NOT NULL CHECK (data_set ~ '^[a-z][a-z0-9_]{0,63}$'),
    day date NOT NULL,
    as_of timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (data_set, day)
);
-- The time up to which data is complete never goes back.
CREATE FUNCTION report.guard_as_of() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.as_of < OLD.as_of THEN
        RAISE EXCEPTION 'data does not become older' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER data_set_forward BEFORE UPDATE ON report.data_set
    FOR EACH ROW EXECUTE FUNCTION report.guard_as_of();
CREATE TRIGGER filled_forward BEFORE UPDATE ON report.filled
    FOR EACH ROW EXECUTE FUNCTION report.guard_as_of();
SELECT kit.keep('report.data_set', 'state');
SELECT kit.keep('report.filled', 'state');

-- One day of one data set, as the owner module has it now. A record that the owner no longer
-- has is left out, unless an event wrote it after the owner was read.
CREATE FUNCTION report.rebuild(p_set text, p_day date, p_started bigint, p_rows jsonb)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH given AS (
        SELECT g.record_key, g.version, g.category, g.currency, g.amount, g.party_id, g.detail
        FROM jsonb_to_recordset(p_rows) AS g (record_key text, version bigint, category text,
            currency text, amount bigint, party_id text, detail text)
    ), written AS (
        INSERT INTO report.fact AS f (data_set, record_key, version, business_date, category,
            currency, amount, party_id, detail)
        SELECT p_set, g.record_key, g.version, p_day, g.category, g.currency, g.amount,
            g.party_id, g.detail FROM given g
        ON CONFLICT (data_set, record_key) DO UPDATE SET version = excluded.version,
            business_date = excluded.business_date, category = excluded.category,
            currency = excluded.currency, amount = excluded.amount,
            party_id = excluded.party_id, detail = excluded.detail, live = true
        WHERE excluded.version >= f.version
        RETURNING 1
    ), gone AS (
        UPDATE report.fact f SET live = false
        WHERE f.data_set = p_set AND f.business_date = p_day AND f.live
            AND f.changed_at < timestamptz 'epoch' + p_started * interval '1 microsecond'
            AND NOT EXISTS (SELECT 1 FROM given g WHERE g.record_key = f.record_key)
        RETURNING 1
    )
    SELECT (SELECT count(*) FROM written) + (SELECT count(*) FROM gone);
$$;
GRANT EXECUTE ON FUNCTION report.rebuild(text, date, bigint, jsonb) TO report_write;
