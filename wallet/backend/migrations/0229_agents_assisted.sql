-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Assisted services and registrations at an outlet (AGT-080, AGT-083, AGT-084).

-- One envelope is handed out once. The payer code is never kept: only that it was used.
CREATE TABLE agents.card_handout (
    cause_id uuid NOT NULL,
    envelope_number text PRIMARY KEY CHECK (length(envelope_number) BETWEEN 1 AND 100),
    handout_id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    actor_id text NOT NULL CHECK (actor_id ~ '^pty_[0-9a-z]{26}$'),
    customer_id text NOT NULL CHECK (customer_id ~ '^pty_[0-9a-z]{26}$'),
    at timestamptz NOT NULL,
    CHECK (actor_id <> customer_id)
);
SELECT kit.keep('agents.card_handout', 'history');

CREATE FUNCTION agents.tell_card() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM agents.errand('card', NEW.handout_id::text, NEW.customer_id, NEW.at);
    RETURN NEW;
END $$;
CREATE TRIGGER card_told AFTER INSERT ON agents.card_handout
    FOR EACH ROW EXECUTE FUNCTION agents.tell_card();

-- What supervision counts beside the services (AGT-110).
CREATE TABLE agents.signal (
    cause_id uuid NOT NULL,
    signal_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('code_ok', 'code_failed', 'distance', 'complaint')),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    at timestamptz NOT NULL
);
CREATE INDEX signal_by_time ON agents.signal (at, outlet_id, kind);
SELECT kit.keep('agents.signal', 'history');

-- One registration earns once: for each application and each customer (AGT-080). `refused`
-- marks a customer of the own numbers or a service that the outlet does not offer.
CREATE TABLE agents.registration (
    cause_id uuid NOT NULL,
    application_id text PRIMARY KEY CHECK (application_id ~ '^app_[0-9a-z]{26}$'),
    customer_id text NOT NULL UNIQUE CHECK (customer_id ~ '^pty_[0-9a-z]{26}$'),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    state text NOT NULL CHECK (state IN ('due', 'refused', 'credited')),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    CHECK ((state = 'credited') = (movement_id IS NOT NULL))
);
CREATE INDEX registration_due ON agents.registration (application_id) WHERE state = 'due';
SELECT kit.keep('agents.registration', 'state');

CREATE FUNCTION agents.guard_registration() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state = 'credited' OR (NEW.state = 'due' AND EXISTS (
            SELECT FROM agents.outlet AS o WHERE o.outlet_id = NEW.outlet_id
                AND (o.agent_id = NEW.customer_id OR EXISTS (SELECT FROM agents.assistant AS a
                    WHERE a.outlet_id = o.outlet_id AND a.party_id = NEW.customer_id
                        AND a.active)))) THEN
            RAISE EXCEPTION 'nobody earns on the own registration' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.customer_id <> OLD.customer_id OR NEW.outlet_id <> OLD.outlet_id
        OR NEW.application_id <> OLD.application_id
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) <> ('due', 'credited'))
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id) THEN
        RAISE EXCEPTION 'a registration earns once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_registration BEFORE INSERT OR UPDATE ON agents.registration
    FOR EACH ROW EXECUTE FUNCTION agents.guard_registration();

-- The credit that `movement` booked becomes one commission item, paid out with all other.
CREATE FUNCTION agents.registration_credited(p_application text, p_movement text,
    p_currency text, p_gross bigint, p_tax bigint, p_now timestamptz, p_offset bigint)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.registration;
BEGIN
    UPDATE agents.registration SET state = 'credited', movement_id = p_movement
    WHERE application_id = p_application AND state = 'due' RETURNING * INTO held;
    IF held.application_id IS NULL THEN
        RETURN false;
    END IF;
    INSERT INTO agents.commission (movement_id, receiver_id, outlet_id, currency, gross_minor,
        tax_minor, net_minor, earned_on)
    SELECT p_movement, o.agent_id, o.outlet_id, p_currency, p_gross, p_tax, p_gross - p_tax,
        agents.local_date(p_now, p_offset)
    FROM agents.outlet AS o WHERE o.outlet_id = held.outlet_id;
    RETURN true;
END $$;

GRANT EXECUTE ON FUNCTION agents.registration_credited(text, text, text, bigint, bigint,
    timestamptz, bigint) TO agents_write;
