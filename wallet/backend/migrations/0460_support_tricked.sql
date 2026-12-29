-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Customers who paid because of a deception (SUP-093 to SUP-099), and the claims of other
-- institutions whose customers were deceived. All payments of one deception are one dispute.
DO $$
DECLARE
    v_name name;
BEGIN
    SELECT c.conname INTO STRICT v_name FROM pg_constraint AS c
        WHERE c.conrelid = 'support.dispute'::regclass AND c.contype = 'c'
            AND pg_get_constraintdef(c.oid) LIKE '%CASE kind%';
    EXECUTE format('ALTER TABLE support.dispute DROP CONSTRAINT %I', v_name);
END;
$$;
ALTER TABLE support.dispute DROP CONSTRAINT dispute_kind_check;
ALTER TABLE support.dispute ADD CONSTRAINT dispute_kind_check CHECK (kind IN ('not_me',
    'tricked', 'wrong_amount', 'twice', 'not_received', 'not_delivered', 'failed_but_charged',
    'wrong_receiver', 'no_cash_from_agent', 'cash_wrong_at_agent', 'goods_or_service',
    'refund_missing', 'atm_no_cash'));
ALTER TABLE support.dispute ADD CONSTRAINT dispute_kind_result
    CHECK (result IS NULL OR result IN ('refused', 'withdrawn') OR CASE kind
        WHEN 'not_me' THEN result IN ('reversal', 'return', 'chargeback', 'adjustment')
        WHEN 'tricked' THEN result IN ('return', 'adjustment')
        WHEN 'wrong_amount' THEN result IN ('reversal', 'refund', 'adjustment')
        WHEN 'twice' THEN result IN ('reversal', 'refund', 'chargeback')
        WHEN 'not_received' THEN result IN ('return', 'reversal', 'adjustment')
        WHEN 'not_delivered' THEN result IN ('delivered', 'reversal', 'refund')
        WHEN 'failed_but_charged' THEN result IN ('reversal', 'adjustment')
        WHEN 'wrong_receiver' THEN result IN ('return', 'reversal')
        WHEN 'no_cash_from_agent' THEN result IN ('reversal', 'adjustment')
        WHEN 'cash_wrong_at_agent' THEN result IN ('reversal', 'adjustment')
        WHEN 'goods_or_service' THEN result IN ('refund', 'chargeback')
        WHEN 'refund_missing' THEN result IN ('refund', 'chargeback')
        ELSE result IN ('chargeback', 'reversal', 'adjustment') END);
-- One person never refuses a deceived customer (SUP-094).
ALTER TABLE support.dispute ADD CONSTRAINT tricked_refused_by_two
    CHECK (kind <> 'tricked' OR result IS DISTINCT FROM 'refused' OR decided_second IS NOT NULL);

-- What the law of the place said when the person reported it; a later rule changes no case.
CREATE TABLE support.deception (
    dispute_id uuid PRIMARY KEY REFERENCES support.dispute (id),
    refund boolean NOT NULL,
    in_time boolean NOT NULL,
    refund_max bigint CHECK (refund_max >= 0),
    excess_max bigint NOT NULL CHECK (excess_max >= 0),
    share integer NOT NULL CHECK (share BETWEEN 0 AND 100),
    reasons text[] NOT NULL,
    refund_hours integer CHECK (refund_hours > 0),
    -- Whether the institution failed the person (SUP-099); nothing while it is not known.
    failing boolean,
    -- 1 at half and 2 at 80% of the time for the decision and for the money (SUP-095).
    decide_warned smallint NOT NULL DEFAULT 0 CHECK (decide_warned BETWEEN 0 AND 2),
    refund_warned smallint NOT NULL DEFAULT 0 CHECK (refund_warned BETWEEN 0 AND 2),
    cause_id uuid NOT NULL);
SELECT kit.keep('support.deception', 'passing');
REVOKE INSERT, DELETE ON support.deception FROM support_write;

CREATE TABLE support.deceived_payment (
    dispute_id uuid NOT NULL REFERENCES support.deception (dispute_id),
    movement_id uuid NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    movement_at timestamptz NOT NULL,
    -- The money went to another institution, which bears its share.
    outside boolean NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (dispute_id, movement_id));
CREATE INDEX deceived_payment_movement ON support.deceived_payment (movement_id);
SELECT kit.keep('support.deceived_payment', 'passing');
REVOKE INSERT, UPDATE, DELETE ON support.deceived_payment FROM support_write;

-- Money that a recall brought back to the customer.
CREATE TABLE support.deception_return (
    reference text PRIMARY KEY CHECK (char_length(reference) BETWEEN 1 AND 100),
    dispute_id uuid NOT NULL,
    movement_id uuid NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    noted_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    FOREIGN KEY (dispute_id, movement_id)
        REFERENCES support.deceived_payment (dispute_id, movement_id));
CREATE INDEX deception_return_dispute ON support.deception_return (dispute_id, movement_id);
SELECT kit.keep('support.deception_return', 'passing');
REVOKE INSERT, UPDATE, DELETE ON support.deception_return FROM support_write;

-- What the owner of the money is asked for: the claim against the other institution, always
-- its whole amount, and what a return is set against, always the difference.
CREATE TABLE support.deception_due (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    dispute_id uuid NOT NULL REFERENCES support.deception (dispute_id),
    kind text NOT NULL CHECK (kind IN ('claim', 'set_against')),
    movement_id uuid NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    amount bigint NOT NULL CHECK (amount >= 0),
    told_at timestamptz,
    tried_at timestamptz,
    done_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (dispute_id, kind, movement_id, revision),
    CHECK (kind <> 'set_against' OR (amount > 0 AND (done_at IS NULL OR told_at IS NOT NULL))));
CREATE INDEX deception_due_open ON support.deception_due (tried_at NULLS FIRST, id)
    WHERE done_at IS NULL;
SELECT kit.keep('support.deception_due', 'passing');
REVOKE INSERT, DELETE ON support.deception_due FROM support_write;

CREATE FUNCTION support.guard_deception() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.dispute_id, NEW.refund, NEW.in_time, NEW.refund_max, NEW.excess_max, NEW.share,
            NEW.reasons, NEW.refund_hours) IS DISTINCT FROM
            (OLD.dispute_id, OLD.refund, OLD.in_time, OLD.refund_max, OLD.excess_max, OLD.share,
            OLD.reasons, OLD.refund_hours)
        -- A failing that was found is not taken away again.
        OR (OLD.failing IS NOT NULL AND NEW.failing IS DISTINCT FROM OLD.failing)
        OR NEW.decide_warned < OLD.decide_warned OR NEW.refund_warned < OLD.refund_warned THEN
        RAISE EXCEPTION 'what held at the report stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON support.deception
    FOR EACH ROW EXECUTE FUNCTION support.guard_deception();

CREATE FUNCTION support.guard_deception_due() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.dispute_id, NEW.kind, NEW.movement_id, NEW.revision, NEW.amount) IS DISTINCT FROM
            (OLD.dispute_id, OLD.kind, OLD.movement_id, OLD.revision, OLD.amount)
        OR (OLD.done_at IS NOT NULL AND NEW.done_at IS DISTINCT FROM OLD.done_at)
        OR (OLD.told_at IS NOT NULL AND NEW.told_at IS DISTINCT FROM OLD.told_at) THEN
        RAISE EXCEPTION 'what was asked and answered stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON support.deception_due
    FOR EACH ROW EXECUTE FUNCTION support.guard_deception_due();

-- What was paid for a dispute as its result and not taken back.
CREATE FUNCTION support.paid_as_result(p_id uuid) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(CASE WHEN m.act = 'take_back_result' THEN -m.amount
        ELSE m.amount END), 0)::bigint
    FROM support.dispute_money AS m WHERE m.dispute_id = p_id AND m.state = 'done'
        AND m.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment',
            'take_back_result');
$$;

-- Whether one of these movements stands in a dispute that is open or for which money was paid
-- or asked, other than this one: such a loss is not claimed a second time (SUP-097).
CREATE FUNCTION support.claimed_elsewhere(p_movements uuid[], p_own uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH near AS (
        SELECT d.id, d.state FROM support.dispute AS d WHERE d.movement_id = ANY (p_movements)
        UNION
        SELECT d.id, d.state FROM support.deceived_payment AS p
            JOIN support.dispute AS d ON d.id = p.dispute_id
            WHERE p.movement_id = ANY (p_movements))
    SELECT EXISTS (SELECT 1 FROM near AS n WHERE n.id IS DISTINCT FROM p_own
        AND (n.state <> 'closed' OR EXISTS (SELECT 1 FROM support.dispute_money AS m
            WHERE m.dispute_id = n.id AND m.state <> 'refused'
                AND m.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment'))));
$$;
GRANT EXECUTE ON FUNCTION support.claimed_elsewhere(uuid[], uuid) TO support_read, support_write;

-- Whether the movement stands in a deception that is open or was refunded. Until the end of the
-- transaction nobody else opens a dispute about it.
CREATE FUNCTION support.in_deception(p_movement uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7503, hashtext(p_movement::text));
    RETURN EXISTS (SELECT 1 FROM support.deceived_payment AS p
        JOIN support.dispute AS d ON d.id = p.dispute_id
        WHERE p.movement_id = p_movement
            AND (d.state <> 'closed' OR support.paid_as_result(d.id) > 0));
END;
$$;
GRANT EXECUTE ON FUNCTION support.in_deception(uuid) TO support_write;

-- A movement of a deception has no second dispute, whoever asks.
CREATE FUNCTION support.guard_deceived_movement() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF support.in_deception(NEW.movement_id) THEN
        RAISE EXCEPTION 'this payment is part of a deception' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_deceived BEFORE INSERT ON support.dispute
    FOR EACH ROW EXECUTE FUNCTION support.guard_deceived_movement();

-- Joins the payments of one deception to the dispute that was opened for them.
CREATE FUNCTION support.join_deception(p_id uuid, p_law jsonb, p_payments jsonb) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d support.dispute;
    v_movements uuid[];
BEGIN
    SELECT x.* INTO STRICT d FROM support.dispute AS x WHERE x.id = p_id FOR UPDATE;
    SELECT array_agg(DISTINCT p.movement_id ORDER BY p.movement_id) INTO v_movements
        FROM jsonb_to_recordset(p_payments) AS p (movement_id uuid);
    PERFORM pg_advisory_xact_lock(7503, hashtext(m::text)) FROM unnest(v_movements) AS m;
    IF support.claimed_elsewhere(v_movements, p_id) THEN
        RETURN false;
    END IF;
    INSERT INTO support.deception (dispute_id, refund, in_time, refund_max, excess_max, share,
        reasons, refund_hours)
    SELECT p_id, l.refund, l.in_time, l.refund_max, l.excess_max, l.share, l.reasons,
        l.refund_hours
    FROM jsonb_to_record(p_law) AS l (refund boolean, in_time boolean, refund_max bigint,
        excess_max bigint, share integer, reasons text[], refund_hours integer);
    INSERT INTO support.deceived_payment (dispute_id, movement_id, amount, movement_at, outside)
    SELECT p_id, p.movement_id, p.amount, p.movement_at, p.outside
    FROM jsonb_to_recordset(p_payments) AS p (movement_id uuid, amount bigint,
        movement_at timestamptz, outside boolean);
    IF d.kind <> 'tricked' OR NOT d.movement_id = ANY (v_movements)
        OR d.amount <> (SELECT sum(p.amount) FROM support.deceived_payment AS p
            WHERE p.dispute_id = p_id) THEN
        RAISE EXCEPTION 'the dispute is about its payments' USING ERRCODE = 'WC003';
    END IF;
    RETURN true;
END;
$$;
GRANT EXECUTE ON FUNCTION support.join_deception(uuid, jsonb, jsonb) TO support_write;

-- What a decision may grant: between `least` and `most`, both without what already came back
-- and stayed with the customer.
CREATE FUNCTION support.deception_bounds(p_id uuid, OUT returned bigint, OUT least_due bigint,
    OUT most_due bigint)
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d support.dispute;
    x support.deception;
BEGIN
    SELECT o.* INTO STRICT d FROM support.dispute AS o WHERE o.id = p_id;
    SELECT o.* INTO STRICT x FROM support.deception AS o WHERE o.dispute_id = p_id;
    SELECT coalesce(sum(r.amount), 0) - (SELECT coalesce(sum(s.amount), 0)
            FROM support.deception_due AS s
            WHERE s.dispute_id = p_id AND s.kind = 'set_against')
        INTO returned FROM support.deception_return AS r WHERE r.dispute_id = p_id;
    most_due := greatest(d.amount - returned, 0);
    least_due := 0;
    IF x.refund THEN
        most_due := least(most_due, coalesce(x.refund_max, most_due));
        least_due := greatest(most_due - x.excess_max, 0);
    END IF;
END;
$$;
GRANT EXECUTE ON FUNCTION support.deception_bounds(uuid) TO support_read, support_write;

-- The rules of a decision about a deceived customer (SUP-094, SUP-096, SUP-099).
CREATE FUNCTION support.guard_deception_decided() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    x support.deception;
    b record;
BEGIN
    IF NEW.kind <> 'tricked' OR NEW.state <> 'decided' OR OLD.state = 'decided' THEN
        RETURN NEW;
    END IF;
    SELECT o.* INTO STRICT x FROM support.deception AS o WHERE o.dispute_id = NEW.id;
    SELECT o.* INTO STRICT b FROM support.deception_bounds(NEW.id) AS o;
    IF NEW.result = 'refused' THEN
        IF NEW.reason_code = 'gross_negligence' AND x.failing IS NOT FALSE THEN
            RAISE EXCEPTION 'the institution failed the person, or it is not known'
                USING ERRCODE = 'WC003';
        END IF;
        IF x.refund AND b.least_due > 0 AND (NOT NEW.reason_code = ANY (x.reasons)
                OR (NEW.reason_code = 'late_report' AND x.in_time)) THEN
            RAISE EXCEPTION 'no reason of the law' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.result_amount NOT BETWEEN b.least_due AND b.most_due THEN
        RAISE EXCEPTION 'not what the law gives' USING ERRCODE = 'WC003';
    END IF;
    -- What a recall was already set against is not taken from the customer once more.
    IF OLD.round > 0 AND NEW.result_amount < support.paid_as_result(NEW.id)
        AND EXISTS (SELECT 1 FROM support.deception_due AS s
            WHERE s.dispute_id = NEW.id AND s.kind = 'set_against') THEN
        RAISE EXCEPTION 'a return was set against this refund' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_deception BEFORE UPDATE OF state ON support.dispute
    FOR EACH ROW EXECUTE FUNCTION support.guard_deception_decided();

-- Works out anew what is claimed and set against. The customer has at most the loss: what the
-- refund and the returns give above it goes back to the institution. The other institutions
-- owe their share of what this one still bears, each for its own payment, rounded down.
CREATE FUNCTION support.settle_deception(p_id uuid) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d support.dispute;
    x support.deception;
    v_paid bigint;
    v_returned bigint;
    v_set bigint;
    v_more bigint;
BEGIN
    SELECT o.* INTO STRICT d FROM support.dispute AS o WHERE o.id = p_id FOR UPDATE;
    SELECT o.* INTO STRICT x FROM support.deception AS o WHERE o.dispute_id = p_id;
    v_paid := support.paid_as_result(p_id);
    SELECT coalesce(sum(r.amount), 0) INTO v_returned FROM support.deception_return AS r
        WHERE r.dispute_id = p_id;
    SELECT coalesce(sum(s.amount), 0) INTO v_set FROM support.deception_due AS s
        WHERE s.dispute_id = p_id AND s.kind = 'set_against';
    v_more := v_paid + v_returned - d.amount - v_set;
    IF v_more > 0 THEN
        INSERT INTO support.deception_due (dispute_id, kind, movement_id, revision, amount)
        SELECT p_id, 'set_against', d.movement_id, count(*)::integer + 1, v_more
        FROM support.deception_due AS s WHERE s.dispute_id = p_id AND s.kind = 'set_against';
        v_set := v_set + v_more;
    END IF;
    INSERT INTO support.deception_due (dispute_id, kind, movement_id, revision, amount)
    SELECT p_id, 'claim', c.movement_id, coalesce(l.revision, 0) + 1, c.amount
    FROM (SELECT p.movement_id, p.outside,
            greatest(least(p.rest, v_paid - v_set - p.before), 0) * x.share / 100 AS amount
        FROM (SELECT q.movement_id, q.outside, q.rest, (sum(q.rest) OVER
                (ORDER BY q.movement_at, q.movement_id) - q.rest)::bigint AS before
            FROM (SELECT o.movement_id, o.outside, o.movement_at, o.amount
                    - coalesce((SELECT sum(r.amount) FROM support.deception_return AS r
                        WHERE r.dispute_id = p_id AND r.movement_id = o.movement_id), 0)::bigint
                    AS rest
                FROM support.deceived_payment AS o WHERE o.dispute_id = p_id) AS q) AS p) AS c
    LEFT JOIN LATERAL (SELECT s.revision, s.amount FROM support.deception_due AS s
        WHERE s.dispute_id = p_id AND s.kind = 'claim' AND s.movement_id = c.movement_id
        ORDER BY s.revision DESC LIMIT 1) AS l ON true
    WHERE c.outside AND c.amount <> coalesce(l.amount, 0);
END;
$$;

CREATE FUNCTION support.settle_when_paid() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'done' AND OLD.state <> 'done' AND EXISTS (SELECT 1
            FROM support.deception AS x WHERE x.dispute_id = NEW.dispute_id) THEN
        PERFORM support.settle_deception(NEW.dispute_id);
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER settle_deception AFTER UPDATE OF state ON support.dispute_money
    FOR EACH ROW EXECUTE FUNCTION support.settle_when_paid();

-- Money that a recall brought back for a payment of a deception, once for each reference.
CREATE FUNCTION support.note_return(p_reference text, p_movement uuid, p_amount bigint,
    p_currency text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_dispute uuid;
BEGIN
    PERFORM pg_advisory_xact_lock(7503, hashtext(p_movement::text));
    IF EXISTS (SELECT 1 FROM support.deception_return AS r WHERE r.reference = p_reference) THEN
        RETURN 'had';
    END IF;
    SELECT p.dispute_id INTO v_dispute FROM support.deceived_payment AS p
        JOIN support.dispute AS d ON d.id = p.dispute_id
        WHERE p.movement_id = p_movement AND d.currency = p_currency
        ORDER BY (d.state <> 'closed') DESC, d.created_at DESC LIMIT 1;
    IF v_dispute IS NULL THEN
        RETURN 'none';
    END IF;
    PERFORM 1 FROM support.dispute AS d WHERE d.id = v_dispute FOR UPDATE;
    INSERT INTO support.deception_return (reference, dispute_id, movement_id, amount)
    VALUES (p_reference, v_dispute, p_movement, p_amount);
    IF (SELECT sum(r.amount) FROM support.deception_return AS r
            WHERE r.dispute_id = v_dispute AND r.movement_id = p_movement)
        > (SELECT p.amount FROM support.deceived_payment AS p
            WHERE p.dispute_id = v_dispute AND p.movement_id = p_movement) THEN
        RAISE EXCEPTION 'more came back than was paid' USING ERRCODE = 'WC003';
    END IF;
    PERFORM support.settle_deception(v_dispute);
    RETURN 'done';
END;
$$;
GRANT EXECUTE ON FUNCTION support.note_return(text, uuid, bigint, text) TO support_write;

-- The claim of another institution for its deceived customer, whose money arrived here.
CREATE TABLE support.incoming_claim (
    id uuid PRIMARY KEY,
    number text NOT NULL UNIQUE CHECK (number ~ '^[0-9A-HJKMNP-TV-Z]{11}$'),
    claimant text NOT NULL CHECK (claimant ~ '^[A-Z0-9_-]{2,35}$'),
    reference text NOT NULL CHECK (char_length(reference) BETWEEN 1 AND 100),
    movement_id uuid NOT NULL,
    party_id uuid NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3,4}$'),
    received bigint NOT NULL CHECK (received > 0),
    claimed bigint NOT NULL CHECK (claimed > 0),
    share integer NOT NULL CHECK (share BETWEEN 0 AND 100),
    registered_by text NOT NULL CHECK (registered_by <> ''),
    opened_at timestamptz NOT NULL,
    due_at timestamptz NOT NULL,
    -- 1 in the queue, 2 at half and 3 at 80% of the time, 4 passed, 5 taken from the queue.
    warned smallint NOT NULL DEFAULT 0 CHECK (warned BETWEEN 0 AND 5),
    granted bigint CHECK (granted BETWEEN 0 AND claimed),
    reason_code text,
    statement bytea,
    decided_by text,
    decided_second text,
    decided_at timestamptz,
    movement_paid uuid,
    tried_at timestamptz,
    paid_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (claimant, reference),
    CHECK (due_at > opened_at),
    -- Never above the share of the law and never above what arrived.
    CHECK (granted <= received * share / 100),
    CHECK ((granted IS NULL) = (decided_at IS NULL) AND (granted IS NULL) = (reason_code IS NULL)
        AND (granted IS NULL) = (decided_by IS NULL)
        AND (granted IS NULL) = (statement IS NULL)),
    CHECK (decided_by IS NULL OR (decided_second IS NOT NULL AND decided_second <> decided_by)),
    CHECK (paid_at IS NULL OR (granted > 0 AND movement_paid IS NOT NULL)));
-- One payment that arrived is claimed once, unless a claim for it was refused.
CREATE UNIQUE INDEX incoming_claim_movement ON support.incoming_claim (movement_id)
    WHERE granted IS DISTINCT FROM 0;
CREATE INDEX incoming_claim_watched ON support.incoming_claim (due_at, id) WHERE warned < 5;
CREATE INDEX incoming_claim_unpaid ON support.incoming_claim (tried_at NULLS FIRST, id)
    WHERE granted > 0 AND paid_at IS NULL;
SELECT kit.keep('support.incoming_claim', 'passing');
REVOKE DELETE ON support.incoming_claim FROM support_write;

CREATE FUNCTION support.guard_incoming_claim() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.granted IS NOT NULL OR NEW.paid_at IS NOT NULL OR NEW.warned <> 0
            OR NEW.opened_at > transaction_timestamp() + interval '5 minutes' THEN
            RAISE EXCEPTION 'a claim begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.number, NEW.claimant, NEW.reference, NEW.movement_id, NEW.party_id,
            NEW.currency, NEW.received, NEW.claimed, NEW.share, NEW.registered_by, NEW.opened_at,
            NEW.due_at) IS DISTINCT FROM
            (OLD.id, OLD.number, OLD.claimant, OLD.reference, OLD.movement_id, OLD.party_id,
            OLD.currency, OLD.received, OLD.claimed, OLD.share, OLD.registered_by, OLD.opened_at,
            OLD.due_at)
        OR (OLD.granted IS NOT NULL AND (NEW.granted, NEW.reason_code, NEW.statement,
                NEW.decided_by, NEW.decided_second, NEW.decided_at) IS DISTINCT FROM
                (OLD.granted, OLD.reason_code, OLD.statement, OLD.decided_by, OLD.decided_second,
                OLD.decided_at))
        OR (OLD.movement_paid IS NOT NULL AND NEW.movement_paid IS DISTINCT FROM OLD.movement_paid)
        OR (OLD.paid_at IS NOT NULL AND NEW.paid_at IS DISTINCT FROM OLD.paid_at)
        OR NEW.warned < OLD.warned THEN
        RAISE EXCEPTION 'a claim and its decision stay' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.incoming_claim
    FOR EACH ROW EXECUTE FUNCTION support.guard_incoming_claim();

CREATE OR REPLACE FUNCTION support.delete_dispute(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM support.dispute AS d WHERE d.id = p_id FOR UPDATE;
    IF NOT FOUND THEN
        RETURN true;
    END IF;
    IF EXISTS (SELECT 1 FROM support.dispute AS d WHERE d.id = p_id AND d.state <> 'closed')
        OR EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = p_id
            AND (m.state = 'asked' OR (m.state = 'done' AND m.confirmed_at IS NULL)))
        -- A booked credit that is still to be taken back.
        OR EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = p_id
            AND m.state = 'done' AND m.act IN ('provisional_credit', 'dispute_credit')
            AND NOT EXISTS (SELECT 1 FROM support.dispute_money AS t WHERE t.dispute_id = p_id
                AND t.state = 'done' AND t.act IN ('take_back_provisional', 'take_back_credit')
                AND t.amount = m.amount)) THEN
        RETURN false;
    END IF;
    -- A claim or a return that its owner has not taken over yet.
    IF EXISTS (SELECT 1 FROM support.deception_due AS s WHERE s.dispute_id = p_id
            AND s.done_at IS NULL) THEN
        RETURN false;
    END IF;
    DELETE FROM support.deception_due WHERE dispute_id = p_id;
    DELETE FROM support.deception_return WHERE dispute_id = p_id;
    DELETE FROM support.deceived_payment WHERE dispute_id = p_id;
    DELETE FROM support.deception WHERE dispute_id = p_id;
    DELETE FROM support.dispute_outbox WHERE dispute_id = p_id;
    DELETE FROM support.dispute_money WHERE dispute_id = p_id;
    DELETE FROM support.dispute_evidence WHERE dispute_id = p_id;
    DELETE FROM support.case_statement WHERE subject_id = p_id;
    DELETE FROM support.case_step WHERE subject_id = p_id;
    DELETE FROM support.dispute WHERE id = p_id;
    RETURN true;
END;
$$;
