-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- How statements and movements come in, and how an exception opens and ends. Every function takes
-- `given` with the time `at` and, where an exception can open, its deadlines `due` and
-- `dueCharged`. It returns the answer and the events.

CREATE FUNCTION settlement.exception_json(e settlement.exception) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', e.id,
        'kind', 'SETTLEMENT_EXCEPTION_KIND_' || upper(e.kind), 'source', e.source,
        'businessDate', e.business_date, 'amount', settlement.money(e.currency, e.amount),
        'movementId', e.movement_id, 'statementId', s.id, 'linePosition', e.position,
        'batchId', e.batch_id, 'counterparty', e.counterparty,
        'customerCharged', e.customer_charged, 'openedAt', settlement.instant(e.opened_at),
        'dueAt', settlement.instant(e.due_at), 'resolution', e.resolution,
        'resolvedBy', to_jsonb(e.resolved_by),
        'state', 'SETTLEMENT_EXCEPTION_STATE_' || upper(e.state)))
    FROM (SELECT 1) AS one LEFT JOIN settlement.statement AS s ON s.row_id = e.statement_row
$$;

-- Opens one exception about its subject and puts it into the queue; nothing if it is open already.
CREATE FUNCTION settlement.open_exception(e settlement.exception, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    x settlement.exception;
BEGIN
    INSERT INTO settlement.exception (kind, source, business_date, amount, currency, account_id,
        movement_id, crossing_row, statement_row, position, batch_id, counterparty,
        customer_charged, opened_at, due_at, subject)
    VALUES (e.kind, e.source, e.business_date, e.amount, e.currency, e.account_id, e.movement_id,
        e.crossing_row, e.statement_row, e.position, e.batch_id, e.counterparty,
        COALESCE(e.customer_charged, false), (given->>'at')::timestamptz, (CASE WHEN e.customer_charged
            THEN given->>'dueCharged' ELSE given->>'due' END)::timestamptz, e.subject)
    ON CONFLICT (subject) WHERE state <> 'resolved' DO NOTHING RETURNING * INTO x;
    IF x.row_id IS NULL THEN RETURN '[]'; END IF;
    PERFORM settlement.send('queue_put', x.id, jsonb_strip_nulls(jsonb_build_object('exceptionId',
        x.id, 'kind', x.kind, 'dueAt', settlement.instant(x.due_at), 'charged', x.customer_charged)),
        x.opened_at);
    -- Money that left without a movement is the worst that a statement can show (STL-085).
    IF x.kind = 'missing_inside' THEN
        PERFORM settlement.send('alert', 'highest/' || x.id, jsonb_build_object('exceptionId', x.id,
            'reason', 'money_left_without_movement', 'highest', true), x.opened_at);
    END IF;
    RETURN jsonb_build_array(jsonb_build_object('type', 'exceptionOpened', 'subject', x.id, 'data',
        jsonb_strip_nulls(jsonb_build_object('exceptionId', x.id,
            'kind', 'SETTLEMENT_EXCEPTION_KIND_' || upper(x.kind), 'source', x.source,
            'movementId', x.movement_id, 'batchId', x.batch_id, 'counterparty', x.counterparty,
            'amount', settlement.money(x.currency, x.amount), 'customerCharged', x.customer_charged,
            'dueAt', settlement.instant(x.due_at)))));
END $$;

-- Ends an exception, once.
CREATE FUNCTION settlement.end_exception(x bigint, how text, movements text[], at timestamptz)
RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e settlement.exception;
BEGIN
    UPDATE settlement.exception AS y SET state = 'resolved', resolution = how,
        resolved_by = movements WHERE y.row_id = x AND y.state <> 'resolved' RETURNING * INTO e;
    IF e.row_id IS NULL THEN RETURN '[]'; END IF;
    PERFORM settlement.send('queue_withdraw', e.id, jsonb_build_object('exceptionId', e.id), at);
    RETURN jsonb_build_array(jsonb_build_object('type', 'exceptionResolved', 'subject', e.id, 'data',
        jsonb_build_object('exceptionId', e.id,
            'kind', 'SETTLEMENT_EXCEPTION_KIND_' || upper(e.kind), 'resolution', how,
            'movementIds', to_jsonb(movements))));
END $$;

-- A batch whose sums, lines and ledger do not agree (STL-012).
CREATE FUNCTION settlement.batch_differs(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    b settlement.batch;
    e settlement.exception;
BEGIN
    SELECT * INTO STRICT b FROM settlement.batch AS x WHERE x.id = request->>'batchId';
    e.kind := 'batch_differs'; e.source := 'ledger'; e.business_date := b.business_date;
    e.amount := abs(b.payout); e.currency := b.currency; e.batch_id := b.id;
    e.counterparty := b.counterparty; e.subject := 'batch/' || b.id;
    RETURN QUERY SELECT NULL::jsonb, settlement.open_exception(e, given);
END $$;

CREATE FUNCTION settlement.statement_json(s settlement.statement) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', s.id, 'source', s.source, 'accountId', s.account_id,
        'kind', 'SETTLEMENT_STATEMENT_KIND_' || upper(s.kind), 'number', s.number,
        'version', s.version, 'businessDate', s.business_date,
        'openingBalance', settlement.money(s.currency, s.opening),
        'closingBalance', settlement.money(s.currency, s.closing),
        'totalDebit', settlement.money(s.currency, s.total_debit),
        'totalCredit', settlement.money(s.currency, s.total_credit), 'lineCount', s.line_count,
        'calculated', to_jsonb(s.calculated),
        'origin', 'SETTLEMENT_STATEMENT_ORIGIN_' || upper(s.origin),
        'rawHash', encode(s.raw_hash, 'hex'), 'deliveredToWatch', s.watched,
        'state', 'SETTLEMENT_STATEMENT_STATE_' || upper(s.state))
$$;

-- Whether each statement of an account follows the one before; opens and ends `balance_break`.
CREATE FUNCTION settlement.chain(s settlement.statement, given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    n settlement.statement;
    p settlement.statement;
    e settlement.exception;
    good boolean;
    told jsonb := '[]';
    x bigint;
BEGIN
    FOR n IN (SELECT * FROM settlement.statement AS y WHERE y.row_id = s.row_id)
        UNION ALL (SELECT * FROM settlement.statement AS y WHERE y.source = s.source
            AND y.account_id = s.account_id AND y.kind = s.kind AND y.complete
            AND y.state <> 'replaced' AND y.covers_to > s.covers_to ORDER BY y.covers_to LIMIT 1)
    LOOP
        p := NULL;
        SELECT * INTO p FROM settlement.statement AS y WHERE y.source = n.source
            AND y.account_id = n.account_id AND y.kind = n.kind AND y.complete
            AND y.state <> 'replaced' AND y.covers_to < n.covers_to
            ORDER BY y.covers_to DESC LIMIT 1;
        good := p.row_id IS NULL OR p.closing = n.opening AND p.currency = n.currency
            AND n.covers_from >= p.covers_to
            AND (n.before_number IS NULL OR n.before_number = p.number);
        UPDATE settlement.statement AS y SET follows = good
            WHERE y.row_id = n.row_id AND y.follows <> good;
        IF good THEN
            SELECT y.row_id INTO x FROM settlement.exception AS y
                WHERE y.subject = 'break/' || n.id AND y.state <> 'resolved';
            told := told || settlement.end_exception(x, 'statement', '{}', (given->>'at')::timestamptz);
        ELSE
            e.kind := 'balance_break'; e.source := n.source; e.business_date := n.business_date;
            e.amount := abs(n.opening - p.closing); e.currency := n.currency;
            e.account_id := n.account_id; e.statement_row := n.row_id; e.subject := 'break/' || n.id;
            told := told || settlement.open_exception(e, given);
        END IF;
    END LOOP;
    RETURN told;
END $$;

-- A corrected version: what is unchanged keeps its match, the rest is named (STL-054).
CREATE FUNCTION settlement.replace_statement(old settlement.statement, new settlement.statement,
    given jsonb) RETURNS jsonb
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r record;
    e settlement.exception;
    told jsonb := '[]';
    at timestamptz := (given->>'at')::timestamptz;
BEGIN
    WITH both_sides AS (SELECT l.*, row_number() OVER (PARTITION BY l.statement_row, l.external_ref,
            l.side, l.amount ORDER BY l.position) AS nth FROM settlement.statement_line AS l
        WHERE l.statement_row IN (old.row_id, new.row_id)),
    pairs AS (SELECT o.position AS was, n.position AS now, o.result, o.match_row
        FROM both_sides AS o JOIN both_sides AS n ON n.statement_row = new.row_id
            AND n.external_ref = o.external_ref AND n.side = o.side AND n.amount = o.amount
            AND n.nth = o.nth AND to_jsonb(n)
                - '{cause_id,statement_row,position,result,match_row,nth,was}'::text[] = to_jsonb(o)
                - '{cause_id,statement_row,position,result,match_row,nth,was}'::text[]
        WHERE o.statement_row = old.row_id)
    UPDATE settlement.statement_line AS n SET result = p.result, match_row = p.match_row, was = p.was
        FROM pairs AS p WHERE n.statement_row = new.row_id AND n.position = p.now;
    UPDATE settlement.exception AS x SET statement_row = new.row_id, position = n.position
        FROM settlement.statement_line AS n WHERE n.statement_row = new.row_id
            AND n.was IS NOT NULL AND x.statement_row = old.row_id AND x.position = n.was
            AND x.state <> 'resolved';
    FOR r IN SELECT o.*, m.row_id AS matched, m.ended_at, n.position AS now, n.amount AS now_amount,
            c.movement_id, c.row_id AS crossing, c.counterparty
        FROM settlement.statement_line AS o LEFT JOIN settlement.match AS m ON m.row_id = o.match_row
        LEFT JOIN LATERAL (SELECT y.position, y.amount FROM settlement.statement_line AS y
            WHERE y.statement_row = new.row_id AND y.external_ref = o.external_ref
                AND y.was IS NULL
            ORDER BY y.position LIMIT 1) AS n ON true
        LEFT JOIN LATERAL (SELECT y.* FROM settlement.crossing AS y WHERE y.match_row = o.match_row
            ORDER BY y.row_id LIMIT 1) AS c ON true
        WHERE o.statement_row = old.row_id AND o.result <> 'open'
            AND NOT EXISTS (SELECT FROM settlement.statement_line AS y
                WHERE y.statement_row = new.row_id AND y.was = o.position) ORDER BY o.position
    LOOP
        told := told || COALESCE((SELECT jsonb_agg(t.one) FROM settlement.exception AS x,
            jsonb_array_elements(settlement.end_exception(x.row_id, 'statement', '{}', at)) AS t (one)
            WHERE x.statement_row = old.row_id AND x.position = r.position
                AND x.state = 'open'), '[]');
        CONTINUE WHEN r.matched IS NULL;
        UPDATE settlement.match AS m SET ended_at = at WHERE m.row_id = r.matched
            AND m.ended_at IS NULL;
        UPDATE settlement.crossing AS c SET result = 'exception', match_row = NULL
            WHERE c.match_row = r.matched;
        UPDATE settlement.statement_line AS n SET result = 'exception'
            WHERE n.statement_row = new.row_id AND n.position = r.now;
        e := NULL;
        e.kind := 'statement_changed'; e.source := new.source; e.business_date := new.business_date;
        e.amount := abs(r.amount - COALESCE(r.now_amount, 0)); e.currency := new.currency;
        e.account_id := new.account_id; e.movement_id := r.movement_id;
        e.crossing_row := r.crossing; e.counterparty := r.counterparty;
        e.statement_row := CASE WHEN r.now IS NOT NULL THEN new.row_id ELSE old.row_id END;
        e.position := COALESCE(r.now, r.position);
        e.subject := 'changed/' || old.id || '/' || r.position;
        told := told || settlement.open_exception(e, given);
    END LOOP;
    UPDATE settlement.statement AS s SET state = 'replaced' WHERE s.row_id = old.row_id;
    -- The day is compared and booked again with what is new.
    UPDATE settlement.run AS x SET state = 'running', step = 0 WHERE x.source = new.source
        AND x.business_date = new.business_date AND x.state = 'finished';
    RETURN told;
END $$;

-- One part of a statement. The same part again changes nothing; another content is refused.
CREATE FUNCTION settlement.take_statement(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    h jsonb := request->'head';
    s settlement.statement;
    old settlement.statement;
    told jsonb := '[]';
    x bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(concat_ws(' ', h->>'source', h->>'accountId')));
    IF (h->>'origin' = 'hand' OR (h->>'version')::integer > 1) AND NOT given ? 'first' THEN
        PERFORM settlement.refuse('S1258');
    END IF;
    SELECT * INTO old FROM settlement.statement AS y WHERE y.source = h->>'source'
        AND y.account_id = h->>'accountId' AND y.kind = h->>'kind' AND y.number = h->>'number'
        AND y.version = (h->>'version')::integer - 1 AND y.complete;
    IF (h->>'version')::integer > 1 AND old.row_id IS NULL THEN PERFORM settlement.refuse('S1257'); END IF;
    INSERT INTO settlement.statement (source, account_id, kind, number, version, before_number,
        business_date, currency, opening, closing, total_debit, total_credit, line_count,
        covers_from, covers_to, calculated, origin, raw_hash, first_signer, second_signer, watched)
    VALUES (h->>'source', h->>'accountId', h->>'kind', h->>'number', (h->>'version')::integer,
        h->>'before', (h->>'date')::date, h->>'currency', (h->>'opening')::bigint,
        (h->>'closing')::bigint, (h->>'debit')::bigint, (h->>'credit')::bigint,
        (h->>'count')::integer, (h->>'from')::timestamptz, (h->>'to')::timestamptz,
        ARRAY(SELECT jsonb_array_elements_text(h->'calculated')), h->>'origin',
        decode(h->>'hash', 'hex'), given->>'first', given->>'second', (given->>'watched')::boolean)
    ON CONFLICT DO NOTHING RETURNING * INTO s;
    IF s.row_id IS NULL THEN
        SELECT * INTO s FROM settlement.statement AS y WHERE y.source = h->>'source'
            AND y.account_id = h->>'accountId' AND y.kind = h->>'kind' AND y.number = h->>'number'
            AND y.version = (h->>'version')::integer;
        IF s.raw_hash <> decode(h->>'hash', 'hex') OR s.line_count <> (h->>'count')::integer
            OR s.opening <> (h->>'opening')::bigint OR s.closing <> (h->>'closing')::bigint
            OR s.currency <> h->>'currency' OR s.business_date <> (h->>'date')::date THEN
            PERFORM settlement.refuse('SOTHR');
        END IF;
    END IF;
    IF NOT s.complete THEN
        INSERT INTO settlement.statement_line (statement_row, position, external_ref, request_key,
            movement_reference, structured_reference, side, amount, fee, named_currency,
            named_amount, booked_at, value_date, entry_code, reverses_entry_ref)
        SELECT s.row_id, t.position, t."externalRef", t."requestKey", t."movementReference",
            t."structuredReference", t.side, t.amount, t.fee, t."namedCurrency", t."namedAmount",
            t."bookedAt", t."valueDate", t."entryCode", t."reversesEntryRef"
        FROM jsonb_to_recordset(request->'lines') AS t (position integer, "externalRef" text,
            "requestKey" text, "movementReference" text, "structuredReference" text, side text,
            amount bigint, fee bigint, "namedCurrency" text, "namedAmount" bigint,
            "bookedAt" timestamptz, "valueDate" date, "entryCode" text, "reversesEntryRef" text)
        ON CONFLICT DO NOTHING;
        IF EXISTS (SELECT FROM jsonb_to_recordset(request->'lines') AS t (position integer,
                "externalRef" text, side text, amount bigint)
            JOIN settlement.statement_line AS l ON l.statement_row = s.row_id
                AND l.position = t.position
            WHERE (l.external_ref, l.side, l.amount) <> (t."externalRef", t.side, t.amount)) THEN
            PERFORM settlement.refuse('SOTHR');
        END IF;
    END IF;
    IF (request->>'last')::boolean AND NOT s.complete THEN
        IF (SELECT (count(*), COALESCE(max(l.position), 0),
                COALESCE(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0),
                COALESCE(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0))
            FROM settlement.statement_line AS l WHERE l.statement_row = s.row_id)
            <> (s.line_count::bigint, s.line_count, s.total_debit::numeric, s.total_credit::numeric)
        THEN
            PERFORM settlement.refuse('SOTHR');
        END IF;
        UPDATE settlement.statement AS y SET complete = true WHERE y.row_id = s.row_id
            RETURNING * INTO s;
        IF old.row_id IS NOT NULL THEN told := settlement.replace_statement(old, s, given); END IF;
        told := told || settlement.chain(s, given);
        SELECT y.row_id INTO x FROM settlement.exception AS y WHERE y.state <> 'resolved'
            AND y.subject = concat_ws('/', 'missing', s.source, s.account_id, s.business_date);
        told := told || settlement.end_exception(x, 'statement', '{}', (given->>'at')::timestamptz);
        SELECT * INTO s FROM settlement.statement AS y WHERE y.row_id = s.row_id;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('statement', settlement.statement_json(s),
        'complete', s.complete, 'follows', s.follows, 'first', s.first_signer,
        'next', (SELECT COALESCE(max(l.position), 0) FROM settlement.statement_line AS l
            WHERE l.statement_row = s.row_id)), told;
END $$;

CREATE FUNCTION settlement.run_json(r settlement.run) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', r.id, 'source', r.source, 'businessDate', r.business_date,
        'state', 'SETTLEMENT_RUN_STATE_' || upper(r.state)) || r.sums
$$;

CREATE FUNCTION settlement.start_run(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r settlement.run;
BEGIN
    INSERT INTO settlement.run (source, business_date)
    VALUES (request->>'source', (request->>'businessDate')::date) ON CONFLICT DO NOTHING;
    SELECT * INTO r FROM settlement.run AS x WHERE x.source = request->>'source'
        AND x.business_date = (request->>'businessDate')::date;
    RETURN QUERY SELECT jsonb_build_object('run', settlement.run_json(r)), '[]'::jsonb;
END $$;

-- One part of the movements of a day. A final state never changes; an unknown one becomes known.
CREATE FUNCTION settlement.take_crossings(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r settlement.run;
BEGIN
    SELECT * INTO STRICT r FROM settlement.run AS x WHERE x.id = request->>'runId' FOR NO KEY UPDATE;
    IF r.taken OR r.cursor IS DISTINCT FROM request->>'after' THEN
        RETURN QUERY SELECT jsonb_build_object('cursor', r.cursor, 'taken', r.taken), '[]'::jsonb;
        RETURN;
    END IF;
    INSERT INTO settlement.crossing AS c (source, movement_id, side, account_id, counterparty, amount,
        currency, expected, expected_currency, reference, request_key, external_ref,
        structured_reference, part_of, business_date, sent_at, ends_at, state, customer_paid)
    SELECT r.source, t."movementId", t.side, t."accountId", t.counterparty, t.amount, t.currency,
        t.expected, t."expectedCurrency", t.reference, t."requestKey", t."externalRef",
        t."structuredReference", t."partOf", t."businessDate", t."sentAt", t."endsAt", t.state,
        t."customerPaid"
    FROM jsonb_to_recordset(request->'movements') AS t ("movementId" text, side text,
        "accountId" text, counterparty text, amount bigint, currency text, expected bigint,
        "expectedCurrency" text, reference text, "requestKey" text, "externalRef" text,
        "structuredReference" text, "partOf" text, "businessDate" date, "sentAt" timestamptz,
        "endsAt" timestamptz, state text, "customerPaid" boolean)
    ON CONFLICT (source, movement_id, side) DO UPDATE
        SET state = CASE c.state WHEN 'unknown' THEN EXCLUDED.state ELSE c.state END,
        external_ref = COALESCE(c.external_ref, EXCLUDED.external_ref)
        WHERE c.state = 'unknown' OR c.external_ref IS NULL;
    UPDATE settlement.run AS x SET cursor = COALESCE(request->>'cursor', x.cursor),
        taken = (request->>'last')::boolean WHERE x.row_id = r.row_id RETURNING * INTO r;
    RETURN QUERY SELECT jsonb_build_object('cursor', r.cursor, 'taken', r.taken), '[]'::jsonb;
END $$;
