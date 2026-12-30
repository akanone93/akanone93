-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The report of cash above the threshold of the pack (RPT-061), and the yearly statement of
-- charges and interest for each customer (RPT-062).

-- One day of the report: who took part in cash on this day and reached the threshold with all
-- cash of the window that ends on it, in and out together. Cash in a currency without a
-- threshold is reported whole. Answers how many lines the day has.
CREATE FUNCTION report.fill_cash(p_day date, p_window integer, p_currencies text[],
    p_person bigint[], p_business bigint[], p_started bigint)
RETURNS bigint LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found jsonb;
BEGIN
    IF p_window NOT BETWEEN 1 AND 366 OR p_day IS NULL
        OR cardinality(p_currencies) <> cardinality(p_person)
        OR cardinality(p_currencies) <> cardinality(p_business)
    THEN
        RAISE EXCEPTION 'outside the range' USING ERRCODE = 'check_violation';
    END IF;
    WITH cash AS (
        SELECT f.party_id, f.currency, f.category, sum(f.amount)::bigint AS amount,
            bool_or(f.business_date = p_day) AS on_day
        FROM report.fact AS f
        WHERE f.data_set = 'cash' AND f.live AND f.party_id IS NOT NULL
            AND f.currency IS NOT NULL
            AND f.business_date BETWEEN p_day - (p_window - 1) AND p_day
        GROUP BY f.party_id, f.currency, f.category
    ), summed AS (
        SELECT c.*, sum(c.amount) OVER who AS whole, bool_or(c.on_day) OVER who AS took_part,
            bool_and(c.category LIKE 'business%') OVER who AS is_business
        FROM cash AS c WINDOW who AS (PARTITION BY c.party_id, c.currency)
    ), reached AS (
        SELECT s.* FROM summed AS s
        LEFT JOIN unnest(p_currencies, p_person, p_business) AS t(currency, person, business)
            ON t.currency = s.currency
        WHERE s.took_part
            AND s.whole >= coalesce(CASE WHEN s.is_business THEN t.business ELSE t.person END, 0)
    )
    SELECT coalesce(jsonb_agg(jsonb_build_object('record_key', concat(p_day, '_', r.n),
        'version', 1, 'category', r.category, 'currency', r.currency, 'amount', r.amount,
        'party_id', r.party_id)), '[]'::jsonb)
    INTO found
    FROM (SELECT x.*, row_number() OVER (ORDER BY x.party_id, x.currency, x.category) AS n
        FROM reached AS x) AS r;
    PERFORM report.rebuild('cash_transactions', p_day, p_started, found);
    RETURN jsonb_array_length(found);
END $$;
REVOKE EXECUTE ON FUNCTION report.fill_cash(
    date, integer, text[], bigint[], bigint[], bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION report.fill_cash(
    date, integer, text[], bigint[], bigint[], bigint) TO report_write;

CREATE INDEX fact_charges ON report.fact (party_id, business_date)
    WHERE data_set = 'customer_charges' AND live;

-- Whose statement of which year has left. Once written it stands, so that nobody gets two.
CREATE TABLE report.yearly_statement (
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    year integer NOT NULL CHECK (year BETWEEN 2000 AND 9999),
    sent_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (year, party_id)
);
SELECT kit.keep('report.yearly_statement', 'history');
