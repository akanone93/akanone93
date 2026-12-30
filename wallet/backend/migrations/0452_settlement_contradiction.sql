-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The engine of movements says that an external system contradicts a final state (MOV-026).
-- One exception for each movement, however often it is said, also after people have decided.

CREATE FUNCTION settlement.contradicted(request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c settlement.crossing;
    e settlement.exception;
    told jsonb;
BEGIN
    e.subject := 'contradiction/' || (request->>'movementId');
    PERFORM pg_advisory_xact_lock(7371, hashtext(e.subject));
    IF EXISTS (SELECT FROM settlement.exception AS x WHERE x.movement_id = request->>'movementId'
        AND x.subject = e.subject) THEN
        RETURN QUERY SELECT NULL::jsonb, '[]'::jsonb;
        RETURN;
    END IF;
    SELECT x.* INTO c FROM settlement.crossing AS x WHERE x.source = request->>'source'
        AND x.movement_id = request->>'movementId' ORDER BY x.row_id LIMIT 1;
    e.kind := 'contradicts_final'; e.source := request->>'source';
    e.business_date := (request->>'businessDate')::date;
    e.amount := (request->>'amount')::bigint; e.currency := request->>'currency';
    e.movement_id := request->>'movementId'; e.crossing_row := c.row_id;
    e.account_id := c.account_id; e.counterparty := c.counterparty;
    -- The customer has paid, and the outside says that nothing was carried out.
    e.customer_charged := NOT (request->>'carriedOut')::boolean;
    told := settlement.open_exception(e, given);
    PERFORM settlement.send('alert', e.subject, jsonb_build_object(
        'exceptionId', told->0->>'subject', 'reason', 'contradicts_final', 'highest', false),
        (given->>'at')::timestamptz);
    RETURN QUERY SELECT NULL::jsonb, told;
END $$;
GRANT EXECUTE ON FUNCTION settlement.contradicted(jsonb, jsonb) TO settlement_write;

CREATE OR REPLACE FUNCTION settlement.change(name text, request jsonb, given jsonb,
    OUT answer text, OUT events text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a jsonb;
    e jsonb;
BEGIN
    IF name <> ALL (ARRAY['batch_differs', 'take_statement', 'start_run', 'take_crossings',
        'next_step', 'sign_payment', 'sign_booking', 'take_item', 'resolve', 'note_posting',
        'note_position', 'propose', 'remind', 'errand_done', 'contradicted']) THEN
        RAISE EXCEPTION 'no such change' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT x.answer, x.events FROM settlement.%I($1, $2) AS x', name)
        INTO a, e USING request, given;
    answer := a::text;
    events := e::text;
END $$;
