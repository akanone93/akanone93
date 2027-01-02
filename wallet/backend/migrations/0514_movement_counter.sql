-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Services at the counter of an agent (AGT-050, AGT-060, AGT-081, AGT-082): the quote keeps the
-- outlet and the person who stood there, and the float of an agent moves with them only.

CREATE TABLE movement.counter (
    quote_id uuid NOT NULL REFERENCES movement.quote (id),
    receiving boolean NOT NULL,
    actor text NOT NULL CHECK (actor ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    agent text NOT NULL CHECK (agent ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    outlet_id text NOT NULL CHECK (outlet_id ~ '^agt_[0-9a-hjkmnp-tv-z]{26}$'),
    outlet_number text NOT NULL CHECK (char_length(outlet_number) BETWEEN 1 AND 40),
    outlet_name text NOT NULL CHECK (char_length(outlet_name) BETWEEN 1 AND 200),
    cause_id uuid NOT NULL,
    PRIMARY KEY (quote_id, receiving)
);
SELECT kit.keep('movement.counter', 'history');

-- The types that exist only at a counter.
CREATE FUNCTION movement.at_counter_only(p_type text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_type IN ('cash_in', 'cash_out', 'float_transfer');
$$;

CREATE FUNCTION movement.put_counter(
    p_quote uuid, p_receiving boolean, p_actor text, p_agent text, p_outlet text, p_number text,
    p_name text)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote
        AND (movement.at_counter_only(q.movement_type) OR q.movement_type IN
            ('bill_payment', 'prepaid_purchase', 'airtime_purchase', 'claim_transfer'))
        AND (NOT p_receiving OR q.movement_type = 'float_transfer')
        -- A customer takes cash out alone; whatever a float pays belongs to its agent.
        AND CASE WHEN p_receiving THEN q.destination_party = p_agent
            WHEN q.movement_type = 'cash_out' THEN q.party = p_actor
                AND q.destination_party = p_agent
            ELSE q.party = p_agent END
        AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no counter for this quote' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.counter
        (quote_id, receiving, actor, agent, outlet_id, outlet_number, outlet_name)
    VALUES (p_quote, p_receiving, p_actor, p_agent, p_outlet, p_number, p_name);
END;
$$;

CREATE FUNCTION movement.guard_counter() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF movement.at_counter_only(NEW.movement_type)
        AND (SELECT count(*) FROM movement.counter AS c WHERE c.quote_id = NEW.quote_id)
            <> (1 + (NEW.movement_type = 'float_transfer')::integer)
    THEN
        RAISE EXCEPTION 'no counter for this movement' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_counter BEFORE INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_counter();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER b_counter;

REVOKE INSERT, UPDATE, DELETE ON movement.counter FROM movement_write;
REVOKE EXECUTE ON FUNCTION movement.at_counter_only(text),
    movement.put_counter(uuid, boolean, text, text, text, text, text), movement.guard_counter() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.put_counter(uuid, boolean, text, text, text, text, text) TO movement_write;
GRANT EXECUTE ON FUNCTION movement.at_counter_only(text) TO movement_read, movement_write;
