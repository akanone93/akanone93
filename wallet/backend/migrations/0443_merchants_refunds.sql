-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Refunds, price list, disputes, restriction and the end of a merchant (MER-060 to MER-088).

CREATE TABLE merchants.refund (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    payment_row bigint NOT NULL REFERENCES merchants.payment,
    amount bigint NOT NULL CHECK (amount > 0),
    -- The person who gives the money back, or the key of an online shop.
    person text,
    key_row bigint,
    refund_reference text CHECK (refund_reference ~ '^[ -~]{1,64}$'),
    reason_code text NOT NULL,
    quote_id text UNIQUE,
    movement_id text UNIQUE,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'refused')),
    created_at timestamptz NOT NULL,
    -- Until then a refund that nobody submits keeps its part of the payment.
    ends_at timestamptz NOT NULL,
    final_at timestamptz,
    CHECK ((person IS NULL) <> (key_row IS NULL)),
    CHECK ((state = 'open') = (final_at IS NULL)),
    CHECK (state <> 'done' OR movement_id IS NOT NULL)
);
CREATE INDEX refund_of_payment ON merchants.refund (payment_row);
CREATE INDEX refund_of_person ON merchants.refund (person, created_at) WHERE person IS NOT NULL;
CREATE INDEX refund_of_key ON merchants.refund (key_row, created_at) WHERE key_row IS NOT NULL;
CREATE UNIQUE INDEX refund_reference ON merchants.refund (key_row, refund_reference)
    WHERE key_row IS NOT NULL;
CREATE INDEX refund_open ON merchants.refund (ends_at, row_id) WHERE state = 'open';

-- All refunds of a payment that are done or may still be done are never more than what was paid,
-- whatever the caller has checked (MER-060, MER-065).
CREATE FUNCTION merchants.guard_refund() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p merchants.payment;
BEGIN
    IF TG_OP = 'UPDATE' AND (OLD.state <> 'open' OR NEW.payment_row <> OLD.payment_row
        OR NEW.amount <> OLD.amount OR NEW.person IS DISTINCT FROM OLD.person
        OR NEW.key_row IS DISTINCT FROM OLD.key_row
        OR (OLD.quote_id IS NOT NULL AND NEW.quote_id IS DISTINCT FROM OLD.quote_id)
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id))
    THEN
        RAISE EXCEPTION 'this change of a refund is not allowed' USING ERRCODE = 'WC003';
    ELSIF TG_OP = 'INSERT' THEN
        SELECT * INTO p FROM merchants.payment AS x WHERE x.row_id = NEW.payment_row
            FOR NO KEY UPDATE;
        IF NEW.state <> 'open' OR p.state NOT IN ('received', 'refunded_part')
            OR p.refunded + NEW.amount + COALESCE((SELECT sum(r.amount) FROM merchants.refund AS r
                WHERE r.payment_row = p.row_id AND r.state = 'open'), 0) > p.amount + p.tip THEN
            RAISE EXCEPTION 'more than was paid' USING ERRCODE = 'M1117';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_refund BEFORE INSERT OR UPDATE ON merchants.refund
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_refund();
SELECT kit.keep('merchants.refund', 'state');

-- Sums of one day, for the watch over growth and refunds (MER-083): a busy merchant is never added
-- up from its payments.
CREATE TABLE merchants.day_total (
    merchant_row bigint NOT NULL REFERENCES merchants.merchant (row_id),
    day date NOT NULL,
    paid bigint NOT NULL DEFAULT 0 CHECK (paid >= 0),
    refunded bigint NOT NULL DEFAULT 0 CHECK (refunded >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (merchant_row, day)
);
SELECT kit.keep('merchants.day_total', 'state');
CREATE FUNCTION merchants.count_day() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p merchants.payment;
    back boolean := TG_TABLE_NAME = 'refund';
BEGIN
    IF back THEN SELECT * INTO p FROM merchants.payment AS x WHERE x.row_id = NEW.payment_row;
    ELSE p := NEW; END IF;
    IF p.environment = 'live' THEN
        INSERT INTO merchants.day_total AS d (merchant_row, day, paid, refunded)
        VALUES (p.merchant_row, (NEW.final_at AT TIME ZONE 'UTC')::date,
            CASE WHEN back THEN 0 ELSE NEW.amount END, CASE WHEN back THEN NEW.amount ELSE 0 END)
        ON CONFLICT (merchant_row, day) DO UPDATE SET paid = d.paid + EXCLUDED.paid,
            refunded = d.refunded + EXCLUDED.refunded;
    END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER count_payment AFTER UPDATE ON merchants.payment FOR EACH ROW
    WHEN (OLD.state = 'not_yet_received' AND NEW.state = 'received')
    EXECUTE FUNCTION merchants.count_day();
CREATE TRIGGER count_refund AFTER UPDATE ON merchants.refund FOR EACH ROW
    WHEN (OLD.state = 'open' AND NEW.state = 'done') EXECUTE FUNCTION merchants.count_day();

-- What a payment shows as given back is what its refunds are, at the end of every change.
CREATE FUNCTION merchants.check_refunded() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.refunded <> COALESCE((SELECT sum(r.amount) FROM merchants.refund AS r
        WHERE r.payment_row = NEW.row_id AND r.state = 'done'), 0) THEN
        RAISE EXCEPTION 'refunded is the sum of the refunds' USING ERRCODE = 'WC003';
    END IF;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER check_refunded AFTER INSERT OR UPDATE OF refunded ON merchants.payment
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION merchants.check_refunded();

CREATE FUNCTION merchants.refund_json(r merchants.refund, unsettled bigint) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', r.id, 'paymentId', p.id,
        'amount', merchants.money(m.currency, r.amount),
        'left', merchants.money(m.currency, p.amount + p.tip - p.refunded - COALESCE((
            SELECT sum(o.amount) FROM merchants.refund AS o
            WHERE o.payment_row = p.row_id AND o.state = 'open'), 0)),
        'fromUnsettled', merchants.money(m.currency, least(r.amount, unsettled)),
        'fromWallet', merchants.money(m.currency, greatest(r.amount - unsettled, 0)),
        'state', merchants.word('REFUND_STATE', r.state))
    FROM merchants.payment AS p JOIN merchants.merchant AS m ON m.row_id = p.merchant_row
    WHERE p.row_id = r.payment_row
$$;

-- Whether this person sees this payment (MER-013): the own shift, the own shop, or all.
CREATE FUNCTION merchants.sees(who jsonb, p merchants.payment) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT who ? 'staff' OR COALESCE((SELECT a.role <> 'cashier' OR EXISTS (
            SELECT FROM merchants.shift AS h WHERE h.row_id = p.shift_row
                AND h.party_id = a.party_id AND h.closed_at IS NULL)
        FROM merchants.seat(who, p.merchant_row, p.shop_row) AS a WHERE a.row_id IS NOT NULL), false)
$$;

CREATE FUNCTION merchants.payment_of(who jsonb, merchant bigint, asked jsonb)
RETURNS merchants.payment
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p merchants.payment;
BEGIN
    SELECT * INTO p FROM merchants.payment AS x WHERE x.merchant_row = merchant
        AND (x.id = (asked->>'paymentId')::uuid OR x.reference = asked->>'reference'
            OR x.receipt_code = asked->>'receiptCode') ORDER BY x.row_id LIMIT 1;
    IF p.row_id IS NULL OR NOT merchants.sees(who, p) THEN PERFORM merchants.refuse('MNONE');
    END IF;
    RETURN p;
END $$;

-- Takes the part of the payment for this refund before anything is asked elsewhere.
CREATE FUNCTION merchants.prepare_refund(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, false);
    p merchants.payment := merchants.payment_of(who, m.row_id, request);
    a merchants.person_access := merchants.seat(who, m.row_id, p.shop_row);
    r merchants.refund;
    sum_asked bigint := merchants.minor(m.currency, request->'amount');
    today bigint;
BEGIN
    -- One refund of a person at a time, so that the limit of the day holds.
    PERFORM FROM merchants.person_access AS x WHERE x.row_id = a.row_id FOR UPDATE;
    -- The same request again, after a try that ended half way or beside one that runs.
    SELECT * INTO r FROM merchants.refund AS x WHERE x.id = merchants.named(given->>'reference');
    IF r.row_id IS NOT NULL THEN
        IF r.payment_row <> p.row_id OR r.amount <> sum_asked THEN PERFORM merchants.refuse('MREUS');
        END IF;
        RETURN QUERY SELECT jsonb_build_object('refund', merchants.refund_json(r,
            (given->>'unsettled')::bigint)), '[]'::jsonb;
        RETURN;
    END IF;
    PERFORM merchants.must(m, 'keep');
    IF m.state = 'suspended' THEN PERFORM merchants.refuse('M2105'); END IF;
    SELECT COALESCE(sum(x.amount), 0) INTO today FROM merchants.refund AS x
        WHERE x.person = who->>'person' AND x.created_at >= date_trunc('day', at, given->>'zone')
            AND x.state <> 'refused';
    IF p.state NOT IN ('received', 'refunded_part') THEN PERFORM merchants.refuse('M1117');
    ELSIF p.final_at <= at - make_interval(secs => (given->>'periodSeconds')::integer) THEN
        PERFORM merchants.refuse('M2108');
    ELSIF sum_asked <= 0 THEN PERFORM merchants.refuse('MF001');
    ELSIF sum_asked > a.refund_limit OR today > a.refund_day_limit - sum_asked THEN
        PERFORM merchants.refuse('M2107');
    END IF;
    INSERT INTO merchants.refund (id, payment_row, amount, person, reason_code, created_at, ends_at)
    VALUES (merchants.named(given->>'reference'), p.row_id, sum_asked, who->>'person', request->>'reasonCode', at,
        (given->>'endsAt')::timestamptz) RETURNING * INTO r;
    IF sum_asked > (given->>'unsettled')::bigint + (given->>'wallet')::bigint THEN
        PERFORM merchants.refuse('M2109');
    END IF;
    RETURN QUERY SELECT jsonb_build_object('refund', merchants.refund_json(r,
        (given->>'unsettled')::bigint)), '[]'::jsonb;
END $$;

-- What is needed to ask `movement` for the refund, and the quote that it gave.
CREATE FUNCTION merchants.refund_facts(refund uuid) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('merchantId', m.id, 'partyId', m.party_id,
        'movementId', p.movement_id, 'amount', r.amount, 'currency', m.currency,
        'cardRef', p.card_ref, 'state', r.state, 'quoteId', r.quote_id, 'reason', r.reason_code,
        'refundMovementId', r.movement_id, 'environment', p.environment))
    FROM merchants.refund AS r JOIN merchants.payment AS p ON p.row_id = r.payment_row
        JOIN merchants.merchant AS m ON m.row_id = p.merchant_row WHERE r.id = refund
$$;

-- News about a refund: its quote, its movement, or that it did not take place. The same again
-- changes nothing.
CREATE FUNCTION merchants.note_refund(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    r merchants.refund;
    p merchants.payment;
    m merchants.merchant;
    news text := request->>'state';
BEGIN
    SELECT * INTO r FROM merchants.refund AS x WHERE x.id = (request->>'refundId')::uuid
        OR x.quote_id = request->>'quoteId' OR x.movement_id = request->>'movementId'
        ORDER BY x.row_id LIMIT 1 FOR UPDATE;
    IF r.row_id IS NULL THEN RETURN; END IF;
    SELECT * INTO p FROM merchants.payment AS x WHERE x.row_id = r.payment_row FOR NO KEY UPDATE;
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.row_id = p.merchant_row;
    IF r.state <> 'open' THEN
        RETURN QUERY SELECT jsonb_build_object('state', r.state), '[]'::jsonb;
        RETURN;
    END IF;
    UPDATE merchants.refund AS x SET quote_id = COALESCE(x.quote_id, request->>'quoteId'),
        movement_id = COALESCE(x.movement_id, request->>'movementId'),
        ends_at = CASE WHEN request ? 'movementId' THEN 'infinity' ELSE x.ends_at END,
        state = CASE news WHEN 'completed' THEN 'done' WHEN 'not_paid' THEN 'refused'
            ELSE 'open' END,
        final_at = CASE WHEN news IN ('completed', 'not_paid') THEN at END
    WHERE x.row_id = r.row_id RETURNING * INTO r;
    IF r.state = 'done' THEN
        UPDATE merchants.payment AS x SET refunded = x.refunded + r.amount,
            state = CASE WHEN x.refunded + r.amount = x.amount + x.tip THEN 'refunded'
                ELSE 'refunded_part' END WHERE x.row_id = p.row_id RETURNING * INTO p;
        PERFORM merchants.send(m, 'tell', 'refunded/' || r.id, jsonb_build_object('merchantId',
            m.id, 'kind', 'refunded', 'paymentId', p.id), at);
        RETURN QUERY SELECT jsonb_build_object('state', r.state), CASE WHEN p.environment = 'live'
            THEN jsonb_build_array(jsonb_build_object('type', 'refundMade', 'data',
                jsonb_build_object('merchantId', m.id, 'movementId', r.movement_id,
                    'originalMovementId', p.movement_id,
                    'amount', merchants.money(m.currency, r.amount)))) ELSE '[]' END;
        RETURN;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('state', r.state), '[]'::jsonb;
END $$;

-- Refunds that nobody submitted give their part back. One with a movement, or one that was sent
-- without a clear answer, waits for `movement`.
CREATE FUNCTION merchants.end_refunds(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE merchants.refund AS x SET state = 'refused', final_at = (who->>'at')::timestamptz
    WHERE x.row_id IN (SELECT r.row_id FROM merchants.refund AS r WHERE r.state = 'open'
        AND r.ends_at <= (who->>'at')::timestamptz AND r.movement_id IS NULL
        ORDER BY r.ends_at, r.row_id LIMIT (given->>'page')::integer FOR UPDATE SKIP LOCKED);
    SELECT '{}'::jsonb, '[]'::jsonb
$$;

CREATE TABLE merchants.price_item (
    cause_id uuid NOT NULL,
    merchant_row bigint NOT NULL REFERENCES merchants.merchant,
    position integer NOT NULL CHECK (position BETWEEN 1 AND 1000),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    amount bigint NOT NULL CHECK (amount > 0),
    PRIMARY KEY (merchant_row, position)
);
SELECT kit.keep('merchants.price_item', 'passing');

CREATE FUNCTION merchants.price_json(m merchants.merchant) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('etag', m.price_etag::text, 'items', COALESCE((SELECT jsonb_agg(
        jsonb_build_object('name', i.name, 'amount', merchants.money(m.currency, i.amount))
        ORDER BY i.position) FROM merchants.price_item AS i WHERE i.merchant_row = m.row_id), '[]'))
$$;
CREATE FUNCTION merchants.put_price_list(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
BEGIN
    PERFORM merchants.must(m, 'keep');
    IF m.price_etag::text <> COALESCE(request->>'etag', '0') THEN PERFORM merchants.refuse('MCHNG'); END IF;
    IF jsonb_array_length(COALESCE(request->'items', '[]')) > (given->>'most')::integer THEN
        PERFORM merchants.refuse('MF013');
    END IF;
    DELETE FROM merchants.price_item AS i WHERE i.merchant_row = m.row_id;
    INSERT INTO merchants.price_item (merchant_row, position, name, amount)
    SELECT m.row_id, t.place, t.item->>'name', merchants.minor(m.currency, t.item->'amount')
    FROM jsonb_array_elements(COALESCE(request->'items', '[]')) WITH ORDINALITY AS t (item, place);
    UPDATE merchants.merchant AS x SET price_etag = x.price_etag + 1 WHERE x.row_id = m.row_id
        RETURNING * INTO m;
    RETURN QUERY SELECT merchants.price_json(m), '[]'::jsonb;
EXCEPTION WHEN check_violation THEN
    PERFORM merchants.refuse('MF013');
END $$;

CREATE TABLE merchants.dispute_notice (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    merchant_row bigint NOT NULL REFERENCES merchants.merchant,
    payment_row bigint NOT NULL REFERENCES merchants.payment,
    dispute_id text NOT NULL UNIQUE CHECK (dispute_id ~ '^[A-Za-z0-9_-]{1,64}$'),
    reason_code text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    opened_at timestamptz NOT NULL,
    deadline_at timestamptz NOT NULL,
    evidence uuid[] NOT NULL DEFAULT '{}' CHECK (cardinality(evidence) <= 100),
    state text NOT NULL DEFAULT 'notified' CHECK (state IN ('notified', 'evidence_submitted',
        'accepted', 'expired', 'won', 'lost')),
    reserve_effect bigint CHECK (reserve_effect >= 0),
    CHECK (deadline_at > opened_at),
    CHECK ((state IN ('won', 'lost')) = (reserve_effect IS NOT NULL))
);
CREATE INDEX dispute_of_merchant ON merchants.dispute_notice (merchant_row, row_id);
CREATE INDEX dispute_due ON merchants.dispute_notice (deadline_at, row_id)
    WHERE state = 'notified';
CREATE FUNCTION merchants.guard_dispute() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT OLD.evidence <@ NEW.evidence OR NEW.deadline_at <> OLD.deadline_at
        OR NEW.amount <> OLD.amount OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('notified', 'evidence_submitted'), ('notified', 'accepted'), ('notified', 'expired'),
            ('evidence_submitted', 'won'), ('evidence_submitted', 'lost'), ('accepted', 'lost'),
            ('expired', 'won'), ('expired', 'lost'))) THEN
        RAISE EXCEPTION 'this change of a dispute is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_dispute BEFORE UPDATE ON merchants.dispute_notice
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_dispute();
SELECT kit.keep('merchants.dispute_notice', 'state');

CREATE FUNCTION merchants.dispute_json(d merchants.dispute_notice) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', d.id, 'merchantId', m.id, 'paymentId', p.id,
        'disputeId', CASE WHEN d.dispute_id ~ '^dsp_' THEN d.dispute_id END,
        'reasonCode', d.reason_code, 'amount', merchants.money(m.currency, d.amount),
        'deadlineAt', merchants.moment(d.deadline_at), 'evidence', to_jsonb(d.evidence),
        'state', merchants.word('NOTICE_STATE', d.state),
        'reserveEffect', merchants.money(m.currency, d.reserve_effect)))
    FROM merchants.merchant AS m, merchants.payment AS p
    WHERE m.row_id = d.merchant_row AND p.row_id = d.payment_row
$$;

-- Restricts a merchant by a rule, and tells risk and the merchant why (MER-082).
CREATE FUNCTION merchants.restrict(INOUT m merchants.merchant, why text, at timestamptz,
    INOUT events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF m.state <> 'active' THEN RETURN; END IF;
    UPDATE merchants.merchant AS x SET state = 'restricted', reason_code = why
        WHERE x.row_id = m.row_id RETURNING * INTO m;
    PERFORM merchants.send(m, 'risk_case', m.id || '/' || why || '/' || m.etag,
        jsonb_build_object('merchantId', m.id, 'reason', why), at);
    PERFORM merchants.send(m, 'tell', m.id || '/' || why || '/' || m.etag,
        jsonb_build_object('merchantId', m.id, 'kind', 'restricted', 'reason', why), at);
    events := events || jsonb_build_array(merchants.state_event(m, 'active'));
END $$;

CREATE FUNCTION merchants.open_dispute(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    m merchants.merchant;
    p merchants.payment;
    d merchants.dispute_notice;
    said jsonb := '[]';
    since timestamptz := at - interval '90 days';
    sales bigint;
    bad bigint;
BEGIN
    SELECT * INTO p FROM merchants.payment AS x WHERE x.movement_id = request->>'movementId';
    IF p.row_id IS NULL THEN RETURN; END IF;
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.row_id = p.merchant_row
        FOR NO KEY UPDATE;
    INSERT INTO merchants.dispute_notice (merchant_row, payment_row, dispute_id, reason_code,
        amount, opened_at, deadline_at)
    VALUES (m.row_id, p.row_id, request->>'disputeId', request->>'reasonCode',
        least((request->>'amount')::bigint, p.amount + p.tip), at, (given->>'deadline')::timestamptz)
    ON CONFLICT (dispute_id) DO NOTHING RETURNING * INTO d;
    IF d.row_id IS NULL THEN RETURN; END IF;
    PERFORM merchants.send(m, 'tell', 'dispute/' || d.id, jsonb_build_object('merchantId', m.id,
        'kind', 'dispute', 'noticeId', d.id), at);
    SELECT count(*) INTO bad FROM merchants.dispute_notice AS x
        WHERE x.merchant_row = m.row_id AND x.state <> 'won' AND x.opened_at > since;
    SELECT count(*) INTO sales FROM merchants.payment AS x
        WHERE x.merchant_row = m.row_id AND x.final_at > since AND x.receipt_code IS NOT NULL;
    IF bad >= (given->>'least')::integer AND bad * 1000000 > sales * (given->>'ratio')::bigint THEN
        SELECT r.events INTO said FROM merchants.restrict(m, 'disputes', at, said) AS r;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('dispute', merchants.dispute_json(d)), said;
END $$;

-- `SubmitEvidence` and `AcceptDispute`: until the deadline, whatever the clean-up has done.
CREATE FUNCTION merchants.answer_dispute(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, false);
    d merchants.dispute_notice;
    papers uuid[] := merchants.texts(request->'evidence')::uuid[];
    accepted boolean := (given->>'accept')::boolean;
BEGIN
    SELECT x.* INTO d FROM merchants.dispute_notice AS x
        WHERE x.id = (request->>'noticeId')::uuid AND x.merchant_row = m.row_id FOR UPDATE;
    IF d.row_id IS NULL OR (merchants.seat(who, m.row_id, (SELECT p.shop_row
        FROM merchants.payment AS p WHERE p.row_id = d.payment_row))).row_id IS NULL THEN
        PERFORM merchants.refuse('MNONE');
    ELSIF d.deadline_at <= at OR d.state = 'expired' THEN PERFORM merchants.refuse('M2110');
    ELSIF d.state <> 'notified' AND (accepted OR d.state <> 'evidence_submitted') THEN
        PERFORM merchants.refuse('MCHNG');
    ELSIF NOT accepted AND cardinality(papers) = 0 THEN PERFORM merchants.refuse('MF004');
    END IF;
    UPDATE merchants.dispute_notice AS x SET state = CASE WHEN accepted THEN 'accepted'
        ELSE 'evidence_submitted' END, evidence = x.evidence || papers
    WHERE x.row_id = d.row_id RETURNING * INTO d;
    PERFORM merchants.send(m, 'dispute', d.id || '/' || d.state || '/' || cardinality(d.evidence),
        jsonb_build_object('disputeId', d.dispute_id, 'accepted', accepted, 'evidence', papers), at);
    RETURN QUERY SELECT jsonb_build_object('dispute', merchants.dispute_json(d)), '[]'::jsonb;
EXCEPTION WHEN check_violation THEN
    PERFORM merchants.refuse('MF004');
END $$;

CREATE FUNCTION merchants.expire_disputes(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE merchants.dispute_notice AS x SET state = 'expired' WHERE x.row_id IN (
        SELECT d.row_id FROM merchants.dispute_notice AS d WHERE d.state = 'notified'
            AND d.deadline_at <= (who->>'at')::timestamptz
        ORDER BY d.deadline_at, d.row_id LIMIT (given->>'page')::integer FOR UPDATE SKIP LOCKED);
    SELECT '{}'::jsonb, '[]'::jsonb
$$;

CREATE FUNCTION merchants.decide_dispute(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d merchants.dispute_notice;
    m merchants.merchant;
    won boolean := (request->>'won')::boolean;
BEGIN
    SELECT * INTO d FROM merchants.dispute_notice AS x WHERE x.dispute_id = request->>'disputeId'
        FOR UPDATE;
    IF d.row_id IS NULL OR d.state IN ('won', 'lost') THEN RETURN; END IF;
    IF d.state = 'notified' THEN
        UPDATE merchants.dispute_notice AS x SET state = 'expired' WHERE x.row_id = d.row_id;
    ELSIF d.state = 'accepted' THEN won := false;
    END IF;
    UPDATE merchants.dispute_notice AS x SET state = CASE WHEN won THEN 'won' ELSE 'lost' END,
        reserve_effect = CASE WHEN won THEN 0 ELSE x.amount END WHERE x.row_id = d.row_id
        RETURNING * INTO d;
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.row_id = d.merchant_row;
    PERFORM merchants.send(m, 'tell', 'decided/' || d.id, jsonb_build_object('merchantId', m.id,
        'kind', 'dispute_decided', 'noticeId', d.id), (who->>'at')::timestamptz);
    RETURN QUERY SELECT jsonb_build_object('dispute', merchants.dispute_json(d)), '[]'::jsonb;
END $$;

-- `merchant.SetStatus`, and `risk` or `parties` with `given.rule` (MER-085, MER-086). Down needs one
-- person, up from a suspension two.
CREATE FUNCTION merchants.set_status(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    old text := m.state;
    wished text := merchants.plain('STATE', request->>'status');
    staff text[] := merchants.texts(who->'staff');
BEGIN
    IF given ? 'rule' THEN
        IF wished = 'active' OR m.state = wished OR m.state NOT IN ('active', 'restricted') THEN
            RETURN;
        END IF;
    ELSE
        PERFORM merchants.same(m, request);
    END IF;
    IF wished NOT IN ('active', 'restricted', 'suspended') OR wished = old
        OR old NOT IN ('active', 'restricted', 'suspended') THEN PERFORM merchants.refuse('MCHNG');
    ELSIF old = 'suspended' AND cardinality(staff) <> 2 THEN PERFORM merchants.refuse('MPAIR');
    END IF;
    UPDATE merchants.merchant AS x SET state = wished, reason_code = request->>'reasonCode',
        lifted_by = CASE WHEN old = 'suspended' THEN staff ELSE x.lifted_by END
    WHERE x.row_id = m.row_id RETURNING * INTO m;
    PERFORM merchants.send(m, 'tell', m.id || '/state/' || m.etag, jsonb_build_object('merchantId',
        m.id, 'kind', wished, 'reason', request->>'reasonCode'), (who->>'at')::timestamptz);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)),
        jsonb_build_array(merchants.state_event(m, old));
END $$;

-- What a merchant still has open here; what stands elsewhere is asked there (MER-087).
CREATE FUNCTION merchants.open_items(merchant bigint) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT COALESCE(jsonb_agg(jsonb_build_object('kind', merchants.word('OPEN_ITEM_KIND', i.kind),
        'count', i.number)), '[]') FROM (
        SELECT 'dispute' AS kind, count(*) AS number FROM merchants.dispute_notice AS d
            WHERE d.merchant_row = merchant AND d.state NOT IN ('won', 'lost')
        UNION ALL SELECT 'payment', count(*) FROM merchants.payment AS p
            WHERE p.merchant_row = merchant AND p.state = 'not_yet_received'
        UNION ALL SELECT 'refund', count(*) FROM merchants.refund AS r
            JOIN merchants.payment AS p ON p.row_id = r.payment_row
            WHERE p.merchant_row = merchant AND r.state = 'open'
        UNION ALL SELECT 'link', count(*) FROM merchants.link AS l
            JOIN merchants.shop AS s ON s.row_id = l.shop_row
            WHERE s.merchant_row = merchant AND l.state = 'open') AS i WHERE i.number > 0
$$;

CREATE FUNCTION merchants.close_merchant(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    old text := m.state;
    a merchants.person_access;
BEGIN
    -- A payment since the module asked what the merchant has: it asks again.
    IF (given->>'seen')::bigint IS DISTINCT FROM (SELECT COALESCE(max(p.row_id), 0)
        FROM merchants.payment AS p WHERE p.merchant_row = m.row_id) THEN
        PERFORM merchants.refuse('MCHNG');
    END IF;
    IF NOT given ? 'rule' THEN PERFORM merchants.same(m, request); END IF;
    IF old = 'closed' THEN PERFORM merchants.refuse('MCHNG'); END IF;
    IF EXISTS (SELECT FROM jsonb_array_elements(merchants.open_items(m.row_id)) AS i
        WHERE i->>'kind' <> 'MERCHANT_OPEN_ITEM_KIND_LINK') THEN
        PERFORM merchants.refuse('M2112');
    END IF;
    UPDATE merchants.link AS x SET state = 'void' FROM merchants.shop AS s
        WHERE s.row_id = x.shop_row AND s.merchant_row = m.row_id AND x.state = 'open';
    UPDATE merchants.code AS x SET state = 'void' FROM merchants.till AS t, merchants.shop AS s
        WHERE t.row_id = x.till_row AND s.row_id = t.shop_row AND s.merchant_row = m.row_id
            AND x.state = 'open';
    PERFORM merchants.end_keys(m.row_id);
    FOR a IN SELECT * FROM merchants.person_access AS x WHERE x.merchant_row = m.row_id
        AND x.active AND x.role <> 'owner' LOOP
        PERFORM merchants.end_access(a, at);
    END LOOP;
    UPDATE merchants.till AS x SET active = false, device_id = NULL FROM merchants.shop AS s
        WHERE s.row_id = x.shop_row AND s.merchant_row = m.row_id;
    UPDATE merchants.merchant AS x SET state = 'closed', reason_code = request->>'reasonCode'
        WHERE x.row_id = m.row_id RETURNING * INTO m;
    IF m.wallet_id IS NOT NULL THEN
        PERFORM merchants.send(m, 'close_wallet', m.id, jsonb_build_object('walletId',
            m.wallet_id), at);
    END IF;
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)),
        jsonb_build_array(merchants.state_event(m, old));
END $$;
