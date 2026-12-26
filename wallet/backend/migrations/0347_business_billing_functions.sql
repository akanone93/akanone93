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
        LEFT JOIN business.option v ON v.account_id = i.account_id
            AND v.key = 'business.reminderPlan'
        CROSS JOIN LATERAL (SELECT coalesce(business.plan_days(v.value), p_plan) AS days) AS p
        WHERE i.state = 'overdue' AND i.reminder_plan IS DISTINCT FROM 'none'
            AND i.registration <> 'waiting' AND i.reminders_sent < cardinality(p.days)
            AND business.today() >= i.due_date + p.days[i.reminders_sent + 1]
        ON CONFLICT DO NOTHING RETURNING invoice_id
    )
    UPDATE business.invoice SET reminders_sent = reminders_sent + 1
    WHERE id IN (SELECT invoice_id FROM added);
    GET DIAGNOSTICS bills = ROW_COUNT;
    WITH added AS (
        INSERT INTO business.notice (kind, collection_id, line, day)
        SELECT 'reminder', l.collection_id, l.line, business.today() FROM business.collection c
        JOIN business.line l ON l.collection_id = c.id
        LEFT JOIN business.option v ON v.account_id = c.account_id
            AND v.key = 'business.reminderPlan'
        CROSS JOIN LATERAL (SELECT coalesce(business.plan_days(v.value), p_plan) AS days) AS p
        WHERE c.state = 'open' AND NOT l.removed AND l.paid < l.amount
            AND l.reminders_sent < cardinality(p.days)
            AND business.today() >= c.due_date + p.days[l.reminders_sent + 1]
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

-- Direct debits of the payers of a collection (BUS-084). A charge is a file of kind
-- collections; each of its lines rests on a mandate of the same company, payer account and
-- currency, is announced in time and goes at most once to the network.
CREATE TABLE business.mandate (
    account_id text NOT NULL REFERENCES business.account (id),
    reference text NOT NULL CHECK (reference ~ '^[A-Za-z0-9-]{1,35}$'),
    payer_hash text NOT NULL CHECK (payer_hash ~ '^[0-9a-f]{64}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    signed_on date NOT NULL,
    max_minor bigint CHECK (max_minor > 0),
    source text NOT NULL CHECK (source IN ('uploaded', 'confirmed')),
    -- The last day on which the pack of the day of its entry lets it hold.
    ends_on date NOT NULL,
    ended_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (account_id, reference)
);
SELECT kit.keep('business.mandate', 'state');

CREATE TABLE business.debit (
    file_id text NOT NULL,
    row_no integer NOT NULL,
    account_id text NOT NULL REFERENCES business.account (id),
    collection_id uuid NOT NULL,
    line integer NOT NULL,
    mandate_reference text NOT NULL,
    signed_on date NOT NULL,
    announced_on date,
    sent_at timestamptz,
    -- The refund period when it was sent, for a settlement that is heard without terms.
    refund_days integer CHECK (refund_days BETWEEN 0 AND 3660),
    -- Why a line was never sent.
    why text CHECK (why IN ('day_passed', 'not_announced', 'mandate', 'collection',
        'company')),
    -- The reason code of the network.
    network_code text CHECK (length(network_code) <= 35),
    -- From the settlement: what stays reserved of it, and until which day (BUS-085).
    settled_on date,
    movement_id text CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    reserve_minor bigint CHECK (reserve_minor >= 0),
    reserve_until date,
    held boolean NOT NULL DEFAULT false,
    released_at timestamptz,
    -- What came back, how much of it the reserve covers and what nobody covered.
    returned_minor bigint CHECK (returned_minor > 0),
    return_code text CHECK (length(return_code) <= 35),
    returned_at timestamptz,
    from_reserve_minor bigint CHECK (from_reserve_minor >= 0),
    booked boolean NOT NULL DEFAULT false,
    debt_minor bigint CHECK (debt_minor >= 0),
    CONSTRAINT debit_sent CHECK (num_nulls(sent_at, refund_days) IN (0, 2)),
    CONSTRAINT debit_settlement CHECK (num_nulls(settled_on, movement_id, reserve_minor,
        reserve_until) IN (0, 4)),
    CONSTRAINT debit_return CHECK (returned_minor IS NULL OR settled_on IS NOT NULL),
    CONSTRAINT debit_booking CHECK ((NOT booked AND debt_minor IS NULL)
        OR (booked AND returned_minor IS NOT NULL AND debt_minor <= returned_minor)),
    cause_id uuid NOT NULL,
    PRIMARY KEY (file_id, row_no),
    FOREIGN KEY (file_id, row_no) REFERENCES business.file_line (file_id, row_no),
    FOREIGN KEY (collection_id, line) REFERENCES business.line (collection_id, line),
    FOREIGN KEY (account_id, mandate_reference)
        REFERENCES business.mandate (account_id, reference)
);
CREATE INDEX debit_line ON business.debit (collection_id, line);
CREATE UNIQUE INDEX debit_movement ON business.debit (movement_id);
-- What still has money to hold, to book or to release.
CREATE INDEX debit_money ON business.debit (reserve_until, file_id, row_no)
    WHERE settled_on IS NOT NULL
    AND (released_at IS NULL OR (returned_at IS NOT NULL AND NOT booked));
CREATE INDEX debit_owing ON business.debit (account_id) WHERE settled_on IS NOT NULL;
SELECT kit.keep('business.debit', 'state');
CREATE INDEX file_debits ON business.file (execute_on, id)
    WHERE kind = 'collections' AND state IN ('approved', 'scheduled', 'executing', 'stopped');

-- A mandate is fixed: it can only end.
CREATE FUNCTION business.guard_mandate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.signed_on > business.today() OR NEW.ends_on < business.today()
            OR NEW.ended_at IS NOT NULL THEN
            RAISE EXCEPTION 'mandate is not in force' USING ERRCODE = 'WC003';
        END IF;
    ELSIF to_jsonb(NEW) - '{ended_at,cause_id}'::text[]
        IS DISTINCT FROM to_jsonb(OLD) - '{ended_at,cause_id}'::text[]
        OR (OLD.ended_at IS NOT NULL AND NEW.ended_at IS DISTINCT FROM OLD.ended_at) THEN
        RAISE EXCEPTION 'mandate is fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER mandate_guard BEFORE INSERT OR UPDATE ON business.mandate
    FOR EACH ROW EXECUTE FUNCTION business.guard_mandate();

-- Whether the mandate covers this payment today. p_days is the longest life that the pack
-- gives a mandate now; nothing leaves the life that was set at its entry.
CREATE FUNCTION business.mandate_holds(p_account text, p_reference text, p_hash text,
    p_currency text, p_amount bigint, p_signed date, p_days integer) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.mandate m WHERE m.account_id = p_account
        AND m.reference = p_reference AND m.payer_hash = p_hash AND m.currency = p_currency
        AND m.signed_on = p_signed AND m.ended_at IS NULL AND business.today() <= m.ends_on
        AND (p_days IS NULL OR business.today() <= m.signed_on + p_days)
        AND (m.max_minor IS NULL OR p_amount <= m.max_minor));
$$;

-- Whether the line of the collection still owes this much, and no other debit of it lives.
CREATE FUNCTION business.debit_open(p_account text, p_file text, p_row integer,
    p_collection uuid, p_line integer, p_amount bigint, p_currency text, p_wallet text)
RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM business.line l
        JOIN business.collection c ON c.id = l.collection_id
        WHERE l.collection_id = p_collection AND l.line = p_line AND NOT l.removed
        AND c.account_id = p_account AND c.state = 'open' AND c.currency = p_currency
        AND c.wallet_id = p_wallet AND l.amount - l.paid >= p_amount)
    AND NOT EXISTS (SELECT 1 FROM business.debit d
        JOIN business.file_line o ON o.file_id = d.file_id AND o.row_no = d.row_no
        WHERE d.collection_id = p_collection AND d.line = p_line
        AND (d.file_id, d.row_no) <> (p_file, p_row) AND d.returned_at IS NULL
        AND o.state IN ('sending', 'pending', 'completed'));
$$;

CREATE FUNCTION business.guard_debit() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.announced_on IS NOT NULL OR NEW.sent_at IS NOT NULL
            OR NEW.settled_on IS NOT NULL OR NEW.held OR NEW.released_at IS NOT NULL
            OR NOT EXISTS (
            SELECT 1 FROM business.file f
            JOIN business.file_line l ON l.file_id = f.id AND l.row_no = NEW.row_no
            WHERE f.id = NEW.file_id AND f.account_id = NEW.account_id
            AND f.kind = 'collections' AND f.state = 'checked'
            AND business.mandate_holds(NEW.account_id, NEW.mandate_reference, l.target_hash,
                f.currency, l.amount_minor, NEW.signed_on, NULL)) THEN
            RAISE EXCEPTION 'a debit needs its mandate' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.file_id, NEW.row_no, NEW.account_id, NEW.collection_id, NEW.line,
        NEW.mandate_reference, NEW.signed_on) IS DISTINCT FROM (OLD.file_id, OLD.row_no,
        OLD.account_id, OLD.collection_id, OLD.line, OLD.mandate_reference, OLD.signed_on)
        OR (NEW.announced_on IS DISTINCT FROM OLD.announced_on AND (OLD.announced_on
            IS NOT NULL OR NEW.announced_on IS DISTINCT FROM business.today()))
        OR (OLD.sent_at IS NOT NULL AND (NEW.sent_at, NEW.refund_days)
            IS DISTINCT FROM (OLD.sent_at, OLD.refund_days)) THEN
        RAISE EXCEPTION 'a debit is fixed' USING ERRCODE = 'WC003';
    ELSIF (OLD.settled_on IS NOT NULL AND (NEW.settled_on, NEW.movement_id,
            NEW.reserve_minor, NEW.reserve_until) IS DISTINCT FROM (OLD.settled_on,
            OLD.movement_id, OLD.reserve_minor, OLD.reserve_until))
        OR (OLD.settled_on IS NULL AND NEW.settled_on IS NOT NULL AND (NEW.sent_at IS NULL
            OR NEW.settled_on IS DISTINCT FROM business.today()
            OR NEW.reserve_until < NEW.settled_on))
        OR (OLD.returned_at IS NOT NULL AND (NEW.returned_at, NEW.returned_minor,
            NEW.return_code, NEW.from_reserve_minor) IS DISTINCT FROM (OLD.returned_at,
            OLD.returned_minor, OLD.return_code, OLD.from_reserve_minor))
        OR (OLD.booked AND (NEW.booked, NEW.debt_minor)
            IS DISTINCT FROM (OLD.booked, OLD.debt_minor))
        OR (OLD.released_at IS NOT NULL AND NEW.released_at IS DISTINCT FROM OLD.released_at)
    THEN
        RAISE EXCEPTION 'money of a debit is fixed' USING ERRCODE = 'WC003';
    ELSIF OLD.released_at IS NULL AND NEW.released_at IS NOT NULL AND NOT coalesce(NEW.booked
        OR (NEW.returned_at IS NULL AND business.today() > NEW.reserve_until), false) THEN
        RAISE EXCEPTION 'reserve is not yet free' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER debit_guard BEFORE INSERT OR UPDATE ON business.debit
    FOR EACH ROW EXECUTE FUNCTION business.guard_debit();

-- What the approvers of a charge approve: every line with its mandate, the day and account.
CREATE FUNCTION business.debit_content(p_file text) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT encode(sha256(convert_to(f.source_wallet || '|' || coalesce(f.execute_on::text, '')
        || '|' || coalesce(f.currency, '') || '|' || coalesce(string_agg(l.row_no || ':'
        || l.target_hash || ':' || l.amount_minor || ':' || d.mandate_reference || ':'
        || d.signed_on || ':' || d.collection_id || ':' || d.line, ',' ORDER BY l.row_no), ''),
        'UTF8')), 'hex')
    FROM business.file f
    LEFT JOIN business.file_line l ON l.file_id = f.id AND NOT l.left_out
    LEFT JOIN business.debit d ON d.file_id = l.file_id AND d.row_no = l.row_no
    WHERE f.id = p_file GROUP BY f.id;
$$;

-- No line without an active mandate goes to approval, and nothing but what was approved is
-- carried out.
CREATE FUNCTION business.guard_debit_file() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.execute_on IS NULL OR NEW.content_hash IS DISTINCT FROM
        business.debit_content(NEW.id) OR (NEW.state = 'submitted' AND EXISTS (
        SELECT 1 FROM business.file_line l
        LEFT JOIN business.debit d ON d.file_id = l.file_id AND d.row_no = l.row_no
        WHERE l.file_id = NEW.id AND NOT l.left_out AND (d.file_id IS NULL
            OR NOT business.mandate_holds(NEW.account_id, d.mandate_reference, l.target_hash,
                NEW.currency, l.amount_minor, d.signed_on, NULL)))) THEN
        RAISE EXCEPTION 'a debit needs its mandate and what was approved'
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER file_of_debits BEFORE UPDATE ON business.file FOR EACH ROW
    WHEN (NEW.kind = 'collections' AND NEW.state <> OLD.state
        AND NEW.state IN ('submitted', 'executing'))
    EXECUTE FUNCTION business.guard_debit_file();

-- A mandate that the company uploaded or the payer confirmed, for the account of the
-- organisation. The same again is the same mandate; another content under a reference is not.
CREATE FUNCTION business.put_mandate(p_org text, p jsonb, p_days integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company text;
    found business.mandate;
    v_signed date := (p ->> 'signed_on')::date;
BEGIN
    SELECT a.id INTO company FROM business.account a
    WHERE a.party_id = p_org AND a.state = 'active' FOR UPDATE;
    IF company IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    SELECT m.* INTO found FROM business.mandate m
    WHERE m.account_id = company AND m.reference = p ->> 'reference';
    IF found.reference IS NOT NULL THEN
        RETURN CASE WHEN (found.payer_hash, found.currency, found.signed_on, found.max_minor,
            found.source) IS NOT DISTINCT FROM (p ->> 'payer_hash', p ->> 'currency', v_signed,
            (p ->> 'max_minor')::bigint, p ->> 'source') AND found.ended_at IS NULL
            THEN 'OK' ELSE 'DIFFERS' END;
    END IF;
    IF NOT coalesce(p_days > 0 AND v_signed <= business.today()
        AND v_signed + p_days >= business.today(), false) THEN
        RETURN 'INVALID';
    END IF;
    INSERT INTO business.mandate (account_id, reference, payer_hash, currency, signed_on,
        max_minor, source, ends_on)
    VALUES (company, p ->> 'reference', p ->> 'payer_hash', p ->> 'currency', v_signed,
        (p ->> 'max_minor')::bigint, p ->> 'source', v_signed + p_days);
    RETURN 'OK';
END $$;

CREATE FUNCTION business.end_mandate(p_org text, p_reference text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    company text;
BEGIN
    SELECT a.id INTO company FROM business.account a
    WHERE a.party_id = p_org AND a.state <> 'closed' FOR UPDATE;
    UPDATE business.mandate SET ended_at = transaction_timestamp()
    WHERE account_id = company AND reference = p_reference AND ended_at IS NULL;
    RETURN FOUND;
END $$;

-- The checked lines of a charge. A line that names no open line of a collection of this
-- account, or no mandate that covers it, is faulty (BUS-084).
CREATE FUNCTION business.put_debit_lines(p_file text, p_lines jsonb, p_currency text,
    p_days integer, p_mandate_days integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
    outcome text;
BEGIN
    outcome := business.put_lines(p_file, p_lines, p_currency, p_days);
    IF outcome <> 'OK' THEN
        RETURN outcome;
    END IF;
    SELECT f.* INTO target FROM business.file f WHERE f.id = p_file;
    IF target.kind <> 'collections' THEN
        RAISE EXCEPTION 'no charge' USING ERRCODE = 'WC003';
    END IF;
    WITH given AS (
        SELECT * FROM jsonb_to_recordset(p_lines) AS x(row_no integer, reference text,
            mandate text, signed date)),
    named AS (
        SELECT g.row_no, g.mandate, g.signed, r.collection_id, r.line, l.verdict,
            coalesce(business.mandate_holds(target.account_id, g.mandate, l.target_hash,
                target.currency, l.amount_minor, g.signed, p_mandate_days), false) AS covered,
            coalesce(business.debit_open(target.account_id, p_file, g.row_no, r.collection_id,
                r.line, l.amount_minor, target.currency, target.source_wallet), false)
                AND row_number() OVER (PARTITION BY r.collection_id, r.line
                    ORDER BY g.row_no) = 1 AS owed
        FROM given g
        JOIN business.file_line l ON l.file_id = p_file AND l.row_no = g.row_no
        LEFT JOIN business.reference r ON r.account_id = target.account_id
            AND r.reference = g.reference AND r.collection_id IS NOT NULL),
    kept AS (
        INSERT INTO business.debit (file_id, row_no, account_id, collection_id, line,
            mandate_reference, signed_on)
        SELECT p_file, n.row_no, target.account_id, n.collection_id, n.line, n.mandate,
            n.signed
        FROM named n WHERE n.covered AND n.owed AND n.verdict <> 'faulty'
        RETURNING row_no)
    UPDATE business.file_line l SET verdict = 'faulty', codes = ARRAY(
        SELECT DISTINCT c FROM unnest(l.codes
            || CASE WHEN n.covered THEN '{}'::text[] ELSE '{mandate_invalid}' END
            || CASE WHEN n.owed THEN '{}'::text[] ELSE '{not_in_collection}' END) AS c
        ORDER BY c)
    FROM named n WHERE l.file_id = p_file AND l.row_no = n.row_no
        AND NOT (n.covered AND n.owed);
    PERFORM business.recount_file(p_file);
    RETURN 'OK';
END $$;

-- On its day an approved charge begins: the order says that the approvals hold.
CREATE FUNCTION business.begin_debits(p_file text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT f.* INTO target FROM business.file f WHERE f.id = p_file FOR UPDATE;
    IF target.kind IS DISTINCT FROM 'collections' THEN
        RETURN false;
    END IF;
    IF target.state IN ('approved', 'scheduled') AND business.today() >= target.execute_on
        AND business.start_release((SELECT o.id FROM business.orders o
            WHERE o.content_id = p_file), business.today()) IS NOT NULL THEN
        UPDATE business.file SET state = 'executing' WHERE id = p_file;
        RETURN true;
    END IF;
    RETURN target.state = 'executing';
END $$;

-- The payer of this line was told today.
CREATE FUNCTION business.debit_announced(p_file text, p_row integer) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    UPDATE business.debit d SET announced_on = business.today()
    FROM business.file f, business.file_line l
    WHERE d.file_id = p_file AND d.row_no = p_row AND d.announced_on IS NULL
        AND f.id = d.file_id AND f.state IN ('approved', 'scheduled', 'executing')
        AND l.file_id = d.file_id AND l.row_no = d.row_no AND l.state = 'not_sent'
        AND NOT l.left_out;
    RETURN FOUND;
END $$;

-- The only way of a line to the network, once. SEND: the caller now hands it over. READ: it
-- was handed over, or may have been, and only its outcome is asked. No notice period or
-- mandate life given means that the debits are off or nobody said: nothing is sent.
CREATE FUNCTION business.begin_debit(p_file text, p_row integer, p_notice integer,
    p_mandate_days integer, p_refund_days integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
    sent business.file_line;
    debit business.debit;
    v_why text;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT f.* INTO target FROM business.file f WHERE f.id = p_file FOR UPDATE;
    SELECT l.* INTO sent FROM business.file_line l
    WHERE l.file_id = p_file AND l.row_no = p_row FOR UPDATE;
    SELECT d.* INTO debit FROM business.debit d WHERE d.file_id = p_file AND d.row_no = p_row;
    IF sent.state IN ('sending', 'pending') AND target.kind = 'collections' THEN
        RETURN 'READ';
    ELSIF sent.state IS DISTINCT FROM 'not_sent' OR sent.left_out THEN
        RETURN 'DONE';
    ELSIF target.kind <> 'collections' OR target.state <> 'executing'
        -- Never early.
        OR business.today() < target.execute_on THEN
        RETURN 'WAIT';
    END IF;
    v_why := CASE
        WHEN business.today() > target.execute_on THEN 'day_passed'
        WHEN debit.announced_on IS NULL OR debit.announced_on > target.execute_on
            - coalesce(p_notice, 0) THEN 'not_announced'
        WHEN NOT business.mandate_holds(target.account_id, debit.mandate_reference,
            sent.target_hash, target.currency, sent.amount_minor, debit.signed_on,
            p_mandate_days) THEN 'mandate'
        WHEN NOT business.debit_open(target.account_id, p_file, p_row, debit.collection_id,
            debit.line, sent.amount_minor, target.currency, target.source_wallet)
            THEN 'collection'
        WHEN NOT EXISTS (SELECT 1 FROM business.account a WHERE a.id = target.account_id
            AND a.state = 'active') THEN 'company'
    END;
    IF v_why IS NULL AND num_nulls(p_notice, p_mandate_days, p_refund_days) > 0 THEN
        RETURN 'WAIT';
    END IF;
    UPDATE business.file_line SET state = 'sending' WHERE file_id = p_file AND row_no = p_row;
    IF v_why IS NOT NULL THEN
        UPDATE business.file_line SET state = 'refused'
        WHERE file_id = p_file AND row_no = p_row;
        UPDATE business.debit SET why = v_why WHERE file_id = p_file AND row_no = p_row;
        RETURN 'REFUSED';
    END IF;
    UPDATE business.debit SET sent_at = transaction_timestamp(),
        refund_days = p_refund_days
    WHERE file_id = p_file AND row_no = p_row;
    RETURN 'SEND';
END $$;

-- The charges that still have work, the nearest day first.
CREATE FUNCTION business.debit_files(p_limit integer) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(x.id), '[]')::text FROM (SELECT f.id FROM business.file f
        WHERE f.kind = 'collections' AND f.state IN ('approved', 'scheduled', 'executing',
            'stopped')
        -- What left before a stop still ends one way or the other.
        AND (f.state <> 'stopped' OR EXISTS (SELECT 1 FROM business.file_line l
            WHERE l.file_id = f.id AND l.state IN ('sending', 'pending')))
        ORDER BY f.execute_on, f.id LIMIT p_limit) AS x;
$$;

-- The lines of a charge that are not yet final, with what each call outside says of them.
CREATE FUNCTION business.debit_work(p_file text) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(jsonb_build_object('row', l.row_no, 'target', l.target_id,
        'amount', l.amount_minor, 'mandate', d.mandate_reference,
        'announced', d.announced_on IS NOT NULL, 'state', l.state,
        'left', f.execute_on - business.today()) ORDER BY l.row_no), '[]')::text
    FROM business.file_line l
    JOIN business.file f ON f.id = l.file_id
    JOIN business.debit d ON d.file_id = l.file_id AND d.row_no = l.row_no
    WHERE l.file_id = p_file AND NOT l.left_out
        AND l.state IN ('not_sent', 'sending', 'pending');
$$;

-- What the network says of a debit, with its own code. A final state never changes.
CREATE FUNCTION business.debit_result(p_file text, p_row integer, p_state text, p_code text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    IF NOT EXISTS (SELECT 1 FROM business.debit d WHERE d.file_id = p_file
        AND d.row_no = p_row AND d.sent_at IS NOT NULL) THEN
        RAISE EXCEPTION 'nothing was sent' USING ERRCODE = 'WC003';
    END IF;
    UPDATE business.debit SET network_code = left(p_code, 35)
    WHERE file_id = p_file AND row_no = p_row AND network_code IS NULL;
    RETURN business.line_result(p_file, p_row, p_state, NULL, NULL);
END $$;

-- A debit settled: the share of the reserve and its end are fixed from the values of this
-- day, and the line of the collection is paid once (BUS-085).
CREATE FUNCTION business.debit_settled(p_file text, p_row integer, p_movement text,
    p_percent integer, p_refund_days integer) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    target business.file;
    sent business.file_line;
    debit business.debit;
    paid jsonb;
    v_days integer;
BEGIN
    -- The same order of locks as a return: the movement first.
    PERFORM pg_advisory_xact_lock(7392, hashtext(p_movement));
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT f.* INTO target FROM business.file f WHERE f.id = p_file;
    SELECT l.* INTO sent FROM business.file_line l
    WHERE l.file_id = p_file AND l.row_no = p_row;
    SELECT d.* INTO debit FROM business.debit d
    WHERE d.file_id = p_file AND d.row_no = p_row FOR UPDATE;
    -- Money that came is always recorded: without terms of today those of the sending hold.
    v_days := coalesce(p_refund_days, debit.refund_days);
    IF debit.sent_at IS NULL THEN
        RAISE EXCEPTION 'nothing was sent' USING ERRCODE = 'WC003';
    ELSIF debit.settled_on IS NOT NULL THEN
        RETURN jsonb_build_object('outcome', 'ALREADY');
    ELSIF sent.state NOT IN ('sending', 'pending') THEN
        RETURN jsonb_build_object('outcome', 'STATE');
    ELSIF NOT coalesce(p_percent BETWEEN 0 AND 100 AND v_days BETWEEN 0 AND 3660,
        false) THEN
        RAISE EXCEPTION 'reserve out of bounds' USING ERRCODE = 'WC003';
    END IF;
    UPDATE business.debit SET settled_on = business.today(), movement_id = p_movement,
        reserve_minor = ceil(sent.amount_minor::numeric * p_percent / 100),
        reserve_until = business.today() + v_days
    WHERE file_id = p_file AND row_no = p_row;
    paid := business.book_payment(p_movement, target.source_wallet, sent.amount_minor,
        target.currency, (SELECT l.reference FROM business.line l
            WHERE l.collection_id = debit.collection_id AND l.line = debit.line),
        transaction_timestamp());
    -- A report of the movement that came first, without the reference, gets its line.
    IF paid ->> 'outcome' = 'ALREADY' THEN
        UPDATE business.payment SET collection_id = debit.collection_id, line = debit.line
        WHERE movement_id = p_movement AND account_id = target.account_id
            AND invoice_id IS NULL AND collection_id IS NULL AND returned_at IS NULL;
        IF FOUND THEN
            PERFORM business.settle_line(debit.collection_id, debit.line);
        END IF;
    END IF;
    RETURN jsonb_build_object('outcome', 'OK', 'paid', paid, 'finished',
        business.line_result(p_file, p_row, 'completed', p_movement, NULL),
        'amount', sent.amount_minor, 'currency', target.currency,
        'wallet', target.source_wallet, 'organisation', (SELECT a.party_id
            FROM business.account a WHERE a.id = target.account_id),
        'reserve', (SELECT d.reserve_minor FROM business.debit d
            WHERE d.file_id = p_file AND d.row_no = p_row));
END $$;

-- A settled debit came back, once: the line of the collection is open again. The booking
-- against the reserve and the account follows.
CREATE FUNCTION business.debit_returned(p_file text, p_row integer, p_amount bigint,
    p_code text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    debit business.debit;
BEGIN
    PERFORM pg_advisory_xact_lock(7392, hashtext(coalesce((SELECT d.movement_id
        FROM business.debit d WHERE d.file_id = p_file AND d.row_no = p_row), '')));
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT d.* INTO debit FROM business.debit d
    WHERE d.file_id = p_file AND d.row_no = p_row FOR UPDATE;
    IF debit.settled_on IS NULL THEN
        RETURN jsonb_build_object('outcome', 'NOT_SETTLED');
    END IF;
    IF debit.returned_minor IS NOT NULL THEN
        RETURN jsonb_build_object('outcome', CASE WHEN debit.returned_minor = p_amount
            THEN 'ALREADY' ELSE 'DIFFERS' END,
            'excess', greatest(p_amount - debit.returned_minor, 0),
            'account', debit.account_id, 'currency',
            (SELECT f.currency FROM business.file f WHERE f.id = p_file));
    END IF;
    UPDATE business.debit SET returned_minor = p_amount, returned_at = transaction_timestamp(),
        return_code = left(p_code, 35), from_reserve_minor = CASE WHEN released_at IS NULL
            THEN least(reserve_minor, p_amount) ELSE 0 END
    WHERE file_id = p_file AND row_no = p_row;
    PERFORM business.return_payment(debit.movement_id, left(p_code, 35));
    RETURN jsonb_build_object('outcome', 'OK');
END $$;

CREATE FUNCTION business.debit_held(p_file text, p_row integer) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE business.debit SET held = true WHERE file_id = p_file AND row_no = p_row
        AND settled_on IS NOT NULL AND returned_at IS NULL AND released_at IS NULL;
    RETURN FOUND;
END $$;

-- What the reserve and the account gave back; the rest is a named debt.
CREATE FUNCTION business.debit_booked(p_file text, p_row integer, p_taken bigint)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    debit business.debit;
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    SELECT d.* INTO debit FROM business.debit d
    WHERE d.file_id = p_file AND d.row_no = p_row FOR UPDATE;
    IF debit.returned_minor IS NULL OR debit.booked THEN
        RETURN jsonb_build_object('outcome', 'ALREADY');
    ELSIF NOT coalesce(p_taken BETWEEN 0 AND debit.returned_minor, false) THEN
        RAISE EXCEPTION 'nothing is invented' USING ERRCODE = 'WC003';
    END IF;
    UPDATE business.debit SET booked = true, debt_minor = returned_minor - p_taken
    WHERE file_id = p_file AND row_no = p_row;
    RETURN jsonb_build_object('outcome', 'OK', 'debt', debit.returned_minor - p_taken,
        'excess', greatest(debit.returned_minor - (SELECT l.amount_minor
            FROM business.file_line l WHERE l.file_id = p_file AND l.row_no = p_row), 0),
        'account', debit.account_id, 'currency',
        (SELECT f.currency FROM business.file f WHERE f.id = p_file));
END $$;

-- The reserve ends: after its last day, or once the return is booked.
CREATE FUNCTION business.debit_released(p_file text, p_row integer) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM business.account a JOIN business.file f ON f.account_id = a.id
    WHERE f.id = p_file FOR UPDATE OF a;
    UPDATE business.debit SET released_at = transaction_timestamp()
    WHERE file_id = p_file AND row_no = p_row AND settled_on IS NOT NULL
        AND released_at IS NULL;
END $$;

-- The settled debits with work: to book, to release, to hold, or still able to come back.
CREATE FUNCTION business.debit_watch(p_limit integer) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(x.one), '[]')::text FROM (SELECT jsonb_build_object(
        'file', d.file_id, 'row', d.row_no, 'organisation', a.party_id,
        'wallet', f.source_wallet, 'currency', f.currency,
        'reserve', coalesce(d.reserve_minor, 0), 'returned', d.returned_minor,
        'fromReserve', d.from_reserve_minor,
        'book', d.returned_at IS NOT NULL AND NOT d.booked,
        'release', d.released_at IS NULL AND (d.booked
            OR (d.returned_at IS NULL AND business.today() > d.reserve_until)),
        'hold', NOT d.held AND d.returned_at IS NULL AND d.released_at IS NULL
            AND d.reserve_minor > 0 AND business.today() <= d.reserve_until,
        'poll', d.returned_at IS NULL AND business.today() <= d.reserve_until) AS one
        FROM business.debit d
        JOIN business.file f ON f.id = d.file_id
        JOIN business.account a ON a.id = d.account_id
        WHERE d.settled_on IS NOT NULL
            AND (d.released_at IS NULL OR (d.returned_at IS NOT NULL AND NOT d.booked))
        ORDER BY d.reserve_until, d.file_id, d.row_no LIMIT p_limit) AS x;
$$;

REVOKE INSERT, UPDATE, DELETE ON business.mandate, business.debit FROM business_write;
GRANT EXECUTE ON FUNCTION
    business.debit_content(text), business.put_mandate(text, jsonb, integer),
    business.end_mandate(text, text),
    business.put_debit_lines(text, jsonb, text, integer, integer),
    business.begin_debits(text), business.debit_announced(text, integer),
    business.begin_debit(text, integer, integer, integer, integer), business.debit_files(integer),
    business.debit_work(text), business.debit_result(text, integer, text, text),
    business.debit_settled(text, integer, text, integer, integer),
    business.debit_returned(text, integer, bigint, text), business.debit_held(text, integer),
    business.debit_booked(text, integer, bigint), business.debit_released(text, integer),
    business.debit_watch(integer)
    TO business_write;
