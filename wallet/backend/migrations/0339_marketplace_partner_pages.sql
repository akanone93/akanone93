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
    IF num_nulls(p_partner, p_environment, p_key, p_person) > 0 THEN
        RAISE EXCEPTION 'a value is missing' USING ERRCODE = 'WC003';
    END IF;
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
CREATE INDEX partner_call_time ON market.partner_call (signed_at);
SELECT kit.keep('market.partner_call', 'passing');
REVOKE UPDATE, DELETE ON market.partner_call FROM market_write;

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
    -- A signed call reaches live data, so a test key takes none (MKT-015).
    WHERE k.fingerprint = p_fingerprint AND k.ended_at IS NULL AND k.environment = 'live'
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

-- Deletes calls that can no longer be repeated: none is taken that was signed more than
-- 900 seconds ago, and what is deleted is an hour old.
CREATE FUNCTION market.forget_calls(p_limit bigint) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH old AS MATERIALIZED (
        SELECT c.fingerprint, c.signed_at, c.request_key FROM market.partner_call AS c
        WHERE c.signed_at < transaction_timestamp() - interval '1 hour'
        ORDER BY c.signed_at LIMIT greatest(coalesce(p_limit, 0), 0) FOR UPDATE SKIP LOCKED
    ), gone AS (
        DELETE FROM market.partner_call AS c USING old AS o
        WHERE c.fingerprint = o.fingerprint AND c.signed_at = o.signed_at
            AND c.request_key = o.request_key
        RETURNING 1
    )
    SELECT count(*) FROM gone;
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
    market.forfeit_points(text, text[]),
    market.forget_calls(bigint)
    TO market_write;
GRANT EXECUTE ON FUNCTION market.closure_obligations(text) TO market_read;

-- The end of a partnership (MKT-123, MKT-124). The partner record is never removed.
CREATE TABLE market.partner_end (
    partner_id text PRIMARY KEY REFERENCES market.partner (id),
    refund_until timestamptz NOT NULL,
    wound_down boolean NOT NULL DEFAULT false,
    alerted boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX partner_end_open ON market.partner_end (wound_down, refund_until);
SELECT kit.keep('market.partner_end', 'state');
REVOKE INSERT, UPDATE ON market.partner_end FROM market_write;

-- Starts the time in which an ended partner may still refund; it never moves.
CREATE FUNCTION market.begin_end(p_partner text, p_days integer) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO market.partner_end (partner_id, refund_until)
    SELECT p.id, transaction_timestamp() + make_interval(days => least(greatest(p_days, 14), 180))
    FROM market.partner AS p WHERE p.id = p_partner AND p.state = 'ended'
    ON CONFLICT (partner_id) DO NOTHING;
$$;

CREATE FUNCTION market.guard_end_refund() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM market.payment_request AS r
            JOIN market.partner AS p ON p.id = r.partner_id
            LEFT JOIN market.partner_end AS e ON e.partner_id = p.id
            WHERE r.id = NEW.request_id AND p.state = 'ended'
                AND coalesce(e.refund_until <= transaction_timestamp(), true)) THEN
        RAISE EXCEPTION 'the time for refunds has passed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_end BEFORE INSERT ON market.refund
    FOR EACH ROW EXECUTE FUNCTION market.guard_end_refund();
ALTER TABLE market.refund ENABLE ALWAYS TRIGGER guard_end;

-- Cancels what is not yet submitted and ends the offers, and marks the end as done once no
-- mandate and no access is left.
CREATE FUNCTION market.wind_down(p_partner text) RETURNS TABLE (request text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM market.partner_end AS e WHERE e.partner_id = p_partner) THEN
        RETURN;
    END IF;
    UPDATE market.offer AS f SET state = 'ended'
    WHERE f.partner_id = p_partner AND f.state <> 'ended';
    UPDATE market.partner_end AS e SET wound_down = true
    WHERE e.partner_id = p_partner
        AND NOT EXISTS (SELECT 1 FROM market.mandate AS m
            WHERE m.partner_id = p_partner AND m.state = 'active')
        AND NOT EXISTS (SELECT 1 FROM market.access_scope AS s
            WHERE s.partner_id = p_partner AND s.ended_at IS NULL);
    RETURN QUERY UPDATE market.payment_request AS r SET state = 'cancelled'
        WHERE r.partner_id = p_partner AND r.state IN ('open', 'reviewing') RETURNING r.id;
END;
$$;

-- After the time for refunds: ends the keys, unless a payment or refund is still open, which
-- is told once.
CREATE FUNCTION market.end_keys_due(p_limit bigint) RETURNS TABLE (partner text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e market.partner_end;
BEGIN
    FOR e IN SELECT x.* FROM market.partner_end AS x
        WHERE x.refund_until <= transaction_timestamp()
            AND EXISTS (SELECT 1 FROM market.partner_key AS k
                WHERE k.partner_id = x.partner_id AND k.ended_at IS NULL)
        ORDER BY x.alerted, x.refund_until LIMIT p_limit FOR UPDATE SKIP LOCKED
    LOOP
        IF EXISTS (SELECT 1 FROM market.payment_request AS r
                WHERE r.partner_id = e.partner_id AND r.state = 'processing')
            OR EXISTS (SELECT 1 FROM market.refund AS f
                JOIN market.payment_request AS r ON r.id = f.request_id
                WHERE r.partner_id = e.partner_id AND f.state = 'asked') THEN
            IF NOT e.alerted THEN
                UPDATE market.partner_end AS x SET alerted = true
                WHERE x.partner_id = e.partner_id;
                partner := e.partner_id;
                RETURN NEXT;
            END IF;
        ELSE
            UPDATE market.partner_key AS k SET ended_at = date_trunc('milliseconds',
                transaction_timestamp()) WHERE k.partner_id = e.partner_id AND k.ended_at IS NULL;
        END IF;
    END LOOP;
END;
$$;

-- Whether the merchant account of an ended partner may be closed (MKT-124).
CREATE FUNCTION market.account_closable(p_partner text) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM market.partner_end AS e
            WHERE e.partner_id = p_partner AND e.refund_until <= transaction_timestamp())
        AND NOT EXISTS (SELECT 1 FROM market.payment_request AS r
            WHERE r.partner_id = p_partner AND r.state = 'processing')
        AND NOT EXISTS (SELECT 1 FROM market.refund AS f
            JOIN market.payment_request AS r ON r.id = f.request_id
            WHERE r.partner_id = p_partner AND f.state = 'asked');
$$;

GRANT EXECUTE ON FUNCTION
    market.begin_end(text, integer),
    market.wind_down(text),
    market.end_keys_due(bigint)
    TO market_write;
GRANT EXECUTE ON FUNCTION market.account_closable(text) TO market_read;

-- The ways to reach a partner that customers see (MKT-061), and the service levels that two of
-- the staff agree with an approval (MKT-065).
ALTER TABLE market.partner
    ADD COLUMN contact_ref text CHECK (contact_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    ADD COLUMN level_availability integer CHECK (level_availability BETWEEN 0 AND 1000000),
    ADD COLUMN level_errors integer CHECK (level_errors BETWEEN 0 AND 1000000),
    ADD COLUMN level_success integer CHECK (level_success BETWEEN 0 AND 1000000),
    ADD COLUMN level_complaints bigint CHECK (level_complaints >= 0),
    ADD CONSTRAINT partner_levels CHECK (num_nonnulls(level_availability, level_errors,
        level_success, level_complaints) IN (0, 4));

CREATE FUNCTION market.guard_levels() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.level_availability IS NOT NULL THEN
            RAISE EXCEPTION 'a partner begins without service levels' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.level_availability, NEW.level_errors, NEW.level_success, NEW.level_complaints)
            IS DISTINCT FROM (OLD.level_availability, OLD.level_errors, OLD.level_success,
                OLD.level_complaints)
        AND NOT (OLD.state = 'checking' AND NEW.state = 'approved') THEN
        RAISE EXCEPTION 'service levels come with the approval' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_levels BEFORE INSERT OR UPDATE ON market.partner
    FOR EACH ROW EXECUTE FUNCTION market.guard_levels();
ALTER TABLE market.partner ENABLE ALWAYS TRIGGER guard_levels;

CREATE INDEX payment_request_partner_time ON market.payment_request (partner_id, created_at);

-- The levels that the last seconds miss. What was not measured is not a miss.
CREATE FUNCTION market.levels_missed(p_partner text, p_seconds bigint) RETURNS text[]
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH reported AS (
        SELECT coalesce(sum(h.calls), 0) AS calls, coalesce(sum(h.errors), 0) AS errors,
            coalesce(sum(h.complaints), 0) AS complaints
        FROM market.mini_app AS a JOIN market.health_report AS h ON h.mini_app_id = a.id
        WHERE a.partner_id = p_partner
            AND h.received_at > transaction_timestamp() - make_interval(secs => p_seconds)
    ), asked AS (
        SELECT count(*) FILTER (WHERE r.state = 'paid') AS paid,
            count(*) FILTER (WHERE r.state IN ('paid', 'not_paid')) AS ended
        FROM market.payment_request AS r
        WHERE r.partner_id = p_partner
            AND r.created_at > transaction_timestamp() - make_interval(secs => p_seconds)
    )
    SELECT array_remove(ARRAY[
        CASE WHEN (reported.calls - reported.errors) * 1000000
            < reported.calls * p.level_availability THEN 'availability' END,
        CASE WHEN reported.errors * 1000000 > reported.calls * p.level_errors THEN 'errors' END,
        CASE WHEN asked.paid * 1000000 < asked.ended * p.level_success::bigint
            THEN 'payment_success' END,
        CASE WHEN reported.complaints > p.level_complaints THEN 'complaints' END], NULL)
    FROM market.partner AS p, reported, asked WHERE p.id = p_partner;
$$;

-- What staff have been told of; it begins anew once the levels are met again.
CREATE TABLE market.level_alert (
    partner_id text PRIMARY KEY REFERENCES market.partner (id),
    missed text[] NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('market.level_alert', 'state');
REVOKE INSERT, UPDATE ON market.level_alert FROM market_write;

-- Whether staff have to be told now: a level is missed that they were not told of.
CREATE FUNCTION market.levels_alert(p_partner text, p_seconds bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_missed text[] := coalesce(market.levels_missed(p_partner, p_seconds), '{}');
    told text[];
BEGIN
    INSERT INTO market.level_alert (partner_id, missed) VALUES (p_partner, '{}')
    ON CONFLICT (partner_id) DO NOTHING;
    SELECT a.missed INTO told FROM market.level_alert AS a WHERE a.partner_id = p_partner
    FOR UPDATE;
    UPDATE market.level_alert AS a SET missed = now_missed WHERE a.partner_id = p_partner;
    RETURN NOT now_missed <@ told;
END;
$$;
GRANT EXECUTE ON FUNCTION market.levels_missed(text, bigint) TO market_write, market_read;
GRANT EXECUTE ON FUNCTION market.levels_alert(text, bigint) TO market_write;
