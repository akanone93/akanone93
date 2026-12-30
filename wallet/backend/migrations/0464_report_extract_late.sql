-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What arrives or changes after the extract of its day goes into the next one (RPT-060). A
-- changed record is taken back with its old values and counted again with the new ones, so that
-- the sum over all extracts is always that of the read model.

-- The records that no extract holds as they are now.
CREATE TABLE report.extract_waiting (
    data_set text NOT NULL,
    record_key text NOT NULL,
    business_date date NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (data_set, record_key)
);
CREATE INDEX extract_waiting_by_day ON report.extract_waiting (business_date);

-- What the extracts hold of a record.
CREATE TABLE report.extracted (
    data_set text NOT NULL,
    record_key text NOT NULL,
    business_date date NOT NULL,
    category text NOT NULL,
    currency text,
    amount bigint,
    counted boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (data_set, record_key)
);

-- Lines taken for the next extract, until its files are stored.
CREATE TABLE report.extract_line (
    n bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    data_set text NOT NULL,
    record_key text NOT NULL,
    party_id text,
    business_date date NOT NULL,
    category text NOT NULL,
    currency text,
    amount bigint,
    entry text NOT NULL CHECK (entry IN ('counted', 'taken_back')),
    cause_id uuid NOT NULL
);
CREATE INDEX extract_line_of_party ON report.extract_line (party_id) WHERE party_id IS NOT NULL;
SELECT kit.keep('report.extract_waiting', 'passing');
SELECT kit.keep('report.extracted', 'state');
SELECT kit.keep('report.extract_line', 'passing');
-- Only the functions below write them; the module removes the lines that its files hold.
REVOKE INSERT, UPDATE, DELETE ON report.extract_waiting FROM report_write;
REVOKE INSERT, UPDATE ON report.extracted FROM report_write;
REVOKE INSERT, UPDATE ON report.extract_line FROM report_write;

INSERT INTO report.extracted (data_set, record_key, business_date, category, currency, amount,
    counted, cause_id)
SELECT f.data_set, f.record_key, f.business_date, f.category, f.currency, f.amount, true,
    f.cause_id
FROM report.fact f
WHERE f.live AND f.data_set <> 'tax_residence'
    AND f.business_date <= (SELECT max(b.day) FROM report.warehouse_batch b);
INSERT INTO report.extract_waiting (data_set, record_key, business_date, cause_id)
SELECT f.data_set, f.record_key, f.business_date, f.cause_id
FROM report.fact f
WHERE f.live AND f.data_set <> 'tax_residence'
    AND NOT EXISTS (SELECT 1 FROM report.extracted e
        WHERE e.data_set = f.data_set AND e.record_key = f.record_key);

CREATE FUNCTION report.extract_waits() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO report.extract_waiting AS w (data_set, record_key, business_date)
    VALUES (NEW.data_set, NEW.record_key, NEW.business_date)
    ON CONFLICT (data_set, record_key) DO UPDATE SET business_date = excluded.business_date;
    RETURN NULL;
END $$;
CREATE TRIGGER fact_added AFTER INSERT ON report.fact
    FOR EACH ROW WHEN (NEW.data_set <> 'tax_residence') EXECUTE FUNCTION report.extract_waits();
CREATE TRIGGER fact_changed AFTER UPDATE ON report.fact
    FOR EACH ROW WHEN (NEW.data_set <> 'tax_residence'
        AND (NEW.business_date, NEW.category, NEW.currency, NEW.amount, NEW.live)
        IS DISTINCT FROM (OLD.business_date, OLD.category, OLD.currency, OLD.amount, OLD.live))
    EXECUTE FUNCTION report.extract_waits();

-- Takes up to p_most records of this day and earlier ones for the next extract and answers how
-- many it took. The table is locked first: every change of a record is then either wholly seen
-- here or waits for the extract after this one.
CREATE FUNCTION report.take_extract(p_day date, p_most integer) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    taken bigint;
BEGIN
    LOCK TABLE report.extract_waiting IN SHARE ROW EXCLUSIVE MODE;
    WITH chosen AS (
        SELECT w.data_set, w.record_key FROM report.extract_waiting w
        WHERE w.business_date <= p_day
        ORDER BY w.business_date LIMIT p_most
    ), gone AS (
        DELETE FROM report.extract_waiting w USING chosen c
        WHERE w.data_set = c.data_set AND w.record_key = c.record_key
        RETURNING w.data_set, w.record_key
    ), changed AS (
        SELECT f.data_set, f.record_key, f.party_id, f.business_date, f.category, f.currency,
            f.amount, f.live, coalesce(e.counted, false) AS counted,
            e.business_date AS old_date, e.category AS old_category,
            e.currency AS old_currency, e.amount AS old_amount
        FROM gone g
        JOIN report.fact f ON f.data_set = g.data_set AND f.record_key = g.record_key
        LEFT JOIN report.extracted e
            ON e.data_set = g.data_set AND e.record_key = g.record_key
        WHERE CASE WHEN f.live AND coalesce(e.counted, false)
            THEN (f.business_date, f.category, f.currency, f.amount)
                IS DISTINCT FROM (e.business_date, e.category, e.currency, e.amount)
            ELSE f.live OR coalesce(e.counted, false) END
    ), noted AS (
        INSERT INTO report.extracted AS e (data_set, record_key, business_date, category,
            currency, amount, counted)
        SELECT c.data_set, c.record_key, c.business_date, c.category, c.currency, c.amount,
            c.live FROM changed c
        ON CONFLICT (data_set, record_key) DO UPDATE SET
            business_date = excluded.business_date, category = excluded.category,
            currency = excluded.currency, amount = excluded.amount, counted = excluded.counted
    ), lines AS (
        INSERT INTO report.extract_line (data_set, record_key, party_id, business_date,
            category, currency, amount, entry)
        SELECT c.data_set, c.record_key, c.party_id, l.business_date, l.category, l.currency,
            l.amount, l.entry
        FROM changed c CROSS JOIN LATERAL (
            SELECT c.old_date, c.old_category, c.old_currency, -c.old_amount, 'taken_back', 1
            WHERE c.counted
            UNION ALL
            SELECT c.business_date, c.category, c.currency, c.amount, 'counted', 2
            WHERE c.live
        ) AS l (business_date, category, currency, amount, entry, place)
        ORDER BY c.data_set, c.record_key, l.place
    )
    SELECT count(*) INTO taken FROM gone;
    RETURN taken;
END $$;
GRANT EXECUTE ON FUNCTION report.take_extract(date, integer) TO report_write;

CREATE OR REPLACE FUNCTION report.erase(p_party text, p_digest bytea, p_pseudonym text, p_at bigint)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO report.erased (party_digest, pseudonym, erased_at)
    VALUES (p_digest, p_pseudonym, timestamptz 'epoch' + p_at * interval '1 millisecond')
    ON CONFLICT (party_digest) DO NOTHING;
    UPDATE report.fact f SET party_id = NULL,
        record_key = CASE WHEN f.data_set = 'tax_residence'
            THEN 'erased_' || replace(gen_random_uuid()::text, '-', '') ELSE f.record_key END,
        detail = CASE WHEN f.data_set = 'tax_residence' THEN NULL ELSE f.detail END,
        live = f.live AND f.data_set <> 'tax_residence'
    WHERE f.party_id = p_party;
    UPDATE report.extract_line l SET party_id = NULL WHERE l.party_id = p_party;
    WITH gone AS (
        DELETE FROM report.run_line l WHERE l.party_id = p_party RETURNING l.run_id
    )
    UPDATE report.run r SET state = CASE r.state WHEN 'ready' THEN 'expired'
        ELSE 'cancelled' END, lease_until = NULL
    WHERE r.id IN (SELECT g.run_id FROM gone g) AND r.state IN ('ready', 'running', 'queued')
        AND NOT EXISTS (SELECT 1 FROM report.submission s WHERE s.report_id = r.id);
    SELECT count(*) FROM report.erased e WHERE e.party_digest = p_digest;
$$;
