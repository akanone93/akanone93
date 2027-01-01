-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- MOV-112 to MOV-114: until when money that is reserved may leave. The end is written with the
-- hold and never moved, nothing is sent after it, and what was not sent by then ends as
-- `failed`. What the guard has refused ends so at once.

ALTER TABLE movement.deadline ADD COLUMN send_until_ms bigint;
COMMENT ON COLUMN movement.deadline.send_until_ms IS
    'The last instant at which the request may leave; empty for a movement that a module serves.';

DROP FUNCTION movement.note_hold(uuid, uuid, bigint);
CREATE FUNCTION movement.note_hold(p_movement uuid, p_hold uuid, p_deadline bigint, p_until bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.movement AS m SET hold_id = p_hold, etag = m.etag + 1
        WHERE m.id = p_movement AND m.state = 'authorised' AND m.hold_id IS NULL;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    INSERT INTO movement.deadline (movement_id, deadline_ms, send_until_ms)
        VALUES (p_movement, p_deadline, p_until);
    RETURN true;
END;
$$;
REVOKE EXECUTE ON FUNCTION movement.note_hold(uuid, uuid, bigint, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.note_hold(uuid, uuid, bigint, bigint) TO movement_write;

-- No request is recorded after the end, and no permission outlives it, for every role.
CREATE FUNCTION movement.guard_send_window() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    until_ms bigint;
BEGIN
    SELECT d.send_until_ms INTO until_ms FROM movement.deadline AS d
        WHERE d.movement_id = NEW.movement_id;
    IF until_ms IS NULL OR NEW.sent_ms >= until_ms OR NEW.not_after_ms > until_ms THEN
        RAISE EXCEPTION 'the time for the sending has ended' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_send_window BEFORE INSERT ON movement.sent
    FOR EACH ROW EXECUTE FUNCTION movement.guard_send_window();
ALTER TABLE movement.sent ENABLE ALWAYS TRIGGER b_send_window;

-- "It could not be sent" is said only after the end, so no movement is given up early. One that
-- was authorised before this migration has no end and never leaves, so it may end at once.
CREATE FUNCTION movement.guard_unsent() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'authorised' AND NEW.state = 'failed' AND NEW.reason = 'WLT-1113'
        AND movement.leaves(NEW.movement_type)
        AND NOT EXISTS (SELECT FROM movement.deadline AS d
            WHERE d.movement_id = NEW.id AND coalesce(d.send_until_ms <= NEW.final_ms, true))
    THEN
        RAISE EXCEPTION 'the time for the sending has not ended' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER c_unsent BEFORE UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_unsent();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_unsent;
REVOKE EXECUTE ON FUNCTION movement.guard_send_window(), movement.guard_unsent() FROM PUBLIC;
