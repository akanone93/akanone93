-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Bills, airtime and transfers that somebody pays in cash (AGT-081, AGT-082, W-0037): the float
-- pays, the drawer gets the amount with the charges, and whoever pays gets a receipt. Whoever
-- pays needs no wallet, so a service of these kinds may have no customer.

ALTER TABLE agents.cash_service
    DROP CONSTRAINT cash_service_kind_check,
    ALTER COLUMN customer_id DROP NOT NULL,
    ADD CONSTRAINT cash_service_kind_check
        CHECK (kind IN ('cash_in', 'cash_out', 'bill', 'airtime', 'claim_transfer')),
    ADD CONSTRAINT cash_service_customer
        CHECK (customer_id IS NOT NULL OR kind IN ('bill', 'airtime', 'claim_transfer')),
    -- The sender of a transfer is always recorded.
    ADD CONSTRAINT cash_service_sender CHECK (kind <> 'claim_transfer' OR payer_ref IS NOT NULL);

CREATE OR REPLACE FUNCTION agents.guard_service() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.quote_id, NEW.kind, NEW.outlet_id, NEW.agent_id, NEW.customer_id, NEW.currency,
            NEW.amount_minor, NEW.fee_minor, NEW.tax_minor, NEW.commission_minor,
            NEW.commission_tax_minor, NEW.own_deal, NEW.identity_needed, NEW.payer_ref)
        IS DISTINCT FROM (OLD.quote_id, OLD.kind, OLD.outlet_id, OLD.agent_id, OLD.customer_id,
            OLD.currency, OLD.amount_minor, OLD.fee_minor, OLD.tax_minor, OLD.commission_minor,
            OLD.commission_tax_minor, OLD.own_deal, OLD.identity_needed, OLD.payer_ref)
        OR (OLD.actor_id IS NOT NULL AND NEW.actor_id IS DISTINCT FROM OLD.actor_id)
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (OLD.state <> 'prepared' AND (NEW.state <> OLD.state
            OR NEW.movement_id IS DISTINCT FROM OLD.movement_id)) THEN
        RAISE EXCEPTION 'what was quoted and how it ended stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;

CREATE OR REPLACE FUNCTION agents.prepare_service(p jsonb, p_now timestamptz)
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
    -- Whoever pays may be nobody that is known: that is never an own deal.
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
    p_own := p_own OR p_customer IS NOT NULL
        AND (p_customer = agent OR p_customer IS NOT DISTINCT FROM p_actor);
    IF p_own THEN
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
        p_own, p_identity, p_payer, p_now, today)
    ON CONFLICT (quote_id) DO NOTHING;
    RETURN CASE WHEN FOUND THEN 'OK' ELSE 'CHANGED' END;
END $$;

-- The cash that was taken for a service, once, in the open shift of whoever served.
CREATE FUNCTION agents.cash_taken(held agents.cash_service, p_movement text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor, movement_id)
    VALUES ((SELECT s.shift_id FROM agents.shift AS s WHERE s.outlet_id = held.outlet_id
            AND s.party_id = held.actor_id AND s.closed_at IS NULL),
        held.outlet_id, 'service_in',
        held.amount_minor + CASE WHEN held.kind = 'cash_in' THEN 0
            ELSE held.fee_minor + held.tax_minor END,
        p_movement)
    ON CONFLICT (movement_id, kind) WHERE movement_id IS NOT NULL DO NOTHING;
END $$;

CREATE OR REPLACE FUNCTION agents.service_ended(p_quote text, p_movement text,
    p_completed boolean, p_now timestamptz) RETURNS boolean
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
        -- The float has the money again and the drawer still has the cash of the sender.
        IF held.movement_id IS NOT NULL THEN
            PERFORM agents.errand('closed_report',
                format('cash of transfer %s goes back to its sender', p_movement), '', p_now);
        END IF;
        RETURN true;
    END IF;
    UPDATE agents.cash_service SET state = 'completed', movement_id = p_movement,
        completed_at = p_now WHERE quote_id = p_quote;
    IF held.kind <> 'cash_out' THEN
        PERFORM agents.cash_taken(held, p_movement);
    END IF;
    IF held.kind = 'cash_in' THEN
        PERFORM agents.errand('cash_in', p_quote, held.customer_id, p_now);
    ELSIF held.kind IN ('bill', 'airtime') AND held.customer_id IS NOT NULL THEN
        PERFORM agents.errand('counter', p_quote, held.customer_id, p_now);
    END IF;
    RETURN true;
END $$;

-- A transfer waits for whoever claims it; the cash of the sender is in the drawer already.
CREATE FUNCTION agents.service_waits(p_quote text, p_movement text, p_now timestamptz)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.cash_service;
BEGIN
    SELECT s.* INTO held FROM agents.cash_service AS s WHERE s.quote_id = p_quote FOR UPDATE;
    IF held.quote_id IS NULL OR held.kind <> 'claim_transfer' OR held.state <> 'prepared'
        OR held.movement_id IS NOT NULL THEN
        RETURN false;
    END IF;
    UPDATE agents.cash_service SET movement_id = p_movement WHERE quote_id = p_quote;
    PERFORM agents.cash_taken(held, p_movement);
    IF held.customer_id IS NOT NULL THEN
        PERFORM agents.errand('counter', p_quote, held.customer_id, p_now);
    END IF;
    RETURN true;
END $$;

CREATE OR REPLACE FUNCTION agents.tell_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'failed' THEN
        IF NEW.customer_id IS NOT NULL THEN
            PERFORM agents.errand('failed', NEW.quote_id, NEW.customer_id, NEW.created_at);
        END IF;
        IF NEW.actor_id IS NOT NULL THEN
            PERFORM agents.errand('failed', NEW.quote_id, NEW.actor_id, NEW.created_at);
        END IF;
    ELSIF NEW.kind = 'cash_out' THEN
        PERFORM agents.errand('receipt', NEW.quote_id, NEW.customer_id, NEW.completed_at);
    END IF;
    RETURN NEW;
END $$;

-- Every service with cash that came in is told to whoever served (AGT-122).
DROP TRIGGER tell_actor ON agents.cash_service;
CREATE TRIGGER tell_actor AFTER UPDATE ON agents.cash_service FOR EACH ROW
    WHEN (OLD.state = 'prepared' AND NEW.state = 'completed' AND NEW.kind <> 'cash_out'
        AND NEW.actor_id IS NOT NULL)
    EXECUTE FUNCTION agents.tell_actor();

GRANT EXECUTE ON FUNCTION agents.cash_taken(agents.cash_service, text),
    agents.service_waits(text, text, timestamptz) TO agents_write;
