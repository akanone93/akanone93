-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a movement has reserved and counted follows its state, at the end of every transaction
-- and for every role: a movement that ends without money moved has its counters and its money
-- back, and an open one keeps both (MOV-022, MOV-029, MOV-040).

CREATE UNIQUE INDEX movement_by_hold ON movement.movement (hold_id) WHERE hold_id IS NOT NULL;

CREATE FUNCTION movement.check_agrees(p_id uuid) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m record;
    counted text;
    held record;
BEGIN
    SELECT x.state, x.hold_id INTO m FROM movement.movement AS x WHERE x.id = p_id;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    SELECT r.state INTO counted FROM pricing.reservations AS r WHERE r.movement_id = p_id;
    SELECT h.state, h.released INTO held FROM ledger.hold AS h WHERE h.id = m.hold_id;
    IF (m.state IN ('failed', 'cancelled', 'expired', 'refused')
            AND (counted IN ('reserved', 'confirmed', 'returned') OR held.state = 'active'))
        OR (m.state IN ('authorised', 'dispatched', 'pending')
            AND (counted IS DISTINCT FROM 'reserved' AND counted IS NOT NULL
                OR m.hold_id IS NOT NULL
                    AND (held.state IS DISTINCT FROM 'active' OR held.released <> 0)))
        OR (m.state = 'completed'
            AND (counted IN ('reserved', 'released') OR held.state IN ('active', 'released')))
    THEN
        RAISE EXCEPTION 'money, counters and state of a movement do not agree'
            USING ERRCODE = 'check_violation';
    END IF;
END;
$$;

CREATE FUNCTION movement.guard_agrees() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_SCHEMA = 'movement' THEN
        PERFORM movement.check_agrees(NEW.id);
    ELSIF TG_TABLE_SCHEMA = 'pricing' THEN
        PERFORM movement.check_agrees(NEW.movement_id);
    ELSE
        PERFORM movement.check_agrees(m.id) FROM movement.movement AS m WHERE m.hold_id = NEW.id;
    END IF;
    RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER d_agrees AFTER UPDATE ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_agrees();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER d_agrees;
CREATE CONSTRAINT TRIGGER movement_agrees AFTER UPDATE ON pricing.reservations
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_agrees();
ALTER TABLE pricing.reservations ENABLE ALWAYS TRIGGER movement_agrees;
CREATE CONSTRAINT TRIGGER movement_agrees AFTER UPDATE ON ledger.hold
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_agrees();
ALTER TABLE ledger.hold ENABLE ALWAYS TRIGGER movement_agrees;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
