-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Orders that two people sign, the end of exceptions by people, positions and proposals, and what
-- the module reads (settlement.md 4.5, 5.5, 5.8 and 15.2).

CREATE FUNCTION settlement.postings(owner text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT COALESCE(jsonb_agg(settlement.posting_json(p) ORDER BY p.row_id), '[]')
    FROM settlement.posting AS p WHERE p.belongs = owner AND p.state NOT IN ('prepared', 'dropped')
$$;

-- An account from which money left without a movement pays nothing until two people have judged
-- the line (STL-085).
CREATE FUNCTION settlement.must_pay(account text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM settlement.exception AS e WHERE e.account_id = account
        AND e.kind = 'missing_inside' AND e.state <> 'resolved') THEN
        PERFORM settlement.refuse('S0018');
    END IF;
END $$;

-- One payment of `PayCounterparty`. `most` is the amount on which ledger and outside report agree,
-- or the own money of the last proof, made at `mostAt`.
CREATE FUNCTION settlement.sign_payment(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    sum bigint := (request->>'amount')::bigint;
    used numeric;
    p settlement.posting;
BEGIN
    PERFORM pg_advisory_xact_lock(7373, hashtext(concat_ws(' ', request->>'counterparty',
        request->>'purpose', request->>'currency')));
    SELECT * INTO p FROM settlement.posting AS x WHERE x.name = request->>'name';
    IF p.row_id IS NOT NULL THEN
        -- The same request again, after a try that ended half way.
        IF (p.purpose, p.amount, p.currency, p.account_id, p.counterparty, p.destination_id)
            IS DISTINCT FROM (request->>'purpose', sum, request->>'currency', request->>'accountId',
                request->>'counterparty', request->>'destinationId') THEN
            PERFORM settlement.refuse('S0007');
        END IF;
        RETURN QUERY SELECT settlement.postings(p.name), '[]'::jsonb;
        RETURN;
    END IF;
    IF sum <= 0 THEN PERFORM settlement.refuse('S0002'); END IF;
    PERFORM settlement.must_pay(request->>'accountId');
    IF given ? 'most' THEN
        SELECT COALESCE(sum(y.amount), 0) INTO used FROM settlement.posting AS y
            WHERE y.purpose = request->>'purpose' AND y.currency = request->>'currency'
                AND y.counterparty IS NOT DISTINCT FROM request->>'counterparty'
                AND (y.state = 'signed' OR y.state = 'done'
                    AND y.signed_at >= (given->>'mostAt')::timestamptz);
        IF used + sum > (given->>'most')::bigint THEN
            PERFORM settlement.refuse(CASE request->>'purpose' WHEN 'income_withdrawal'
                THEN 'S1263' ELSE 'S0002' END);
        END IF;
    END IF;
    INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, account_id,
        counterparty, destination_id, first_signer, second_signer, signed_at, state)
    VALUES (request->>'name', request->>'name', request->>'purpose', 'debit', sum,
        request->>'currency', request->>'accountId', request->>'counterparty',
        request->>'destinationId', given->>'first', given->>'second',
        (given->>'at')::timestamptz, 'signed');
    RETURN QUERY SELECT settlement.postings(request->>'name'), '[]'::jsonb;
END $$;

-- The booking of the day, signed once as a whole.
CREATE FUNCTION settlement.sign_booking(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r settlement.run;
BEGIN
    SELECT * INTO r FROM settlement.run AS x WHERE x.id = request->>'runId' FOR NO KEY UPDATE;
    IF r.row_id IS NULL THEN PERFORM settlement.refuse('S0004'); END IF;
    IF r.state <> 'finished' THEN PERFORM settlement.refuse('S1250'); END IF;
    -- Exactly what the two people saw, and not what a correction has made since.
    IF (SELECT COALESCE(sum(p.amount), 0) FROM settlement.posting AS p WHERE p.belongs = r.id
        AND p.state = 'prepared') <> (given->>'total')::numeric THEN
        PERFORM settlement.refuse('S1250');
    END IF;
    UPDATE settlement.posting AS p SET state = 'signed', first_signer = given->>'first',
        second_signer = given->>'second', signed_at = (given->>'at')::timestamptz
        WHERE p.belongs = r.id AND p.state = 'prepared';
    -- The same two people again get what they have signed.
    IF NOT FOUND AND NOT EXISTS (SELECT FROM settlement.posting AS p WHERE p.belongs = r.id
        AND (p.first_signer, p.second_signer) = (given->>'first', given->>'second')) THEN
        PERFORM settlement.refuse('S1251');
    END IF;
    RETURN QUERY SELECT settlement.postings(r.id), '[]'::jsonb;
END $$;

-- Unclaimed money, a claim or an estate: one transfer for each item (STL-094).
CREATE FUNCTION settlement.take_item(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    called text := 'dormancy/' || (request->>'itemId');
BEGIN
    INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, movement,
        signed_at, state)
    VALUES (called, called, 'dormancy_transfer', 'debit', (request->>'amount')::bigint,
        request->>'currency', request->>'itemId', (given->>'at')::timestamptz, 'signed')
    ON CONFLICT (name) DO NOTHING;
    RETURN QUERY SELECT settlement.postings(called), '[]'::jsonb;
END $$;

CREATE FUNCTION settlement.allowed(kind text) RETURNS text[]
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE kind WHEN 'missing_outside' THEN '{match,return,reversal}'
        WHEN 'missing_inside' THEN '{match,network_settlement,network_cost}'
        WHEN 'unknown_credit' THEN '{match,adjustment,network_settlement}'
        WHEN 'amount_differs' THEN '{network_cost,adjustment}'
        WHEN 'contradicts_final'
            THEN '{return,reversal,adjustment,network_settlement,network_cost}'
        WHEN 'executed_twice' THEN '{return,network_settlement,network_cost}'
        WHEN 'currency_differs' THEN '{match,network_cost}'
        WHEN 'date_differs' THEN '{match}'
        WHEN 'statement_changed' THEN '{reversal,adjustment,network_settlement}'
        WHEN 'batch_differs' THEN '{adjustment}'
        WHEN 'mirror_differs' THEN '{match,adjustment}'
        WHEN 'transit_differs' THEN '{match,adjustment}' ELSE '{}' END::text[]
$$;

-- What two people decide about a difference. A match acts at once; money moves with a posting, and
-- the exception ends when that is done.
CREATE FUNCTION settlement.resolve(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e settlement.exception;
    l settlement.waiting_line;
    c settlement.crossing;
    how text := request->>'resolution';
    papers text[] := ARRAY(SELECT jsonb_array_elements_text(request->'evidence'));
    told jsonb := '[]';
BEGIN
    SELECT * INTO e FROM settlement.exception AS x WHERE x.id = request->>'exceptionId' FOR UPDATE;
    -- The same decision again gets what became of it.
    IF e.state <> 'open' AND e.resolution = how AND e.evidence = papers
        AND (e.first_signer, e.second_signer) = (given->>'first', given->>'second') THEN
        RETURN QUERY SELECT jsonb_build_object('exception', settlement.exception_json(e),
            'postings', settlement.postings(e.id)), told;
        RETURN;
    END IF;
    IF e.row_id IS NULL THEN PERFORM settlement.refuse('S0004');
    ELSIF e.state <> 'open' THEN PERFORM settlement.refuse('S1261');
    ELSIF how <> ALL (settlement.allowed(e.kind)) THEN PERFORM settlement.refuse('S1259');
    ELSIF COALESCE(cardinality(papers), 0) = 0 THEN PERFORM settlement.refuse('S1260');
    END IF;
    UPDATE settlement.exception AS x SET evidence = papers, first_signer = given->>'first',
        second_signer = given->>'second', resolution = how,
        state = CASE how WHEN 'match' THEN 'open' ELSE 'proposed' END
        WHERE x.row_id = e.row_id RETURNING * INTO e;
    IF how = 'match' THEN
        SELECT y.*, s.source, s.account_id, s.kind, s.currency, s.business_date, s.id INTO l
            FROM settlement.statement_line AS y JOIN settlement.statement AS s
            ON s.row_id = y.statement_row WHERE s.state <> 'replaced' AND s.complete
            AND s.source = e.source AND y.result IN ('open', 'exception')
            AND y.position = COALESCE(e.position, (request->>'linePosition')::integer)
            AND CASE WHEN e.position IS NOT NULL THEN s.row_id = e.statement_row
                ELSE s.id = (request->>'lineStatementId')::uuid END;
        SELECT * INTO c FROM settlement.crossing AS y WHERE y.source = e.source AND y.side = l.side
            AND y.movement_id = COALESCE(e.movement_id, request->>'movementId')
            AND y.result IN ('open', 'exception') FOR NO KEY UPDATE;
        IF l.position IS NULL OR c.row_id IS NULL OR c.state = 'failed' OR NOT (
            l.currency = c.expected_currency AND l.amount = c.expected
            OR e.kind = 'currency_differs' AND request->'amount'->>'currencyCode' = c.currency
                AND (request->'amount'->>'minorUnits')::bigint = c.amount) THEN
            PERFORM settlement.refuse('S1259');
        END IF;
        told := settlement.tie(NULL, 'hand', l.statement_row, l.position, ARRAY[c.row_id],
            CASE WHEN l.currency = c.expected_currency THEN l.amount - c.expected ELSE 0 END, given);
        PERFORM settlement.rebook(l.statement_row);
    ELSE
        IF request ? 'amount' AND ((request->'amount'->>'currencyCode') <> e.currency
            OR COALESCE((request->'amount'->>'minorUnits')::bigint, 0) <> e.amount) OR e.amount = 0
            THEN PERFORM settlement.refuse('S0002');
        ELSIF how IN ('return', 'reversal') AND e.movement_id IS NULL THEN
            PERFORM settlement.refuse('S1259');
        END IF;
        INSERT INTO settlement.posting (name, belongs, purpose, side, amount, currency, account_id,
            counterparty, movement, first_signer, second_signer, signed_at, state)
        VALUES (e.id || '/' || (SELECT count(*) FROM settlement.posting AS p WHERE p.belongs = e.id),
            e.id, how, COALESCE((SELECT y.side FROM settlement.statement_line AS y
                WHERE y.statement_row = e.statement_row AND y.position = e.position),
                (SELECT y.side FROM settlement.crossing AS y WHERE y.row_id = e.crossing_row), 'debit'),
            e.amount, e.currency, e.account_id, e.counterparty, e.movement_id, given->>'first',
            given->>'second', (given->>'at')::timestamptz, 'signed');
    END IF;
    SELECT * INTO e FROM settlement.exception AS x WHERE x.row_id = e.row_id;
    RETURN QUERY SELECT jsonb_build_object('exception', settlement.exception_json(e), 'postings',
        settlement.postings(e.id)), told;
END $$;

-- What `movement` says about an order. Only a certain answer changes anything.
CREATE FUNCTION settlement.note_posting(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p settlement.posting;
    e settlement.exception;
    told jsonb := '[]';
BEGIN
    PERFORM pg_advisory_xact_lock(7373, hashtext(concat_ws(' ', request->>'counterparty',
        request->>'purpose', request->>'currency')));
    SELECT * INTO p FROM settlement.posting AS x WHERE x.name = request->>'name' FOR UPDATE;
    IF p.state = 'signed' AND (p.movement_id IS NULL OR request->>'state' <> 'signed'
        AND COALESCE(request->>'movementId', p.movement_id) = p.movement_id) THEN
        UPDATE settlement.posting AS x SET state = request->>'state',
            movement_id = COALESCE(x.movement_id, request->>'movementId') WHERE x.row_id = p.row_id RETURNING * INTO p;
        SELECT * INTO e FROM settlement.exception AS x WHERE x.id = p.belongs
            AND x.state = 'proposed' FOR UPDATE;
        IF e.row_id IS NOT NULL AND p.state = 'done' THEN
            told := settlement.end_exception(e.row_id, e.resolution, ARRAY[p.movement_id],
                (given->>'at')::timestamptz);
        ELSIF e.row_id IS NOT NULL AND p.state = 'failed' THEN
            UPDATE settlement.exception AS x SET state = 'open', resolution = NULL,
                first_signer = NULL, second_signer = NULL WHERE x.row_id = e.row_id;
        END IF;
    END IF;
    RETURN QUERY SELECT settlement.posting_json(p), told;
END $$;

CREATE TABLE settlement.position (
    cause_id uuid NOT NULL,
    counterparty text NOT NULL CHECK (counterparty ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    owed_to_us bigint NOT NULL CHECK (owed_to_us >= 0),
    owed_by_us bigint NOT NULL CHECK (owed_by_us >= 0),
    in_flight bigint NOT NULL CHECK (in_flight >= 0),
    exposure bigint NOT NULL,
    cap bigint NOT NULL CHECK (cap >= 0),
    -- Newer facts replace older ones and never the other way.
    seen bigint NOT NULL,
    state text NOT NULL CHECK (state IN ('normal', 'warned', 'cut_off')),
    changed_at timestamptz NOT NULL,
    PRIMARY KEY (counterparty, currency),
    CHECK (exposure = greatest(owed_to_us - owed_by_us + in_flight, 0)),
    CHECK (exposure < cap OR state = 'cut_off')
);
SELECT kit.keep('settlement.position', 'state');

CREATE FUNCTION settlement.position_json(p settlement.position) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('counterparty', p.counterparty, 'currency', p.currency,
        'owedToUs', settlement.money(p.currency, p.owed_to_us),
        'owedByUs', settlement.money(p.currency, p.owed_by_us),
        'inFlight', settlement.money(p.currency, p.in_flight),
        'exposure', settlement.money(p.currency, p.exposure),
        'cap', settlement.money(p.currency, p.cap),
        'state', 'SETTLEMENT_POSITION_STATE_' || upper(p.state),
        'changedAt', settlement.instant(p.changed_at))
$$;

-- `given`: the shares `first` and `second` in millionths, and the day.
CREATE FUNCTION settlement.note_position(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p settlement.position;
    old text;
    e bigint := greatest((request->>'owedToUs')::bigint - (request->>'owedByUs')::bigint
        + (request->>'inFlight')::bigint, 0);
    top bigint := (request->>'cap')::bigint;
    warned boolean := e::numeric * 1000000 >= top::numeric * (given->>'first')::bigint;
    now_is text;
    at timestamptz := (given->>'at')::timestamptz;
BEGIN
    INSERT INTO settlement.position (counterparty, currency, owed_to_us, owed_by_us, in_flight,
        exposure, cap, seen, state, changed_at)
    VALUES (request->>'counterparty', request->>'currency', 0, 0, 0, 0, greatest(top, 1), -1,
        'normal', at) ON CONFLICT DO NOTHING;
    SELECT * INTO p FROM settlement.position AS x WHERE x.counterparty = request->>'counterparty'
        AND x.currency = request->>'currency' FOR NO KEY UPDATE;
    IF p.seen >= (request->>'seen')::bigint THEN
        RETURN QUERY SELECT settlement.position_json(p), '[]'::jsonb;
        RETURN;
    END IF;
    old := p.state;
    -- Once cut off, only an exposure below the first share opens it again (STL-042).
    now_is := CASE WHEN e >= top OR old = 'cut_off' AND warned THEN 'cut_off'
        WHEN warned THEN 'warned' ELSE 'normal' END;
    UPDATE settlement.position AS x SET owed_to_us = (request->>'owedToUs')::bigint,
        owed_by_us = (request->>'owedByUs')::bigint, in_flight = (request->>'inFlight')::bigint,
        exposure = e, cap = top, seen = (request->>'seen')::bigint, state = now_is,
        changed_at = CASE WHEN now_is = old THEN x.changed_at ELSE at END
        WHERE x.counterparty = p.counterparty AND x.currency = p.currency RETURNING * INTO p;
    IF e::numeric * 1000000 >= top::numeric * (given->>'second')::bigint THEN
        PERFORM settlement.send('alert', concat_ws('/', 'exposure', p.counterparty, p.currency,
            now_is, given->>'day'), jsonb_build_object('reason', 'exposure_' || now_is,
            'counterparty', p.counterparty, 'highest', now_is = 'cut_off'), at);
    END IF;
    RETURN QUERY SELECT settlement.position_json(p), CASE WHEN now_is = old THEN '[]'::jsonb
        ELSE jsonb_build_array(jsonb_build_object('type', 'positionChanged', 'subject',
            p.counterparty, 'data', jsonb_build_object('counterparty', p.counterparty,
                'currency', p.currency, 'state', 'SETTLEMENT_POSITION_STATE_' || upper(p.state),
                'exposure', settlement.money(p.currency, p.exposure),
                'cap', settlement.money(p.currency, p.cap)))) END;
END $$;

-- What the module proposes on a day; a person decides about it.
CREATE TABLE settlement.proposal (
    cause_id uuid NOT NULL,
    day date NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('net_payment', 'supply', 'in_advance')),
    counterparty text NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    account_id text NOT NULL,
    destination_id text NOT NULL,
    PRIMARY KEY (counterparty, currency, day, purpose)
);
SELECT kit.keep('settlement.proposal', 'state');

CREATE FUNCTION settlement.propose(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    done boolean := false;
BEGIN
    IF NOT EXISTS (SELECT FROM settlement.exception AS e WHERE e.account_id = request->>'accountId'
        AND e.kind = 'missing_inside' AND e.state <> 'resolved') THEN
        INSERT INTO settlement.proposal AS p (day, purpose, counterparty, currency, amount,
            account_id, destination_id)
        VALUES ((given->>'day')::date, request->>'purpose', request->>'counterparty',
            request->>'currency', (request->>'amount')::bigint, request->>'accountId',
            request->>'destinationId')
        ON CONFLICT (counterparty, currency, day, purpose) DO UPDATE SET amount = EXCLUDED.amount,
            account_id = EXCLUDED.account_id, destination_id = EXCLUDED.destination_id;
        done := true;
    END IF;
    IF request->>'purpose' = 'supply' THEN
        PERFORM settlement.send('alert', concat_ws('/', 'supply', request->>'accountId',
            given->>'day'), jsonb_build_object('reason', 'supply_above_need', 'counterparty',
            request->>'counterparty', 'highest', false), (given->>'at')::timestamptz);
    END IF;
    RETURN QUERY SELECT to_jsonb(done), '[]'::jsonb;
END $$;

-- An exception whose time is over is told on every business day and never ends by it (STL-084).
CREATE FUNCTION settlement.remind(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM settlement.send('alert', 'overdue/' || e.id || '/' || (given->>'day'),
            jsonb_build_object('exceptionId', e.id, 'reason', 'exception_overdue', 'highest', false),
            (given->>'at')::timestamptz)
        FROM settlement.exception AS e WHERE e.state <> 'resolved'
            AND e.due_at <= (given->>'at')::timestamptz AND NOT EXISTS (SELECT
                FROM settlement.errand AS x WHERE x.task = 'alert'
                    AND x.name = 'overdue/' || e.id || '/' || (given->>'day'))
        ORDER BY e.due_at, e.row_id LIMIT 1000;
    RETURN QUERY SELECT NULL::jsonb, '[]'::jsonb;
END $$;

CREATE FUNCTION settlement.errand_done(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE settlement.errand AS e SET done = (request->>'good')::boolean, tries = e.tries + 1,
        next_at = (given->>'at')::timestamptz + make_interval(secs => least(3600,
            5 * 2 ^ least(e.tries, 10))) WHERE e.row_id = (request->>'row')::bigint AND NOT e.done;
    RETURN QUERY SELECT NULL::jsonb, '[]'::jsonb;
END $$;
