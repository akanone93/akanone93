-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Mandates (MKT-050 to MKT-052). A mandate keeps the terms that the customer approved, and a
-- charge exists only through a function that holds the mandate while it sums the period.

CREATE TABLE market.mandate (
    id text PRIMARY KEY CHECK (id ~ '^mnd_[0-9a-hjkmnp-tv-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    partner_id text NOT NULL REFERENCES market.partner (id),
    mini_app_id text NOT NULL REFERENCES market.mini_app (id),
    approval_ref text NOT NULL CHECK (approval_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    max_per_charge bigint NOT NULL CHECK (max_per_charge > 0),
    max_per_period bigint NOT NULL,
    period text NOT NULL CHECK (period IN ('week', 'month', 'year')),
    valid_to timestamptz NOT NULL,
    state text NOT NULL CHECK (state IN ('active', 'ended')),
    cause_id uuid NOT NULL,
    CONSTRAINT mandate_sizes CHECK (max_per_charge <= max_per_period)
);
CREATE INDEX mandate_party ON market.mandate (party_id, partner_id);
CREATE INDEX mandate_partner ON market.mandate (partner_id);
SELECT kit.keep('market.mandate', 'state');

CREATE FUNCTION market.guard_mandate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    partner market.partner;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT p.* INTO partner FROM market.partner AS p WHERE p.id = NEW.partner_id;
        IF NEW.state <> 'active' OR partner.state <> 'active'
            OR NOT market.serves(NEW.mini_app_id, '{}')
            OR NOT EXISTS (SELECT 1 FROM market.mini_app AS a
                WHERE a.id = NEW.mini_app_id AND a.partner_id = NEW.partner_id)
            OR NEW.currency IS DISTINCT FROM partner.currency
            OR NEW.max_per_period > coalesce(partner.limit_mandate, 0)
            OR NEW.valid_to <= transaction_timestamp() THEN
            RAISE EXCEPTION 'no such mandate' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.party_id, NEW.partner_id, NEW.mini_app_id, NEW.approval_ref,
            NEW.currency, NEW.max_per_charge, NEW.max_per_period, NEW.period, NEW.valid_to)
        IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.partner_id, OLD.mini_app_id,
            OLD.approval_ref, OLD.currency, OLD.max_per_charge, OLD.max_per_period, OLD.period,
            OLD.valid_to)
        OR (OLD.state = 'ended' AND NEW.state <> 'ended') THEN
        RAISE EXCEPTION 'an approved mandate stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON market.mandate
    FOR EACH ROW EXECUTE FUNCTION market.guard_mandate();
ALTER TABLE market.mandate ENABLE ALWAYS TRIGGER guard;

CREATE TABLE market.charge (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    mandate_id text NOT NULL REFERENCES market.mandate (id),
    partner_id text NOT NULL REFERENCES market.partner (id),
    reference text NOT NULL CHECK (length(reference) BETWEEN 1 AND 35),
    amount bigint NOT NULL CHECK (amount > 0),
    state text NOT NULL CHECK (state IN ('asked', 'done', 'refused')),
    fee bigint NOT NULL DEFAULT 0 CHECK (fee >= 0),
    asked_at timestamptz NOT NULL,
    finished_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (mandate_id, reference)
);
CREATE INDEX charge_period ON market.charge (mandate_id, asked_at);
CREATE INDEX charge_day ON market.charge (partner_id, asked_at);
CREATE INDEX charge_done ON market.charge (partner_id, finished_at);
SELECT kit.keep('market.charge', 'state');
REVOKE INSERT, UPDATE ON market.charge FROM market_write;

-- What a partner has taken or is taking in the last 24 hours, payments and charges.
CREATE OR REPLACE FUNCTION market.partner_today(p_partner text) RETURNS numeric
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT sum(r.amount) FROM market.payment_request AS r
            WHERE r.partner_id = p_partner AND r.state IN ('processing', 'paid')
                AND r.submitted_at > transaction_timestamp() - interval '24 hours'), 0)
        + coalesce((SELECT sum(c.amount) FROM market.charge AS c
            WHERE c.partner_id = p_partner AND c.state IN ('asked', 'done')
                AND c.asked_at > transaction_timestamp() - interval '24 hours'), 0);
$$;

-- A charge. Answers NEW, ASKED, DONE, REFUSED, CONFLICT, NOT_FOUND or LIMIT. The period is
-- the time of one period before now, so no stretch of that length holds more than the limit.
CREATE FUNCTION market.take_charge(
    p_mandate text, p_partner text, p_movement text, p_reference text, p_amount bigint,
    p_currency text, OUT outcome text, OUT movement text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    partner market.partner;
    held market.mandate;
    asked market.charge;
    used numeric;
    serving boolean;
BEGIN
    IF num_nulls(p_reference, p_amount, p_currency) > 0 THEN
        RAISE EXCEPTION 'a value is missing' USING ERRCODE = 'WC003';
    END IF;
    -- One charge or submission of a partner at a time, for the day.
    PERFORM pg_advisory_xact_lock(7381, hashtext(p_partner));
    SELECT p.* INTO partner FROM market.partner AS p WHERE p.id = p_partner FOR SHARE;
    SELECT m.* INTO held FROM market.mandate AS m
    WHERE m.id = p_mandate AND m.partner_id = p_partner FOR UPDATE;
    IF held.id IS NULL THEN
        outcome := 'NOT_FOUND';
        RETURN;
    END IF;
    PERFORM 1 FROM market.mini_app AS a WHERE a.id = held.mini_app_id FOR SHARE;
    serving := held.state = 'active' AND held.valid_to > transaction_timestamp()
        AND market.serves(held.mini_app_id, '{}');
    SELECT c.* INTO asked FROM market.charge AS c
    WHERE c.mandate_id = p_mandate AND c.reference = p_reference;
    IF asked.movement_id IS NOT NULL THEN
        movement := asked.movement_id;
        outcome := CASE WHEN asked.amount <> p_amount OR held.currency <> p_currency
            THEN 'CONFLICT' WHEN asked.state = 'asked' AND NOT serving THEN 'LIMIT'
            ELSE upper(asked.state) END;
        RETURN;
    END IF;
    SELECT coalesce(sum(c.amount), 0) INTO used FROM market.charge AS c
    WHERE c.mandate_id = p_mandate AND c.state IN ('asked', 'done')
        AND c.asked_at > transaction_timestamp() - CASE held.period
            WHEN 'week' THEN interval '7 days' WHEN 'month' THEN interval '1 month'
            ELSE interval '1 year' END;
    IF NOT serving OR held.currency <> p_currency OR p_amount <= 0
        OR p_amount > held.max_per_charge OR used + p_amount > held.max_per_period
        OR p_amount > partner.limit_payment
        OR market.partner_today(p_partner) + p_amount > partner.limit_day THEN
        outcome := 'LIMIT';
        RETURN;
    END IF;
    INSERT INTO market.charge (movement_id, mandate_id, partner_id, reference, amount, state,
        asked_at)
    VALUES (p_movement, p_mandate, p_partner, p_reference, p_amount, 'asked',
        date_trunc('milliseconds', transaction_timestamp()));
    movement := p_movement;
    outcome := 'NEW';
END;
$$;

CREATE FUNCTION market.finish_charge(
    p_movement text, p_done boolean, p_fee bigint, p_currency text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_done IS NULL THEN
        RAISE EXCEPTION 'an unknown answer decides nothing' USING ERRCODE = 'WC003';
    END IF;
    IF p_done AND EXISTS (SELECT 1 FROM market.charge AS c
        JOIN market.mandate AS m ON m.id = c.mandate_id
        WHERE c.movement_id = p_movement AND m.currency IS DISTINCT FROM p_currency) THEN
        RAISE EXCEPTION 'a fee of another currency' USING ERRCODE = 'WC003';
    END IF;
    UPDATE market.charge AS c
    SET state = CASE WHEN p_done THEN 'done' ELSE 'refused' END,
        fee = CASE WHEN p_done THEN p_fee ELSE 0 END,
        finished_at = date_trunc('milliseconds', transaction_timestamp())
    WHERE c.movement_id = p_movement AND c.state = 'asked';
    RETURN CASE WHEN FOUND THEN 'DONE' ELSE 'NONE' END;
END;
$$;

CREATE FUNCTION market.lock_mandate(p_id text)
RETURNS TABLE (party_id text, partner_id text, state text)
LANGUAGE sql VOLATILE AS $$
SELECT m.party_id, m.partner_id, m.state FROM market.mandate AS m WHERE m.id = p_id FOR UPDATE
$$;

GRANT EXECUTE ON FUNCTION
    market.partner_today(text),
    market.take_charge(text, text, text, text, bigint, text),
    market.finish_charge(text, boolean, bigint, text),
    market.lock_mandate(text)
    TO market_write;
