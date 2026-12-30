-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Closing (TRF-082). A party that was closed gets no new payee, schedule, request or split,
-- also while the closing runs: every insert takes the lock of the party that closing holds.

CREATE TABLE transfer.closed_party (
    cause_id uuid NOT NULL,
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    closure_id text NOT NULL
);
SELECT kit.keep('transfer.closed_party', 'history');

CREATE FUNCTION transfer.guard_closed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    named text;
BEGIN
    FOR named IN SELECT v FROM jsonb_each_text(to_jsonb(NEW)) AS f (k, v)
        WHERE f.k IN ('party_id', 'owner_party_id', 'requester_party_id', 'payer_party_id')
        ORDER BY v LOOP
        PERFORM pg_advisory_xact_lock_shared(7526, hashtext(named));
        IF EXISTS (SELECT 1 FROM transfer.closed_party c WHERE c.party_id = named) THEN
            RAISE EXCEPTION 'the party is closed' USING ERRCODE = 'WC003';
        END IF;
    END LOOP;
    RETURN NEW;
END;
$$;
CREATE TRIGGER closed BEFORE INSERT ON transfer.payee
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_closed();
CREATE TRIGGER closed BEFORE INSERT ON transfer.schedule
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_closed();
CREATE TRIGGER closed BEFORE INSERT ON transfer.money_request
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_closed();
CREATE TRIGGER closed BEFORE INSERT ON transfer.split
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_closed();

-- What still ties a party here: claim transfers it sent that wait, transfers abroad that are
-- neither paid out nor returned, and recalls asked against it.
CREATE FUNCTION transfer.obligations(p_party text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(jsonb_agg(jsonb_build_object('movement', o.movement_id, 'action', o.action)
        ORDER BY o.movement_id), '[]'::jsonb)::text
    FROM (
        SELECT c.movement_id, 'cancel_transfer' AS action FROM transfer.claim c
        WHERE c.sender_party_id = p_party AND c.state = 'waiting'
        UNION ALL
        SELECT r.movement_id, 'cancel_remittance' FROM transfer.remittance r
        WHERE r.party_id = p_party AND r.state NOT IN ('paid_out', 'returned')
        UNION ALL
        SELECT x.movement_id, 'answer_recall' FROM transfer.recall x
        JOIN transfer.arrival a ON a.movement_id = x.movement_id
        WHERE a.receiver = p_party AND x.state = 'asked'
    ) AS o
$$;

-- Ends what the module keeps for a party; asked again it finds nothing left. A request with a
-- payment in progress stays until that payment is decided. The mandates of the cancelled
-- schedules are ended by the schedule job.
CREATE FUNCTION transfer.close_party(p_party text, p_closure text) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7526, hashtext(p_party));
    INSERT INTO transfer.closed_party (party_id, closure_id) VALUES (p_party, p_closure)
    ON CONFLICT (party_id) DO NOTHING;
    UPDATE transfer.schedule SET state = 'cancelled', etag = etag + 1
    WHERE party_id = p_party AND state IN ('active', 'paused');
    UPDATE transfer.split SET state = 'closed' WHERE owner_party_id = p_party AND state = 'open';
    UPDATE transfer.money_request
    SET state = CASE WHEN requester_party_id = p_party THEN 'cancelled' ELSE 'declined' END
    WHERE (requester_party_id = p_party OR payer_party_id = p_party) AND state = 'open'
        AND movement_id IS NULL
        AND (live_quote_id IS NULL OR live_quote_expires_at <= transaction_timestamp());
    UPDATE transfer.payee SET state = 'new', etag = etag + 1
    WHERE owner_party_id = p_party AND state = 'blocked';
    UPDATE transfer.payee SET state = 'removed', etag = etag + 1
    WHERE owner_party_id = p_party AND state IN ('new', 'confirmed');
    RETURN true;
END;
$$;

REVOKE EXECUTE ON FUNCTION transfer.close_party(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.close_party(text, text) TO transfer_write;
GRANT EXECUTE ON FUNCTION transfer.obligations(text) TO transfer_read, transfer_write;
