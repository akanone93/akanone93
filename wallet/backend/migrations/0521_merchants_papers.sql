-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Receipts and credit notes that the place of the shop wants registered with the authority
-- (MER-100, BUS-086). A paper begins in the transaction that notes the money, so that no crash
-- can lose it, and it is registered once.

-- What the country asks for, as the program has read it last from the signed pack.
CREATE TABLE merchants.paper_rule (
    cause_id uuid NOT NULL,
    kind text PRIMARY KEY CHECK (kind IN ('receipt', 'credit_note')),
    rule text NOT NULL CHECK (rule IN ('none', 'before', 'after')),
    -- The period in which the law lets a paper be registered afterwards.
    hours integer CHECK (hours BETWEEN 1 AND 8760),
    CHECK (rule <> 'after' OR hours IS NOT NULL)
);
SELECT kit.keep('merchants.paper_rule', 'state');

CREATE TABLE merchants.paper (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('receipt', 'credit_note')),
    payment_row bigint NOT NULL REFERENCES merchants.payment,
    refund_row bigint UNIQUE REFERENCES merchants.refund,
    number text NOT NULL UNIQUE CHECK (number ~ '^[0-9A-Z-]{10,35}$'),
    issued_at timestamptz NOT NULL,
    -- 'unknown' while the program has not said what the pack asks for: then nothing is handed out.
    rule text NOT NULL CHECK (rule IN ('unknown', 'before', 'after')),
    hours integer,
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'registered', 'not_needed')),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_at timestamptz NOT NULL,
    authority_number text CHECK (length(authority_number) BETWEEN 1 AND 64 AND authority_number !~ '[[:cntrl:]]'),
    signature text CHECK (length(signature) BETWEEN 1 AND 1000 AND signature !~ '[[:cntrl:]]'),
    code text CHECK (length(code) BETWEEN 1 AND 1000 AND code !~ '[[:cntrl:]]'),
    registered_at timestamptz,
    CHECK ((kind = 'credit_note') = (refund_row IS NOT NULL)),
    CHECK ((state = 'registered') = (authority_number IS NOT NULL)),
    CHECK ((state = 'registered') = (registered_at IS NOT NULL))
);
CREATE UNIQUE INDEX paper_of_payment ON merchants.paper (payment_row) WHERE refund_row IS NULL;
CREATE INDEX paper_due ON merchants.paper (next_at, row_id) WHERE state = 'waiting';
SELECT kit.keep('merchants.paper', 'state');

CREATE FUNCTION merchants.guard_paper() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state <> 'waiting' OR NEW.id <> OLD.id OR NEW.kind <> OLD.kind
        OR NEW.payment_row <> OLD.payment_row OR NEW.refund_row IS DISTINCT FROM OLD.refund_row
        OR NEW.number <> OLD.number OR NEW.issued_at <> OLD.issued_at
        OR NEW.attempts < OLD.attempts
        OR (NEW.state = 'not_needed' AND OLD.rule <> 'unknown')
        OR (NEW.rule <> OLD.rule AND OLD.rule <> 'unknown')
    THEN
        RAISE EXCEPTION 'this change of a paper is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_paper BEFORE UPDATE ON merchants.paper
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_paper();

-- The paper of a payment that arrived, or of a refund that is done.
CREATE FUNCTION merchants.open_paper() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    asked merchants.paper_rule;
    p merchants.payment;
    refund bigint;
BEGIN
    SELECT * INTO asked FROM merchants.paper_rule AS r WHERE r.kind = TG_ARGV[0];
    IF asked.rule = 'none' THEN
        RETURN NULL;
    END IF;
    IF TG_ARGV[0] = 'credit_note' THEN
        refund := NEW.row_id;
        SELECT * INTO p FROM merchants.payment AS x WHERE x.row_id = NEW.payment_row;
    ELSE
        p := NEW;
    END IF;
    -- A trial of an online shop is no sale.
    IF p.environment <> 'live' THEN
        RETURN NULL;
    END IF;
    INSERT INTO merchants.paper (kind, payment_row, refund_row, number, issued_at, rule, hours,
        next_at)
    VALUES (TG_ARGV[0], p.row_id, refund, p.receipt_code || COALESCE('-' || refund, ''),
        NEW.final_at, COALESCE(asked.rule, 'unknown'), asked.hours, NEW.final_at);
    RETURN NULL;
END $$;
CREATE TRIGGER open_paper AFTER UPDATE OF state ON merchants.payment FOR EACH ROW
    WHEN (OLD.state = 'not_yet_received' AND NEW.state = 'received')
    EXECUTE FUNCTION merchants.open_paper('receipt');
CREATE TRIGGER open_paper AFTER UPDATE OF state ON merchants.refund FOR EACH ROW
    WHEN (OLD.state = 'open' AND NEW.state = 'done')
    EXECUTE FUNCTION merchants.open_paper('credit_note');

-- Keeps what the pack asks for, and settles the papers that began before it was known.
CREATE FUNCTION merchants.set_paper_rule(asked_kind text, asked_rule text, asked_hours integer)
RETURNS boolean
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO merchants.paper_rule AS r (kind, rule, hours)
    VALUES (asked_kind, asked_rule, asked_hours)
    ON CONFLICT (kind) DO UPDATE SET rule = excluded.rule, hours = excluded.hours
        WHERE (r.rule, r.hours) IS DISTINCT FROM (excluded.rule, excluded.hours);
    UPDATE merchants.paper AS x SET hours = asked_hours,
        state = CASE asked_rule WHEN 'none' THEN 'not_needed' ELSE x.state END,
        rule = CASE asked_rule WHEN 'none' THEN x.rule ELSE asked_rule END
    WHERE x.state = 'waiting' AND x.rule = 'unknown' AND x.kind = asked_kind;
    SELECT true
$$;

-- What has to be registered now. A credit note corrects a receipt and waits for its number.
CREATE FUNCTION merchants.papers_due(at timestamptz, page integer) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_agg(jsonb_build_object('row', d.row_id::text, 'id', d.id, 'kind', d.kind,
        'number', d.number, 'issuedAt', merchants.moment(d.issued_at), 'merchantId', m.id,
        'shopId', s.id, 'currency', m.currency,
        'amount', COALESCE(r.amount, p.amount + p.tip)::text,
        'corrects', CASE WHEN r.row_id IS NOT NULL THEN o.authority_number END)
        ORDER BY d.next_at, d.row_id)
    FROM (SELECT x.* FROM merchants.paper AS x WHERE x.state = 'waiting' AND x.rule <> 'unknown'
            AND x.next_at <= at AND (x.refund_row IS NULL OR NOT EXISTS (
                SELECT FROM merchants.paper AS w WHERE w.payment_row = x.payment_row
                    AND w.refund_row IS NULL AND w.state = 'waiting'))
        ORDER BY x.next_at, x.row_id LIMIT page) AS d
    JOIN merchants.payment AS p ON p.row_id = d.payment_row
    JOIN merchants.merchant AS m ON m.row_id = p.merchant_row
    JOIN merchants.shop AS s ON s.row_id = p.shop_row
    LEFT JOIN merchants.refund AS r ON r.row_id = d.refund_row
    LEFT JOIN merchants.paper AS o ON o.payment_row = d.payment_row AND o.refund_row IS NULL
$$;

-- What the authority gave, or one more try without an answer. A paper that is later than the law
-- allows is shown to staff, once a day for a merchant.
CREATE FUNCTION merchants.paper_tried(paper bigint, at timestamptz, given jsonb) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d merchants.paper;
    m merchants.merchant;
BEGIN
    UPDATE merchants.paper AS x SET attempts = x.attempts + 1,
        state = CASE WHEN given ? 'number' THEN 'registered' ELSE x.state END,
        authority_number = given->>'number', signature = given->>'signature',
        code = given->>'code', registered_at = CASE WHEN given ? 'number' THEN at END,
        next_at = at + make_interval(secs => least(30 * power(2, least(x.attempts, 10)), 3600))
    WHERE x.row_id = paper AND x.state = 'waiting' RETURNING * INTO d;
    IF d.state = 'waiting' AND at > d.issued_at + make_interval(hours => COALESCE(d.hours, 1)) THEN
        SELECT x.* INTO m FROM merchants.merchant AS x
            JOIN merchants.payment AS p ON p.merchant_row = x.row_id
            WHERE p.row_id = d.payment_row;
        PERFORM merchants.send(m, 'review', 'paper_late/' || m.id || '/' || (at AT TIME ZONE 'UTC')::date,
            jsonb_build_object('merchantId', m.id, 'reason', 'paper_late'), at);
    END IF;
    RETURN d.row_id IS NOT NULL;
END $$;

-- Before the authority has it, nothing is handed out, except where the law allows it afterwards:
-- always, or after the authority did not answer.
CREATE FUNCTION merchants.held_back(d merchants.paper) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT COALESCE(d.state = 'waiting' AND (d.rule = 'unknown'
        OR (d.rule = 'before' AND (d.hours IS NULL OR d.attempts = 0))), false)
$$;

-- A text of the authority, which may hold any character, as the interface carries it.
CREATE FUNCTION merchants.carried(value text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT replace(encode(convert_to(value, 'UTF8'), 'base64'), chr(10), '')
$$;

CREATE FUNCTION merchants.paper_json(d merchants.paper) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN d.state <> 'not_needed' THEN jsonb_strip_nulls(jsonb_build_object(
        'number', CASE WHEN NOT merchants.held_back(d) THEN d.number END,
        'state', merchants.word('PAPER_STATE', d.state),
        'authorityNumber', merchants.carried(d.authority_number),
        'signature', merchants.carried(d.signature), 'code', merchants.carried(d.code),
        'registeredAt', merchants.moment(d.registered_at))) END
$$;

CREATE OR REPLACE FUNCTION merchants.payment_json(p merchants.payment) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', p.id, 'movementId', p.movement_id,
        'reference', p.reference, 'shopId', s.id,
        'tillId', (SELECT t.id FROM merchants.till AS t WHERE t.row_id = p.till_row),
        'shiftId', (SELECT h.id FROM merchants.shift AS h WHERE h.row_id = p.shift_row),
        'codeId', (SELECT c.id FROM merchants.code AS c WHERE c.row_id = p.code_row),
        'linkId', (SELECT l.id FROM merchants.link AS l WHERE l.row_id = p.link_row),
        'method', merchants.word('METHOD', p.method), 'amount', merchants.money(m.currency, p.amount),
        'tip', merchants.money(m.currency, p.tip), 'fee', merchants.money(m.currency, p.fee),
        'tax', merchants.money(m.currency, p.tax),
        'net', merchants.money(m.currency, p.amount + p.tip - p.fee - p.tax),
        'receiptCode', CASE WHEN NOT merchants.held_back(d) THEN p.receipt_code END,
        'paper', merchants.paper_json(d), 'state', merchants.word('SHOWN_STATE', p.state),
        'refundedTotal', merchants.money(m.currency, p.refunded),
        'orderReference', p.order_reference, 'startedAt', merchants.moment(p.started_at),
        'finalAt', merchants.moment(p.final_at)))
    FROM merchants.merchant AS m JOIN merchants.shop AS s ON s.row_id = p.shop_row
    LEFT JOIN merchants.paper AS d ON d.payment_row = p.row_id AND d.refund_row IS NULL
    WHERE m.row_id = p.merchant_row
$$;

-- The paper of the own payment or of the own money back. Whoever did not pay learns nothing.
CREATE FUNCTION merchants.get_paper(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p merchants.payment;
    d merchants.paper;
    refund bigint;
    merchant text;
BEGIN
    SELECT r.row_id INTO refund FROM merchants.refund AS r
        WHERE r.movement_id = request->>'movementId' AND r.state = 'done';
    SELECT x.* INTO p FROM merchants.payment AS x WHERE x.state NOT IN ('not_yet_received', 'not_paid')
        AND (x.movement_id = request->>'movementId' OR x.row_id = (
            SELECT r.payment_row FROM merchants.refund AS r WHERE r.row_id = refund));
    SELECT m.id INTO merchant FROM merchants.merchant AS m WHERE m.row_id = p.merchant_row;
    IF p.row_id IS NULL OR p.payer IS DISTINCT FROM
        sha256(convert_to(merchant || (who->>'person'), 'UTF8')) THEN
        PERFORM merchants.refuse('MNONE');
    END IF;
    SELECT x.* INTO d FROM merchants.paper AS x WHERE x.payment_row = p.row_id
        AND x.refund_row IS NOT DISTINCT FROM refund;
    RETURN jsonb_strip_nulls(jsonb_build_object('paper', merchants.paper_json(d)));
END $$;

CREATE OR REPLACE FUNCTION merchants.reading(name text, who jsonb, request jsonb, given jsonb)
RETURNS text
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a jsonb;
BEGIN
    IF name <> ALL (ARRAY['get_merchant', 'list_merchants', 'list_links', 'list_payments',
        'get_payment', 'check_receipt', 'get_price_list', 'list_disputes', 'list_keys',
        'list_webhooks', 'poster', 'report', 'get_online', 'get_paper']) THEN
        RAISE EXCEPTION 'no such reading' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT merchants.%I($1, $2, $3)', name) INTO a USING who, request, given;
    RETURN a::text;
END $$;

DO $$
DECLARE
    f record;
BEGIN
    FOR f IN SELECT p.oid::regprocedure AS name, p.provolatile <> 'v' AS reads FROM pg_proc AS p
        JOIN pg_namespace AS n ON n.oid = p.pronamespace
        WHERE n.nspname = 'merchants' AND p.proname IN ('guard_paper', 'open_paper',
            'set_paper_rule', 'papers_due', 'paper_tried', 'held_back', 'carried', 'paper_json', 'get_paper')
    LOOP
        EXECUTE format('REVOKE EXECUTE ON FUNCTION %s FROM PUBLIC', f.name);
        EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO merchants_write', f.name);
        IF f.reads THEN
            EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO merchants_read', f.name);
        END IF;
    END LOOP;
END $$;
