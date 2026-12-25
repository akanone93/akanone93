-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Money that goes back (TRF-070) and recalls (TRF-073 to TRF-075). Money only goes back by a
-- payment that its holder approves in movement; together never more than was received.

CREATE TABLE transfer.money_back (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY REFERENCES transfer.prepared (quote_id),
    origin_movement_id text NOT NULL CHECK (origin_movement_id ~ '^mov_[0-9a-z]{26}$'),
    expires_at timestamptz NOT NULL,
    released boolean NOT NULL DEFAULT false
);
SELECT kit.keep('transfer.money_back', 'state');
CREATE INDEX money_back_origin ON transfer.money_back (origin_movement_id);

-- A completed payment to another customer: who sent what to whom.
CREATE VIEW transfer.arrival WITH (security_invoker = true) AS
    SELECT l.movement_id, p.party_id AS sender, y.target_party_id AS receiver, p.amount,
        p.currency, y.target_wallet_id AS wallet, c.completed_at
    FROM transfer.movement_link l
    JOIN transfer.completed c ON c.quote_id = l.quote_id
    JOIN transfer.prepared p ON p.quote_id = l.quote_id
    JOIN transfer.payee y ON y.id = p.payee_id
    WHERE y.target_party_id IS NOT NULL AND y.target_wallet_id IS NOT NULL;
GRANT SELECT ON transfer.arrival TO transfer_read, transfer_write;

CREATE FUNCTION transfer.returned(p_movement text) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(p.amount), 0)::bigint FROM transfer.money_back b
    JOIN transfer.prepared p ON p.quote_id = b.quote_id
    WHERE b.origin_movement_id = p_movement AND NOT b.released
$$;

CREATE FUNCTION transfer.guard_money_back() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.quote_id, NEW.origin_movement_id, NEW.expires_at)
            IS DISTINCT FROM (OLD.quote_id, OLD.origin_movement_id, OLD.expires_at)
            OR (OLD.released AND NOT NEW.released)
            OR EXISTS (SELECT 1 FROM transfer.completed c WHERE c.quote_id = OLD.quote_id) THEN
            RAISE EXCEPTION 'this return does not change so' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    PERFORM pg_advisory_xact_lock(7524, hashtext(NEW.origin_movement_id));
    IF NEW.released OR NOT EXISTS (SELECT 1 FROM transfer.arrival a
        JOIN transfer.prepared p ON p.quote_id = NEW.quote_id
        JOIN transfer.payee y ON y.id = p.payee_id
        WHERE a.movement_id = NEW.origin_movement_id AND p.party_id = a.receiver
            AND y.target_party_id = a.sender AND p.currency = a.currency
            AND p.amount + transfer.returned(a.movement_id) <= a.amount) THEN
        RAISE EXCEPTION 'more than was received' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.money_back
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_money_back();

CREATE FUNCTION transfer.hold_return(p_movement text, p_quote text, p_expires timestamptz)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a record;
    p record;
BEGIN
    PERFORM pg_advisory_xact_lock(7524, hashtext(p_movement));
    IF EXISTS (SELECT 1 FROM transfer.money_back
        WHERE quote_id = p_quote AND origin_movement_id = p_movement AND NOT released) THEN
        RETURN 'held';
    END IF;
    SELECT * INTO a FROM transfer.arrival WHERE movement_id = p_movement;
    SELECT d.party_id, d.currency, d.amount, y.target_party_id INTO p
    FROM transfer.prepared d JOIN transfer.payee y ON y.id = d.payee_id
    WHERE d.quote_id = p_quote;
    IF a.movement_id IS NULL OR p.party_id IS DISTINCT FROM a.receiver
        OR p.target_party_id IS DISTINCT FROM a.sender OR p.currency <> a.currency THEN
        RETURN 'unknown';
    END IF;
    IF p.amount + transfer.returned(p_movement) > a.amount THEN
        RETURN 'exceeds';
    END IF;
    INSERT INTO transfer.money_back (quote_id, origin_movement_id, expires_at)
    VALUES (p_quote, p_movement, p_expires);
    RETURN 'held';
END;
$$;

CREATE TABLE transfer.recall (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    movement_id text NOT NULL UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    requester_party_id text NOT NULL CHECK (requester_party_id ~ '^pty_[0-9a-z]{26}$'),
    receiver_party_id text NOT NULL CHECK (receiver_party_id ~ '^pty_[0-9a-z]{26}$'),
    reason_code text NOT NULL CHECK (reason_code ~ '^[a-z0-9_]{1,40}$'),
    state text NOT NULL DEFAULT 'asked'
        CHECK (state IN ('asked', 'accepted', 'refused', 'no_answer', 'case')),
    answer_due_at timestamptz NOT NULL,
    return_quote_id text REFERENCES transfer.money_back (quote_id),
    return_movement_id text UNIQUE CHECK (return_movement_id ~ '^mov_[0-9a-z]{26}$')
);
SELECT kit.keep('transfer.recall', 'state');
CREATE INDEX recall_requester ON transfer.recall (requester_party_id, id);
CREATE INDEX recall_receiver ON transfer.recall (receiver_party_id, id);
CREATE INDEX recall_return ON transfer.recall (return_quote_id);
CREATE INDEX recall_due ON transfer.recall (answer_due_at) WHERE state = 'asked';

-- Whether the return of a recall can still arrive.
CREATE FUNCTION transfer.return_live(p_quote text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM transfer.money_back b
        WHERE b.quote_id = p_quote AND NOT b.released
            AND (b.expires_at > transaction_timestamp()
                OR EXISTS (SELECT 1 FROM transfer.movement_link l WHERE l.quote_id = p_quote)))
$$;

CREATE FUNCTION transfer.guard_recall() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'asked' OR NEW.return_quote_id IS NOT NULL
            OR NEW.return_movement_id IS NOT NULL OR NOT EXISTS (
                SELECT 1 FROM transfer.arrival a WHERE a.movement_id = NEW.movement_id
                    AND a.sender = NEW.requester_party_id AND a.receiver = NEW.receiver_party_id
                    AND a.completed_at > transaction_timestamp() - interval '400 days') THEN
            RAISE EXCEPTION 'not a payment of this person' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.movement_id, NEW.requester_party_id, NEW.receiver_party_id,
        NEW.reason_code, NEW.answer_due_at) IS DISTINCT FROM (OLD.id, OLD.movement_id,
        OLD.requester_party_id, OLD.receiver_party_id, OLD.reason_code, OLD.answer_due_at)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('asked', 'accepted'),
            ('asked', 'refused'), ('asked', 'no_answer'), ('refused', 'case'),
            ('no_answer', 'case'), ('no_answer', 'accepted')))
        OR (NEW.state = 'no_answer' AND OLD.state = 'asked'
            AND OLD.answer_due_at > transaction_timestamp())
        OR (NEW.return_quote_id IS DISTINCT FROM OLD.return_quote_id AND (
            OLD.state NOT IN ('asked', 'no_answer') OR transfer.return_live(OLD.return_quote_id)
            OR NOT EXISTS (SELECT 1 FROM transfer.money_back b
                WHERE b.quote_id = NEW.return_quote_id
                AND b.origin_movement_id = NEW.movement_id)))
        -- Accepted only when the money of the approved return has moved.
        OR ((NEW.state = 'accepted' OR NEW.return_movement_id IS NOT NULL) AND NOT EXISTS (
            SELECT 1 FROM transfer.movement_link l
            JOIN transfer.completed c ON c.quote_id = l.quote_id
            WHERE l.quote_id = NEW.return_quote_id
                AND l.movement_id = NEW.return_movement_id)) THEN
        RAISE EXCEPTION 'this recall does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.recall
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_recall();

CREATE FUNCTION transfer.recall_view(r transfer.recall) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', r.id, 'movement', r.movement_id, 'state', r.state,
        'requester', r.requester_party_id, 'receiver', r.receiver_party_id,
        'return_quote', r.return_quote_id,
        'due', to_char(r.answer_due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))
$$;

-- 'unknown': no completed payment of this person to a customer; 'late': the window passed;
-- 'open': a recall of this payment exists.
CREATE FUNCTION transfer.add_recall(p_id uuid, p_movement text, p_party text, p_reason text,
    p_window bigint, p_answer bigint) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a record;
BEGIN
    SELECT * INTO a FROM transfer.arrival
    WHERE movement_id = p_movement AND sender = p_party;
    IF NOT FOUND THEN
        RETURN 'unknown';
    END IF;
    IF a.completed_at <= transaction_timestamp() - make_interval(secs => p_window) THEN
        RETURN 'late';
    END IF;
    INSERT INTO transfer.recall (id, movement_id, requester_party_id, receiver_party_id,
        reason_code, answer_due_at)
    VALUES (p_id, p_movement, p_party, a.receiver, p_reason,
        transaction_timestamp() + make_interval(secs => p_answer))
    ON CONFLICT (movement_id) DO NOTHING;
    IF NOT FOUND THEN
        RETURN 'open';
    END IF;
    RETURN 'stored';
END;
$$;

-- The receiver refuses, or the requester hands a recall without a return to staff.
CREATE FUNCTION transfer.close_recall(p_id uuid, p_party text, p_state text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.recall;
BEGIN
    SELECT * INTO r FROM transfer.recall WHERE id = p_id
        AND p_party = CASE WHEN p_state = 'refused' THEN receiver_party_id
            ELSE requester_party_id END
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'none';
    END IF;
    IF r.state = p_state THEN
        RETURN 'same';
    END IF;
    IF transfer.return_live(r.return_quote_id) OR NOT (
        (p_state = 'refused' AND r.state = 'asked')
        OR (p_state = 'case' AND r.state IN ('refused', 'no_answer'))) THEN
        RETURN 'closed';
    END IF;
    UPDATE transfer.recall SET state = p_state WHERE id = p_id;
    RETURN 'done';
END;
$$;

CREATE FUNCTION transfer.hold_recall(p_id uuid, p_party text, p_quote text,
    p_expires timestamptz) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.recall;
    held text;
BEGIN
    SELECT * INTO r FROM transfer.recall
    WHERE id = p_id AND receiver_party_id = p_party FOR UPDATE;
    IF NOT FOUND OR r.state NOT IN ('asked', 'no_answer') THEN
        RETURN 'closed';
    END IF;
    IF r.return_quote_id = p_quote THEN
        RETURN 'held';
    END IF;
    IF transfer.return_live(r.return_quote_id) THEN
        RETURN 'closed';
    END IF;
    held := transfer.hold_return(r.movement_id, p_quote, p_expires);
    IF held = 'held' THEN
        UPDATE transfer.recall SET return_quote_id = p_quote WHERE id = p_id;
    END IF;
    RETURN held;
END;
$$;

-- What movement told about a return: it moved (the recall is accepted) or it never will.
CREATE FUNCTION transfer.return_moved(p_quote text, p_movement text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r transfer.recall;
BEGIN
    IF p_movement IS NULL THEN
        UPDATE transfer.money_back b SET released = true
        WHERE b.quote_id = p_quote AND NOT b.released
            AND NOT EXISTS (SELECT 1 FROM transfer.completed c WHERE c.quote_id = p_quote);
        RETURN '';
    END IF;
    UPDATE transfer.recall SET state = 'accepted', return_movement_id = p_movement
    WHERE return_quote_id = p_quote AND state IN ('asked', 'no_answer')
    RETURNING * INTO r;
    IF r.id IS NULL THEN
        RETURN '';
    END IF;
    RETURN transfer.recall_view(r)::text;
END;
$$;

CREATE FUNCTION transfer.lapse_recalls(p_page integer) RETURNS text
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (
        UPDATE transfer.recall r SET state = 'no_answer'
        WHERE r.id IN (SELECT d.id FROM transfer.recall d
            WHERE d.state = 'asked' AND d.answer_due_at <= transaction_timestamp()
            ORDER BY d.answer_due_at LIMIT p_page FOR UPDATE SKIP LOCKED)
        RETURNING r.id, r.movement_id
    )
    SELECT coalesce(jsonb_agg(jsonb_build_object('id', id, 'movement', movement_id,
        'state', 'no_answer')), '[]')::text FROM done
$$;

REVOKE EXECUTE ON FUNCTION transfer.hold_return(text, text, timestamptz),
    transfer.add_recall(uuid, text, text, text, bigint, bigint),
    transfer.close_recall(uuid, text, text), transfer.hold_recall(uuid, text, text, timestamptz),
    transfer.return_moved(text, text), transfer.lapse_recalls(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.hold_return(text, text, timestamptz),
    transfer.add_recall(uuid, text, text, text, bigint, bigint),
    transfer.close_recall(uuid, text, text), transfer.hold_recall(uuid, text, text, timestamptz),
    transfer.return_moved(text, text), transfer.lapse_recalls(integer) TO transfer_write;
GRANT EXECUTE ON FUNCTION transfer.returned(text), transfer.return_live(text),
    transfer.recall_view(transfer.recall) TO transfer_read, transfer_write;
