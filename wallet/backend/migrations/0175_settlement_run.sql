-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The run of a day, its booking, the orders that people sign, and positions (settlement.md 4.5,
-- 4.6, 5.5 to 5.8).

-- One movement that this module orders. `movement` gets it under its name, which never changes.
CREATE TABLE settlement.posting (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL UNIQUE CHECK (length(name) BETWEEN 1 AND 200),
    -- The run, the exception, the request or the item to which it belongs.
    belongs text NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('net_payment', 'supply', 'in_advance', 'cost',
        'income_withdrawal', 'settled', 'unclear', 'match', 'return', 'reversal', 'network_settlement',
        'network_cost', 'adjustment', 'dormancy_transfer')),
    side text NOT NULL CHECK (side IN ('debit', 'credit')),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    account_id text,
    counterparty text,
    destination_id text,
    movement text,
    statement_row bigint REFERENCES settlement.statement,
    first_signer text,
    second_signer text,
    signed_at timestamptz,
    state text NOT NULL DEFAULT 'prepared'
        CHECK (state IN ('prepared', 'signed', 'done', 'failed', 'dropped')),
    movement_id text CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    CHECK ((first_signer IS NULL) = (second_signer IS NULL) AND first_signer <> second_signer),
    -- Nothing moves without two people, except money that the law has judged (STL-094).
    CHECK (state NOT IN ('signed', 'done', 'failed') OR first_signer IS NOT NULL
        OR purpose = 'dormancy_transfer'),
    -- A movement under way has a name before it is done.
    CHECK (state <> 'done' OR movement_id IS NOT NULL),
    CHECK (movement_id IS NULL OR state IN ('signed', 'done', 'failed')),
    -- Money leaves to an outside party only to a registered account (STL-045).
    CHECK (purpose NOT IN ('net_payment', 'supply', 'in_advance', 'income_withdrawal')
        OR destination_id IS NOT NULL AND account_id IS NOT NULL)
);
SELECT kit.keep('settlement.posting', 'state');
CREATE INDEX posting_belongs ON settlement.posting (belongs, row_id);
CREATE INDEX posting_open ON settlement.posting (row_id) WHERE state = 'signed';
CREATE INDEX posting_party ON settlement.posting (counterparty, purpose) WHERE state = 'signed';
CREATE INDEX posting_statement ON settlement.posting (statement_row) WHERE statement_row IS NOT NULL;

CREATE FUNCTION settlement.guard_posting() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state IN ('done', 'failed', 'dropped') OR NEW.state = 'prepared'
        OR OLD.state = 'signed' AND NEW.state NOT IN ('signed', 'done', 'failed')
        OR OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id
        OR OLD.first_signer IS NOT NULL AND (OLD.first_signer, OLD.second_signer)
            IS DISTINCT FROM (NEW.first_signer, NEW.second_signer)
        OR to_jsonb(OLD) - '{cause_id,state,movement_id,first_signer,second_signer,signed_at}'::text[]
            <> to_jsonb(NEW) - '{cause_id,state,movement_id,first_signer,second_signer,signed_at}'::text[] THEN
        RAISE EXCEPTION 'an order does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON settlement.posting
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_posting();

CREATE FUNCTION settlement.posting_json(p settlement.posting) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('name', p.name, 'belongs', p.belongs,
        'purpose', p.purpose, 'side', p.side, 'amount', p.amount, 'currency', p.currency,
        'accountId', p.account_id, 'counterparty', p.counterparty, 'destinationId', p.destination_id,
        'movement', p.movement, 'first', p.first_signer, 'second', p.second_signer,
        'state', p.state, 'movementId', p.movement_id))
$$;

-- The booking of the day: account 1000 comes to the balance of the statement, line by line
-- explained, unclear or cost (STL-068). What an earlier version has booked is taken off.
CREATE FUNCTION settlement.prepare_bookings(r settlement.run) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s settlement.statement;
    b record;
    total numeric := 0;
BEGIN
    UPDATE settlement.posting AS p SET state = 'dropped' WHERE p.belongs = r.id
        AND p.state = 'prepared';
    FOR s IN SELECT * FROM settlement.statement AS y WHERE y.source = r.source
        AND y.business_date = r.business_date AND y.kind = 'account_statement' AND y.complete
        AND y.state <> 'replaced' AND y.follows ORDER BY y.account_id, y.row_id
    LOOP
        total := 0;
        FOR b IN WITH wanted AS (
            SELECT CASE WHEN l.result IN ('matched', 'cancelled_out') THEN 'settled'
                    ELSE 'unclear' END AS purpose,
                sum(CASE l.side WHEN 'credit' THEN 1 ELSE -1 END
                    * (l.amount - COALESCE(m.difference, 0))) AS net, l.side
            FROM settlement.statement_line AS l LEFT JOIN settlement.match AS m
                ON m.row_id = l.match_row WHERE l.statement_row = s.row_id GROUP BY 1, l.side
            UNION ALL SELECT 'cost', sum(CASE l.side WHEN 'credit' THEN 1 ELSE -1 END * m.difference),
                'debit' FROM settlement.statement_line AS l JOIN settlement.match AS m
                ON m.row_id = l.match_row WHERE l.statement_row = s.row_id),
        booked AS (SELECT p.purpose, sum(CASE p.side WHEN 'credit' THEN p.amount ELSE -p.amount END)
                AS net, p.side FROM settlement.posting AS p JOIN settlement.statement AS y
                ON y.row_id = p.statement_row
            WHERE (y.source, y.account_id, y.kind, y.number)
                = (s.source, s.account_id, s.kind, s.number) AND p.state IN ('signed', 'done')
            GROUP BY p.purpose, p.side)
        SELECT x.purpose, x.side, sum(x.net) AS net, sum(x.full_net) AS full_net
            FROM (SELECT w.purpose, w.side, w.net, w.net AS full_net FROM wanted AS w
                UNION ALL SELECT y.purpose, CASE y.purpose WHEN 'cost' THEN 'debit' ELSE y.side END,
                    -y.net, 0 FROM booked AS y) AS x
            GROUP BY x.purpose, x.side ORDER BY x.purpose, x.side
        LOOP
            total := total + COALESCE(b.full_net, 0);
            CONTINUE WHEN COALESCE(b.net, 0) = 0;
            INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, account_id,
                statement_row)
            VALUES (concat_ws('/', r.id, s.id, b.purpose, b.side, (SELECT count(*)
                FROM settlement.posting AS p WHERE p.belongs = r.id)), r.id, b.purpose,
                CASE WHEN b.net > 0 THEN 'credit' ELSE 'debit' END, abs(b.net)::bigint, s.currency,
                s.account_id, s.row_id);
        END LOOP;
        IF total <> s.closing - s.opening THEN PERFORM settlement.refuse('SPROF'); END IF;
        -- Once for each set of items that nothing explains.
        PERFORM settlement.send('put_statement', s.id || '/' || (SELECT md5(COALESCE(string_agg(
                l.position::text, ',' ORDER BY l.position), '')) FROM settlement.statement_line AS l
                WHERE l.statement_row = s.row_id AND l.result NOT IN ('matched', 'cancelled_out')),
            jsonb_build_object('statementId', s.id), 'epoch');
    END LOOP;
END $$;

-- A day that is finished is booked again after somebody or something has explained a line of it.
CREATE FUNCTION settlement.rebook(statement bigint) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r settlement.run;
BEGIN
    SELECT x.* INTO r FROM settlement.statement AS s JOIN settlement.run AS x
        ON x.source = s.source AND x.business_date = s.business_date
        WHERE s.row_id = statement AND x.state = 'finished' FOR NO KEY UPDATE OF x;
    -- Only a day that had a booking gets another one.
    IF EXISTS (SELECT FROM settlement.posting AS p WHERE p.belongs = r.id) THEN
        PERFORM settlement.prepare_bookings(r);
    END IF;
    UPDATE settlement.run AS x SET sums = settlement.sums(r) WHERE x.row_id = r.row_id;
END $$;

-- Numbers and sums of the lines of a day for each currency.
CREATE FUNCTION settlement.sums(r settlement.run) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_object_agg(g.word, g.sums)) FROM (
        SELECT v.word, (SELECT jsonb_agg(jsonb_build_object('count', x.many::text,
                'amount', settlement.money(x.currency, x.total)) ORDER BY x.currency)
            FROM (SELECT s.currency, count(*) AS many, sum(l.amount)::bigint AS total
                FROM settlement.statement AS s JOIN settlement.statement_line AS l
                    ON l.statement_row = s.row_id
                WHERE s.source = r.source AND s.business_date = r.business_date AND s.complete
                    AND s.state <> 'replaced' AND l.result = ANY (v.results)
                GROUP BY s.currency) AS x) AS sums
        FROM (VALUES ('matched', '{matched,cancelled_out}'::text[]), ('open', '{open}'),
            ('exceptions', '{exception}')) AS v (word, results)) AS g
$$;

-- The next step of a run. Whoever repeats it after a crash gets the next one that is not stored.
CREATE FUNCTION settlement.next_step(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r settlement.run;
    e settlement.exception;
    a text;
    told jsonb := '[]';
    more boolean := false;
    at timestamptz := (given->>'at')::timestamptz;
BEGIN
    -- One run of a source at a time: two never look for the same line.
    PERFORM pg_advisory_xact_lock(7372, hashtext((SELECT x.source FROM settlement.run AS x
        WHERE x.id = request->>'runId')));
    SELECT * INTO STRICT r FROM settlement.run AS x WHERE x.id = request->>'runId' FOR NO KEY UPDATE;
    IF r.state = 'finished' THEN
        RETURN QUERY SELECT jsonb_build_object('run', settlement.run_json(r)), told;
        RETURN;
    END IF;
    IF r.state = 'waiting' THEN
        -- Without its statements a day is not judged (STL-053).
        FOR a IN SELECT x.id FROM jsonb_array_elements_text(given->'accounts') AS x (id)
            WHERE NOT EXISTS (SELECT FROM settlement.statement AS s WHERE s.source = r.source
                AND s.account_id = x.id AND s.business_date = r.business_date AND s.complete)
            ORDER BY x.id LOOP
            more := true;
            CONTINUE WHEN at < (given->>'lateAt')::timestamptz;
            e.kind := 'statement_missing'; e.source := r.source; e.business_date := r.business_date;
            e.amount := 0; e.currency := given->>'currency'; e.account_id := a;
            e.subject := concat_ws('/', 'missing', r.source, a, r.business_date);
            told := told || settlement.open_exception(e, given);
        END LOOP;
        IF more OR NOT r.taken OR jsonb_array_length(given->'accounts') = 0 THEN
            RETURN QUERY SELECT jsonb_build_object('run', settlement.run_json(r)), told;
            RETURN;
        END IF;
        UPDATE settlement.run AS x SET state = 'running' WHERE x.row_id = r.row_id RETURNING * INTO r;
    END IF;
    IF r.step = 0 THEN told := told || settlement.cancel_out(r, given);
    ELSIF r.step <= 6 THEN
        IF given->'rules' @> to_jsonb(r.step) THEN
            told := told || CASE WHEN r.step <= 3 THEN settlement.by_name(r, r.step, given)
                WHEN r.step = 5 THEN settlement.by_sum(r, given)
                ELSE settlement.by_content(r, r.step, given) END;
            more := told IS NULL;
            told := COALESCE(told, '[]');
        END IF;
    ELSIF r.step = 7 THEN
        SELECT x.told, x.more INTO told, more FROM settlement.leftovers(r, given) AS x;
    ELSIF r.step = 8 THEN
        IF (given->>'booked')::boolean THEN PERFORM settlement.prepare_bookings(r); END IF;
    ELSE
        UPDATE settlement.statement AS s SET state = 'compared' WHERE s.source = r.source
            AND s.business_date = r.business_date AND s.complete AND s.state = 'received';
        UPDATE settlement.run AS x SET state = 'finished', sums = settlement.sums(r)
            WHERE x.row_id = r.row_id RETURNING * INTO r;
        RETURN QUERY SELECT jsonb_build_object('run', settlement.run_json(r)), told
            || jsonb_build_array(jsonb_build_object('type', 'reconciliationFinished', 'subject', r.id,
                'data', jsonb_build_object('runId', r.id, 'source', r.source,
                    'businessDate', r.business_date) || r.sums));
        RETURN;
    END IF;
    IF NOT more THEN
        UPDATE settlement.run AS x SET step = x.step + 1 WHERE x.row_id = r.row_id RETURNING * INTO r;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('run', settlement.run_json(r)), told;
END $$;
