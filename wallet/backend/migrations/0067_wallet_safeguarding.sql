-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The proof that the money of customers is covered (WAL-050 to WAL-053, WAL-055; wallets.md §4.3).
-- The database computes every figure itself from the ledger and the stored statements, so the
-- module can neither state a figure nor change a proof.

CREATE TABLE wallet.proof (
    business_date date NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    version integer NOT NULL CHECK (version > 0),
    kind text NOT NULL CHECK (kind IN ('daily', 'start_of_day', 'on_demand')),
    result text NOT NULL CHECK (result IN ('covered', 'short', 'differs', 'incomplete')),
    statements bigint NOT NULL,
    on_its_way_in bigint NOT NULL CHECK (on_its_way_in >= 0),
    on_its_way_out bigint NOT NULL CHECK (on_its_way_out >= 0),
    cover bigint NOT NULL,
    interest_owed bigint NOT NULL CHECK (interest_owed >= 0),
    required bigint NOT NULL CHECK (required >= 0),
    own_money bigint NOT NULL,
    tolerance bigint NOT NULL,
    largest_unexplained bigint NOT NULL CHECK (largest_unexplained >= 0),
    accounts text NOT NULL,
    items text NOT NULL,
    missing text NOT NULL,
    made_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (currency, business_date, version),
    CONSTRAINT proof_cover_adds_up CHECK (cover = statements + on_its_way_in - on_its_way_out),
    CONSTRAINT proof_own_money_adds_up CHECK (own_money = cover - required),
    CONSTRAINT proof_interest_is_required CHECK (required >= interest_owed),
    -- `wallet.safeguardTolerance` is at most 0.001% of the required money.
    CONSTRAINT proof_tolerance_bounded CHECK (tolerance >= 0 AND tolerance <= required / 100000),
    CONSTRAINT proof_covered_is_covered CHECK (result <> 'covered'
        OR (own_money >= 0 AND cover >= required AND missing = '[]'
            AND largest_unexplained <= tolerance)),
    CONSTRAINT proof_short_is_short CHECK (result <> 'short' OR own_money < 0),
    CONSTRAINT proof_missing_is_incomplete CHECK ((result = 'incomplete') = (missing <> '[]'))
);
COMMENT ON TABLE wallet.proof IS 'Safeguarding proofs with their inputs. Never changed.';
CREATE INDEX proof_latest ON wallet.proof (currency, made_at DESC);
SELECT kit.keep('wallet.proof', 'history');

-- Makes one proof. A daily proof is of a closed day, from its closing balances and statements;
-- any other is of the open day, from present balances and the balances of the banks that the
-- caller has read (p_accounts first those that were read, p_bank their balances in that order).
-- The same inputs give the version that exists already. Outcomes: done, not_closed, bad_account.
CREATE FUNCTION wallet.prove(
    p_currency text, p_day date, p_kind text, p_accounts uuid[], p_bank bigint[],
    p_transit text[], p_transit_days integer[], p_tolerance_ppm integer,
    p_interest_ppm integer,
    OUT word text, OUT day text, OUT version integer, OUT fresh boolean)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    d date;
    made record;
    last wallet.proof%ROWTYPE;
BEGIN
    fresh := false;
    IF p_tolerance_ppm NOT BETWEEN 0 AND 10 OR p_interest_ppm NOT BETWEEN 0 AND 1000000
        OR p_kind NOT IN ('daily', 'start_of_day', 'on_demand')
        OR cardinality(p_transit) <> cardinality(p_transit_days)
        OR EXISTS (SELECT FROM unnest(p_transit) AS t(code)
            WHERE t.code NOT IN ('1100', '1110', '1120', '1200'))
        OR EXISTS (SELECT FROM unnest(p_transit_days) AS t(days) WHERE t.days NOT BETWEEN 0 AND 5)
    THEN
        RAISE EXCEPTION 'outside the range' USING ERRCODE = 'check_violation';
    END IF;
    -- One proof of a currency at a time.
    PERFORM pg_advisory_xact_lock(7364, hashtext(p_currency));
    IF p_kind = 'daily' THEN
        SELECT x.business_date INTO d FROM ledger.day AS x
            WHERE x.business_date = p_day AND x.state = 'closed';
    ELSE
        SELECT x.business_date INTO d FROM ledger.day AS x WHERE x.state = 'open';
    END IF;
    IF d IS NULL THEN
        word := 'not_closed';
        RETURN;
    END IF;
    day := d::text;
    IF cardinality(p_accounts) = 0 OR EXISTS (SELECT FROM unnest(p_accounts) AS u(id)
        WHERE NOT EXISTS (SELECT FROM ledger.account AS a
            WHERE a.id = u.id AND a.code = '1000' AND a.currency = p_currency))
    THEN
        word := 'bad_account';
        RETURN;
    END IF;
    -- Every figure comes from this one statement, so from one state of the database.
    WITH listed AS (
        SELECT DISTINCT ON (u.id) u.id, u.bank
        FROM unnest(p_accounts, CASE WHEN p_kind = 'daily' THEN '{}'::bigint[] ELSE p_bank END)
            AS u(id, bank)
        WHERE u.id IS NOT NULL ORDER BY u.id, u.bank
    ), stated AS (
        -- The latest version of the day, unless its opening is no longer the closing before it.
        SELECT l.id, l.bank, s.version AS statement_version, s.closing,
            s.content::jsonb AS content,
            p_kind = 'daily' AND (s.closing IS NULL
                OR (prior.closing IS NOT NULL AND prior.closing <> s.opening))
                OR p_kind <> 'daily' AND l.bank IS NULL AS gone
        FROM listed AS l
        LEFT JOIN LATERAL (SELECT t.version, t.opening, t.closing, t.content
            FROM wallet.statement AS t WHERE p_kind = 'daily' AND t.account_id = l.id
                AND t.business_date = d AND t.currency = p_currency
            ORDER BY t.version DESC LIMIT 1) AS s ON true
        LEFT JOIN LATERAL (SELECT t.closing FROM wallet.statement AS t
            WHERE t.account_id = l.id AND t.business_date < d
            ORDER BY t.business_date DESC, t.version DESC LIMIT 1) AS prior ON true
    ), item AS (
        SELECT s.id, i.value AS line, i.place,
            i.value ->> 'side' = 'WALLET_PROOF_SIDE_STATEMENT' AS of_statement,
            coalesce((i.value -> 'amount' ->> 'minorUnits')::bigint, 0) AS amount,
            i.value ? 'reference' AS named
        FROM stated AS s CROSS JOIN LATERAL jsonb_array_elements(
            coalesce(s.content -> 'items', '[]'::jsonb)) WITH ORDINALITY AS i(value, place)
        WHERE NOT s.gone
    ), seen AS (
        -- A proof with present balances has no items of its day. What the latest statement
        -- has shown of the money on its way in is still not counted again.
        SELECT coalesce(sum((i.value -> 'amount' ->> 'minorUnits')::bigint), 0) AS amount
        FROM listed AS l
        CROSS JOIN LATERAL (SELECT t.content FROM wallet.statement AS t
            WHERE p_kind <> 'daily' AND t.account_id = l.id AND t.business_date <= d
            ORDER BY t.business_date DESC, t.version DESC LIMIT 1) AS s
        CROSS JOIN LATERAL jsonb_array_elements(
            coalesce(s.content::jsonb -> 'items', '[]'::jsonb)) AS i(value)
        WHERE i.value ->> 'side' = 'WALLET_PROOF_SIDE_STATEMENT'
            AND (i.value -> 'amount' ->> 'minorUnits')::bigint > 0
    ), balance AS (
        -- Booked balances on the normal side, per account. A balance below zero counts for
        -- nothing: what one customer owes never lowers what is owed to the others.
        SELECT a.id, a.code, greatest(coalesce(CASE WHEN p_kind = 'daily' THEN (
                SELECT CASE a.normal_side WHEN 'debit' THEN b.booked_debit - b.booked_credit
                    ELSE b.booked_credit - b.booked_debit END
                FROM ledger.day_balance AS b
                WHERE b.account_id = a.id AND b.business_date <= d
                ORDER BY b.business_date DESC LIMIT 1)
            ELSE (SELECT n.booked FROM ledger.balance_now(a.id) AS n) END, 0), 0) AS booked
        FROM ledger.account AS a WHERE a.currency = p_currency AND a.code = ANY (p_transit
            || '{2000,2010,2020,2030,2050,2100,2110,2200,2210,2220,2300,2600,2400,2410,2420,2500,2510,2900}'::text[])
    ), transit AS (
        -- The newest part counts: what came in within the days of `wallet.safeguardCounting`.
        SELECT coalesce(sum(least(b.booked, young.amount)), 0) AS amount
        FROM balance AS b
        JOIN unnest(p_transit, p_transit_days) AS c(code, days) ON c.code = b.code
        CROSS JOIN LATERAL (SELECT coalesce(sum(l.amount), 0) AS amount FROM ledger.line AS l
            WHERE l.account_id = b.id AND l.side = 'debit'
                AND l.business_date > d - c.days AND l.business_date <= d) AS young
    ), figure AS (
        SELECT coalesce(sum(i.amount) FILTER (WHERE i.of_statement AND i.amount > 0), 0)
                AS shown_in,
            coalesce(sum(-i.amount) FILTER (WHERE NOT i.of_statement AND i.amount < 0), 0)
                AS not_shown_out
        FROM item AS i
    ), interest AS (
        -- Interest that the statements have shown, each item once.
        SELECT ceil(coalesce(sum(x.amount), 0) * p_interest_ppm / 1000000) AS owed
        FROM (
            SELECT DISTINCT l.id, i.value ->> 'itemDate' AS item_date,
                i.value ->> 'reference' AS reference,
                (i.value -> 'amount' ->> 'minorUnits')::bigint AS amount
            FROM listed AS l
            CROSS JOIN LATERAL (SELECT DISTINCT ON (t.business_date) t.content
                FROM wallet.statement AS t
                WHERE t.account_id = l.id AND t.business_date <= d
                ORDER BY t.business_date, t.version DESC) AS s
            CROSS JOIN LATERAL jsonb_array_elements(
                coalesce(s.content::jsonb -> 'items', '[]'::jsonb)) AS i(value)
            WHERE i.value ->> 'code' = 'interest'
                AND i.value ->> 'side' = 'WALLET_PROOF_SIDE_STATEMENT'
                AND (i.value -> 'amount' ->> 'minorUnits')::bigint > 0
        ) AS x
    ), bank AS (
        SELECT s.id, s.gone, coalesce(s.statement_version, 0) AS statement_version,
            coalesce(s.content ->> 'number', 'present_balance') AS number,
            coalesce(CASE WHEN p_kind = 'daily' THEN s.closing ELSE s.bank END, 0) AS held,
            own.booked AS ledger,
            CASE WHEN s.gone THEN 0 ELSE
                coalesce(CASE WHEN p_kind = 'daily' THEN s.closing ELSE s.bank END, 0)
                - own.booked - coalesce((SELECT sum(CASE WHEN i.of_statement THEN i.amount
                    ELSE -i.amount END) FROM item AS i WHERE i.id = s.id AND i.named), 0)
            END AS unexplained
        FROM stated AS s CROSS JOIN LATERAL (SELECT coalesce(CASE WHEN p_kind = 'daily' THEN (
                SELECT b.booked_debit - b.booked_credit FROM ledger.day_balance AS b
                WHERE b.account_id = s.id AND b.business_date <= d
                ORDER BY b.business_date DESC LIMIT 1)
            ELSE (SELECT n.booked FROM ledger.balance_now(s.id) AS n) END, 0) AS booked) AS own
    ), total AS (
        SELECT (SELECT coalesce(sum(b.held) FILTER (WHERE NOT b.gone), 0) FROM bank AS b)
                AS statements,
            greatest((SELECT t.amount FROM transit AS t) - f.shown_in
                - (SELECT x.amount FROM seen AS x), 0) AS way_in,
            (SELECT coalesce(sum(b.booked), 0) FROM balance AS b
                WHERE b.code IN ('2400', '2410', '2420', '2500', '2510', '2900'))
                + f.not_shown_out AS way_out,
            (SELECT i.owed FROM interest AS i) AS interest,
            (SELECT coalesce(sum(b.booked), 0) FROM balance AS b
                WHERE b.code IN ('2000', '2010', '2020', '2030', '2050', '2100', '2110', '2200',
                    '2210', '2220', '2300', '2600'))
                + (SELECT i.owed FROM interest AS i) AS required
        FROM figure AS f
    )
    SELECT t.statements::bigint AS statements, t.way_in::bigint AS way_in,
        t.way_out::bigint AS way_out,
        (t.statements + t.way_in - t.way_out)::bigint AS cover, t.interest::bigint AS interest,
        t.required::bigint AS required,
        (t.statements + t.way_in - t.way_out - t.required)::bigint AS own,
        div(t.required * p_tolerance_ppm, 1000000)::bigint AS tolerance,
        (SELECT coalesce(max(abs(b.unexplained)), 0)::bigint FROM bank AS b) AS largest,
        (SELECT coalesce(jsonb_agg(jsonb_build_array(b.id, b.number, b.statement_version, b.held,
            b.ledger, b.unexplained) ORDER BY b.id), '[]'::jsonb)::text
            FROM bank AS b WHERE NOT b.gone) AS accounts,
        (SELECT coalesce(jsonb_agg(i.line ORDER BY i.id, i.place), '[]'::jsonb)::text
            FROM item AS i) AS items,
        (SELECT coalesce(jsonb_agg(b.id ORDER BY b.id), '[]'::jsonb)::text
            FROM bank AS b WHERE b.gone) AS missing
    INTO made FROM total AS t;
    SELECT x.* INTO last FROM wallet.proof AS x
        WHERE x.currency = p_currency AND x.business_date = d ORDER BY x.version DESC LIMIT 1;
    word := 'done';
    IF last.kind = p_kind AND (last.statements, last.on_its_way_in, last.on_its_way_out,
            last.interest_owed, last.required, last.tolerance, last.accounts, last.items,
            last.missing)
        = (made.statements, made.way_in, made.way_out, made.interest, made.required,
            made.tolerance, made.accounts, made.items, made.missing)
    THEN
        version := last.version;
        RETURN;
    END IF;
    version := coalesce(last.version, 0) + 1;
    fresh := true;
    INSERT INTO wallet.proof (business_date, currency, version, kind, result, statements,
        on_its_way_in, on_its_way_out, cover, interest_owed, required, own_money, tolerance,
        largest_unexplained, accounts, items, missing)
    VALUES (d, p_currency, version, p_kind,
        CASE WHEN made.missing <> '[]' THEN 'incomplete'
            WHEN made.largest > made.tolerance THEN 'differs'
            WHEN made.own < 0 THEN 'short'
            ELSE 'covered' END,
        made.statements, made.way_in, made.way_out, made.cover, made.interest, made.required,
        made.own, made.tolerance, made.largest, made.accounts, made.items, made.missing);
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.proof FROM wallet_write;
REVOKE EXECUTE ON FUNCTION wallet.prove(
    text, date, text, uuid[], bigint[], text[], integer[], integer, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.prove(
    text, date, text, uuid[], bigint[], text[], integer[], integer, integer) TO wallet_write;
