-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The only ways in which a payment file and its lines change.

-- One part of an upload; the same part again gives the same answer (BUS-030).
CREATE FUNCTION business.take_part(p jsonb, p_sealed bytea) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    up business.upload;
    seen text;
    v_position integer := (p ->> 'position')::int;
    v_length bigint := (p ->> 'length')::bigint;
    made business.file;
BEGIN
    IF NOT coalesce(v_length > 0 AND v_position >= 0, false) THEN
        RAISE EXCEPTION 'a part has a place and a size' USING ERRCODE = 'WC003';
    END IF;
    -- A finished upload that was cleared away is answered from its file.
    SELECT f.* INTO made FROM business.file f
    WHERE f.upload_caller = p ->> 'caller' AND f.upload_key = p ->> 'key';
    IF made.id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM business.upload u
        WHERE u.caller = p ->> 'caller' AND u.key = p ->> 'key') THEN
        IF v_position = 0 AND (p -> 'meta' ->> 'sha256', p -> 'meta' ->> 'wallet',
            p -> 'meta' ->> 'kind', p -> 'meta' ->> 'format')
            IS DISTINCT FROM (made.file_hash, made.source_wallet, made.kind, made.format) THEN
            RETURN jsonb_build_object('outcome', 'KEY_REUSED');
        END IF;
        RETURN jsonb_build_object('outcome', 'OK', 'complete', true, 'file', made.id,
            'meta', jsonb_build_object('account', made.account_id, 'creator', made.creator_id,
            'kind', made.kind, 'wallet', made.source_wallet));
    END IF;
    IF v_position = 0 THEN
        INSERT INTO business.upload (caller, key, meta, size_bytes, received, parts)
        VALUES (p ->> 'caller', p ->> 'key', p -> 'meta', (p -> 'meta' ->> 'size')::bigint, 0, 0)
        ON CONFLICT (caller, key) DO NOTHING;
    END IF;
    SELECT u.* INTO up FROM business.upload u
    WHERE u.caller = p ->> 'caller' AND u.key = p ->> 'key' FOR UPDATE;
    IF up.key IS NULL THEN
        RETURN jsonb_build_object('outcome', 'ORDER');
    END IF;
    IF v_position = 0 AND up.meta <> p -> 'meta' THEN
        RETURN jsonb_build_object('outcome', 'KEY_REUSED');
    END IF;
    SELECT q.digest INTO seen FROM business.upload_part q
    WHERE q.caller = up.caller AND q.key = up.key AND q.position = v_position;
    IF seen IS NOT NULL THEN
        IF seen <> p ->> 'digest' THEN
            RETURN jsonb_build_object('outcome', 'KEY_REUSED');
        END IF;
    ELSIF up.file_id IS NOT NULL OR v_position <> up.parts THEN
        RETURN jsonb_build_object('outcome', 'ORDER');
    ELSIF up.received + v_length > up.size_bytes THEN
        RETURN jsonb_build_object('outcome', 'TOO_LONG');
    ELSE
        INSERT INTO business.upload_part (caller, key, position, sealed, digest)
        VALUES (up.caller, up.key, v_position, p_sealed, p ->> 'digest');
        UPDATE business.upload SET received = received + v_length, parts = parts + 1,
            touched_at = transaction_timestamp()
        WHERE caller = up.caller AND key = up.key RETURNING * INTO up;
    END IF;
    RETURN jsonb_build_object('outcome', 'OK', 'complete', up.received = up.size_bytes,
        'file', up.file_id, 'meta', up.meta);
END $$;

-- The complete upload becomes one file, once.
CREATE FUNCTION business.make_file(p_caller text, p_key text, p_file text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    up business.upload;
BEGIN
    SELECT u.* INTO up FROM business.upload u
    WHERE u.caller = p_caller AND u.key = p_key FOR UPDATE;
    IF up.file_id IS NOT NULL OR up.received IS DISTINCT FROM up.size_bytes THEN
        RETURN up.file_id;
    END IF;
    PERFORM business.own_wallet(up.meta ->> 'account', up.meta ->> 'wallet');
    INSERT INTO business.file (id, account_id, creator_id, kind, format, state, source_wallet,
        execute_on, file_hash, upload_caller, upload_key)
    VALUES (p_file, up.meta ->> 'account', up.meta ->> 'creator', up.meta ->> 'kind',
        up.meta ->> 'format', 'uploaded', up.meta ->> 'wallet', (up.meta ->> 'execute_on')::date,
        up.meta ->> 'sha256', p_caller, p_key);
    UPDATE business.upload SET file_id = p_file WHERE caller = p_caller AND key = p_key;
    PERFORM business.note(up.meta ->> 'account', up.meta ->> 'creator', 'file.uploaded',
        p_file, up.meta ->> 'sha256');
    RETURN p_file;
END $$;

CREATE FUNCTION business.drop_upload(p_caller text, p_key text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    DELETE FROM business.upload u WHERE u.caller = p_caller AND u.key = p_key
        AND u.file_id IS NULL;
$$;

CREATE FUNCTION business.clear_upload(p_file text) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.upload_part q SET sealed = NULL FROM business.upload u
    WHERE u.file_id = p_file AND q.caller = u.caller AND q.key = u.key;
$$;

-- A virus or an unreadable file: final, the bytes go, the faulty rows stay named (BUS-031).
CREATE FUNCTION business.reject_file(p_file text, p_reason text, p_rows int[]) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.file f WHERE f.id = p_file AND f.state = 'uploaded' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    INSERT INTO business.file_line (file_id, row_no, verdict)
    SELECT p_file, r, 'faulty' FROM unnest(p_rows) AS r ON CONFLICT DO NOTHING;
    UPDATE business.file SET state = 'rejected', reason = p_reason WHERE id = p_file;
    PERFORM business.clear_upload(p_file);
END $$;

-- Whether the company has paid or is paying the same outside this file (BUS-035).
CREATE FUNCTION business.paid_recently(p_account text, p_file text, p_hash text,
    p_amount bigint, p_days int) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.file_line l JOIN business.file f ON f.id = l.file_id
        WHERE l.target_hash = p_hash AND l.amount_minor = p_amount
        AND f.account_id = p_account AND f.id <> p_file
        -- Money taken in and money paid out say nothing of each other.
        AND (f.kind = 'collections') = (SELECT n.kind = 'collections' FROM business.file n
            WHERE n.id = p_file)
        AND f.state IN ('submitted', 'approved', 'scheduled', 'executing', 'finished',
            'stopped')
        AND l.state NOT IN ('failed', 'refused', 'cancelled') AND NOT l.left_out
        AND f.created_at > transaction_timestamp() - make_interval(days => p_days));
$$;

-- Whether the line does not say what the supplier list says, or the supplier cannot be paid.
CREATE FUNCTION business.details_differ(p_account text, p_target text, p_hash text)
RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.supplier s WHERE s.account_id = p_account
        AND s.external_ref = p_target AND (s.state <> 'active' OR s.details_hash <> p_hash)
        -- A removed entry counts until the same account is in the list again.
        AND (s.state <> 'removed' OR NOT EXISTS (SELECT 1 FROM business.supplier n
            WHERE n.account_id = p_account AND n.external_ref = p_target
            AND n.state <> 'removed')));
$$;
GRANT EXECUTE ON FUNCTION business.details_differ(text, text, text)
    TO business_write, business_read;

-- The lines of a check, written once: marks, number and total are made here (BUS-033, 035).
CREATE FUNCTION business.put_lines(p_file text, p_lines jsonb, p_currency text,
    p_days int) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT f.* INTO target FROM business.file f WHERE f.id = p_file FOR UPDATE;
    IF target.state IS DISTINCT FROM 'uploaded' THEN
        RETURN 'STATE';
    END IF;
    WITH given AS (
        SELECT * FROM jsonb_to_recordset(p_lines) AS x(row_no int, target_id text, masked text,
            target_hash text, amount_minor bigint, reference_ref text, codes jsonb,
            faulty boolean)),
    marked AS (
        SELECT g.*, ARRAY(SELECT jsonb_array_elements_text(g.codes))
            || CASE WHEN g.target_hash IS NOT NULL AND row_number() OVER (
                PARTITION BY g.target_hash, g.amount_minor ORDER BY g.row_no) > 1
                THEN ARRAY['duplicate_in_file'] ELSE '{}'::text[] END
            || CASE WHEN business.paid_recently(target.account_id, p_file, g.target_hash,
                g.amount_minor, p_days) THEN ARRAY['paid_recently'] ELSE '{}'::text[] END
            || CASE WHEN business.details_differ(target.account_id, g.target_id,
                g.target_hash) THEN ARRAY['details_differ'] ELSE '{}'::text[] END AS marks
        FROM given g)
    INSERT INTO business.file_line (file_id, row_no, target_id, masked, target_hash,
        amount_minor, reference_ref, codes, verdict)
    SELECT p_file, m.row_no, m.target_id, m.masked, m.target_hash, m.amount_minor,
        m.reference_ref, ARRAY(SELECT DISTINCT c FROM unnest(m.marks) AS c ORDER BY c),
        CASE WHEN m.faulty OR m.target_id IS NULL OR m.target_hash IS NULL
            OR m.amount_minor IS NULL OR 'details_differ' = ANY (m.marks) THEN 'faulty'
            WHEN cardinality(m.marks) > 0 THEN 'warning' ELSE 'good' END
    FROM marked m;
    UPDATE business.file SET state = 'checked', currency = p_currency WHERE id = p_file;
    PERFORM business.recount_file(p_file);
    PERFORM business.clear_upload(p_file);
    RETURN 'OK';
END $$;

-- Number and total of the lines that are not left out. A change takes the price away: the
-- file is checked again before it is sent for approval.
CREATE FUNCTION business.recount_file(p_file text) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.file f SET number = t.n, total_minor = t.total, content_hash = NULL,
        fee_minor = NULL, items_hash = t.items
    -- The same payments give the same hash, whatever the file and its references say.
    FROM (SELECT count(*)::int AS n, coalesce(sum(l.amount_minor), 0)::bigint AS total,
        encode(sha256(convert_to(coalesce(string_agg(coalesce(l.target_hash, '') || ':'
            || coalesce(l.amount_minor, 0), ',' ORDER BY l.target_hash, l.amount_minor), ''),
            'UTF8')), 'hex') AS items
        FROM business.file_line l WHERE l.file_id = p_file AND NOT l.left_out) AS t
    WHERE f.id = p_file;
$$;

CREATE FUNCTION business.price_file(p_file text, p_total bigint, p_hash text, p_fee bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.file SET content_hash = p_hash, fee_minor = p_fee
    WHERE id = p_file AND state = 'checked' AND total_minor = p_total;
    RETURN FOUND;
END $$;

-- A line is left out with a note (BUS-037), only before the file is sent for approval.
CREATE FUNCTION business.leave_out(p_account text, p_file text, p_row int, p_note text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
BEGIN
    SELECT f.* INTO target FROM business.file f
    WHERE f.id = p_file AND f.account_id = p_account FOR UPDATE;
    IF target.id IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF target.state <> 'checked' THEN
        RETURN 'NOT_OPEN';
    END IF;
    UPDATE business.file_line SET left_out = true, note_ref = p_note
    WHERE file_id = p_file AND row_no = p_row;
    IF NOT FOUND THEN
        RETURN 'NOT_FOUND';
    END IF;
    PERFORM business.recount_file(p_file);
    RETURN 'OK';
END $$;

-- A corrected line runs the checks of a line again (BUS-037).
CREATE FUNCTION business.correct_line(p_account text, p_file text, p_row int, p jsonb,
    p_days int) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
    v_target text := p ->> 'target_id';
    v_hash text := p ->> 'target_hash';
    v_amount bigint := (p ->> 'amount_minor')::bigint;
    marks text[] := ARRAY(SELECT jsonb_array_elements_text(p -> 'codes'));
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT f.* INTO target FROM business.file f
    WHERE f.id = p_file AND f.account_id = p_account FOR UPDATE;
    IF target.id IS NULL OR NOT EXISTS (SELECT 1 FROM business.file_line l
        WHERE l.file_id = p_file AND l.row_no = p_row) THEN
        RETURN 'NOT_FOUND';
    END IF;
    -- A charge is uploaded again: a corrected line would lose its mandate.
    IF target.state <> 'checked' OR target.kind = 'collections' THEN
        RETURN 'NOT_OPEN';
    END IF;
    IF (SELECT coalesce(sum(l.amount_minor), 0) FROM business.file_line l
        WHERE l.file_id = p_file AND l.row_no <> p_row AND NOT l.left_out)
        + coalesce(v_amount, 0) > 9223372036854775807 THEN
        RETURN 'TOTAL';
    END IF;
    IF EXISTS (SELECT 1 FROM business.file_line l WHERE l.file_id = p_file
        AND l.row_no <> p_row AND NOT l.left_out
        AND l.target_hash = v_hash AND l.amount_minor = v_amount) THEN
        marks := marks || '{duplicate_in_file}';
    END IF;
    IF business.paid_recently(p_account, p_file, v_hash, v_amount, p_days) THEN
        marks := marks || '{paid_recently}';
    END IF;
    IF business.details_differ(p_account, v_target, v_hash) THEN
        marks := marks || '{details_differ}';
    END IF;
    UPDATE business.file_line SET target_id = v_target, masked = p ->> 'masked',
        target_hash = v_hash, amount_minor = v_amount, reference_ref = p ->> 'reference_ref',
        left_out = false, codes = ARRAY(SELECT DISTINCT c FROM unnest(marks) AS c ORDER BY c),
        verdict = CASE WHEN (p ->> 'faulty')::boolean OR v_target IS NULL OR v_hash IS NULL
            OR v_amount IS NULL OR 'details_differ' = ANY (marks) THEN 'faulty'
            WHEN cardinality(marks) > 0 THEN 'warning' ELSE 'good' END
    WHERE file_id = p_file AND row_no = p_row;
    PERFORM business.recount_file(p_file);
    RETURN 'OK';
END $$;

-- Sends a checked file for approval; the order is made in the same transaction (BUS-036).
CREATE FUNCTION business.submit_file(p_account text, p_file text, p_hash text, p_reason text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT f.* INTO target FROM business.file f
    WHERE f.id = p_file AND f.account_id = p_account FOR UPDATE;
    IF target.id IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    IF target.state <> 'checked' THEN
        RETURN 'NOT_OPEN';
    END IF;
    IF EXISTS (SELECT 1 FROM business.file_line l WHERE l.file_id = p_file
        AND NOT l.left_out AND l.verdict = 'faulty') OR target.number = 0 THEN
        RETURN 'FAULTY';
    END IF;
    IF target.content_hash IS DISTINCT FROM p_hash THEN
        RETURN 'CONTENT_CHANGED';
    END IF;
    IF EXISTS (SELECT 1 FROM business.file f WHERE f.account_id = p_account
        AND f.items_hash = target.items_hash AND f.source_wallet = target.source_wallet
        AND f.id <> p_file AND NOT (target.copy_failed AND f.id = target.copy_of)
        AND f.state IN ('submitted', 'approved', 'scheduled', 'executing', 'finished',
            'stopped')) THEN
        IF p_reason IS NULL THEN
            RETURN 'DUPLICATE';
        END IF;
        -- The approvers see the warning on every line.
        UPDATE business.file_line SET verdict = 'warning', codes = codes || '{paid_recently}'
        WHERE file_id = p_file AND NOT left_out AND NOT 'paid_recently' = ANY (codes);
    END IF;
    UPDATE business.orders SET content_hash = p_hash, amount_minor = target.total_minor
    WHERE content_id = p_file AND state = 'draft';
    UPDATE business.file SET state = 'submitted', duplicate_reason = p_reason
    WHERE id = p_file;
    RETURN 'OK';
END $$;

-- At execution: something differs from what was approved, so nothing is sent (BUS-041).
CREATE FUNCTION business.return_file(p_file text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    PERFORM business.return_order(o.id, 'order.file_differs') FROM business.orders o
    WHERE o.content_id = p_file AND o.state = 'approved' AND NOT o.release_started;
    UPDATE business.file SET content_hash = NULL, fee_minor = NULL, execution_day = NULL
    WHERE id = p_file AND state = 'checked';
END $$;

-- No cover: the file waits until its execution day has passed, then it is over (BUS-042).
CREATE FUNCTION business.uncovered_file(p_file text, p_today date) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    day date;
BEGIN
    -- A day that has not come discards nothing.
    p_today := least(p_today, (transaction_timestamp() AT TIME ZONE 'UTC')::date);
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    UPDATE business.file SET state = 'scheduled', execution_day =
        coalesce(execution_day, greatest(execute_on, p_today))
    WHERE id = p_file AND state IN ('approved', 'scheduled') RETURNING execution_day INTO day;
    IF day IS NULL THEN
        RETURN 'WAITS';
    END IF;
    IF p_today <= day THEN
        -- The creator is told once.
        UPDATE business.file SET uncovered_told = true
        WHERE id = p_file AND NOT uncovered_told;
        RETURN CASE WHEN FOUND THEN 'TELL' ELSE 'WAITS' END;
    END IF;
    UPDATE business.file SET reason = 'WLT-2165' WHERE id = p_file;
    UPDATE business.orders SET state = 'withdrawn'
    WHERE content_id = p_file AND state = 'approved' AND NOT release_started;
    RETURN 'DISCARDED';
END $$;

-- A file with a later date waits for it (§3.4).
CREATE FUNCTION business.schedule_file(p_file text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    UPDATE business.file SET state = 'scheduled' WHERE id = p_file AND state = 'approved';
END $$;

-- Before the container leaves: every line is marked as being sent. The same container is
-- sent again under the same ID until it is answered, never anything else.
CREATE FUNCTION business.begin_send(p_file text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT f.* INTO target FROM business.file f WHERE f.id = p_file FOR UPDATE;
    -- A charge never leaves as a container of payments.
    IF target.kind = 'collections' THEN
        RETURN false;
    END IF;
    IF target.state IN ('approved', 'scheduled') THEN
        UPDATE business.file SET state = 'executing' WHERE id = p_file;
        UPDATE business.file_line SET state = 'sending'
        WHERE file_id = p_file AND NOT left_out;
        RETURN true;
    END IF;
    RETURN coalesce(target.state = 'executing', false);
END $$;

-- The file ends when every line that was sent is final; a stopped file stays stopped.
CREATE FUNCTION business.finish_file(p_file text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    done record;
BEGIN
    -- A charge goes line by line: what has not left yet is still to come.
    IF EXISTS (SELECT 1 FROM business.file_line l JOIN business.file f ON f.id = l.file_id
        WHERE l.file_id = p_file AND (l.state IN ('sending', 'pending')
        OR (l.state = 'not_sent' AND NOT l.left_out AND f.kind = 'collections'
            AND f.state = 'executing'))) THEN
        RETURN NULL;
    END IF;
    UPDATE business.file f
    SET state = CASE f.state WHEN 'executing' THEN 'finished' ELSE f.state END
    WHERE f.id = p_file AND (f.state = 'executing' OR (f.state = 'stopped' AND EXISTS (
        SELECT 1 FROM business.orders o WHERE o.content_id = p_file
        AND o.state IN ('approved', 'executing'))))
    RETURNING f.account_id, f.currency, f.kind INTO done;
    IF done.account_id IS NULL THEN
        RETURN NULL;
    END IF;
    -- A report of movement proves that it took the container.
    UPDATE business.orders SET state = 'executing', handed = true
    WHERE content_id = p_file AND state = 'approved' AND release_started;
    PERFORM business.finish_order(p_file, CASE
        WHEN count(*) FILTER (WHERE l.state = 'completed') = count(*) THEN 'completed'
        WHEN count(*) FILTER (WHERE l.state = 'completed') = 0 THEN 'failed'
        ELSE 'partly' END)
    FROM business.file_line l WHERE l.file_id = p_file AND NOT l.left_out;
    RETURN jsonb_build_object('account', done.account_id, 'sums', CASE
        WHEN done.kind <> 'salaries' THEN (SELECT jsonb_agg(
        jsonb_build_object('state', 'BUSINESS_LINE_STATE_' || upper(s.state), 'count', s.n,
            'sum', jsonb_build_object('currencyCode', done.currency,
                'minorUnits', s.total::text)) ORDER BY s.state)
        FROM (SELECT l.state, count(*) AS n, sum(l.amount_minor) AS total
            FROM business.file_line l WHERE l.file_id = p_file AND NOT l.left_out
            GROUP BY l.state) AS s) ELSE '[]'::jsonb END);
END $$;

-- What movement reports of one line; a final state never changes.
CREATE FUNCTION business.line_result(p_file text, p_row int, p_state text, p_movement text,
    p_reason text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    UPDATE business.file_line SET state = p_state,
        movement_id = coalesce(movement_id, p_movement), reason = p_reason
    WHERE file_id = p_file AND row_no = p_row AND state IN ('sending', 'pending')
        AND state <> p_state;
    RETURN business.finish_file(p_file);
END $$;

-- Stops a file (BUS-045). Before it is sent every line is cancelled. On its way only the rows
-- that movement names as never sent are cancelled; without them the caller has to ask.
CREATE FUNCTION business.stop_file(p_account text, p_file text, p_rows int[]) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
    of_order business.orders;
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT f.* INTO target FROM business.file f
    WHERE f.id = p_file AND f.account_id = p_account FOR UPDATE;
    IF target.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    SELECT o.* INTO of_order FROM business.orders o WHERE o.content_id = p_file FOR UPDATE;
    IF target.state IN ('checked', 'submitted', 'approved', 'scheduled') THEN
        UPDATE business.file_line SET state = 'cancelled'
        WHERE file_id = p_file AND NOT left_out AND verdict <> 'faulty';
        UPDATE business.orders SET state = 'withdrawn'
        WHERE id = of_order.id AND state IN ('draft', 'waiting', 'approved')
            AND NOT release_started;
        UPDATE business.file SET state = 'discarded'
        WHERE id = p_file AND state <> 'discarded';
    ELSIF target.state = 'executing' AND target.kind = 'collections' THEN
        UPDATE business.file_line SET state = 'sending'
        WHERE file_id = p_file AND state = 'not_sent' AND NOT left_out;
        IF NOT FOUND THEN
            RETURN jsonb_build_object('outcome', 'NOT_STOPPABLE');
        END IF;
        -- Those just marked never left: every line that did has its time of sending.
        UPDATE business.file_line l SET state = 'cancelled' FROM business.debit d
        WHERE l.file_id = p_file AND d.file_id = l.file_id AND d.row_no = l.row_no
            AND l.state = 'sending' AND d.sent_at IS NULL;
        UPDATE business.file SET state = 'stopped' WHERE id = p_file;
    ELSIF target.state = 'executing' THEN
        -- Until movement has taken the container, nobody can say what was not sent.
        IF NOT coalesce(of_order.handed, false) THEN
            RETURN jsonb_build_object('outcome', 'UNANSWERED');
        END IF;
        IF p_rows IS NULL THEN
            RETURN jsonb_build_object('outcome', 'ASK');
        END IF;
        UPDATE business.file_line SET state = 'cancelled'
        WHERE file_id = p_file AND row_no = ANY (p_rows) AND state = 'sending';
        IF NOT FOUND THEN
            RETURN jsonb_build_object('outcome', 'NOT_STOPPABLE');
        END IF;
        UPDATE business.file SET state = 'stopped' WHERE id = p_file;
    ELSIF target.state = 'finished' THEN
        RETURN jsonb_build_object('outcome', 'NOT_STOPPABLE');
    ELSIF target.state <> 'stopped' AND NOT (target.state = 'discarded' AND EXISTS (
        SELECT 1 FROM business.file_line l WHERE l.file_id = p_file
        AND l.state = 'cancelled')) THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    RETURN (SELECT jsonb_build_object('outcome', 'OK', 'state', (SELECT
            'BUSINESS_FILE_STATE_' || upper(f.state) FROM business.file f WHERE f.id = p_file),
        'cancelled', count(*) FILTER (WHERE l.state = 'cancelled'),
        'sent', count(*) FILTER (WHERE l.state NOT IN ('cancelled', 'not_sent')))
        FROM business.file_line l WHERE l.file_id = p_file);
END $$;

-- A new file from lines of an earlier one, which is checked and approved like any other
-- (BUS-044). The same failed lines give the same living copy.
CREATE FUNCTION business.copy_file(p_account text, p_source text, p_id text, p_creator text,
    p_failed boolean) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    source business.file;
    made text;
BEGIN
    PERFORM 1 FROM business.account a WHERE a.id = p_account FOR UPDATE;
    SELECT f.* INTO source FROM business.file f
    WHERE f.id = p_source AND f.account_id = p_account FOR UPDATE;
    IF source.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    END IF;
    IF source.kind = 'collections' OR source.state NOT IN ('finished', 'stopped')
        OR EXISTS (SELECT 1
        FROM business.file_line l WHERE l.file_id = p_source
        AND l.state IN ('sending', 'pending')) THEN
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    IF p_failed THEN
        SELECT f.id INTO made FROM business.file f WHERE f.copy_of = p_source
            AND f.copy_failed AND f.state NOT IN ('rejected', 'discarded');
        IF made IS NOT NULL THEN
            RETURN jsonb_build_object('outcome', 'OK', 'file', made);
        END IF;
        IF NOT EXISTS (SELECT 1 FROM business.file_line l WHERE l.file_id = p_source
            AND l.state IN ('failed', 'refused')) THEN
            RETURN jsonb_build_object('outcome', 'NOT_OPEN');
        END IF;
    ELSIF source.kind <> 'salaries' OR source.state <> 'finished' OR EXISTS (
        SELECT 1 FROM business.file f WHERE f.account_id = p_account AND f.kind = 'salaries'
        AND f.source_wallet = source.source_wallet AND f.state = 'finished'
        AND (f.created_at, f.id) > (source.created_at, source.id)) THEN
        -- The next salary file begins with the last finished one (BUS-052).
        RETURN jsonb_build_object('outcome', 'NOT_OPEN');
    END IF;
    INSERT INTO business.file (id, account_id, creator_id, kind, format, state,
        source_wallet, currency, file_hash, copy_of, copy_failed)
    VALUES (p_id, p_account, p_creator, source.kind, source.format, 'uploaded',
        source.source_wallet, source.currency, source.file_hash, p_source, p_failed);
    RETURN jsonb_build_object('outcome', 'OK', 'file', p_id);
END $$;

-- The container is refused as a whole.
CREATE FUNCTION business.refuse_file(p_file text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    UPDATE business.file_line SET state = 'refused'
    WHERE file_id = p_file AND state = 'sending';
    RETURN business.finish_file(p_file);
END $$;

REVOKE INSERT, UPDATE, DELETE ON business.file, business.file_line, business.upload,
    business.upload_part FROM business_write;
GRANT EXECUTE ON FUNCTION
    business.take_part(jsonb, bytea), business.make_file(text, text, text),
    business.drop_upload(text, text), business.reject_file(text, text, int[]),
    business.put_lines(text, jsonb, text, int),
    business.price_file(text, bigint, text, bigint),
    business.leave_out(text, text, int, text),
    business.correct_line(text, text, int, jsonb, int),
    business.submit_file(text, text, text, text), business.return_file(text),
    business.uncovered_file(text, date), business.begin_send(text),
    business.line_result(text, int, text, text, text), business.refuse_file(text),
    business.schedule_file(text), business.stop_file(text, text, int[]), business.finish_file(text),
    business.copy_file(text, text, text, text, boolean)
    TO business_write;
