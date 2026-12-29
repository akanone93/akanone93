-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a movement has reserved and counted follows its state: at every change of the row of a
-- movement, for every role, a movement that ends without money moved has its counters and its
-- money back, and an open one keeps both (MOV-022, MOV-029, MOV-040). A module writes only its
-- own schema (ARC-003): a hold or a counter that was ended behind the engine is found when the
-- movement takes its next step, which then stops, and staff are told.

CREATE UNIQUE INDEX movement_by_hold ON movement.movement (hold_id) WHERE hold_id IS NOT NULL;

CREATE FUNCTION movement.agrees(p_id uuid) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m record;
    counted text;
    held record;
BEGIN
    SELECT x.state, x.hold_id INTO m FROM movement.movement AS x WHERE x.id = p_id;
    IF NOT FOUND THEN
        RETURN true;
    END IF;
    SELECT r.state INTO counted FROM pricing.reservations AS r WHERE r.movement_id = p_id;
    SELECT h.state, h.released INTO held FROM ledger.hold AS h WHERE h.id = m.hold_id;
    RETURN NOT coalesce(
        (m.state IN ('failed', 'cancelled', 'expired', 'refused')
            AND (counted IN ('reserved', 'confirmed', 'returned') OR held.state = 'active'))
        OR (m.state IN ('authorised', 'dispatched', 'pending')
            AND (counted IS DISTINCT FROM 'reserved' AND counted IS NOT NULL
                OR m.hold_id IS NOT NULL
                    AND (held.state IS DISTINCT FROM 'active' OR held.released <> 0)))
        OR (m.state = 'completed'
            AND (counted IN ('reserved', 'released') OR held.state IN ('active', 'released'))),
        false);
END;
$$;

-- Asked before the next step of an open movement: false, and staff are told, if its money or
-- its counters are not as its state says.
CREATE FUNCTION movement.whole(p_id uuid, p_now bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.movement AS m WHERE m.id = p_id FOR UPDATE;
    IF movement.agrees(p_id) THEN
        RETURN true;
    END IF;
    PERFORM movement.raise_alert(p_id, 'behind', p_now);
    RETURN false;
END;
$$;

CREATE FUNCTION movement.guard_agrees() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT movement.agrees(NEW.id) THEN
        RAISE EXCEPTION 'money, counters and state of a movement do not agree'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER d_agrees AFTER UPDATE ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_agrees();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER d_agrees;

-- What the receiving side leaves to the institution, fixed with the quote of airtime: what was
-- quoted is what is booked.
CREATE TABLE movement.quote_discount (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    discount bigint NOT NULL CHECK (discount >= 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_discount', 'history');

CREATE FUNCTION movement.put_discount(p_quote uuid, p_discount bigint) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote
        AND q.movement_type = 'airtime_purchase' AND p_discount < q.amount
        AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no discount for this quote' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.quote_discount (quote_id, discount) VALUES (p_quote, p_discount);
END;
$$;

-- The reference of a prepaid purchase may be its token, which is personal data of the payer:
-- no role keeps it here.
CREATE FUNCTION movement.guard_token() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM movement.movement AS m
        WHERE m.id = NEW.movement_id AND m.movement_type = 'prepaid_purchase')
    THEN
        NEW.network_ref := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_token BEFORE INSERT ON movement.verdict
    FOR EACH ROW EXECUTE FUNCTION movement.guard_token();
ALTER TABLE movement.verdict ENABLE ALWAYS TRIGGER a_token;

REVOKE INSERT, UPDATE, DELETE ON movement.quote_discount FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.put_discount(uuid, bigint), movement.whole(uuid, bigint)
    TO movement_write;
