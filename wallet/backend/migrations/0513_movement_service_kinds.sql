-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Cash from a machine with a code waits for a service as a payment of a partner does
-- (CRD-080 to CRD-086): the same guards hold for both, and only `cards` reports the cash.

CREATE FUNCTION movement.waits_for_service(p_type text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_type IN ('partner_payment', 'card_withdrawal');
$$;

DROP INDEX movement.movement_served;
CREATE INDEX movement_served ON movement.movement (created_ms, id)
    WHERE state = 'authorised' AND movement_type IN ('partner_payment', 'card_withdrawal');

CREATE OR REPLACE FUNCTION movement.put_service(
    p_quote uuid, p_module text, p_lifetime bigint, p_most integer)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote
        AND movement.waits_for_service(q.movement_type)
        AND (q.movement_type <> 'card_withdrawal' OR p_module IS NOT DISTINCT FROM 'cards')
        AND NOT EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = q.id);
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no service for this quote' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.service (quote_id, module, lifetime_ms, most_captures)
    VALUES (p_quote, p_module, p_lifetime, p_most);
END;
$$;

CREATE OR REPLACE FUNCTION movement.guard_service() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF movement.waits_for_service(NEW.movement_type)
        AND NOT EXISTS (SELECT FROM movement.service AS s WHERE s.quote_id = NEW.quote_id)
    THEN
        RAISE EXCEPTION 'no service for this movement' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION movement.guard_served() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_state record;
    captured bigint;
    closing boolean;
BEGIN
    IF NOT movement.waits_for_service(NEW.movement_type) OR NEW.state = OLD.state THEN
        RETURN NULL;
    END IF;
    SELECT x.state, x.hold_id INTO now_state FROM movement.movement AS x WHERE x.id = NEW.id;
    SELECT count(*) FILTER (WHERE NOT r.released), coalesce(bool_or(r.closing), false)
        INTO captured, closing
        FROM movement.report AS r
        JOIN movement.booked AS b ON b.movement_id = r.movement_id AND b.seq = r.seq
        WHERE r.movement_id = NEW.id;
    IF NEW.state IN ('dispatched', 'pending', 'failed')
        OR (NEW.state = 'expired' AND OLD.state = 'authorised')
        OR (NEW.state = 'completed' AND NOT (closing AND captured > 0))
        OR (NEW.state = 'cancelled' AND OLD.state = 'authorised'
            AND NOT (closing AND captured = 0))
        OR (now_state.state = 'authorised' AND now_state.hold_id IS NULL)
    THEN
        RAISE EXCEPTION 'the service does not allow this state' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;

REVOKE EXECUTE ON FUNCTION movement.waits_for_service(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.waits_for_service(text) TO movement_read, movement_write;
