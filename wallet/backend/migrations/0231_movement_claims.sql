-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Money for a phone number without a wallet (MOV-100, MOV-102, TRF-025, TRF-026): reserved in
-- 2050 with its own journal, then claimed once or mirrored once. The row of the movement
-- decides between a claim, the end of its lifetime and a cancellation. The role of the module
-- writes none of these tables.

CREATE TABLE movement.claim_quote (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    lifetime_ms bigint NOT NULL CHECK (lifetime_ms BETWEEN 86400000 AND 2592000000),
    give_back boolean NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.claim_quote', 'history');

CREATE TABLE movement.claim (
    movement_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    until_ms bigint NOT NULL,
    give_back boolean NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX claim_due ON movement.claim (until_ms, movement_id);
SELECT kit.keep('movement.claim', 'history');

CREATE TABLE movement.claimed (
    movement_id uuid PRIMARY KEY REFERENCES movement.claim (movement_id),
    party text NOT NULL CHECK (party ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    wallet uuid NOT NULL,
    approval_id uuid NOT NULL UNIQUE,
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    -- Under which the limits of the claimant are counted.
    limits_id uuid NOT NULL UNIQUE,
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.claimed', 'history');

-- A claim counts two persons' limits, and the counters of only one can be locked in its
-- transaction. The claimant is judged and counted there; the sender's reservation, which counts
-- already, is confirmed right after it and until then stays here.
CREATE TABLE movement.claim_settling (
    movement_id uuid PRIMARY KEY REFERENCES movement.claimed (movement_id),
    done boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX claim_unsettled ON movement.claim_settling (movement_id) WHERE NOT done;
SELECT kit.keep('movement.claim_settling', 'state');

CREATE FUNCTION movement.settled_claim(p_movement uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE movement.claim_settling AS s SET done = true
    WHERE s.movement_id = p_movement AND NOT s.done AND EXISTS (
        SELECT FROM pricing.reservations AS r
        WHERE r.movement_id = p_movement AND r.state = 'confirmed');
$$;

-- As before, and one exception: a claimed movement whose sender's limits wait to be confirmed.
CREATE OR REPLACE FUNCTION movement.agrees(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m record;
    counted text;
    held record;
BEGIN
    SELECT x.state, x.hold_id INTO m FROM movement.movement AS x WHERE x.id = p_id;
    IF NOT FOUND THEN
        RETURN true;
    END IF;
    SELECT r.state INTO counted FROM pricing.reservations AS r WHERE r.movement_id = p_id;
    SELECT h.state, h.released INTO held FROM ledger.hold AS h WHERE h.id = m.hold_id;
    RETURN NOT coalesce(
        (m.state IN ('failed', 'cancelled', 'expired', 'refused')
            AND (counted IN ('reserved', 'confirmed', 'returned') OR held.state = 'active'))
        OR (m.state IN ('authorised', 'dispatched', 'pending')
            AND (counted IS DISTINCT FROM 'reserved' AND counted IS NOT NULL
                OR m.hold_id IS NOT NULL
                    AND (held.state IS DISTINCT FROM 'active' OR held.released <> 0)))
        OR (m.state = 'completed'
            AND (counted = 'released' OR held.state IN ('active', 'released')
                OR counted = 'reserved' AND NOT EXISTS (SELECT FROM movement.claim_settling AS s
                    WHERE s.movement_id = p_id AND NOT s.done))),
        false);
END;
$$;

CREATE FUNCTION movement.put_claim(p_quote uuid, p_lifetime bigint, p_give_back boolean)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote AND q.movement_type = 'claim_transfer'
        AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no claim for this quote' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.claim_quote (quote_id, lifetime_ms, give_back)
    VALUES (p_quote, p_lifetime, p_give_back);
END;
$$;

-- Opens the time in which the movement can be claimed; answers its end.
CREATE FUNCTION movement.open_claim(p_movement uuid, p_now bigint) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.claim (movement_id, until_ms, give_back)
    SELECT m.id, p_now + q.lifetime_ms, q.give_back
    FROM movement.movement AS m JOIN movement.claim_quote AS q ON q.quote_id = m.quote_id
    WHERE m.id = p_movement AND m.state = 'checking'
    RETURNING until_ms;
$$;

-- recorded, closed (nothing waits), late, self or approval (used before).
-- The claimant becomes a confirmer as of the sending, so every end of theirs since then counts.
CREATE FUNCTION movement.accept_claim(
    p_movement uuid, p_party text, p_wallet uuid, p_approval uuid, p_hash bytea, p_now bigint,
    p_session uuid, p_phone_key text, p_limits uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
    c movement.claim%ROWTYPE;
BEGIN
    SELECT * INTO m FROM movement.movement AS x WHERE x.id = p_movement FOR UPDATE;
    SELECT * INTO c FROM movement.claim AS x WHERE x.movement_id = p_movement;
    IF NOT FOUND OR m.state <> 'awaiting_approval' THEN
        RETURN 'closed';
    END IF;
    IF p_now >= c.until_ms THEN
        RETURN 'late';
    END IF;
    IF p_party = m.party OR p_wallet = m.source THEN
        RETURN 'self';
    END IF;
    IF p_approval IS NULL OR p_approval = m.approval_id
        OR EXISTS (SELECT FROM movement.claimed AS x WHERE x.approval_id = p_approval)
    THEN
        RETURN 'approval';
    END IF;
    IF p_session IS NULL OR p_phone_key IS NULL OR p_phone_key !~ '^[0-9a-f]{64}$' THEN
        RETURN 'approval';
    END IF;
    INSERT INTO movement.confirmer (movement_id, party, session_id, phone_key, at_ms)
    SELECT p_movement, p_party, p_session, p_phone_key, s.at_ms
        FROM movement.confirmer AS s WHERE s.movement_id = p_movement AND s.party = m.party;
    IF NOT FOUND THEN
        RETURN 'approval';
    END IF;
    INSERT INTO movement.claimed
        (movement_id, party, wallet, approval_id, content_hash, limits_id, at_ms)
    VALUES (p_movement, p_party, p_wallet, p_approval, p_hash, p_limits, p_now);
    INSERT INTO movement.claim_settling (movement_id) VALUES (p_movement);
    RETURN 'recorded';
END;
$$;

CREATE FUNCTION movement.guard_claim_new() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.movement_type = 'claim_transfer'
        AND NOT EXISTS (SELECT FROM movement.claim_quote AS q WHERE q.quote_id = NEW.quote_id)
    THEN
        RAISE EXCEPTION 'no claim for this movement' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_claim BEFORE INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_claim_new();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_claim;

-- At the end of every transaction, for every role: a waiting claim has one journal, the
-- reservation; a claimed one is completed with a second; an ended one is mirrored by a second.
CREATE FUNCTION movement.guard_claim() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_state text;
    opened record;
    taken boolean;
    journals bigint;
BEGIN
    IF NEW.movement_type <> 'claim_transfer' OR NEW.state = OLD.state THEN
        RETURN NULL;
    END IF;
    SELECT x.state INTO now_state FROM movement.movement AS x WHERE x.id = NEW.id;
    SELECT c.until_ms INTO opened FROM movement.claim AS c WHERE c.movement_id = NEW.id;
    IF NOT FOUND THEN
        IF now_state IN ('authorised', 'awaiting_approval', 'completed') THEN
            RAISE EXCEPTION 'nothing is reserved to claim' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NULL;
    END IF;
    taken := EXISTS (SELECT FROM movement.claimed AS x WHERE x.movement_id = NEW.id);
    SELECT count(*) INTO journals FROM ledger.journal AS j WHERE j.movement_id = NEW.id;
    IF NOT coalesce(CASE
        WHEN now_state = 'awaiting_approval' THEN NOT taken AND journals = 1
        WHEN now_state = 'completed' THEN taken AND journals = 2
        WHEN now_state = 'cancelled' THEN NOT taken AND journals = 2
        WHEN now_state = 'expired'
            THEN NOT taken AND journals = 2 AND NEW.final_ms >= opened.until_ms
        ELSE false END, false)
    THEN
        RAISE EXCEPTION 'the claim does not allow this state' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER c_claim AFTER UPDATE ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_claim();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_claim;

-- With the reserve journal the act of the sender is carried out: a session or a key of theirs
-- that has ended means nothing any more; their block as a person still holds a claim back.
CREATE OR REPLACE FUNCTION movement.ended_of(p_movement uuid) RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH c AS (
        SELECT x.party, x.session_id, x.phone_key, x.at_ms,
            x.party = m.party
                AND EXISTS (SELECT FROM movement.claim AS k WHERE k.movement_id = x.movement_id)
                AND EXISTS (SELECT FROM ledger.journal AS j WHERE j.movement_id = x.movement_id)
                AS carried
        FROM movement.confirmer AS x JOIN movement.movement AS m ON m.id = x.movement_id
        WHERE x.movement_id = p_movement
    )
    SELECT CASE
        WHEN NOT EXISTS (SELECT FROM movement.watch)
            OR NOT EXISTS (SELECT FROM c)
            OR EXISTS (SELECT FROM c, movement.watch AS w WHERE c.at_ms < w.since_ms)
            THEN 'unknown'
        WHEN EXISTS (SELECT FROM c JOIN movement.ended AS e
                ON e.kind = 'person' AND e.subject = c.party AND e.ended_ms >= c.at_ms)
            THEN 'person'
        WHEN EXISTS (SELECT FROM c JOIN movement.ended AS e
                ON e.kind = 'session' AND e.subject = c.session_id::text WHERE NOT c.carried)
            THEN 'session'
        WHEN EXISTS (SELECT FROM c JOIN movement.ended AS e
                ON e.kind = 'key' AND e.subject = c.phone_key WHERE NOT c.carried)
            THEN 'key'
    END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.claim_quote, movement.claim, movement.claimed,
    movement.claim_settling
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.put_claim(uuid, bigint, boolean), movement.open_claim(uuid, bigint),
    movement.accept_claim(uuid, text, uuid, uuid, bytea, bigint, uuid, text, uuid),
    movement.settled_claim(uuid)
    TO movement_write;
