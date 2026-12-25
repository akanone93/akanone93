-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Partner keys and calls (MKT-120, MKT-121) and the closure of a customer (MKT-122).

-- Only the public part of a key is kept.
ALTER TABLE market.partner_key ADD COLUMN public_key text;

-- A key that one person of the partner has put forward and a second has not confirmed yet.
CREATE TABLE market.key_proposal (
    partner_id text NOT NULL REFERENCES market.partner (id),
    environment text NOT NULL CHECK (environment IN ('test', 'live')),
    fingerprint text NOT NULL CHECK (fingerprint ~ '^[0-9a-f]{64}$'),
    proposed_by text NOT NULL CHECK (proposed_by ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    proposed_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (partner_id, environment, fingerprint)
);
SELECT kit.keep('market.key_proposal', 'passing');
REVOKE INSERT, UPDATE, DELETE ON market.key_proposal FROM market_write;
REVOKE INSERT ON market.partner_key FROM market_write;

-- The only way a key comes in: the public part of a P-256 key (so never a private one), put
-- forward by one person and confirmed by another, at most two live ones for an environment.
-- PROPOSED, ADDED, FULL, TAKEN, BAD or ENDED.
CREATE FUNCTION market.add_key(p_partner text, p_environment text, p_key text,
    p_person text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    bytes bytea;
    print text;
    partner_state text;
    first text;
BEGIN
    IF p_key !~ '^[A-Za-z0-9+/]{100,140}={0,2}$' OR length(p_key) % 4 <> 0 THEN
        RETURN 'BAD';
    END IF;
    bytes := decode(p_key, 'base64');
    IF octet_length(bytes) <> 91 OR left(encode(bytes, 'hex'), 54)
        <> '3059301306072a8648ce3d020106082a8648ce3d03010703420004' THEN
        RETURN 'BAD';
    END IF;
    print := encode(sha256(bytes), 'hex');
    SELECT p.state INTO partner_state FROM market.partner AS p WHERE p.id = p_partner
    FOR NO KEY UPDATE;
    IF partner_state IS NULL OR partner_state = 'ended' THEN
        RETURN 'ENDED';
    END IF;
    IF EXISTS (SELECT 1 FROM market.partner_key AS k WHERE k.fingerprint = print) THEN
        RETURN 'TAKEN';
    END IF;
    IF (SELECT count(*) FROM market.partner_key AS k WHERE k.partner_id = p_partner
            AND k.environment = p_environment AND k.ended_at IS NULL) >= 2 THEN
        RETURN 'FULL';
    END IF;
    SELECT x.proposed_by INTO first FROM market.key_proposal AS x
    WHERE x.partner_id = p_partner AND x.environment = p_environment AND x.fingerprint = print
        AND x.proposed_at > transaction_timestamp() - interval '3 days';
    IF first IS NULL OR first = p_person THEN
        INSERT INTO market.key_proposal AS x (partner_id, environment, fingerprint,
            proposed_by)
        VALUES (p_partner, p_environment, print, p_person)
        ON CONFLICT (partner_id, environment, fingerprint)
        DO UPDATE SET proposed_by = p_person, proposed_at = transaction_timestamp();
        RETURN 'PROPOSED';
    END IF;
    DELETE FROM market.key_proposal AS x WHERE x.partner_id = p_partner
        AND x.environment = p_environment AND x.fingerprint = print;
    INSERT INTO market.partner_key (fingerprint, partner_id, environment, public_key)
    VALUES (print, p_partner, p_environment, p_key);
    RETURN 'ADDED';
END;
$$;

-- Signed calls of partner servers that were taken once (MKT-121).
CREATE TABLE market.partner_call (
    fingerprint text NOT NULL REFERENCES market.partner_key (fingerprint),
    signed_at timestamptz NOT NULL,
    request_key text NOT NULL CHECK (length(request_key) BETWEEN 1 AND 100),
    cause_id uuid NOT NULL,
    PRIMARY KEY (fingerprint, signed_at, request_key)
);
SELECT kit.keep('market.partner_call', 'history');

-- Takes a call whose signature holds: in time by the clock of the database, under a key that
-- still lives, and never twice.
CREATE FUNCTION market.take_call(p_fingerprint text, p_signed_at timestamptz,
    p_request_key text, p_skew integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    partner text;
BEGIN
    IF abs(extract(epoch FROM transaction_timestamp() - p_signed_at)) > least(p_skew, 900) THEN
        RETURN NULL;
    END IF;
    UPDATE market.partner_key AS k SET last_used_at = date_trunc('milliseconds',
        transaction_timestamp())
    WHERE k.fingerprint = p_fingerprint AND k.ended_at IS NULL
    RETURNING k.partner_id INTO partner;
    IF partner IS NULL THEN
        RETURN NULL;
    END IF;
    INSERT INTO market.partner_call (fingerprint, signed_at, request_key)
    VALUES (p_fingerprint, p_signed_at, p_request_key)
    ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    RETURN partner;
END;
$$;

-- What a person still has here (MKT-122).
CREATE FUNCTION market.closure_obligations(p_party text)
RETURNS TABLE (reference text, action text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    (SELECT NULL::text, 'market.RedeemPoints' WHERE EXISTS (SELECT 1
        FROM market.points_lot AS l WHERE l.party_id = p_party AND l.state = 'open'))
    UNION ALL
    (SELECT b.offer_id, 'market.GetPoints' FROM market.benefit AS b
        WHERE b.party_id = p_party AND b.state IN ('pending', 'paying') LIMIT 100)
    UNION ALL
    (SELECT r.id, 'market.CancelPayment' FROM market.payment_request AS r
        WHERE r.party_id = p_party AND r.state IN ('open', 'reviewing', 'processing') LIMIT 100)
    UNION ALL
    (SELECT m.id, 'market.EndMandate' FROM market.mandate AS m
        WHERE m.party_id = p_party AND m.state = 'active' LIMIT 100);
$$;

-- Forfeits the open points of a person who leaves, and says how many.
CREATE FUNCTION market.forfeit_points(p_party text, p_movements text[]) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    lot market.points_lot;
    done integer := 0;
    total bigint := 0;
BEGIN
    PERFORM pg_advisory_xact_lock(7386, hashtext(p_party));
    FOR lot IN SELECT l.* FROM market.points_lot AS l
        WHERE l.party_id = p_party AND l.state = 'open'
        ORDER BY l.id LIMIT cardinality(p_movements) FOR UPDATE
    LOOP
        done := done + 1;
        total := total + lot.remaining;
        UPDATE market.points_lot AS l SET remaining = 0, state = 'expired' WHERE l.id = lot.id;
        INSERT INTO market.points_take (movement_id, party_id, currency, points, state)
        VALUES (p_movements[done], lot.party_id, lot.currency, lot.remaining, 'asked');
        INSERT INTO market.points_entry (party_id, kind, points)
        VALUES (lot.party_id, 'expired', lot.remaining);
    END LOOP;
    RETURN total;
END;
$$;

GRANT EXECUTE ON FUNCTION
    market.add_key(text, text, text, text),
    market.take_call(text, timestamptz, text, integer),
    market.closure_obligations(text),
    market.forfeit_points(text, text[])
    TO market_write;
GRANT EXECUTE ON FUNCTION market.closure_obligations(text) TO market_read;
