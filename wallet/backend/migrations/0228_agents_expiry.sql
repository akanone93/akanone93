-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A request that reaches its expiry becomes `expired` also after one side confirmed cash; who
-- confirmed what goes to `agent_review`, so that the trace stays (AGT-041).

CREATE OR REPLACE FUNCTION agents.guard_rebalance() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'a request begins open' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.outlet_id <> OLD.outlet_id OR NEW.kind <> OLD.kind
        OR NEW.amount_minor <> OLD.amount_minor OR NEW.currency <> OLD.currency
        OR OLD.state IN ('done', 'cancelled', 'expired')
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        -- What a side has said is never taken back.
        OR (OLD.requester_confirmed AND NOT NEW.requester_confirmed)
        OR (OLD.helper_confirmed AND NOT NEW.helper_confirmed)
        OR (OLD.state <> 'open' AND NEW.state <> 'open'
            AND NEW.helper_outlet_id IS DISTINCT FROM OLD.helper_outlet_id)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('open', 'accepted'), ('accepted', 'open'), ('accepted', 'on_the_way'),
            ('accepted', 'done'), ('on_the_way', 'done'), ('open', 'cancelled'),
            ('accepted', 'cancelled'), ('open', 'expired'), ('accepted', 'expired'),
            ('on_the_way', 'expired'), ('on_the_way', 'cancelled'))) THEN
        RAISE EXCEPTION 'this change of a request is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;

-- The item for `agent_review`, where cash was said to move or a transfer was prepared.
CREATE FUNCTION agents.rebalance_trace(r agents.rebalance, p_what text, p_now timestamptz)
RETURNS void LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT agents.errand('rb_trace', format(
        'rebalance %s %s: requester %s confirmed=%s, helper %s confirmed=%s, transfer=%s',
        r.request_id, p_what, r.outlet_id, r.requester_confirmed,
        coalesce(r.helper_outlet_id, 'none'), r.helper_confirmed, r.quote_id IS NOT NULL),
        '', p_now)
    WHERE r.requester_confirmed OR r.helper_confirmed OR r.quote_id IS NOT NULL;
$$;

CREATE OR REPLACE FUNCTION agents.rebalance_end(p_now timestamptz, p_page bigint) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    due record;
    ended agents.rebalance;
    done bigint := 0;
BEGIN
    FOR due IN
        SELECT r.request_id, (a.state <> 'active' OR o.state = 'suspended') AS gone
        FROM agents.rebalance AS r
        JOIN agents.outlet AS o ON o.outlet_id = r.outlet_id
        JOIN agents.agent AS a ON a.row_id = o.agent_row
        WHERE r.state IN ('open', 'accepted', 'on_the_way') AND r.movement_id IS NULL
            AND (a.state <> 'active' OR o.state = 'suspended' OR r.expires_at <= p_now)
        ORDER BY r.expires_at LIMIT p_page FOR UPDATE OF r SKIP LOCKED
    LOOP
        UPDATE agents.rebalance
        SET state = CASE WHEN due.gone THEN 'cancelled' ELSE 'expired' END
        WHERE request_id = due.request_id RETURNING * INTO ended;
        PERFORM agents.errand('rb_ended', ended.request_id::text, o.agent_id, p_now)
        FROM agents.outlet AS o WHERE o.outlet_id = ended.helper_outlet_id;
        PERFORM agents.rebalance_trace(ended, ended.state, p_now);
        done := done + 1;
    END LOOP;
    RETURN done;
END $$;

-- A movement that completes after the end of its request is seen by staff.
CREATE OR REPLACE FUNCTION agents.rebalance_moved(p_quote text, p_movement text) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.rebalance;
BEGIN
    SELECT r.* INTO held FROM agents.rebalance AS r WHERE r.quote_id = p_quote FOR UPDATE;
    IF held.request_id IS NULL OR held.movement_id IS NOT NULL THEN
        RETURN 0;
    ELSIF held.state IN ('cancelled', 'expired') THEN
        PERFORM agents.rebalance_trace(held, 'moved ' || p_movement || ' after the end',
            transaction_timestamp());
        RETURN 0;
    ELSIF held.state NOT IN ('accepted', 'on_the_way') THEN
        RETURN 0;
    END IF;
    UPDATE agents.rebalance SET movement_id = p_movement,
        state = CASE WHEN requester_confirmed AND helper_confirmed THEN 'done' ELSE state END
    WHERE request_id = held.request_id;
    RETURN 1;
END $$;

GRANT EXECUTE ON FUNCTION agents.rebalance_trace(agents.rebalance, text, timestamptz)
    TO agents_write;
