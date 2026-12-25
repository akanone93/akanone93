-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Changes of a goal check who asks again under the lock of the goal, since rights and lock are
-- asked outside before the transaction. At full age the control of a goal ends once.

CREATE FUNCTION savings.guard_control() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.controller_party IS DISTINCT FROM OLD.controller_party
        AND NEW.controller_party IS NOT NULL
    THEN
        RAISE EXCEPTION 'control of a goal only ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER goal_control BEFORE UPDATE ON savings.goal
    FOR EACH ROW EXECUTE FUNCTION savings.guard_control();

-- Whether this person may still change the goal; locks it.
CREATE FUNCTION savings.holds_goal(p_id uuid, p_actor uuid) RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT coalesce(g.controller_party, g.owner_party) = p_actor
            AND g.state <> 'closed'
        FROM savings.goal AS g WHERE g.id = p_id FOR UPDATE), false);
$$;

CREATE FUNCTION savings.ask_exit(p_id uuid, p_actor uuid, p_hours bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT savings.holds_goal(p_id, p_actor) THEN
        RETURN 'GONE';
    END IF;
    UPDATE savings.goal SET exit_requested_at = transaction_timestamp(),
        exit_allowed_at = transaction_timestamp() + make_interval(hours => p_hours::integer)
    WHERE id = p_id AND exit_requested_at IS NULL AND (lock_until IS NOT NULL OR lock_on_target);
    RETURN CASE WHEN FOUND THEN 'ASKED' ELSE 'SAME' END;
END;
$$;

CREATE FUNCTION savings.take_back_exit(p_id uuid, p_actor uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT savings.holds_goal(p_id, p_actor) THEN
        RETURN 'GONE';
    END IF;
    UPDATE savings.goal SET exit_requested_at = NULL, exit_allowed_at = NULL WHERE id = p_id;
    RETURN 'DONE';
END;
$$;

CREATE INDEX goal_controlled_owner ON savings.goal (owner_party)
    WHERE controller_party IS NOT NULL;

-- The holder is of full age: control and open requests of the guardian end, the lock stays.
CREATE FUNCTION savings.hand_over(p_holder uuid) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    moved bigint;
BEGIN
    UPDATE savings.goal SET controller_party = NULL, exit_requested_at = NULL,
        exit_allowed_at = NULL
    WHERE owner_party = p_holder AND controller_party IS NOT NULL AND state <> 'closed';
    GET DIAGNOSTICS moved = ROW_COUNT;
    RETURN moved;
END;
$$;

GRANT EXECUTE ON FUNCTION savings.ask_exit(uuid, uuid, bigint),
    savings.take_back_exit(uuid, uuid), savings.hand_over(uuid),
    savings.holds_goal(uuid, uuid) TO savings_write;
