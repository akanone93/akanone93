-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Payments that wait for a service (MOV-100 to MOV-107): the quote keeps the module that asked
-- for it, the module reports what it has given, and the job books each report once. The role
-- of the module writes none of these tables.

CREATE TABLE movement.service (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    module text NOT NULL CHECK (module IN ('accounts', 'cards', 'lending', 'savings')),
    lifetime_ms bigint NOT NULL CHECK (lifetime_ms > 0),
    most_captures integer NOT NULL CHECK (most_captures > 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.service', 'history');

-- What the module has said: a captured part of the amount, or that the rest will not be given.
CREATE TABLE movement.report (
    movement_id uuid NOT NULL REFERENCES movement.movement (id),
    seq integer NOT NULL CHECK (seq > 0),
    report_key uuid NOT NULL,
    released boolean NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    closing boolean NOT NULL CHECK (closing OR NOT released),
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, seq),
    UNIQUE (movement_id, report_key)
);
CREATE UNIQUE INDEX report_closing ON movement.report (movement_id) WHERE closing;
SELECT kit.keep('movement.report', 'history');

CREATE TABLE movement.booked (
    movement_id uuid NOT NULL,
    seq integer NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, seq),
    FOREIGN KEY (movement_id, seq) REFERENCES movement.report (movement_id, seq)
);
SELECT kit.keep('movement.booked', 'history');

CREATE INDEX movement_served ON movement.movement (created_ms, id)
    WHERE state = 'authorised' AND movement_type = 'partner_payment';

CREATE FUNCTION movement.put_service(
    p_quote uuid, p_module text, p_lifetime bigint, p_most integer)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote AND q.movement_type = 'partner_payment'
        AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no service for this quote' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.service (quote_id, module, lifetime_ms, most_captures)
    VALUES (p_quote, p_module, p_lifetime, p_most);
END;
$$;

-- MOV-101, MOV-105: stored, known (the same report again), reused, foreign (another module),
-- closed (nothing is waiting any more) or amount (above the rest, or one part too many).
CREATE FUNCTION movement.note_report(
    p_movement uuid, p_module text, p_key uuid, p_released boolean, p_amount bigint,
    p_final boolean)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
    s movement.service%ROWTYPE;
    r movement.report%ROWTYPE;
    taken numeric;
    parts integer;
    last boolean;
BEGIN
    SELECT * INTO m FROM movement.movement AS x WHERE x.id = p_movement FOR UPDATE;
    SELECT * INTO s FROM movement.service AS x WHERE x.quote_id = m.quote_id;
    IF NOT FOUND OR s.module IS DISTINCT FROM p_module THEN
        RETURN 'foreign';
    END IF;
    SELECT * INTO r FROM movement.report AS x
        WHERE x.movement_id = p_movement AND x.report_key = p_key;
    IF FOUND THEN
        RETURN CASE WHEN (r.released, r.amount) = (p_released, p_amount)
            AND (r.closing OR NOT p_final) THEN 'known' ELSE 'reused' END;
    END IF;
    IF m.state <> 'authorised' OR m.hold_id IS NULL OR EXISTS (
        SELECT FROM movement.report AS x WHERE x.movement_id = p_movement AND x.closing)
    THEN
        RETURN 'closed';
    END IF;
    SELECT coalesce(sum(x.amount), 0), count(*) INTO taken, parts
        FROM movement.report AS x WHERE x.movement_id = p_movement;
    IF p_amount IS NULL OR p_amount <= 0 OR taken + p_amount > m.amount
        OR (p_released AND (p_final IS NOT TRUE OR taken + p_amount <> m.amount))
    THEN
        RETURN 'amount';
    END IF;
    last := p_released OR p_final IS TRUE OR taken + p_amount = m.amount;
    IF NOT last AND parts + 1 >= s.most_captures THEN
        RETURN 'amount';
    END IF;
    INSERT INTO movement.report (movement_id, seq, report_key, released, amount, closing)
    VALUES (p_movement, parts + 1, p_key, p_released, p_amount, last);
    RETURN 'stored';
END;
$$;

-- One report is booked once, in the order of the reports.
CREATE FUNCTION movement.book_report(p_movement uuid, p_seq integer) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.movement AS m WHERE m.id = p_movement AND m.state = 'authorised'
        FOR UPDATE;
    IF NOT FOUND OR p_seq IS DISTINCT FROM (SELECT min(r.seq) FROM movement.report AS r
        WHERE r.movement_id = p_movement AND NOT EXISTS (SELECT FROM movement.booked AS b
            WHERE b.movement_id = r.movement_id AND b.seq = r.seq))
    THEN
        RETURN false;
    END IF;
    INSERT INTO movement.booked (movement_id, seq) VALUES (p_movement, p_seq);
    RETURN true;
END;
$$;

-- A payment of a partner has its service from the start.
CREATE FUNCTION movement.guard_service() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.movement_type = 'partner_payment'
        AND NOT EXISTS (SELECT FROM movement.service AS s WHERE s.quote_id = NEW.quote_id)
    THEN
        RAISE EXCEPTION 'no service for this movement' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_service BEFORE INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_service();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_service;

-- MOV-105 to MOV-107, for every role: it never leaves, never ends by time once reserved, is
-- completed only by a closing report with a captured part, and is cancelled after its
-- reservation only if the module released the whole.
CREATE FUNCTION movement.guard_served() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_state record;
    captured bigint;
    closing boolean;
BEGIN
    IF NEW.movement_type <> 'partner_payment' OR NEW.state = OLD.state THEN
        RETURN NULL;
    END IF;
    SELECT x.state, x.hold_id INTO now_state FROM movement.movement AS x WHERE x.id = NEW.id;
    SELECT count(*) FILTER (WHERE NOT r.released), coalesce(bool_or(r.closing), false)
        INTO captured, closing
        FROM movement.report AS r
        JOIN movement.booked AS b ON b.movement_id = r.movement_id AND b.seq = r.seq
        WHERE r.movement_id = NEW.id;
    IF NEW.state IN ('dispatched', 'pending', 'failed')
        OR (NEW.state = 'expired' AND OLD.state = 'authorised')
        OR (NEW.state = 'completed' AND NOT (closing AND captured > 0))
        OR (NEW.state = 'cancelled' AND OLD.state = 'authorised'
            AND NOT (closing AND captured = 0))
        OR (now_state.state = 'authorised' AND now_state.hold_id IS NULL)
    THEN
        RAISE EXCEPTION 'the service does not allow this state' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER c_served AFTER UPDATE ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_served();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_served;

REVOKE INSERT, UPDATE, DELETE ON movement.service, movement.report, movement.booked
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.put_service(uuid, text, bigint, integer),
    movement.note_report(uuid, text, uuid, boolean, bigint, boolean),
    movement.book_report(uuid, integer)
    TO movement_write;
