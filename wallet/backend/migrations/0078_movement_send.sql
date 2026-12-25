-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Money sent out (MOV-020 to MOV-029). One movement has at most one request, ever: it is
-- recorded and the movement becomes `dispatched` before anything leaves. A final state of a
-- movement that left rests on one stored verdict of the external system; the triggers hold this
-- for every role. The role of the module writes none of these tables.

-- The types whose money leaves; a release of the module adds to them, never the module.
CREATE FUNCTION movement.leaves(p_type text) RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_type IN ('bank_transfer_out', 'instant_out', 'bill_payment', 'airtime_purchase',
        'prepaid_purchase');
$$;

CREATE TABLE movement.sent (
    movement_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    connector text NOT NULL CHECK (connector ~ '^[a-z0-9_.-]{1,60}$'),
    route_reason text NOT NULL CHECK (route_reason ~ '^[a-z_]{1,40}$'),
    request_key uuid NOT NULL UNIQUE,
    instruction_id uuid NOT NULL UNIQUE,
    permit_id uuid NOT NULL UNIQUE,
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    not_after_ms bigint NOT NULL,
    sent_ms bigint NOT NULL CHECK (sent_ms < not_after_ms),
    not_found_after_ms bigint NOT NULL CHECK (not_found_after_ms > 0),
    -- connectors.md: enquiries are answered for at least 24 h.
    kept_for_ms bigint NOT NULL CHECK (kept_for_ms >= 86400000),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.sent', 'history');

CREATE TABLE movement.enquiry (
    movement_id uuid PRIMARY KEY REFERENCES movement.sent (movement_id),
    accepted boolean NOT NULL DEFAULT false,
    enquiries integer NOT NULL DEFAULT 0 CHECK (enquiries >= 0),
    next_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.enquiry', 'state');

CREATE TABLE movement.deadline (
    movement_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    deadline_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.deadline', 'history');

CREATE TABLE movement.verdict (
    movement_id uuid PRIMARY KEY REFERENCES movement.sent (movement_id),
    done boolean NOT NULL,
    source text NOT NULL CHECK (source IN ('answer', 'enquiry', 'callback', 'not_known', 'staff')),
    proof bytea NOT NULL CHECK (octet_length(proof) = 32),
    network_ref text CHECK (network_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    staff text[] NOT NULL DEFAULT '{}',
    reason text CHECK (reason ~ '^[a-z0-9_.]{1,60}$'),
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT verdict_staff CHECK (CASE WHEN source = 'staff'
        THEN cardinality(staff) = 2 AND staff[1] <> staff[2] AND reason IS NOT NULL
        ELSE cardinality(staff) = 0 END),
    CONSTRAINT verdict_not_known CHECK (source <> 'not_known' OR NOT done)
);
SELECT kit.keep('movement.verdict', 'history');

-- What the staff queue shows (MOV-025, MOV-026, MOV-029).
CREATE TABLE movement.alert (
    movement_id uuid NOT NULL REFERENCES movement.movement (id),
    kind text NOT NULL CHECK (kind IN ('unknown', 'deadline', 'contradiction', 'mismatch',
        'ended', 'behind')),
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, kind)
);
SELECT kit.keep('movement.alert', 'history');
CREATE INDEX movement_leaving ON movement.movement (created_ms, id)
    WHERE state IN ('authorised', 'dispatched', 'pending');

CREATE FUNCTION movement.guard_sent() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    out boolean := movement.leaves(NEW.movement_type);
    left_ boolean := EXISTS (SELECT FROM movement.sent AS s WHERE s.movement_id = NEW.id);
BEGIN
    IF NEW.state = OLD.state THEN
        RETURN NEW;
    END IF;
    IF NOT out THEN
        IF NEW.state IN ('dispatched', 'pending') THEN
            RAISE EXCEPTION 'this movement never leaves' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.state IN ('dispatched', 'pending') AND NOT (left_ AND NEW.hold_id IS NOT NULL))
        OR (NEW.state = 'completed' AND NOT (OLD.state IN ('dispatched', 'pending')
            AND EXISTS (SELECT FROM movement.verdict AS v
                WHERE v.movement_id = NEW.id AND v.done)))
        -- Once a request is recorded, only the word of the external system gives money free.
        OR (NEW.state IN ('failed', 'cancelled', 'expired', 'refused') AND left_
            AND NOT (NEW.state = 'failed' AND EXISTS (SELECT FROM movement.verdict AS v
                WHERE v.movement_id = NEW.id AND NOT v.done)))
    THEN
        RAISE EXCEPTION 'no verdict carries this state' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER c_sent BEFORE UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_sent();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_sent;

-- MOV-020: what may leave holds its money when its transaction ends.
CREATE FUNCTION movement.guard_reserved() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM movement.movement AS m
            WHERE movement.leaves(m.movement_type) AND m.id = NEW.id AND m.state IN ('authorised', 'dispatched', 'pending')
                AND m.hold_id IS NULL)
    THEN
        RAISE EXCEPTION 'the money is not reserved' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER c_reserved AFTER UPDATE ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_reserved();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_reserved;

CREATE FUNCTION movement.note_hold(p_movement uuid, p_hold uuid, p_deadline bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.movement AS m SET hold_id = p_hold, etag = m.etag + 1
        WHERE m.id = p_movement AND m.state = 'authorised' AND m.hold_id IS NULL;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    INSERT INTO movement.deadline (movement_id, deadline_ms) VALUES (p_movement, p_deadline);
    RETURN true;
END;
$$;

-- Records the request and makes the movement `dispatched`; false if it may not leave (again).
-- p_ids: movement, request key, instruction, permit. p_numbers: not after, now, not found
-- after, kept for, first enquiry. Amount and currency are those of the movement.
CREATE FUNCTION movement.send(p_ids uuid[], p_connector text, p_why text, p_numbers bigint[])
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
BEGIN
    SELECT * INTO m FROM movement.movement AS x WHERE x.id = p_ids[1] FOR UPDATE;
    IF m.state IS DISTINCT FROM 'authorised' OR m.hold_id IS NULL
        OR NOT movement.leaves(m.movement_type)
        OR EXISTS (SELECT FROM movement.sent AS s WHERE s.movement_id = m.id)
    THEN
        RETURN false;
    END IF;
    INSERT INTO movement.sent (movement_id, connector, route_reason, request_key,
        instruction_id, permit_id, currency, amount, not_after_ms, sent_ms, not_found_after_ms,
        kept_for_ms)
    VALUES (m.id, p_connector, p_why, p_ids[2], p_ids[3], p_ids[4], m.currency, m.received,
        p_numbers[1], p_numbers[2], p_numbers[3], p_numbers[4]);
    INSERT INTO movement.enquiry (movement_id, next_ms) VALUES (m.id, p_numbers[5]);
    RETURN movement.step(m.id, 'authorised', 'dispatched', NULL, p_numbers[2]);
END;
$$;

CREATE FUNCTION movement.raise_alert(p_movement uuid, p_kind text, p_now bigint)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.alert (movement_id, kind, at_ms) VALUES (p_movement, p_kind, p_now)
    ON CONFLICT (movement_id, kind) DO NOTHING;
$$;

-- MOV-026: an answer that speaks against the stored verdict is kept, and whether
-- `settlement` has opened its exception.
CREATE TABLE movement.contradiction (
    movement_id uuid NOT NULL REFERENCES movement.sent (movement_id),
    proof bytea NOT NULL CHECK (octet_length(proof) = 32),
    carried_out boolean NOT NULL,
    source text NOT NULL,
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, proof)
);
SELECT kit.keep('movement.contradiction', 'history');

CREATE TABLE movement.exception (
    movement_id uuid PRIMARY KEY REFERENCES movement.sent (movement_id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.exception', 'history');

CREATE FUNCTION movement.excepted(p_movement uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.exception (movement_id)
    SELECT p_movement WHERE EXISTS (
        SELECT FROM movement.contradiction AS c WHERE c.movement_id = p_movement)
    ON CONFLICT (movement_id) DO NOTHING;
$$;

-- What an answer of the external system means (MOV-022, MOV-024, MOV-026, MOV-027). The first
-- clear one is kept for ever. p_class: done, refused, accepted, unknown, not_known. Answers
-- done, refused, waiting, repeat, contradiction, ignored (not of this request) or none.
CREATE FUNCTION movement.answer(
    p_movement uuid, p_source text, p_class text, p_connector text, p_key uuid,
    p_amount bigint, p_currency text, p_ref text, p_proof bytea, p_now bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s movement.sent%ROWTYPE;
    v movement.verdict%ROWTYPE;
    seen boolean;
BEGIN
    PERFORM FROM movement.movement AS m WHERE m.id = p_movement FOR UPDATE;
    SELECT * INTO s FROM movement.sent AS x WHERE x.movement_id = p_movement;
    IF NOT FOUND THEN
        RETURN 'none';
    END IF;
    -- Who does not know a request cannot name its amount.
    IF (p_connector, p_key) IS DISTINCT FROM (s.connector, s.request_key)
        OR (p_class <> 'not_known'
            AND (p_amount, p_currency) IS DISTINCT FROM (s.amount, s.currency))
    THEN
        PERFORM movement.raise_alert(p_movement, 'mismatch', p_now);
        RETURN 'ignored';
    END IF;
    SELECT * INTO v FROM movement.verdict AS x WHERE x.movement_id = p_movement;
    IF FOUND THEN
        IF (p_class = 'done' AND NOT v.done)
            OR (p_class IN ('refused', 'not_known') AND v.done)
        THEN
            PERFORM movement.raise_alert(p_movement, 'contradiction', p_now);
            INSERT INTO movement.contradiction (movement_id, proof, carried_out, source, at_ms)
            VALUES (p_movement, p_proof, p_class = 'done', p_source, p_now)
            ON CONFLICT (movement_id, proof) DO NOTHING;
            RETURN 'contradiction';
        END IF;
        RETURN 'repeat';
    END IF;
    IF p_class = 'accepted' THEN
        UPDATE movement.enquiry AS e SET accepted = true WHERE e.movement_id = p_movement;
        RETURN 'waiting';
    END IF;
    SELECT e.accepted INTO seen FROM movement.enquiry AS e WHERE e.movement_id = p_movement;
    -- connectors.md §6 rule 5: "not known" proves nothing too early, too late, or after the
    -- external system had accepted the request.
    IF p_class IN ('done', 'refused') OR (p_class = 'not_known' AND p_source = 'enquiry'
        AND NOT seen AND p_now >= greatest(s.sent_ms, s.not_after_ms) + s.not_found_after_ms
        AND p_now < s.sent_ms + s.kept_for_ms)
    THEN
        INSERT INTO movement.verdict (movement_id, done, source, proof, network_ref, at_ms)
        VALUES (p_movement, p_class = 'done',
            CASE WHEN p_class = 'not_known' THEN 'not_known' ELSE p_source END, p_proof, p_ref,
            p_now);
        RETURN CASE WHEN p_class = 'done' THEN 'done' ELSE 'refused' END;
    END IF;
    RETURN 'waiting';
END;
$$;

CREATE FUNCTION movement.enquired(p_movement uuid, p_next bigint)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE movement.enquiry AS e SET enquiries = e.enquiries + 1, next_ms = p_next
    WHERE e.movement_id = p_movement;
$$;

-- MOV-025: two different persons of the staff, only for an outcome that stayed unknown.
CREATE FUNCTION movement.resolve(
    p_movement uuid, p_done boolean, p_proof bytea, p_ref text, p_staff text[], p_reason text,
    p_now bigint, p_age bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.movement AS m WHERE m.id = p_movement
        AND m.state IN ('dispatched', 'pending') FOR UPDATE;
    IF NOT FOUND OR p_age <= 0
        OR EXISTS (SELECT FROM movement.verdict AS v WHERE v.movement_id = p_movement)
        OR NOT EXISTS (SELECT FROM movement.sent AS s
            WHERE s.movement_id = p_movement AND p_now >= s.sent_ms + p_age)
    THEN
        RETURN false;
    END IF;
    INSERT INTO movement.verdict (movement_id, done, source, proof, network_ref, staff, reason,
        at_ms)
    VALUES (p_movement, p_done, 'staff', p_proof, p_ref, p_staff, p_reason, p_now);
    RETURN true;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.sent, movement.enquiry,
    movement.deadline, movement.verdict, movement.alert, movement.contradiction,
    movement.exception FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.leaves(text),
    movement.note_hold(uuid, uuid, bigint), movement.send(uuid[], text, text, bigint[]),
    movement.raise_alert(uuid, text, bigint),
    movement.answer(uuid, text, text, text, uuid, bigint, text, text, bytea, bigint),
    movement.enquired(uuid, bigint), movement.excepted(uuid),
    movement.resolve(uuid, boolean, bytea, text, text[], text, bigint, bigint)
    TO movement_write;
GRANT EXECUTE ON FUNCTION movement.leaves(text) TO movement_read;
