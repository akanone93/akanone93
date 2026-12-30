-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A recall of a payment that left the institution (TRF-073): it has no receiver here, and
-- payment_network is asked to return the money. That it took the request is kept once.
ALTER TABLE transfer.recall ALTER COLUMN receiver_party_id DROP NOT NULL;
CREATE INDEX recall_network_due ON transfer.recall (id)
    WHERE receiver_party_id IS NULL AND state = 'asked';

CREATE TABLE transfer.recall_sent (
    cause_id uuid NOT NULL,
    recall_id uuid PRIMARY KEY REFERENCES transfer.recall (id),
    sent_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('transfer.recall_sent', 'history');

-- The completed payments of a person that left the institution.
CREATE FUNCTION transfer.left_by(p_movement text, p_party text)
RETURNS TABLE (completed_at timestamptz)
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT c.completed_at FROM transfer.movement_link l
    JOIN transfer.prepared p ON p.quote_id = l.quote_id
    LEFT JOIN transfer.completed c ON c.quote_id = l.quote_id
    WHERE l.movement_id = p_movement AND p.party_id = p_party
        AND p.movement_type IN ('instant_out', 'bank_transfer_out')
$$;
REVOKE EXECUTE ON FUNCTION transfer.left_by(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.left_by(text, text) TO transfer_write;

CREATE OR REPLACE FUNCTION transfer.guard_recall() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'asked' OR NEW.return_quote_id IS NOT NULL
            OR NEW.return_movement_id IS NOT NULL OR NOT (CASE
            WHEN NEW.receiver_party_id IS NULL THEN EXISTS (
                SELECT 1 FROM transfer.left_by(NEW.movement_id, NEW.requester_party_id) o
                WHERE o.completed_at > transaction_timestamp() - interval '400 days')
            ELSE EXISTS (
                SELECT 1 FROM transfer.arrival a WHERE a.movement_id = NEW.movement_id
                    AND a.sender = NEW.requester_party_id AND a.receiver = NEW.receiver_party_id
                    AND a.completed_at > transaction_timestamp() - interval '400 days') END) THEN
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

CREATE OR REPLACE FUNCTION transfer.add_recall(p_id uuid, p_movement text, p_party text,
    p_reason text, p_window bigint, p_answer bigint) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    done timestamptz;
    other text;
BEGIN
    SELECT completed_at, receiver INTO done, other FROM transfer.arrival
    WHERE movement_id = p_movement AND sender = p_party;
    IF NOT FOUND THEN
        SELECT completed_at INTO done FROM transfer.left_by(p_movement, p_party);
        IF NOT FOUND THEN
            RETURN 'unknown';
        END IF;
    END IF;
    IF EXISTS (SELECT 1 FROM transfer.recall WHERE movement_id = p_movement) THEN
        RETURN 'open';
    END IF;
    IF done IS NULL OR done <= transaction_timestamp() - make_interval(secs => p_window) THEN
        RETURN 'late';
    END IF;
    INSERT INTO transfer.recall (id, movement_id, requester_party_id, receiver_party_id,
        reason_code, answer_due_at)
    VALUES (p_id, p_movement, p_party, other, p_reason,
        transaction_timestamp() + make_interval(secs => p_answer))
    ON CONFLICT (movement_id) DO NOTHING;
    IF NOT FOUND THEN
        RETURN 'open';
    END IF;
    RETURN 'stored';
END;
$$;
