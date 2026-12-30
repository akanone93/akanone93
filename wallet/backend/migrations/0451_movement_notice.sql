-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- MOV-091: a customer whose movement stays `pending` for longer than the settings say is told
-- once. The age is counted from the moment it left, by the clock of the engine.

CREATE TABLE movement.notice (
    movement_id uuid PRIMARY KEY REFERENCES movement.sent (movement_id),
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.notice', 'history');

-- True once: for a movement that is still pending at this age and was not told.
CREATE FUNCTION movement.tell_pending(p_movement uuid, p_age bigint, p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_age < 0 THEN
        RETURN false;
    END IF;
    PERFORM FROM movement.movement AS m JOIN movement.sent AS s ON s.movement_id = m.id
        WHERE m.id = p_movement AND m.state = 'pending' AND p_now - s.sent_ms > p_age
        FOR UPDATE OF m;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    INSERT INTO movement.notice (movement_id, at_ms) VALUES (p_movement, p_now)
        ON CONFLICT (movement_id) DO NOTHING;
    RETURN FOUND;
END;
$$;
REVOKE INSERT, UPDATE, DELETE ON movement.notice FROM movement_write;
REVOKE EXECUTE ON FUNCTION movement.tell_pending(uuid, bigint, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.tell_pending(uuid, bigint, bigint) TO movement_write;
