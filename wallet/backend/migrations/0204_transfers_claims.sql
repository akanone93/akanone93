-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Transfers to a number without a wallet (TRF-023 to TRF-026). movement holds the money and
-- decides; here a claim waits for the holder of a number and ends exactly once. The number
-- stands in the vault; here only its reference and keyed hash.

CREATE TABLE transfer.claim_quote (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY REFERENCES transfer.prepared (quote_id),
    receiver_ref text NOT NULL CHECK (receiver_ref ~ '^xac_[0-9a-z]{26}$'),
    receiver_hash bytea NOT NULL CHECK (octet_length(receiver_hash) = 32)
);
SELECT kit.keep('transfer.claim_quote', 'history');

CREATE TABLE transfer.claim (
    cause_id uuid NOT NULL,
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    quote_id text NOT NULL UNIQUE REFERENCES transfer.movement_link (quote_id),
    sender_party_id text NOT NULL,
    receiver_ref text NOT NULL,
    receiver_hash bytea NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    state text NOT NULL DEFAULT 'waiting'
        CHECK (state IN ('waiting', 'claimed', 'returned', 'cancelled')),
    expires_at timestamptz NOT NULL,
    claimant_party_id text CHECK (claimant_party_id ~ '^pty_[0-9a-z]{26}$'),
    CHECK (claimant_party_id <> sender_party_id)
);
SELECT kit.keep('transfer.claim', 'state');
CREATE INDEX claim_number ON transfer.claim (receiver_hash) WHERE state = 'waiting';
CREATE INDEX claim_sent ON transfer.claim (sender_party_id) WHERE state = 'waiting';

CREATE FUNCTION transfer.guard_claim() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'waiting' OR NEW.claimant_party_id IS NOT NULL
            OR NEW.expires_at > transaction_timestamp() + interval '30 days'
            OR NOT EXISTS (SELECT 1 FROM transfer.prepared p
                JOIN transfer.movement_link l ON l.quote_id = p.quote_id
                JOIN transfer.claim_quote q ON q.quote_id = p.quote_id
                WHERE p.quote_id = NEW.quote_id AND p.movement_type = 'claim_transfer'
                    AND l.movement_id = NEW.movement_id AND p.party_id = NEW.sender_party_id
                    AND p.amount = NEW.amount AND p.currency = NEW.currency
                    AND q.receiver_ref = NEW.receiver_ref
                    AND q.receiver_hash = NEW.receiver_hash) THEN
            RAISE EXCEPTION 'not the claim of this payment' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.movement_id, NEW.quote_id, NEW.sender_party_id, NEW.receiver_ref, NEW.receiver_hash,
        NEW.amount, NEW.currency, NEW.expires_at) IS DISTINCT FROM (OLD.movement_id,
        OLD.quote_id, OLD.sender_party_id, OLD.receiver_ref, OLD.receiver_hash, OLD.amount,
        OLD.currency, OLD.expires_at) OR OLD.state <> 'waiting' THEN
        RAISE EXCEPTION 'this claim does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> 'waiting' AND (NEW.state = 'claimed') <> EXISTS (
        SELECT 1 FROM transfer.completed c WHERE c.quote_id = NEW.quote_id) THEN
        RAISE EXCEPTION 'claimed means completed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.claim
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_claim();

-- A payment whose claim ended without the money cannot complete. The lock on the claim
-- makes completion and end take their turns, so that exactly one takes effect (TRF-026).
CREATE FUNCTION transfer.guard_claim_completed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    was text;
BEGIN
    SELECT c.state INTO was FROM transfer.claim c WHERE c.quote_id = NEW.quote_id FOR UPDATE;
    IF was IN ('returned', 'cancelled') THEN
        RAISE EXCEPTION 'this claim has ended' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER claim_open BEFORE INSERT ON transfer.completed
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_claim_completed();

-- What movement told about the quote of a claim. An end that arrives before the wait is
-- kept, so that a late wait opens nothing again. Answers with the claim that began to wait.
CREATE FUNCTION transfer.claim_moved(p_quote text, p_movement text, p_state text,
    p_lifetime integer) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    added bigint;
    made transfer.claim;
BEGIN
    INSERT INTO transfer.claim (movement_id, quote_id, sender_party_id, receiver_ref,
        receiver_hash, amount, currency, expires_at)
    SELECT l.movement_id, p.quote_id, p.party_id, q.receiver_ref, q.receiver_hash, p.amount,
        p.currency, transaction_timestamp() + make_interval(secs => p_lifetime)
    FROM transfer.claim_quote q
    JOIN transfer.prepared p ON p.quote_id = q.quote_id
    JOIN transfer.movement_link l ON l.quote_id = q.quote_id
    WHERE q.quote_id = p_quote AND l.movement_id = p_movement
    ON CONFLICT DO NOTHING;
    GET DIAGNOSTICS added = ROW_COUNT;
    IF p_state <> 'waiting' THEN
        UPDATE transfer.claim c SET state = p_state
        WHERE c.movement_id = p_movement AND c.quote_id = p_quote AND c.state = 'waiting'
            AND (p_state = 'claimed') = EXISTS (
                SELECT 1 FROM transfer.completed d WHERE d.quote_id = c.quote_id);
        RETURN '';
    END IF;
    IF added = 0 THEN
        RETURN '';
    END IF;
    SELECT * INTO made FROM transfer.claim WHERE movement_id = p_movement;
    RETURN jsonb_build_object('movement', made.movement_id, 'ref', made.receiver_ref,
        'amount', made.amount, 'currency', made.currency, 'expires_at',
        to_char(made.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))::text;
END;
$$;

-- Whether this person, who holds the numbers of these hashes now, may claim: 'open', 'closed'
-- or 'none'. The sender, a blocked sender and a stranger all get 'none'.
CREATE FUNCTION transfer.match_claim(p_movement text, p_party text, p_currency text,
    p_hashes jsonb) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c transfer.claim;
BEGIN
    SELECT * INTO c FROM transfer.claim WHERE movement_id = p_movement FOR UPDATE;
    IF NOT FOUND OR c.sender_party_id = p_party OR c.currency <> p_currency
        OR NOT p_hashes ? encode(c.receiver_hash, 'hex')
        OR EXISTS (SELECT 1 FROM transfer.sender_block b
            WHERE b.party_id = p_party AND b.blocked_party_id = c.sender_party_id) THEN
        RETURN 'none';
    END IF;
    IF c.state <> 'waiting' OR c.expires_at <= transaction_timestamp() THEN
        RETURN 'closed';
    END IF;
    UPDATE transfer.claim SET claimant_party_id = p_party WHERE movement_id = p_movement;
    RETURN 'open';
END;
$$;

REVOKE EXECUTE ON FUNCTION transfer.claim_moved(text, text, text, integer),
    transfer.match_claim(text, text, text, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.claim_moved(text, text, text, integer),
    transfer.match_claim(text, text, text, jsonb) TO transfer_write;
