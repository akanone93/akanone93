-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Cash services: what was quoted, for whom, and how it ended (AGT-050..056, AGT-123).

CREATE TABLE agents.cash_service (
    cause_id uuid NOT NULL,
    quote_id text PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('cash_in', 'cash_out')),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    agent_id text NOT NULL,
    actor_id text CHECK (actor_id ~ '^pty_[0-9a-z]{26}$'),
    customer_id text NOT NULL CHECK (customer_id ~ '^pty_[0-9a-z]{26}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    fee_minor bigint NOT NULL CHECK (fee_minor >= 0),
    tax_minor bigint NOT NULL CHECK (tax_minor >= 0),
    commission_minor bigint NOT NULL CHECK (commission_minor >= 0),
    commission_tax_minor bigint NOT NULL
        CHECK (commission_tax_minor BETWEEN 0 AND commission_minor),
    -- The customer is the actor, the agent or one of their relatives.
    own_deal boolean NOT NULL,
    identity_needed boolean NOT NULL,
    payer_ref text,
    created_at timestamptz NOT NULL,
    business_date date NOT NULL,
    state text NOT NULL DEFAULT 'prepared' CHECK (state IN ('prepared', 'completed', 'failed')),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    completed_at timestamptz,
    CHECK ((state = 'completed') = (completed_at IS NOT NULL)),
    CHECK (state <> 'completed' OR movement_id IS NOT NULL)
);
CREATE INDEX service_by_actor ON agents.cash_service (outlet_id, actor_id, business_date);
CREATE INDEX service_by_customer ON agents.cash_service (customer_id, business_date);
SELECT kit.keep('agents.cash_service', 'state');

CREATE FUNCTION agents.guard_service() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.kind <> OLD.kind OR NEW.outlet_id <> OLD.outlet_id OR NEW.agent_id <> OLD.agent_id
        OR NEW.customer_id <> OLD.customer_id OR NEW.currency <> OLD.currency
        OR NEW.amount_minor <> OLD.amount_minor OR NEW.fee_minor <> OLD.fee_minor
        OR NEW.tax_minor <> OLD.tax_minor OR NEW.commission_minor <> OLD.commission_minor
        OR NEW.commission_tax_minor <> OLD.commission_tax_minor
        OR NEW.own_deal <> OLD.own_deal OR NEW.identity_needed <> OLD.identity_needed
        OR (OLD.actor_id IS NOT NULL AND NEW.actor_id IS DISTINCT FROM OLD.actor_id)
        OR (OLD.state <> 'prepared' AND (NEW.state <> OLD.state
            OR NEW.movement_id IS DISTINCT FROM OLD.movement_id)) THEN
        RAISE EXCEPTION 'what was quoted and how it ended stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_service BEFORE UPDATE ON agents.cash_service
    FOR EACH ROW EXECUTE FUNCTION agents.guard_service();

-- Customers who refuse deposits by others (AGT-053).
CREATE TABLE agents.stranger_deposit (
    cause_id uuid NOT NULL,
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    allowed boolean NOT NULL
);
SELECT kit.keep('agents.stranger_deposit', 'state');

CREATE TABLE agents.lookup (
    cause_id uuid NOT NULL,
    lookup_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    actor_id text NOT NULL,
    at timestamptz NOT NULL
);
CREATE INDEX lookup_by_actor ON agents.lookup (actor_id, at);
SELECT kit.keep('agents.lookup', 'history');

-- Counts the look-up and says whether it is still within the hour's number (AGT-051).
CREATE FUNCTION agents.count_lookup(p_actor text, p_now timestamptz, p_limit bigint)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7325, hashtext(p_actor));
    INSERT INTO agents.lookup (actor_id, at) VALUES (p_actor, p_now);
    RETURN (SELECT count(*) <= p_limit FROM agents.lookup AS l
        WHERE l.actor_id = p_actor AND l.at > p_now - interval '1 hour');
END $$;

-- What the customer has already moved today, so that splitting does not stay below a limit.
CREATE FUNCTION agents.day_of_customer(p_customer text, p_kind text, p_date date) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(s.amount_minor), 0)::bigint FROM agents.cash_service AS s
    WHERE s.customer_id = p_customer AND s.business_date = p_date AND s.kind = p_kind
        AND s.state <> 'failed';
$$;

-- Records a quoted service; the limits of the assistant, of own deals and the wish of the
-- customer are decided here, one at a time for each outlet.
CREATE FUNCTION agents.prepare_service(p jsonb, p_now timestamptz)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p_quote text := (p->>'quote')::text;
    p_kind text := (p->>'kind')::text;
    p_outlet text := (p->>'outlet')::text;
    p_actor text := (p->>'actor')::text;
    p_customer text := (p->>'customer')::text;
    p_currency text := (p->>'currency')::text;
    p_amount bigint := (p->>'amount')::bigint;
    p_fee bigint := (p->>'fee')::bigint;
    p_tax bigint := (p->>'tax')::bigint;
    p_commission bigint := (p->>'commission')::bigint;
    p_commission_tax bigint := (p->>'commission_tax')::bigint;
    p_own boolean := (p->>'own')::boolean;
    p_own_limit bigint := (p->>'own_limit')::bigint;
    p_stranger boolean := (p->>'stranger')::boolean;
    p_identity boolean := (p->>'identity')::boolean;
    p_payer text := (p->>'payer')::text;
    p_offset bigint := (p->>'offset')::bigint;
    today date := agents.local_date(p_now, p_offset);
    agent text;
    helper agents.assistant;
    used bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7324, hashtext(p_outlet));
    SELECT o.agent_id INTO agent FROM agents.outlet AS o WHERE o.outlet_id = p_outlet;
    IF p_stranger AND EXISTS (SELECT FROM agents.stranger_deposit AS d
        WHERE d.party_id = p_customer AND NOT d.allowed) THEN
        RETURN 'WLT-2059';
    END IF;
    IF p_own OR p_customer = agent OR p_customer IS NOT DISTINCT FROM p_actor THEN
        SELECT coalesce(sum(s.amount_minor), 0) INTO used FROM agents.cash_service AS s
        WHERE s.customer_id = p_customer AND s.business_date = today AND s.own_deal
            AND s.state <> 'failed';
        IF p_amount > p_own_limit - used THEN
            RETURN 'WLT-2060';
        END IF;
    END IF;
    IF p_actor IS NOT NULL AND p_actor <> agent THEN
        SELECT a.* INTO helper FROM agents.assistant AS a
        WHERE a.outlet_id = p_outlet AND a.party_id = p_actor AND a.active;
        SELECT coalesce(sum(s.amount_minor), 0) INTO used FROM agents.cash_service AS s
        WHERE s.outlet_id = p_outlet AND s.actor_id = p_actor AND s.business_date = today
            AND s.state <> 'failed';
        IF helper.party_id IS NULL OR helper.currency <> p_currency
            OR p_amount > helper.limit_per_service OR p_amount > helper.limit_per_day - used THEN
            RETURN 'WLT-2062';
        END IF;
    END IF;
    INSERT INTO agents.cash_service (quote_id, kind, outlet_id, agent_id, actor_id, customer_id,
        currency, amount_minor, fee_minor, tax_minor, commission_minor, commission_tax_minor,
        own_deal, identity_needed, payer_ref, created_at, business_date)
    VALUES (p_quote, p_kind, p_outlet, agent, p_actor, p_customer, p_currency, p_amount, p_fee,
        p_tax, p_commission, p_commission_tax,
        p_own OR p_customer = agent OR p_customer IS NOT DISTINCT FROM p_actor, p_identity,
        p_payer, p_now, today)
    ON CONFLICT (quote_id) DO NOTHING;
    RETURN CASE WHEN FOUND THEN 'OK' ELSE 'CHANGED' END;
END $$;

-- What `movement` says about a quoted service. The same answer again changes nothing.
CREATE FUNCTION agents.service_ended(p_quote text, p_movement text, p_completed boolean,
    p_now timestamptz) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.cash_service;
BEGIN
    SELECT s.* INTO held FROM agents.cash_service AS s WHERE s.quote_id = p_quote FOR UPDATE;
    IF held.quote_id IS NULL OR held.state <> 'prepared' THEN
        RETURN false;
    END IF;
    IF NOT p_completed THEN
        UPDATE agents.cash_service SET state = 'failed', movement_id = p_movement
        WHERE quote_id = p_quote;
        RETURN true;
    END IF;
    UPDATE agents.cash_service SET state = 'completed', movement_id = p_movement,
        completed_at = p_now WHERE quote_id = p_quote;
    IF held.kind = 'cash_in' THEN
        INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor, movement_id)
        VALUES ((SELECT s.shift_id FROM agents.shift AS s WHERE s.outlet_id = held.outlet_id
                AND s.party_id = held.actor_id AND s.closed_at IS NULL),
            held.outlet_id, 'service_in', held.amount_minor, p_movement);
        PERFORM agents.errand('cash_in', p_quote, held.customer_id, p_now);
    END IF;
    RETURN true;
END $$;

GRANT EXECUTE ON FUNCTION agents.count_lookup(text, timestamptz, bigint),
    agents.day_of_customer(text, text, date),
    agents.prepare_service(jsonb, timestamptz),
    agents.service_ended(text, text, boolean, timestamptz)
    TO agents_write;
GRANT EXECUTE ON FUNCTION agents.day_of_customer(text, text, date) TO agents_read;
