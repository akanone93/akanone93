-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Payment requests and refunds (MKT-040 to MKT-046). The module cannot change what
-- the customer is shown (the guard refuses it), a request is submitted once, and refunds never pass what was paid.

CREATE TABLE market.payment_request (
    id text PRIMARY KEY CHECK (id ~ '^req_[0-9a-hjkmnp-tv-z]{26}$'),
    partner_id text NOT NULL REFERENCES market.partner (id),
    mini_app_id text NOT NULL REFERENCES market.mini_app (id),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    reference text NOT NULL CHECK (length(reference) BETWEEN 1 AND 35),
    description_ref text CHECK (length(description_ref) <= 40),
    return_data text CHECK (length(return_data) <= 512),
    state text NOT NULL CHECK (state IN ('open', 'reviewing', 'processing', 'paid', 'not_paid',
        'expired', 'cancelled')),
    party_id text CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    quote_id text CHECK (quote_id ~ '^qte_[0-9a-hjkmnp-tv-z]{26}$'),
    quote_expires_at timestamptz,
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    expires_at timestamptz NOT NULL,
    submitted_at timestamptz,
    finished_at timestamptz,
    fee bigint NOT NULL DEFAULT 0 CHECK (fee >= 0),
    refunded bigint NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL,
    UNIQUE (partner_id, reference),
    CONSTRAINT request_refunded CHECK (refunded BETWEEN 0 AND amount
        AND (refunded = 0 OR state = 'paid')),
    CONSTRAINT request_submitted CHECK (state NOT IN ('processing', 'paid', 'not_paid')
        OR (movement_id IS NOT NULL AND party_id IS NOT NULL AND submitted_at IS NOT NULL))
);
CREATE INDEX request_partner ON market.payment_request (partner_id, id);
CREATE INDEX request_day ON market.payment_request (partner_id, submitted_at);
CREATE INDEX request_done ON market.payment_request (partner_id, finished_at);
CREATE INDEX request_due ON market.payment_request (state, expires_at);
CREATE INDEX request_party ON market.payment_request (party_id);
SELECT kit.keep('market.payment_request', 'state');

-- What a partner has taken or is taking in the last 24 hours.
CREATE FUNCTION market.partner_today(p_partner text) RETURNS numeric
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT sum(r.amount) FROM market.payment_request AS r
        WHERE r.partner_id = p_partner AND r.state IN ('processing', 'paid')
            AND r.submitted_at > transaction_timestamp() - interval '24 hours'), 0);
$$;
GRANT EXECUTE ON FUNCTION market.partner_today(text) TO market_write;

CREATE FUNCTION market.guard_request() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_ms timestamptz := date_trunc('milliseconds', transaction_timestamp());
    partner market.partner;
    today numeric;
BEGIN
    SELECT p.* INTO partner FROM market.partner AS p WHERE p.id = NEW.partner_id;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.refunded <> 0 OR NEW.fee <> 0
            OR num_nonnulls(NEW.party_id, NEW.quote_id, NEW.movement_id, NEW.submitted_at,
                NEW.finished_at) > 0
            OR NEW.expires_at <= now_ms OR NEW.expires_at > now_ms + interval '24 hours' THEN
            RAISE EXCEPTION 'a request begins open' USING ERRCODE = 'WC003';
        END IF;
        IF partner.state <> 'active' OR NOT market.serves(NEW.mini_app_id, '{}')
            OR NOT EXISTS (SELECT 1 FROM market.mini_app AS a
                WHERE a.id = NEW.mini_app_id AND a.partner_id = NEW.partner_id)
            OR NEW.currency IS DISTINCT FROM partner.currency
            OR NEW.amount > coalesce(partner.limit_payment, 0) THEN
            RAISE EXCEPTION 'the partner cannot ask this' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.partner_id, NEW.mini_app_id, NEW.currency, NEW.amount, NEW.reference,
            NEW.description_ref, NEW.return_data, NEW.expires_at, NEW.created_at)
        IS DISTINCT FROM (OLD.id, OLD.partner_id, OLD.mini_app_id, OLD.currency, OLD.amount,
            OLD.reference, OLD.description_ref, OLD.return_data, OLD.expires_at, OLD.created_at)
    THEN
        RAISE EXCEPTION 'what the customer sees cannot change' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('open', 'reviewing'),
        ('reviewing', 'open'), ('open', 'expired'), ('open', 'cancelled'),
        ('reviewing', 'processing'), ('processing', 'paid'), ('processing', 'not_paid')) THEN
        RAISE EXCEPTION 'no such step of a payment' USING ERRCODE = 'WC003';
    END IF;
    -- What is refunded is what the refunds say, and only the functions write those.
    IF NEW.refunded <> OLD.refunded AND NEW.refunded IS DISTINCT FROM
        (SELECT coalesce(sum(f.amount), 0) FROM market.refund AS f
            WHERE f.request_id = NEW.id AND f.state <> 'refused') THEN
        RAISE EXCEPTION 'refunded without a refund' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state IN ('processing', 'paid', 'not_paid', 'expired', 'cancelled')
        AND (NEW.party_id, NEW.quote_id, NEW.movement_id, NEW.submitted_at)
            IS DISTINCT FROM (OLD.party_id, OLD.quote_id, OLD.movement_id, OLD.submitted_at) THEN
        RAISE EXCEPTION 'a submitted payment stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state IN ('paid', 'not_paid', 'expired', 'cancelled')
        AND (NEW.state, NEW.fee, NEW.finished_at)
            IS DISTINCT FROM (OLD.state, OLD.fee, OLD.finished_at) THEN
        RAISE EXCEPTION 'a final state stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'reviewing' AND NEW.state IN ('reviewing', 'processing')
        AND NEW.party_id IS DISTINCT FROM OLD.party_id
        AND OLD.quote_expires_at > now_ms THEN
        RAISE EXCEPTION 'another person is reviewing' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'processing' AND OLD.state = 'reviewing' THEN
        IF OLD.expires_at <= now_ms OR partner.state <> 'active'
            OR NEW.quote_id IS DISTINCT FROM OLD.quote_id
            OR NOT market.serves(NEW.mini_app_id, '{}') THEN
            RAISE EXCEPTION 'no longer payable' USING ERRCODE = 'WC003';
        END IF;
        -- One submission of a partner at a time, so that two cannot pass the day together.
        PERFORM pg_advisory_xact_lock(7381, hashtext(NEW.partner_id));
        today := market.partner_today(NEW.partner_id);
        IF NEW.amount > partner.limit_payment OR today + NEW.amount > partner.limit_day THEN
            RAISE EXCEPTION 'above a limit of the partner' USING ERRCODE = 'WC003';
        END IF;
        NEW.submitted_at := now_ms;
    END IF;
    IF NEW.state IN ('paid', 'not_paid') AND OLD.state = 'processing' THEN
        NEW.finished_at := now_ms;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON market.payment_request
    FOR EACH ROW EXECUTE FUNCTION market.guard_request();
ALTER TABLE market.payment_request ENABLE ALWAYS TRIGGER guard;

CREATE TABLE market.refund (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    request_id text NOT NULL REFERENCES market.payment_request (id),
    caller text NOT NULL CHECK (length(caller) BETWEEN 1 AND 200),
    request_key text NOT NULL CHECK (request_key ~ '^[0-9a-f-]{36}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL CHECK (state IN ('asked', 'done', 'refused')),
    fee bigint NOT NULL DEFAULT 0 CHECK (fee >= 0),
    finished_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (caller, request_key)
);
CREATE INDEX refund_request ON market.refund (request_id);
CREATE INDEX refund_done ON market.refund (finished_at);
SELECT kit.keep('market.refund', 'state');
REVOKE INSERT, UPDATE ON market.refund FROM market_write;

-- Holds the amount of a refund before the engine is asked. Answers NEW, ASKED, DONE, REFUSED,
-- KEY_REUSED, NOT_FOUND or NOT_POSSIBLE.
CREATE FUNCTION market.reserve_refund(
    p_request text, p_partner text, p_movement text, p_caller text, p_key text,
    p_amount bigint, p_currency text,
    OUT outcome text, OUT movement text, OUT payment text, OUT party text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    paid market.payment_request;
    asked market.refund;
BEGIN
    PERFORM pg_advisory_xact_lock(7383, hashtext(p_caller || ' ' || p_key));
    SELECT r.* INTO paid FROM market.payment_request AS r
    WHERE r.id = p_request AND r.partner_id = p_partner FOR UPDATE;
    SELECT f.* INTO asked FROM market.refund AS f
    WHERE f.caller = p_caller AND f.request_key = p_key;
    payment := paid.movement_id;
    party := paid.party_id;
    IF asked.movement_id IS NOT NULL THEN
        movement := asked.movement_id;
        outcome := CASE WHEN paid.id IS NULL OR asked.request_id <> p_request
            OR asked.amount <> p_amount OR paid.currency <> p_currency THEN 'KEY_REUSED'
            ELSE upper(asked.state) END;
    ELSIF paid.id IS NULL THEN
        outcome := 'NOT_FOUND';
    ELSIF paid.state <> 'paid' OR paid.currency <> p_currency OR p_amount <= 0
        OR p_amount > paid.amount - paid.refunded THEN
        outcome := 'NOT_POSSIBLE';
    ELSE
        INSERT INTO market.refund (movement_id, request_id, caller, request_key, amount, state)
        VALUES (p_movement, p_request, p_caller, p_key, p_amount, 'asked');
        UPDATE market.payment_request AS r SET refunded = r.refunded + p_amount
        WHERE r.id = p_request;
        movement := p_movement;
        outcome := 'NEW';
    END IF;
END;
$$;

-- What the engine has decided about a refund; a refused one frees its amount. A repeat does
-- nothing.
CREATE FUNCTION market.finish_refund(
    p_movement text, p_done boolean, p_fee bigint, p_currency text
)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    asked market.refund;
BEGIN
    IF p_done IS NULL THEN
        RAISE EXCEPTION 'an unknown answer decides nothing' USING ERRCODE = 'WC003';
    END IF;
    PERFORM 1 FROM market.payment_request AS r WHERE r.id =
        (SELECT f.request_id FROM market.refund AS f WHERE f.movement_id = p_movement)
    FOR UPDATE;
    SELECT f.* INTO asked FROM market.refund AS f
    WHERE f.movement_id = p_movement AND f.state = 'asked' FOR UPDATE;
    IF asked.movement_id IS NULL THEN
        RETURN 'NONE';
    END IF;
    IF p_done AND NOT EXISTS (SELECT 1 FROM market.payment_request AS r
        WHERE r.id = asked.request_id AND r.currency = p_currency) THEN
        RAISE EXCEPTION 'a fee of another currency' USING ERRCODE = 'WC003';
    END IF;
    UPDATE market.refund AS f SET state = CASE WHEN p_done THEN 'done' ELSE 'refused' END,
        fee = CASE WHEN p_done THEN p_fee ELSE 0 END,
        finished_at = date_trunc('milliseconds', transaction_timestamp())
    WHERE f.movement_id = p_movement;
    IF NOT p_done THEN
        UPDATE market.payment_request AS r SET refunded = r.refunded - asked.amount
        WHERE r.id = asked.request_id;
    END IF;
    RETURN 'DONE';
END;
$$;

-- The partner number of a payer, made at the first payment (MKT-032).
CREATE FUNCTION market.number_payer(p_party text, p_partner text, p_customer_no text)
RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO market.access (party_id, partner_id, customer_no)
    VALUES (p_party, p_partner, p_customer_no)
    ON CONFLICT (party_id, partner_id) DO NOTHING;
$$;

-- Creates a request, or finds the one with this reference. Answers NEW, SAME, CONFLICT,
-- NOT_FOUND, KEY, STOPPED, CURRENCY or LIMIT.
CREATE FUNCTION market.request_payment(
    p_id text, p_partner text, p_app text, p_currency text, p_amount bigint, p_reference text,
    p_description text, p_return text, p_seconds bigint,
    OUT outcome text, OUT request_id text, OUT expires text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    partner market.partner;
    found_request market.payment_request;
BEGIN
    PERFORM pg_advisory_xact_lock(7384, hashtext(p_partner || ' ' || p_reference));
    SELECT p.* INTO partner FROM market.partner AS p WHERE p.id = p_partner;
    -- A partner whose live keys have all ended signs nothing (MKT-121).
    IF EXISTS (SELECT 1 FROM market.partner_key AS k
            WHERE k.partner_id = p_partner AND k.environment = 'live')
        AND NOT EXISTS (SELECT 1 FROM market.partner_key AS k
            WHERE k.partner_id = p_partner AND k.environment = 'live' AND k.ended_at IS NULL)
    THEN
        outcome := 'KEY';
    ELSIF NOT EXISTS (SELECT 1 FROM market.mini_app AS a
            WHERE a.id = p_app AND a.partner_id = p_partner) THEN
        outcome := 'NOT_FOUND';
    END IF;
    IF outcome IS NOT NULL THEN
        RETURN;
    END IF;
    SELECT r.* INTO found_request FROM market.payment_request AS r
    WHERE r.partner_id = p_partner AND r.reference = p_reference;
    IF found_request.id IS NOT NULL THEN
        outcome := CASE WHEN (found_request.mini_app_id, found_request.currency,
                found_request.amount, found_request.description_ref, found_request.return_data)
            IS NOT DISTINCT FROM (p_app, p_currency, p_amount, p_description, p_return)
            THEN 'SAME' ELSE 'CONFLICT' END;
    ELSIF NOT market.serves(p_app, '{}') THEN
        outcome := 'STOPPED';
    ELSIF p_currency IS DISTINCT FROM partner.currency OR p_amount <= 0 THEN
        outcome := 'CURRENCY';
    ELSIF p_amount > partner.limit_payment OR p_amount > partner.limit_day THEN
        outcome := 'LIMIT';
    ELSE
        INSERT INTO market.payment_request (id, partner_id, mini_app_id, currency, amount,
            reference, description_ref, return_data, state, expires_at)
        VALUES (p_id, p_partner, p_app, p_currency, p_amount, p_reference, p_description,
            p_return, 'open', date_trunc('milliseconds',
                transaction_timestamp() + make_interval(secs => p_seconds::integer)))
        RETURNING * INTO found_request;
        outcome := 'NEW';
    END IF;
    IF outcome IN ('NEW', 'SAME') THEN
        request_id := found_request.id;
        expires := to_char(found_request.expires_at AT TIME ZONE 'UTC',
            'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
    END IF;
END;
$$;

CREATE FUNCTION market.lock_request(p_id text, p_movement text)
RETURNS TABLE (id text, partner_id text, mini_app_id text, state text, party_id text,
    quote_id text, movement_id text, currency text, amount bigint, payable boolean,
    quoted boolean)
LANGUAGE sql VOLATILE AS $$
SELECT r.id, r.partner_id, r.mini_app_id, r.state, r.party_id, r.quote_id, r.movement_id,
    r.currency, r.amount, r.expires_at > transaction_timestamp(),
    coalesce(r.quote_expires_at > transaction_timestamp(), false)
FROM market.payment_request AS r
WHERE r.id = p_id OR r.movement_id = p_movement FOR UPDATE
$$;

-- Requests whose time or quote has ended; only the expired ones are returned.
CREATE FUNCTION market.expire_requests(p_limit bigint)
RETURNS TABLE (id text, partner_id text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    due text[];
BEGIN
    due := ARRAY(SELECT r.id FROM market.payment_request AS r
        WHERE (r.state IN ('open', 'reviewing') AND r.expires_at <= transaction_timestamp())
            OR (r.state = 'reviewing' AND r.quote_expires_at <= transaction_timestamp())
        ORDER BY r.id LIMIT p_limit FOR UPDATE);
    UPDATE market.payment_request AS r SET state = 'open'
    WHERE r.id = ANY (due) AND r.state = 'reviewing';
    RETURN QUERY UPDATE market.payment_request AS r SET state = 'expired'
    WHERE r.id = ANY (due) AND r.expires_at <= transaction_timestamp()
    RETURNING r.id, r.partner_id;
END;
$$;

GRANT EXECUTE ON FUNCTION
    market.reserve_refund(text, text, text, text, text, bigint, text),
    market.finish_refund(text, boolean, bigint, text),
    market.number_payer(text, text, text),
    market.request_payment(text, text, text, text, bigint, text, text, text, bigint),
    market.lock_request(text, text),
    market.expire_requests(bigint)
    TO market_write;
