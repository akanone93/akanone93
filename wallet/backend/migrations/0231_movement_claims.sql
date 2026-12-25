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
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.claimed', 'history');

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
CREATE FUNCTION movement.accept_claim(
    p_movement uuid, p_party text, p_wallet uuid, p_approval uuid, p_hash bytea, p_now bigint)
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
    INSERT INTO movement.claimed (movement_id, party, wallet, approval_id, content_hash, at_ms)
    VALUES (p_movement, p_party, p_wallet, p_approval, p_hash, p_now);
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

REVOKE INSERT, UPDATE, DELETE ON movement.claim_quote, movement.claim, movement.claimed
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.put_claim(uuid, bigint, boolean), movement.open_claim(uuid, bigint),
    movement.accept_claim(uuid, text, uuid, uuid, bytea, bigint)
    TO movement_write;
