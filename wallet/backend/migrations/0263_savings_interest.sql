-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Accrued interest with its history, one posting for each account and period, and the dates on
-- which customers were told of new terms. Accrued is counted in 10^-12 of the currency unit.

CREATE TABLE savings.interest_day (
    cause_id uuid NOT NULL,
    subject_id uuid NOT NULL,
    business_date date NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    balance bigint NOT NULL,
    decimals smallint NOT NULL CHECK (decimals BETWEEN 0 AND 12),
    terms_version integer NOT NULL,
    tier_code text NOT NULL,
    rate_ppm integer NOT NULL CHECK (rate_ppm BETWEEN 0 AND 1000000),
    accrued numeric(38, 0) NOT NULL CHECK (accrued >= 0),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (subject_id, business_date, revision)
);
SELECT kit.keep('savings.interest_day', 'history');

CREATE TABLE savings.interest_posting (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    subject_id uuid NOT NULL,
    period_key text NOT NULL,
    from_date date NOT NULL,
    to_date date NOT NULL CHECK (to_date >= from_date),
    gross bigint NOT NULL CHECK (gross > 0),
    tax bigint NOT NULL CHECK (tax >= 0),
    net bigint NOT NULL CHECK (net >= 0),
    correction boolean NOT NULL,
    state text NOT NULL DEFAULT 'claimed' CHECK (state IN ('claimed', 'done', 'refused')),
    movement_id uuid,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CHECK (gross = tax + net),
    CHECK ((state = 'done') = (movement_id IS NOT NULL))
);
CREATE UNIQUE INDEX posting_once ON savings.interest_posting (subject_id, period_key)
    WHERE state <> 'refused';
CREATE UNIQUE INDEX posting_unfinished ON savings.interest_posting (subject_id)
    WHERE state = 'claimed';
CREATE INDEX posting_subject ON savings.interest_posting (subject_id, to_date);
CREATE INDEX posting_open ON savings.interest_posting (created_at) WHERE state = 'claimed';
SELECT kit.keep('savings.interest_posting', 'state');

CREATE TABLE savings.rate_notice (
    cause_id uuid NOT NULL,
    product_code text NOT NULL,
    version integer NOT NULL,
    informed_on date NOT NULL,
    PRIMARY KEY (product_code, version)
);
SELECT kit.keep('savings.rate_notice', 'history');

-- A date is recorded once; a balance corrected later is a new revision beside the old one.
CREATE FUNCTION savings.note_days(p jsonb) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made bigint;
BEGIN
    INSERT INTO savings.interest_day (subject_id, business_date, revision, balance, decimals,
        terms_version, tier_code, rate_ppm, accrued)
    SELECT w.subject_id, w.business_date, coalesce(l.revision, 0) + 1, w.balance, w.decimals,
        w.terms_version, w.tier_code, w.rate_ppm, w.accrued
    FROM jsonb_to_recordset(p) AS w(subject_id uuid, business_date date, balance bigint,
        decimals smallint, terms_version integer, tier_code text, rate_ppm integer,
        accrued numeric)
    LEFT JOIN LATERAL (
        SELECT d.revision, d.balance FROM savings.interest_day AS d
        WHERE d.subject_id = w.subject_id AND d.business_date = w.business_date
        ORDER BY d.revision DESC LIMIT 1
    ) AS l ON true
    WHERE l.revision IS NULL OR l.balance <> w.balance
    ON CONFLICT DO NOTHING;
    GET DIAGNOSTICS made = ROW_COUNT;
    RETURN made;
END;
$$;

-- What has accrued up to a date, the latest revision of each day, and what was posted.
CREATE FUNCTION savings.interest_totals(p_subject uuid, p_to text) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object(
        'accrued', coalesce(sum(d.accrued), 0)::text,
        'from', min(d.business_date),
        'decimals', coalesce(max(d.decimals), 0),
        'posted', (SELECT coalesce(sum(o.gross), 0) FROM savings.interest_posting AS o
            WHERE o.subject_id = p_subject AND o.state <> 'refused'))::text
    FROM (
        SELECT DISTINCT ON (x.business_date) x.business_date, x.accrued, x.decimals
        FROM savings.interest_day AS x
        WHERE x.subject_id = p_subject AND x.business_date <= p_to::date
        ORDER BY x.business_date, x.revision DESC
    ) AS d;
$$;

-- CLAIMED, BUSY, DONE for a period that has its posting, OVER for more than has accrued.
CREATE FUNCTION savings.claim_posting(
    p_id uuid, p_subject uuid, p_period text, p_to text, p_gross bigint, p_tax bigint
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    totals jsonb;
    last savings.interest_posting;
BEGIN
    PERFORM pg_advisory_xact_lock(7329, hashtext(p_subject::text));
    IF EXISTS (SELECT 1 FROM savings.interest_posting AS o
        WHERE o.subject_id = p_subject AND o.state = 'claimed')
    THEN
        RETURN 'BUSY';
    END IF;
    IF EXISTS (SELECT 1 FROM savings.interest_posting AS o
        WHERE o.subject_id = p_subject AND o.period_key = p_period AND o.state = 'done')
    THEN
        RETURN 'DONE';
    END IF;
    totals := savings.interest_totals(p_subject, p_to)::jsonb;
    IF (totals->>'posted')::numeric + p_gross > ceil((totals->>'accrued')::numeric
        / power(10::numeric, 12 - (totals->>'decimals')::integer))
    THEN
        RETURN 'OVER';
    END IF;
    SELECT o.* INTO last FROM savings.interest_posting AS o
    WHERE o.subject_id = p_subject AND o.state = 'done' ORDER BY o.to_date DESC LIMIT 1;
    INSERT INTO savings.interest_posting (id, subject_id, period_key, from_date, to_date,
        gross, tax, net, correction)
    VALUES (p_id, p_subject, p_period,
        least(coalesce(last.to_date + 1, (totals->>'from')::date), p_to::date), p_to::date,
        p_gross, p_tax, p_gross - p_tax,
        EXISTS (SELECT 1 FROM savings.interest_day AS d WHERE d.subject_id = p_subject
            AND d.business_date <= last.to_date AND d.created_at > last.created_at));
    RETURN 'CLAIMED';
END;
$$;

CREATE FUNCTION savings.finish_posting(p_id uuid, p_movement uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE savings.interest_posting SET movement_id = p_movement,
        state = CASE WHEN p_movement IS NULL THEN 'refused' ELSE 'done' END
    WHERE id = p_id AND state = 'claimed';
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

CREATE FUNCTION savings.note_rate(p_product text, p_version bigint, p_today text)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO savings.rate_notice (product_code, version, informed_on)
    VALUES (p_product, p_version::integer, p_today::date)
    ON CONFLICT DO NOTHING;
    RETURN CASE WHEN FOUND THEN 'NEW' ELSE 'SAME' END;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON savings.interest_day, savings.interest_posting,
    savings.rate_notice FROM savings_write;
GRANT EXECUTE ON FUNCTION savings.note_days(jsonb), savings.interest_totals(uuid, text),
    savings.claim_posting(uuid, uuid, text, text, bigint, bigint),
    savings.finish_posting(uuid, uuid), savings.note_rate(text, bigint, text)
    TO savings_write;
GRANT EXECUTE ON FUNCTION savings.interest_totals(uuid, text) TO savings_read;
