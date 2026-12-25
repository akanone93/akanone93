-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The only way to write what 0346 holds, and the forms in which it is read.

CREATE FUNCTION business.money(p_currency text, p_units bigint) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('currencyCode', p_currency, 'minorUnits', p_units::text);
$$;

CREATE FUNCTION business.invoice_json(i business.invoice) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('invoiceId', (i).id, 'number', (i).number,
        'series', (i).series, 'customerRef', (i).customer_ref, 'lines', (i).lines,
        'net', business.money((i).currency, (i).net),
        'tax', business.money((i).currency, (i).tax),
        'gross', business.money((i).currency, (i).gross),
        'paid', business.money((i).currency, (i).paid),
        'open', business.money((i).currency,
            greatest((i).gross - (i).paid - (i).credited, 0)),
        'dueDate', (i).due_date::text, 'reference', (i).reference,
        'state', 'BUSINESS_INVOICE_STATE_' || upper((i).state),
        'remindersSent', (i).reminders_sent, 'reminderPlan', (i).reminder_plan));
$$;

CREATE FUNCTION business.collection_json(c business.collection) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('collectionId', (c).id, 'titleRef',
        (c).title_ref, 'state', 'BUSINESS_COLLECTION_STATE_' || upper((c).state),
        'dueDate', (c).due_date::text,
        'paidCount', count(*) FILTER (WHERE l.paid >= l.amount),
        'openCount', count(*) FILTER (WHERE l.paid < l.amount),
        'overdueCount', count(*) FILTER (WHERE l.paid < l.amount
            AND (c).due_date < business.today()),
        'paidSum', business.money((c).currency, coalesce(sum(l.paid), 0)::bigint),
        'openSum', business.money((c).currency,
            coalesce(sum(greatest(l.amount - l.paid, 0)), 0)::bigint)))
    FROM business.line l WHERE l.collection_id = (c).id AND NOT l.removed;
$$;

-- What a payment or a credit leaves: the sum, the state and when the item ended.
CREATE FUNCTION business.settle(p_invoice text, p_credited bigint) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE business.invoice i SET paid = business.received(i.id), credited = p_credited,
        state = CASE WHEN business.received(i.id) + p_credited >= i.gross THEN 'paid'
            WHEN i.due_date < business.today() THEN 'overdue'
            WHEN business.received(i.id) > 0 THEN 'partly_paid'
            WHEN i.seen_at IS NOT NULL THEN 'seen' ELSE 'sent' END,
        closed_at = CASE WHEN business.received(i.id) + p_credited >= i.gross
            THEN coalesce(i.closed_at, transaction_timestamp()) END
    WHERE i.id = p_invoice;
$$;

CREATE FUNCTION business.settle_line(p_collection uuid, p_line integer) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    open_lines boolean;
BEGIN
    UPDATE business.line SET paid = business.received_line(p_collection, p_line)
    WHERE collection_id = p_collection AND line = p_line;
    open_lines := EXISTS (SELECT 1 FROM business.line l WHERE l.collection_id = p_collection
        AND NOT l.removed AND l.paid < l.amount);
    UPDATE business.collection SET state = CASE WHEN open_lines THEN 'open' ELSE 'closed' END
    WHERE id = p_collection AND ((state = 'open' AND NOT open_lines)
        OR (state = 'closed' AND open_lines AND closed_by IS NULL));
END $$;

CREATE FUNCTION business.create_invoice(p_id text, p_account text, p_wallet text, p jsonb,
    p_actor text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made business.invoice;
BEGIN
    PERFORM business.own_wallet(p_account, p_wallet);
    INSERT INTO business.invoice (id, account_id, wallet_id, series, customer_ref, lines,
        currency, net, tax, gross, due_date, state, reminder_plan, created_by)
    VALUES (p_id, p_account, p_wallet, p ->> 'series', p ->> 'customer', p -> 'lines',
        p ->> 'currency', (p ->> 'net')::bigint, (p ->> 'tax')::bigint,
        (p ->> 'gross')::bigint, (p ->> 'due')::date, 'draft', p ->> 'plan', p_actor)
    RETURNING * INTO made;
    PERFORM business.note(p_account, p_actor, 'invoice.created', p_id, NULL);
    RETURN business.invoice_json(made);
END $$;

CREATE FUNCTION business.change_invoice(p_account text, p_id text, p jsonb, p_actor text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.invoice;
BEGIN
    SELECT i.* INTO found_row FROM business.invoice i
    WHERE i.id = p_id AND i.account_id = p_account FOR UPDATE;
    IF found_row.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF found_row.state <> 'draft' THEN
        RETURN jsonb_build_object('outcome', 'LOCKED');
    END IF;
    UPDATE business.invoice SET lines = p -> 'lines', currency = p ->> 'currency',
        net = (p ->> 'net')::bigint, tax = (p ->> 'tax')::bigint,
        gross = (p ->> 'gross')::bigint, due_date = (p ->> 'due')::date,
        customer_ref = p ->> 'customer'
    WHERE id = p_id RETURNING * INTO found_row;
    PERFORM business.note(p_account, p_actor, 'invoice.changed', p_id, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'invoice', business.invoice_json(found_row));
END $$;

-- Sends a draft, with the next number of its series, or gives a sent invoice a new link,
-- which ends the one before.
CREATE FUNCTION business.send_invoice(p_account text, p_id text, p_hash bytea,
    p_reference text, p_registration text, p_actor text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.invoice;
    next_number integer;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT i.* INTO found_row FROM business.invoice i
    WHERE i.id = p_id AND i.account_id = p_account FOR UPDATE;
    IF found_row.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF found_row.state = 'cancelled' THEN
        RETURN jsonb_build_object('outcome', 'LOCKED');
    ELSIF found_row.state = 'draft' THEN
        INSERT INTO business.series AS s (account_id, kind, series, last)
        VALUES (p_account, 'invoice', found_row.series, 1)
        ON CONFLICT (account_id, kind, series) DO UPDATE SET last = s.last + 1
        RETURNING s.last INTO next_number;
        UPDATE business.invoice SET state = 'sent', number = next_number,
            reference = p_reference, link_hash = p_hash,
            registration = p_registration
        WHERE id = p_id;
        INSERT INTO business.reference (account_id, reference, invoice_id)
        VALUES (p_account, p_reference, p_id);
    ELSIF found_row.link_hash = p_hash THEN
        -- The same request again: its number and its link stand.
        RETURN jsonb_build_object('outcome', 'OK');
    ELSE
        UPDATE business.invoice SET link_hash = p_hash WHERE id = p_id;
    END IF;
    PERFORM business.note(p_account, p_actor, 'invoice.sent', p_id, NULL);
    RETURN jsonb_build_object('outcome', 'OK');
END $$;

-- A credit note with the next number of the credit series; with p_cancel the whole open
-- amount, which ends an invoice on which nothing was paid. A draft is only cancelled.
CREATE FUNCTION business.credit_invoice(p_account text, p_id text, p_amount bigint,
    p_reason text, p_registration text, p_cancel boolean, p_actor text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.invoice;
    next_number integer;
    value bigint;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT i.* INTO found_row FROM business.invoice i
    WHERE i.id = p_id AND i.account_id = p_account FOR UPDATE;
    IF found_row.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF p_cancel AND found_row.state = 'draft' THEN
        UPDATE business.invoice SET state = 'cancelled', closed_at = transaction_timestamp()
        WHERE id = p_id;
        PERFORM business.note(p_account, p_actor, 'invoice.cancelled', p_id, NULL);
        RETURN jsonb_build_object('outcome', 'OK');
    ELSIF found_row.state IN ('draft', 'cancelled')
        OR (p_cancel AND (found_row.paid > 0 OR found_row.state = 'paid')) THEN
        RETURN jsonb_build_object('outcome', 'LOCKED');
    END IF;
    value := CASE WHEN p_cancel THEN found_row.gross - found_row.credited ELSE p_amount END;
    IF value <= 0 OR value > found_row.gross - found_row.credited THEN
        RETURN jsonb_build_object('outcome', 'TOO_HIGH');
    END IF;
    INSERT INTO business.series AS s (account_id, kind, series, last)
    VALUES (p_account, 'credit', found_row.series, 1)
    ON CONFLICT (account_id, kind, series) DO UPDATE SET last = s.last + 1
    RETURNING s.last INTO next_number;
    INSERT INTO business.credit_note (account_id, series, number, invoice_id, amount,
        reason_ref, registration, created_by)
    VALUES (p_account, found_row.series, next_number, p_id, value, p_reason, p_registration,
        p_actor);
    IF p_cancel THEN
        UPDATE business.invoice SET state = 'cancelled', credited = found_row.credited + value,
            closed_at = transaction_timestamp() WHERE id = p_id;
    ELSE
        PERFORM business.settle(p_id, found_row.credited + value);
    END IF;
    PERFORM business.note(p_account, p_actor,
        CASE WHEN p_cancel THEN 'invoice.cancelled' ELSE 'invoice.credited' END, p_id, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'number', next_number, 'series',
        found_row.series);
END $$;

-- The number, signature and code of the authority, once for each document.
CREATE FUNCTION business.registered(p jsonb) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.invoice i SET registration = 'done', authority = d.value -> 'authority'
    FROM jsonb_array_elements(p) AS d WHERE i.id = d.value ->> 'invoice'
        AND d.value ->> 'credit' IS NULL AND i.registration IN ('waiting', 'late');
    UPDATE business.credit_note c SET registration = 'done', authority = d.value -> 'authority'
    FROM jsonb_array_elements(p) AS d WHERE c.invoice_id = d.value ->> 'invoice'
        AND c.number = (d.value ->> 'credit')::integer AND c.registration IN ('waiting', 'late');
    RETURN 'DONE';
END $$;

-- What a link shows: nothing for an unknown, replaced or ended one, nor before the invoice
-- may be handed out (BUS-076, BUS-086). The first opening marks it seen.
CREATE FUNCTION business.open_invoice(p_hash bytea) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.invoice;
BEGIN
    SELECT i.* INTO found_row FROM business.invoice i
    WHERE i.link_hash = p_hash AND i.state <> 'draft' AND i.registration <> 'waiting'
        AND (i.closed_at IS NULL
            OR i.closed_at > transaction_timestamp() - interval '90 days');
    IF found_row.id IS NULL THEN
        RETURN NULL;
    END IF;
    IF found_row.seen_at IS NULL THEN
        UPDATE business.invoice SET seen_at = transaction_timestamp(),
            state = CASE state WHEN 'sent' THEN 'seen' ELSE state END
        WHERE id = found_row.id AND seen_at IS NULL;
        SELECT i.* INTO found_row FROM business.invoice i WHERE i.id = found_row.id;
    END IF;
    RETURN jsonb_build_object('invoice',
        business.invoice_json(found_row) - 'reminderPlan' - 'remindersSent')::text;
END $$;

-- Money came to an account: counted once, to the item of the same company that carries the
-- reference in the same currency; otherwise it stays unmatched (BUS-073, BUS-081).
CREATE FUNCTION business.book_payment(p_movement text, p_wallet text, p_amount bigint,
    p_currency text, p_reference text, p_received timestamptz) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company text;
    claim business.reference;
    bill business.invoice;
    row_line business.line;
BEGIN
    -- One after another for a movement: its return may be heard first.
    PERFORM pg_advisory_xact_lock(7392, hashtext(p_movement));
    IF EXISTS (SELECT 1 FROM business.returned r WHERE r.movement_id = p_movement) THEN
        RETURN jsonb_build_object('outcome', 'RETURNED');
    END IF;
    SELECT a.id INTO company FROM business.account a
    WHERE a.wallet_ids @> ARRAY[p_wallet] AND a.state <> 'closed' FOR UPDATE;
    IF company IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_OURS');
    END IF;
    INSERT INTO business.payment (movement_id, account_id, wallet_id, amount, currency,
        reference, received_at)
    VALUES (p_movement, company, p_wallet, p_amount, p_currency, left(p_reference, 100),
        p_received)
    ON CONFLICT (movement_id) DO NOTHING;
    IF NOT FOUND THEN
        RETURN jsonb_build_object('outcome', 'ALREADY');
    END IF;
    SELECT r.* INTO claim FROM business.reference r
    WHERE r.account_id = company AND r.reference = p_reference;
    IF claim.invoice_id IS NOT NULL THEN
        SELECT i.* INTO bill FROM business.invoice i WHERE i.id = claim.invoice_id FOR UPDATE;
        IF bill.state <> 'cancelled' AND bill.currency = p_currency THEN
            UPDATE business.payment SET invoice_id = bill.id WHERE movement_id = p_movement;
            PERFORM business.settle(bill.id, bill.credited);
            SELECT i.* INTO bill FROM business.invoice i WHERE i.id = bill.id;
            RETURN jsonb_build_object('outcome', 'MATCHED', 'account', company,
                'invoice', bill.id, 'open', greatest(bill.gross - bill.paid - bill.credited, 0));
        END IF;
    ELSIF claim.collection_id IS NOT NULL THEN
        SELECT l.* INTO row_line FROM business.line l
        JOIN business.collection c ON c.id = l.collection_id
        WHERE l.collection_id = claim.collection_id AND l.line = claim.line AND NOT l.removed
            AND c.state <> 'cancelled' AND c.currency = p_currency FOR UPDATE OF l, c;
        IF row_line.line IS NOT NULL THEN
            UPDATE business.payment SET collection_id = claim.collection_id, line = claim.line
            WHERE movement_id = p_movement;
            PERFORM business.settle_line(claim.collection_id, claim.line);
            RETURN jsonb_build_object('outcome', 'MATCHED', 'account', company,
                'collection', claim.collection_id,
                'open', greatest(row_line.amount - row_line.paid - p_amount, 0));
        END IF;
    END IF;
    RETURN jsonb_build_object('outcome', 'UNMATCHED', 'account', company);
END $$;

-- A user matches an unmatched payment to an invoice of the same company, with the record of
-- who did so.
CREATE FUNCTION business.match_payment(p_account text, p_movement text, p_invoice text,
    p_wallets text[], p_actor text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    money business.payment;
    bill business.invoice;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT p.* INTO money FROM business.payment p WHERE p.movement_id = p_movement
        AND p.account_id = p_account AND p.wallet_id = ANY (p_wallets) FOR UPDATE;
    SELECT i.* INTO bill FROM business.invoice i
    WHERE i.id = p_invoice AND i.account_id = p_account FOR UPDATE;
    IF money.movement_id IS NULL OR bill.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF money.invoice_id IS NOT NULL OR money.collection_id IS NOT NULL
        OR money.returned_at IS NOT NULL THEN
        RETURN jsonb_build_object('outcome', 'TAKEN');
    ELSIF bill.state IN ('draft', 'cancelled', 'paid') THEN
        RETURN jsonb_build_object('outcome', 'LOCKED');
    ELSIF bill.currency <> money.currency THEN
        RETURN jsonb_build_object('outcome', 'CURRENCY');
    END IF;
    UPDATE business.payment SET invoice_id = bill.id, matched_by = p_actor
    WHERE movement_id = p_movement;
    PERFORM business.settle(bill.id, bill.credited);
    SELECT i.* INTO bill FROM business.invoice i WHERE i.id = bill.id;
    PERFORM business.note(p_account, p_actor, 'payment.matched', p_movement, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'invoice', business.invoice_json(bill),
        'amount', money.amount, 'open', greatest(bill.gross - bill.paid - bill.credited, 0));
END $$;

-- A payment came back: once, and the amount is open again (BUS-074).
CREATE FUNCTION business.return_payment(p_movement text, p_reason text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    money business.payment;
BEGIN
    PERFORM pg_advisory_xact_lock(7392, hashtext(p_movement));
    INSERT INTO business.returned (movement_id) VALUES (p_movement) ON CONFLICT DO NOTHING;
    PERFORM 1 FROM business.account a JOIN business.payment p ON p.account_id = a.id
    WHERE p.movement_id = p_movement FOR UPDATE OF a;
    UPDATE business.payment SET returned_at = transaction_timestamp(),
        return_reason = left(p_reason, 100)
    WHERE movement_id = p_movement AND returned_at IS NULL RETURNING * INTO money;
    IF money.movement_id IS NULL THEN
        RETURN 'NOTHING';
    END IF;
    IF money.invoice_id IS NOT NULL THEN
        PERFORM business.settle(money.invoice_id,
            (SELECT i.credited FROM business.invoice i WHERE i.id = money.invoice_id));
    ELSIF money.collection_id IS NOT NULL THEN
        PERFORM business.settle_line(money.collection_id, money.line);
    END IF;
    RETURN 'RETURNED';
END $$;

CREATE FUNCTION business.create_collection(p_id uuid, p_account text, p_wallet text, p jsonb,
    p_actor text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made business.collection;
BEGIN
    PERFORM business.own_wallet(p_account, p_wallet);
    INSERT INTO business.collection (id, account_id, wallet_id, title_ref, currency, due_date,
        state, created_by)
    VALUES (p_id, p_account, p_wallet, p ->> 'title', p ->> 'currency', (p ->> 'due')::date,
        'open', p_actor)
    RETURNING * INTO made;
    INSERT INTO business.line (collection_id, line, account_id, payer_ref, amount, reference)
    SELECT p_id, e.ordinality, p_account, e.value ->> 'payer', (e.value ->> 'amount')::bigint,
        e.value ->> 'reference'
    FROM jsonb_array_elements(p -> 'payers') WITH ORDINALITY AS e;
    INSERT INTO business.reference (account_id, reference, collection_id, line)
    SELECT p_account, l.reference, p_id, l.line FROM business.line l WHERE l.collection_id = p_id;
    PERFORM business.note(p_account, p_actor, 'collection.created', p_id::text, NULL);
    RETURN business.collection_json(made);
END $$;

-- Adds payers and changes or removes lines on which nothing was paid; each changed payer is
-- told. An entry without a line number that removes names the payer (BUS-082, BUS-083).
CREATE FUNCTION business.change_collection(p_account text, p_id uuid, p_payers jsonb,
    p_actor text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.collection;
    changes jsonb;
    last_line integer;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT c.* INTO found_row FROM business.collection c
    WHERE c.id = p_id AND c.account_id = p_account FOR UPDATE;
    IF found_row.id IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF found_row.state <> 'open' THEN
        RETURN jsonb_build_object('outcome', 'STATE');
    END IF;
    -- Each entry with the line that it means; none for a new payer.
    SELECT coalesce(jsonb_agg(e.value || jsonb_build_object('target', l.line, 'had', l.paid,
            'old', l.reference)), '[]'::jsonb) INTO changes
    FROM jsonb_array_elements(p_payers) AS e
    LEFT JOIN business.line l ON l.collection_id = p_id AND NOT l.removed
        AND (l.line = (e.value ->> 'line')::integer OR (e.value ->> 'line' IS NULL
            AND (e.value ->> 'remove')::boolean AND l.payer_ref = e.value ->> 'payer'));
    IF EXISTS (SELECT 1 FROM jsonb_array_elements(changes) AS c WHERE c.value ->> 'target' IS NULL
            AND (c.value ->> 'line' IS NOT NULL OR (c.value ->> 'remove')::boolean)) THEN
        RETURN jsonb_build_object('outcome', 'NOT_FOUND');
    ELSIF EXISTS (SELECT 1 FROM jsonb_array_elements(changes) AS c
            WHERE (c.value ->> 'had')::bigint > 0) THEN
        RETURN jsonb_build_object('outcome', 'PAID');
    ELSIF EXISTS (SELECT 1 FROM jsonb_array_elements(changes) AS c
            WHERE c.value ->> 'target' IS NOT NULL
            GROUP BY c.value ->> 'target' HAVING count(*) > 1) THEN
        RETURN jsonb_build_object('outcome', 'TWICE');
    END IF;
    UPDATE business.line l SET removed = (c.value ->> 'remove')::boolean,
        payer_ref = c.value ->> 'payer',
        amount = CASE WHEN (c.value ->> 'remove')::boolean THEN l.amount
            ELSE (c.value ->> 'amount')::bigint END
    FROM jsonb_array_elements(changes) AS c
    WHERE l.collection_id = p_id AND l.line = (c.value ->> 'target')::integer;
    SELECT coalesce(max(line), 0) INTO last_line FROM business.line WHERE collection_id = p_id;
    INSERT INTO business.line (collection_id, line, account_id, payer_ref, amount, reference)
    SELECT p_id, last_line + e.ordinality, p_account, e.value ->> 'payer',
        (e.value ->> 'amount')::bigint, e.value ->> 'reference'
    FROM jsonb_array_elements(changes) WITH ORDINALITY AS e WHERE e.value ->> 'target' IS NULL;
    INSERT INTO business.reference (account_id, reference, collection_id, line)
    SELECT p_account, l.reference, p_id, l.line FROM business.line l
    WHERE l.collection_id = p_id AND l.line > last_line;
    INSERT INTO business.notice (kind, collection_id, line, day)
    SELECT 'changed', p_id, (c.value ->> 'target')::integer, business.today()
    FROM jsonb_array_elements(changes) AS c WHERE c.value ->> 'target' IS NOT NULL;
    PERFORM business.note(p_account, p_actor, 'collection.changed', p_id::text, NULL);
    RETURN jsonb_build_object('outcome', 'OK', 'collection',
        business.collection_json(found_row));
END $$;

CREATE FUNCTION business.close_collection(p_account text, p_id uuid, p_cancel boolean,
    p_actor text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_row business.collection;
BEGIN
    PERFORM 1 FROM business.account WHERE id = p_account FOR UPDATE;
    SELECT c.* INTO found_row FROM business.collection c
    WHERE c.id = p_id AND c.account_id = p_account FOR UPDATE;
    IF found_row.id IS NULL THEN
        RETURN 'NOT_FOUND';
    ELSIF found_row.state <> 'open' THEN
        RETURN 'STATE';
    ELSIF p_cancel AND EXISTS (SELECT 1 FROM business.line l
            WHERE l.collection_id = p_id AND l.paid > 0) THEN
        RETURN 'PAID';
    END IF;
    UPDATE business.collection SET state = CASE WHEN p_cancel THEN 'cancelled' ELSE 'closed' END,
        closed_by = p_actor WHERE id = p_id;
    PERFORM business.note(p_account, p_actor, 'collection.closed', p_id::text, NULL);
    RETURN 'OK';
END $$;

-- Marks what is overdue and writes the reminders that the plan (days after the due date) asks
-- for now: one a day and item, none for what is paid or cancelled (BUS-077, BUS-082).
CREATE FUNCTION business.take_reminders(p_plan integer[]) RETURNS integer
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    bills integer;
    payers integer;
BEGIN
    UPDATE business.invoice SET state = 'overdue'
    WHERE state IN ('sent', 'seen', 'partly_paid') AND due_date < business.today();
    WITH added AS (
        INSERT INTO business.notice (kind, invoice_id, day)
        SELECT 'reminder', i.id, business.today() FROM business.invoice i
        WHERE i.state = 'overdue' AND i.reminder_plan IS DISTINCT FROM 'none'
            AND i.registration <> 'waiting' AND i.reminders_sent < cardinality(p_plan)
            AND business.today() >= i.due_date + p_plan[i.reminders_sent + 1]
        ON CONFLICT DO NOTHING RETURNING invoice_id
    )
    UPDATE business.invoice SET reminders_sent = reminders_sent + 1
    WHERE id IN (SELECT invoice_id FROM added);
    GET DIAGNOSTICS bills = ROW_COUNT;
    WITH added AS (
        INSERT INTO business.notice (kind, collection_id, line, day)
        SELECT 'reminder', l.collection_id, l.line, business.today() FROM business.collection c
        JOIN business.line l ON l.collection_id = c.id
        WHERE c.state = 'open' AND NOT l.removed AND l.paid < l.amount
            AND l.reminders_sent < cardinality(p_plan)
            AND business.today() >= c.due_date + p_plan[l.reminders_sent + 1]
        ON CONFLICT DO NOTHING RETURNING collection_id, line
    )
    UPDATE business.line SET reminders_sent = reminders_sent + 1
    WHERE (collection_id, line) IN (SELECT collection_id, line FROM added);
    GET DIAGNOSTICS payers = ROW_COUNT;
    RETURN bills + payers;
END $$;

CREATE FUNCTION business.notices_done(p_ids uuid[]) RETURNS integer
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (UPDATE business.notice SET done = true WHERE id = ANY (p_ids) RETURNING 1)
    SELECT count(*)::integer FROM done;
$$;

GRANT EXECUTE ON FUNCTION
    business.money(text, bigint), business.invoice_json(business.invoice),
    business.collection_json(business.collection), business.today()
    TO business_write, business_read;
GRANT EXECUTE ON FUNCTION
    business.create_invoice(text, text, text, jsonb, text),
    business.change_invoice(text, text, jsonb, text),
    business.send_invoice(text, text, bytea, text, text, text),
    business.credit_invoice(text, text, bigint, text, text, boolean, text),
    business.registered(jsonb),
    business.open_invoice(bytea),
    business.book_payment(text, text, bigint, text, text, timestamptz),
    business.match_payment(text, text, text, text[], text),
    business.return_payment(text, text),
    business.create_collection(uuid, text, text, jsonb, text),
    business.change_collection(text, uuid, jsonb, text),
    business.close_collection(text, uuid, boolean, text),
    business.take_reminders(integer[]),
    business.notices_done(uuid[])
    TO business_write;
