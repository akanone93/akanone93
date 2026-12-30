-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Money sent abroad (movements of the type remit_out): it leaves like money sent out, and what
-- the partner is asked and must confirm is the amount in the currency of the receiver.

CREATE OR REPLACE FUNCTION movement.leaves(p_type text) RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_type IN ('bank_transfer_out', 'instant_out', 'bill_payment', 'airtime_purchase',
        'prepaid_purchase', 'remit_out');
$$;

CREATE OR REPLACE FUNCTION movement.send(p_ids uuid[], p_connector text, p_why text, p_numbers bigint[])
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
BEGIN
    SELECT * INTO m FROM movement.movement AS x WHERE x.id = p_ids[1] FOR UPDATE;
    IF m.state IS DISTINCT FROM 'authorised' OR m.hold_id IS NULL
        OR NOT movement.leaves(m.movement_type)
        OR EXISTS (SELECT FROM movement.sent AS s WHERE s.movement_id = m.id)
    THEN
        RETURN false;
    END IF;
    INSERT INTO movement.sent (movement_id, connector, route_reason, request_key,
        instruction_id, permit_id, currency, amount, not_after_ms, sent_ms, not_found_after_ms,
        kept_for_ms)
    SELECT m.id, p_connector, p_why, p_ids[2], p_ids[3], p_ids[4],
        coalesce(e.currency, m.currency), coalesce(e.received, m.received),
        p_numbers[1], p_numbers[2], p_numbers[3], p_numbers[4]
    FROM (SELECT) AS one LEFT JOIN movement.exchange_quote AS e ON e.quote_id = m.quote_id;
    INSERT INTO movement.enquiry (movement_id, next_ms) VALUES (m.id, p_numbers[5]);
    RETURN movement.step(m.id, 'authorised', 'dispatched', NULL, p_numbers[2]);
END;
$$;
