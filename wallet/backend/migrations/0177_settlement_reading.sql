-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What the module shows of statements, runs, exceptions and positions, the work that waits, and the
-- two doors through which the module reaches its functions.

CREATE FUNCTION settlement.unword(prefix text, word text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT lower(substr(word, length('SETTLEMENT_' || prefix || '_') + 1))
$$;

-- A page of rows with the name of the next one, if there is one.
CREATE FUNCTION settlement.page(word text, rows jsonb, size integer) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(word, COALESCE((SELECT jsonb_agg(r.one->'row'
            ORDER BY r.at) FROM jsonb_array_elements(rows) WITH ORDINALITY AS r (one, at)
            WHERE r.at <= size), '[]'), 'nextPageToken', CASE WHEN jsonb_array_length(rows) > size
            THEN rows->(size - 1)->>'key' END))
$$;

CREATE FUNCTION settlement.size(request jsonb) RETURNS integer
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT least(greatest(COALESCE(nullif((request->>'pageSize')::integer, 0), 100), 1), 1000)
$$;

CREATE FUNCTION settlement.list_positions(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT settlement.page('positions', COALESCE(jsonb_agg(x.one ORDER BY x.name, x.currency), '[]'),
        settlement.size(r)) FROM (SELECT p.counterparty AS name, p.currency, jsonb_build_object('key',
            p.counterparty || '~' || p.currency, 'row', settlement.position_json(p)) AS one
        FROM settlement.position AS p WHERE (NOT r ? 'currency' OR p.currency = r->>'currency')
            AND (NOT r ? 'state' OR p.state = settlement.unword('POSITION_STATE', r->>'state'))
            AND (NOT r ? 'pageToken' OR (p.counterparty, p.currency)
                > (split_part(r->>'pageToken', '~', 1), split_part(r->>'pageToken', '~', 2)))
        ORDER BY p.counterparty, p.currency LIMIT settlement.size(r) + 1) AS x
$$;

CREATE FUNCTION settlement.get_position(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('position', settlement.position_json(p), 'proposals',
        (SELECT COALESCE(jsonb_agg(jsonb_build_object(
            'purpose', 'SETTLEMENT_PAYMENT_PURPOSE_' || upper(o.purpose), 'counterparty', o.counterparty,
            'amount', settlement.money(o.currency, o.amount), 'accountId', o.account_id,
            'destinationId', o.destination_id) ORDER BY o.purpose), '[]') FROM settlement.proposal AS o
            WHERE o.counterparty = p.counterparty AND o.currency = p.currency
                AND o.day = (given->>'day')::date))
    FROM settlement.position AS p WHERE p.counterparty = r->>'counterparty'
        AND p.currency = r->>'currency'
$$;

CREATE FUNCTION settlement.list_statements(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT settlement.page('statements', COALESCE(jsonb_agg(x.one ORDER BY x.row_id), '[]'),
        settlement.size(r)) FROM (SELECT s.row_id, jsonb_build_object('key', s.row_id::text, 'row',
            settlement.statement_json(s)) AS one
        FROM settlement.statement AS s WHERE s.row_id > COALESCE((r->>'pageToken')::bigint, 0)
            AND (NOT r ? 'source' OR s.source = r->>'source')
            AND (NOT r ? 'accountId' OR s.account_id = r->>'accountId')
            AND (NOT r ? 'state' OR s.state = settlement.unword('STATEMENT_STATE', r->>'state'))
            AND (NOT r ? 'fromDate' OR s.business_date >= (r->>'fromDate')::date)
            AND (NOT r ? 'toDate' OR s.business_date <= (r->>'toDate')::date)
        ORDER BY s.row_id LIMIT settlement.size(r) + 1) AS x
$$;

CREATE FUNCTION settlement.get_statement(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('statement', settlement.statement_json(s)) || (
        SELECT settlement.page('lines', COALESCE(jsonb_agg(x.one ORDER BY x.position), '[]'),
            settlement.size(r)) FROM (SELECT l.position, jsonb_build_object('key', l.position::text,
                'row', jsonb_strip_nulls(jsonb_build_object('position', l.position,
                    'externalRef', l.external_ref, 'requestKey', l.request_key,
                    'movementReference', l.movement_reference,
                    'structuredReference', l.structured_reference,
                    'side', 'SETTLEMENT_LINE_SIDE_' || upper(l.side),
                    'amount', settlement.money(s.currency, l.amount),
                    'fee', CASE WHEN l.fee IS NOT NULL
                        THEN settlement.money(s.currency, l.fee) END,
                    'bookedAt', settlement.instant(l.booked_at), 'valueDate', l.value_date,
                    'entryCode', l.entry_code, 'reversesEntryRef', l.reverses_entry_ref,
                    'result', 'SETTLEMENT_LINE_RESULT_' || upper(l.result),
                    'matchId', (SELECT m.id FROM settlement.match AS m WHERE m.row_id = l.match_row)))
                ) AS one
            FROM settlement.statement_line AS l WHERE l.statement_row = s.row_id
                AND l.position > COALESCE((r->>'pageToken')::integer, 0)
                AND (NOT r ? 'result' OR l.result = settlement.unword('LINE_RESULT', r->>'result'))
            ORDER BY l.position LIMIT settlement.size(r) + 1) AS x)
    FROM settlement.statement AS s WHERE s.id = (r->>'statementId')::uuid
$$;

CREATE FUNCTION settlement.get_run(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('run', settlement.run_json(x), 'bookings', (
        SELECT COALESCE(jsonb_agg(jsonb_strip_nulls(jsonb_build_object('accountId', p.account_id,
            'side', 'SETTLEMENT_LINE_SIDE_' || upper(p.side),
            'amount', settlement.money(p.currency, p.amount)))
            ORDER BY p.row_id), '[]') FROM settlement.posting AS p
        WHERE p.belongs = x.id AND p.state <> 'dropped'))
    FROM settlement.run AS x WHERE x.id = r->>'runId'
$$;

CREATE FUNCTION settlement.list_exceptions(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT settlement.page('exceptions', COALESCE(jsonb_agg(x.one ORDER BY x.row_id), '[]'),
        settlement.size(r)) FROM (SELECT e.row_id, jsonb_build_object('key', e.row_id::text, 'row',
            settlement.exception_json(e)) AS one
        FROM settlement.exception AS e WHERE e.row_id > COALESCE((r->>'pageToken')::bigint, 0)
            AND (NOT r ? 'kind' OR e.kind = settlement.unword('EXCEPTION_KIND', r->>'kind'))
            AND (NOT r ? 'state' OR e.state = settlement.unword('EXCEPTION_STATE', r->>'state'))
            AND (NOT r ? 'openedBefore' OR e.opened_at < (r->>'openedBefore')::timestamptz)
            AND (NOT r ? 'counterparty' OR e.counterparty = r->>'counterparty')
            AND (NOT r ? 'movementId' OR e.movement_id = r->>'movementId')
        ORDER BY e.row_id LIMIT settlement.size(r) + 1) AS x
$$;

CREATE FUNCTION settlement.get_exception(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('exception', settlement.exception_json(e))
    FROM settlement.exception AS e WHERE e.id = r->>'exceptionId'
$$;

-- What two people are asked to sign: amount, currency and purpose, before `staff` is asked.
CREATE FUNCTION settlement.to_sign(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN r ? 'runId' THEN (SELECT jsonb_build_object('total', COALESCE(sum(p.amount), 0),
            'currency', min(p.currency)) FROM settlement.posting AS p WHERE p.belongs = r->>'runId'
            AND p.state = 'prepared')
        ELSE (SELECT jsonb_build_object('total', e.amount, 'currency', e.currency)
            FROM settlement.exception AS e WHERE e.id = r->>'exceptionId') END
$$;

CREATE FUNCTION settlement.used_before(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_jsonb(EXISTS (SELECT FROM settlement.payout AS p JOIN settlement.batch AS b
        ON b.id = p.batch_id WHERE b.counterparty = r->>'counterparty'
        AND p.destination_id = r->>'destinationId' AND p.outcome = 'completed'))
$$;

-- Runs, errands and orders that wait.
CREATE FUNCTION settlement.due(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE r->>'what' WHEN 'runs' THEN (SELECT jsonb_agg(jsonb_build_object('id', x.id, 'source',
                x.source, 'date', x.business_date, 'state', x.state, 'cursor', x.cursor,
                'taken', x.taken) ORDER BY x.business_date, x.row_id)
            FROM (SELECT * FROM settlement.run AS y WHERE y.state <> 'finished'
                AND (NOT r ? 'run' OR y.id = r->>'run')
                ORDER BY y.business_date, y.row_id LIMIT 100) AS x)
        WHEN 'errands' THEN (SELECT jsonb_agg(jsonb_build_object('row', x.row_id::text, 'task', x.task,
                'name', x.name, 'what', x.what) ORDER BY x.next_at, x.row_id)
            FROM (SELECT * FROM settlement.errand AS y WHERE NOT y.done
                AND y.next_at <= (given->>'at')::timestamptz ORDER BY y.next_at, y.row_id
                LIMIT 100) AS x)
        WHEN 'postings' THEN (SELECT jsonb_agg(settlement.posting_json(x) ORDER BY x.row_id)
            FROM (SELECT * FROM settlement.posting AS y WHERE y.state = 'signed'
                ORDER BY y.row_id LIMIT 100) AS x) END
$$;

-- Balance and items of one statement for the register of the backing (STL-068).
CREATE FUNCTION settlement.backing(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('statement', settlement.statement_json(s), 'items', (
        SELECT COALESCE(jsonb_agg(jsonb_build_object('position', l.position, 'side', l.side, 'amount',
            l.amount) ORDER BY l.position), '[]') FROM settlement.statement_line AS l
        WHERE l.statement_row = s.row_id AND l.result NOT IN ('matched', 'cancelled_out')))
    FROM settlement.statement AS s WHERE s.id = (r->>'statementId')::uuid
$$;

-- A cell of the file of a batch: always in quotes, and never the start of a formula.
CREATE FUNCTION settlement.cell(what text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT '"' || CASE WHEN what ~ '^[=+@\t\r-]' THEN '''' ELSE '' END
        || replace(COALESCE(what, ''), '"', '""') || '"'
$$;

-- The whole file of a batch that takes no more lines, one part of it, and the hash of all.
CREATE FUNCTION settlement.export_batch(r jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH file AS MATERIALIZED (SELECT convert_to('seq,kind,movement_id,relates_to,reference,'
            || 'order_reference,shop_id,currency,gross_minor,fee_minor,tax_minor,net_minor,'
            || 'commission_minor,posted_at' || E'\r\n' || COALESCE(string_agg(concat_ws(',',
                l.account_seq, l.kind, l.movement_id, settlement.cell(l.relates_to),
                settlement.cell(l.reference), settlement.cell(l.order_reference),
                settlement.cell(l.shop_id), b.currency, l.gross, l.fee, l.tax, l.net,
                COALESCE(l.commission::text, ''), settlement.instant(l.posted_at)) || E'\r\n', ''
                ORDER BY l.account_seq), ''), 'UTF8') AS bytes
        FROM settlement.batch AS b LEFT JOIN settlement.batch_line AS l ON l.batch_id = b.id
        WHERE b.id = r->>'batchId' AND b.state <> 'open' GROUP BY b.id)
    SELECT jsonb_build_object('format', 'SETTLEMENT_FILE_FORMAT_CSV', 'part', n.part,
        'parts', n.parts, 'content', translate(encode(substring(f.bytes FROM (n.part - 1) * 262144 + 1
            FOR 262144), 'base64'), E'\n', ''), 'fileHash', encode(sha256(f.bytes), 'hex'))
    FROM file AS f, LATERAL (SELECT COALESCE((r->>'part')::integer, 1) AS part,
        (length(f.bytes) + 262143) / 262144 AS parts) AS n WHERE n.part BETWEEN 1 AND n.parts
$$;

CREATE FUNCTION settlement.change(name text, request jsonb, given jsonb,
    OUT answer text, OUT events text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a jsonb;
    e jsonb;
BEGIN
    IF name <> ALL (ARRAY['batch_differs', 'take_statement', 'start_run', 'take_crossings',
        'next_step', 'sign_payment', 'sign_booking', 'take_item', 'resolve', 'note_posting',
        'note_position', 'propose', 'remind', 'errand_done']) THEN
        RAISE EXCEPTION 'no such change' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT x.answer, x.events FROM settlement.%I($1, $2) AS x', name)
        INTO a, e USING request, given;
    answer := a::text;
    events := e::text;
END $$;

CREATE FUNCTION settlement.reading(name text, request jsonb, given jsonb) RETURNS text
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a jsonb;
BEGIN
    IF name <> ALL (ARRAY['list_positions', 'get_position', 'list_statements', 'get_statement',
        'get_run', 'list_exceptions', 'get_exception', 'to_sign', 'used_before', 'due', 'backing',
        'export_batch'])
    THEN
        RAISE EXCEPTION 'no such reading' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT settlement.%I($1, $2)', name) INTO a USING request, given;
    RETURN a::text;
END $$;

GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA settlement TO settlement_write;
DO $$
DECLARE
    f record;
BEGIN
    -- Whoever only reads calls only what cannot write.
    FOR f IN SELECT p.oid::regprocedure AS name FROM pg_proc AS p
        JOIN pg_namespace AS n ON n.oid = p.pronamespace
        WHERE n.nspname = 'settlement' AND p.provolatile <> 'v' LOOP
        EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO settlement_read', f.name);
    END LOOP;
END $$;
