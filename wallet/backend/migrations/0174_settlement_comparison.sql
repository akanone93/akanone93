-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The comparison of three sides (settlement.md 4.6, 5.7 and 15.3). Each step of a run is one
-- transaction; `run.step` says which one is stored. The order of arrival changes nothing: a run
-- starts when its statements and movements are complete, and each choice is by content.
-- `given`: `at`, `due`, `dueCharged`, `rules`, `shift` (days), `tolerance`, `autoMax`, `profile`
-- (`plain`, `mirror` or `transit`), `booked` (the statements are of account 1000) and `accounts`
-- (whose statements the day needs).

-- The lines of the statements in force of a source that nothing has explained yet.
CREATE VIEW settlement.waiting_line WITH (security_invoker = true) AS
    SELECT l.*, s.source, s.account_id, s.kind, s.currency, s.business_date, s.id AS statement_id
    FROM settlement.statement_line AS l JOIN settlement.statement AS s ON s.row_id = l.statement_row
    WHERE l.result = 'open' AND s.complete AND s.state <> 'replaced';
GRANT SELECT ON settlement.waiting_line TO settlement_read, settlement_write;

-- Ties lines to movements: one match for each line.
CREATE FUNCTION settlement.tie(run bigint, rule text, line_statement bigint, line_position integer,
    crossings bigint[], difference bigint, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m bigint;
    told jsonb := '[]';
    x bigint;
    c settlement.crossing;
    movements text[] := '{}';
    ref text;
    at timestamptz := (given->>'at')::timestamptz;
BEGIN
    INSERT INTO settlement.match (run_row, rule, difference, first_signer, second_signer)
    VALUES (run, rule, difference, given->>'first', given->>'second') RETURNING row_id INTO m;
    UPDATE settlement.statement_line AS l SET result = 'matched', match_row = m
        WHERE l.statement_row = line_statement AND l.position = line_position
            AND l.result <> 'matched' RETURNING l.external_ref INTO STRICT ref;
    FOR c IN UPDATE settlement.crossing AS y SET result = 'matched', match_row = m,
        external_ref = COALESCE(y.external_ref, CASE WHEN cardinality(crossings) = 1 THEN ref END)
        WHERE y.row_id = ANY (crossings) AND y.result <> 'matched' RETURNING y.* LOOP
        movements := movements || c.movement_id;
        -- The line is the evidence for an outcome that nobody knew (STL-063).
        IF c.state = 'unknown' THEN
            PERFORM settlement.send('report', c.movement_id || '/' || c.side || '/seen',
                jsonb_build_object('movementId', c.movement_id, 'executed', true, 'evidence', ref), at);
        END IF;
        FOR x IN SELECT e.row_id FROM settlement.exception AS e WHERE e.crossing_row = c.row_id
            AND e.state = 'open' ORDER BY e.row_id LOOP
            told := told || settlement.end_exception(x, 'match', ARRAY[c.movement_id], at);
        END LOOP;
    END LOOP;
    FOR x IN SELECT e.row_id FROM settlement.exception AS e WHERE e.statement_row = line_statement
        AND e.position = line_position AND e.state = 'open' LOOP
        told := told || settlement.end_exception(x, 'match', movements, at);
    END LOOP;
    RETURN told;
END $$;

-- An exception about a line, a movement or both.
CREATE FUNCTION settlement.differs(kind text, l settlement.waiting_line, c settlement.crossing,
    amount bigint, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e settlement.exception;
    x bigint;
    told jsonb := '[]';
BEGIN
    e.kind := CASE WHEN kind NOT IN ('missing_outside', 'missing_inside', 'unknown_credit',
            'amount_differs') THEN kind
        WHEN given->>'profile' = 'mirror' THEN 'mirror_differs'
        WHEN given->>'profile' = 'transit' THEN 'transit_differs' ELSE kind END;
    e.source := COALESCE(l.source, c.source);
    e.business_date := COALESCE(l.business_date, c.business_date);
    e.amount := amount; e.currency := COALESCE(l.currency, c.expected_currency);
    e.account_id := COALESCE(l.account_id, c.account_id); e.movement_id := c.movement_id;
    e.crossing_row := c.row_id; e.counterparty := c.counterparty;
    e.statement_row := l.statement_row; e.position := l.position;
    -- Money left the customer and the payment did not arrive (STL-081).
    e.customer_charged := COALESCE(c.customer_paid AND c.side = 'debit' AND c.state = 'completed'
        AND kind = 'missing_outside', false);
    e.subject := CASE WHEN l.position IS NULL THEN 'movement/' || c.source || '/' || c.movement_id
        || '/' || c.side ELSE 'line/' || l.statement_id || '/' || l.position END;
    IF l.position IS NOT NULL THEN
        UPDATE settlement.statement_line AS y SET result = 'exception', match_row = NULL
            WHERE y.statement_row = l.statement_row AND y.position = l.position;
        -- What was open about the movement is now said by its line.
        FOR x IN SELECT y.row_id FROM settlement.exception AS y WHERE y.crossing_row = c.row_id
            AND y.statement_row IS NULL AND y.state = 'open' LOOP
            told := told || settlement.end_exception(x, 'statement', '{}', (given->>'at')::timestamptz);
        END LOOP;
    END IF;
    IF kind <> 'executed_twice' THEN
        UPDATE settlement.crossing AS y SET result = 'exception', match_row = NULL
            WHERE y.row_id = c.row_id AND y.result <> 'matched';
    END IF;
    RETURN told || settlement.open_exception(e, given);
END $$;

-- A line that takes back another one: both cancel each other out (STL-065).
CREATE FUNCTION settlement.cancel_out(r settlement.run, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    b settlement.waiting_line;
    f settlement.statement_line;
    c settlement.crossing;
    e settlement.exception;
    told jsonb := '[]';
BEGIN
    FOR b IN SELECT * FROM settlement.waiting_line AS l WHERE l.source = r.source
        AND l.reverses_entry_ref IS NOT NULL ORDER BY l.booked_at, l.external_ref, l.position LOOP
        f := NULL;
        SELECT l.* INTO f FROM settlement.statement AS s JOIN settlement.statement_line AS l
            ON l.statement_row = s.row_id AND l.external_ref = b.reverses_entry_ref
            WHERE s.source = b.source AND s.account_id = b.account_id AND s.complete
                AND s.state <> 'replaced' AND s.currency = b.currency AND l.side <> b.side
                AND l.amount = b.amount AND l.result <> 'cancelled_out'
            ORDER BY l.booked_at, l.statement_row, l.position LIMIT 1;
        CONTINUE WHEN f.position IS NULL;
        IF f.result = 'exception' THEN
            told := told || COALESCE((SELECT jsonb_agg(t.one) FROM settlement.exception AS x,
                jsonb_array_elements(settlement.end_exception(x.row_id, 'statement', '{}',
                    (given->>'at')::timestamptz)) AS t (one)
                WHERE x.statement_row = f.statement_row AND x.position = f.position
                    AND x.state = 'open'), '[]');
        ELSIF f.result = 'matched' THEN
            FOR c IN UPDATE settlement.crossing AS y SET result = 'exception', match_row = NULL
                WHERE y.match_row = f.match_row RETURNING y.* LOOP
                e := NULL;
                e.kind := 'contradicts_final'; e.source := b.source;
                e.business_date := b.business_date; e.amount := c.expected;
                e.currency := c.expected_currency; e.account_id := b.account_id;
                e.movement_id := c.movement_id; e.crossing_row := c.row_id;
                e.counterparty := c.counterparty; e.statement_row := b.statement_row;
                e.position := b.position;
                e.subject := 'back/' || b.statement_id || '/' || b.position || '/' || c.movement_id;
                told := told || settlement.open_exception(e, given);
            END LOOP;
            UPDATE settlement.match AS m SET ended_at = (given->>'at')::timestamptz
                WHERE m.row_id = f.match_row AND m.ended_at IS NULL;
        END IF;
        UPDATE settlement.statement_line AS l SET result = 'cancelled_out', match_row = NULL
            WHERE (l.statement_row, l.position) IN ((f.statement_row, f.position),
                (b.statement_row, b.position));
        -- What stood on 1900 or 2900 is cleared by the booking of its own day.
        IF f.result = 'exception' THEN PERFORM settlement.rebook(f.statement_row); END IF;
    END LOOP;
    RETURN told;
END $$;

-- What fits in every way, all at once: a day can have a million lines (STL-095).
CREATE FUNCTION settlement.tie_all(run bigint, rule text, line_statements bigint[],
    line_positions integer[], crossings bigint[]) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH good AS MATERIALIZED (SELECT t.*, uuidv7() AS id
        FROM unnest(line_statements, line_positions, crossings) AS t (statement_row, position, crossing)),
    made AS (INSERT INTO settlement.match (id, run_row, rule) SELECT g.id, run, rule FROM good AS g
        RETURNING id, row_id),
    lines AS (UPDATE settlement.statement_line AS l SET result = 'matched', match_row = m.row_id
        FROM good AS g JOIN made AS m USING (id)
        WHERE l.statement_row = g.statement_row AND l.position = g.position
        RETURNING g.crossing, m.row_id, l.external_ref)
    UPDATE settlement.crossing AS c SET result = 'matched', match_row = y.row_id,
        external_ref = COALESCE(c.external_ref, y.external_ref)
        FROM lines AS y WHERE c.row_id = y.crossing
$$;

-- Rules 1 to 3: a name that both sides know. What differs besides the name is an exception.
CREATE FUNCTION settlement.by_name(r settlement.run, rule integer, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p record;
    l settlement.waiting_line;
    c settlement.crossing;
    told jsonb := '[]';
    diff bigint;
    wanted record;
BEGIN
    WITH lines AS (SELECT w.*, CASE rule WHEN 1 THEN w.request_key WHEN 2 THEN w.movement_reference
            ELSE w.external_ref END AS name
        FROM settlement.waiting_line AS w WHERE w.source = r.source),
    alone AS (SELECT y.name, y.side, min(y.statement_row) AS statement_row, min(y.position) AS position,
            min(y.amount) AS amount, min(y.currency) AS currency, min(y.value_date) AS value_date
        FROM lines AS y WHERE y.name IS NOT NULL GROUP BY y.name, y.side HAVING count(*) = 1),
    moved AS (SELECT a.statement_row, a.position, min(y.row_id) AS crossing,
            bool_and(y.result = 'open' AND y.state = 'completed' AND y.expected = a.amount
                AND y.currency = a.currency AND abs(a.value_date - y.business_date)
                    <= (given->>'shift')::integer) AS fits
        FROM alone AS a JOIN settlement.crossing AS y ON y.source = r.source AND y.side = a.side
            AND CASE rule WHEN 1 THEN y.request_key = a.name WHEN 2 THEN y.reference = a.name
                ELSE y.external_ref = a.name END
        GROUP BY a.statement_row, a.position HAVING count(*) = 1)
    SELECT array_agg(m.statement_row ORDER BY m.statement_row, m.position) AS statements,
        array_agg(m.position ORDER BY m.statement_row, m.position) AS positions,
        array_agg(m.crossing ORDER BY m.statement_row, m.position) AS crossings
        INTO wanted FROM (SELECT * FROM moved AS y WHERE y.fits
            ORDER BY y.statement_row, y.position LIMIT 50000) AS m;
    PERFORM settlement.tie_all(r.row_id, rule::text, wanted.statements, wanted.positions,
        wanted.crossings);
    -- Nothing: a full part is stored, and the same rule goes on with the next one.
    IF cardinality(wanted.statements) = 50000 THEN RETURN NULL; END IF;
    FOR p IN WITH lines AS (SELECT w AS line, w.side, CASE rule WHEN 1 THEN w.request_key
                WHEN 2 THEN w.movement_reference ELSE w.external_ref END AS name,
                w.booked_at, w.external_ref, w.value_date, w.position
            FROM settlement.waiting_line AS w WHERE w.source = r.source),
        known AS (SELECT DISTINCT y.name, y.side FROM lines AS y WHERE y.name IS NOT NULL),
        moved AS (SELECT k.name, k.side, count(*) AS many, min(y.row_id) AS crossing
            FROM known AS k JOIN settlement.crossing AS y ON y.source = r.source AND y.side = k.side
                AND CASE rule WHEN 1 THEN y.request_key = k.name WHEN 2 THEN y.reference = k.name
                    ELSE y.external_ref = k.name END
            GROUP BY k.name, k.side)
        SELECT y.line, m.crossing, row_number() OVER (PARTITION BY y.name, y.side
            ORDER BY y.booked_at, y.external_ref, y.value_date, y.position) AS nth
        FROM lines AS y JOIN moved AS m ON m.name = y.name AND m.side = y.side AND m.many = 1
        ORDER BY y.booked_at, y.external_ref, y.position
    LOOP
        l := p.line;
        SELECT * INTO c FROM settlement.crossing AS y WHERE y.row_id = p.crossing FOR NO KEY UPDATE;
        IF c.result = 'matched' THEN
            told := told || settlement.differs('executed_twice', l, c, l.amount, given);
            CONTINUE;
        ELSIF c.result = 'exception' AND NOT EXISTS (SELECT FROM settlement.exception AS e
            WHERE e.crossing_row = c.row_id AND e.state = 'open') THEN
            -- People have decided about it, or are doing so: the line contradicts what they chose.
            told := told || settlement.differs('contradicts_final', l, c, l.amount, given);
            CONTINUE;
        ELSIF l.currency = c.currency THEN diff := l.amount - c.amount;
        ELSIF l.named_currency = c.currency THEN diff := l.named_amount - c.amount;
        ELSE
            told := told || settlement.differs('currency_differs', l, c, l.amount, given);
            CONTINUE;
        END IF;
        IF diff <> 0 THEN
            told := told || settlement.differs('amount_differs', l, c, abs(diff), given);
        ELSIF c.state = 'failed' THEN
            told := told || settlement.differs('contradicts_final', l, c, l.amount, given);
        ELSIF abs(l.value_date - c.business_date) > (given->>'shift')::integer THEN
            told := told || settlement.differs('date_differs', l, c, l.amount, given);
        ELSE
            -- The rate of the day can differ from the one that the ledger took (STL-066).
            told := told || settlement.tie(r.row_id, rule::text, l.statement_row, l.position,
                ARRAY[c.row_id], CASE WHEN l.currency = c.expected_currency
                    THEN l.amount - c.expected ELSE 0 END, given);
        END IF;
    END LOOP;
    RETURN told;
END $$;

-- Rules 4 and 6: equal content, and exactly one candidate on each side.
CREATE FUNCTION settlement.by_content(r settlement.run, rule integer, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p record;
    told jsonb := '[]';
BEGIN
    FOR p IN WITH pairs AS (SELECT w.statement_row, w.position, y.row_id AS crossing,
            count(*) OVER (PARTITION BY w.statement_row, w.position) AS movements,
            count(*) OVER (PARTITION BY y.row_id) AS lines
        FROM settlement.waiting_line AS w JOIN settlement.crossing AS y ON y.source = w.source
            AND y.side = w.side AND y.expected = w.amount AND y.expected_currency = w.currency
            AND y.state <> 'failed' AND abs(w.value_date - y.business_date) <= (given->>'shift')::integer
            AND (y.result = 'open' OR y.result = 'exception' AND EXISTS (
                SELECT FROM settlement.exception AS e WHERE e.crossing_row = y.row_id
                    AND e.state = 'open' AND e.statement_row IS NULL))
            AND CASE rule WHEN 4 THEN y.structured_reference = w.structured_reference
                ELSE y.account_id = w.account_id END
        WHERE w.source = r.source)
        SELECT * FROM pairs AS x WHERE x.movements = 1 AND x.lines = 1
            AND (rule = 4 OR (SELECT w.amount FROM settlement.statement_line AS w
                WHERE w.statement_row = x.statement_row AND w.position = x.position)
                <= (given->>'autoMax')::bigint)
        ORDER BY x.statement_row, x.position
    LOOP
        told := told || settlement.tie(r.row_id, rule::text, p.statement_row, p.position,
            ARRAY[p.crossing], 0, given);
    END LOOP;
    RETURN told;
END $$;

-- Rule 5: one line is the sum of known parts. A small difference is a cost, never left out.
CREATE FUNCTION settlement.by_sum(r settlement.run, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p record;
    l settlement.waiting_line;
    none settlement.crossing;
    told jsonb := '[]';
BEGIN
    FOR p IN WITH lines AS (SELECT w AS line, w.side, w.currency, x.name, w.statement_row, w.position,
                w.amount, count(*) OVER (PARTITION BY x.name, w.side, w.currency) AS lines
            FROM settlement.waiting_line AS w CROSS JOIN LATERAL (SELECT DISTINCT v.name
                FROM (VALUES (w.request_key), (w.external_ref), (w.structured_reference)) AS v (name)
                WHERE v.name IS NOT NULL) AS x WHERE w.source = r.source),
        parts AS (SELECT y.part_of AS name, y.side, y.expected_currency AS currency,
                sum(y.expected) AS total, array_agg(y.row_id ORDER BY y.row_id) AS crossings,
                bool_and(y.result = 'open' AND y.state <> 'failed') AS free
            FROM settlement.crossing AS y WHERE y.source = r.source
                AND y.part_of IN (SELECT z.name FROM lines AS z)
            GROUP BY y.part_of, y.side, y.expected_currency)
        SELECT z.line, z.amount - s.total AS diff, s.crossings FROM lines AS z JOIN parts AS s
            ON s.name = z.name AND s.side = z.side AND s.currency = z.currency
        WHERE z.lines = 1 AND s.free ORDER BY z.statement_row, z.position
    LOOP
        l := p.line;
        CONTINUE WHEN (SELECT y.result <> 'open' FROM settlement.statement_line AS y
            WHERE y.statement_row = l.statement_row AND y.position = l.position);
        IF abs(p.diff) <= (given->>'tolerance')::bigint THEN
            told := told || settlement.tie(r.row_id, '5', l.statement_row, l.position, p.crossings,
                p.diff::bigint, given);
        ELSE
            told := told || settlement.differs('amount_differs', l, none, abs(p.diff)::bigint, given);
            UPDATE settlement.crossing AS y SET result = 'exception'
                WHERE y.row_id = ANY (p.crossings);
        END IF;
    END LOOP;
    RETURN told;
END $$;

-- Whether statements in force without a gap cover the whole time of a payment (STL-063).
CREATE FUNCTION settlement.covered(c settlement.crossing, accounts jsonb) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_array_length(accounts) > 0 AND NOT EXISTS (
        SELECT FROM jsonb_array_elements_text(accounts) AS a (id)
        WHERE (c.account_id IS NULL OR c.account_id = a.id) AND NOT COALESCE((
            SELECT min(s.covers_from) <= c.sent_at AND max(s.covers_to) >= c.ends_at
                AND bool_and(s.follows OR s.covers_from <= c.sent_at)
            FROM settlement.statement AS s WHERE s.source = c.source AND s.account_id = a.id
                AND s.complete AND s.state <> 'replaced' AND s.covers_to > c.sent_at
                AND s.covers_from < c.ends_at), false))
$$;

-- What no rule has explained. At most 1,000 of each at once; true while there is more.
CREATE FUNCTION settlement.leftovers(r settlement.run, given jsonb, OUT told jsonb, OUT more boolean)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    l settlement.waiting_line;
    c settlement.crossing;
    no_line settlement.waiting_line;
    no_movement settlement.crossing;
    seen integer := 0;
    at timestamptz := (given->>'at')::timestamptz;
BEGIN
    told := '[]';
    FOR l IN SELECT * FROM settlement.waiting_line AS w WHERE w.source = r.source
        ORDER BY w.statement_row, w.position LIMIT 1000 LOOP
        seen := seen + 1;
        told := told || settlement.differs(CASE l.side WHEN 'debit' THEN 'missing_inside'
            ELSE 'unknown_credit' END, l, no_movement, l.amount, given);
    END LOOP;
    more := seen = 1000;
    seen := 0;
    FOR c IN SELECT * FROM settlement.crossing AS y WHERE y.source = r.source AND y.result = 'open'
        AND settlement.covered(y, given->'accounts')
        AND NOT (y.state = 'unknown' AND EXISTS (SELECT FROM settlement.errand AS e
            WHERE e.task = 'report' AND e.name = y.movement_id || '/' || y.side || '/absent'))
        ORDER BY y.ends_at, y.row_id LIMIT 1000 LOOP
        seen := seen + 1;
        IF c.state = 'completed' THEN
            told := told || settlement.differs('missing_outside', no_line, c, c.expected, given);
        ELSIF c.state = 'failed' THEN
            -- Nothing moved on either side.
            UPDATE settlement.crossing AS y SET result = 'cancelled_out' WHERE y.row_id = c.row_id;
        ELSE
            PERFORM settlement.send('report', c.movement_id || '/' || c.side || '/absent',
                jsonb_build_object('movementId', c.movement_id, 'executed', false, 'evidence', 'statement'), at);
        END IF;
    END LOOP;
    more := more OR seen = 1000;
END $$;
