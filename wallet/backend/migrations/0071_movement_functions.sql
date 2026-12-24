-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The only ways to change the tables of movements. Locks are taken in this order: the key of the
-- caller, the quote, the content of the payment; then the movement, before any counter, wallet
-- or account (kit order of modules).

-- p_ids: quote, session, source, destination. p_texts: type, party, device, channel, party of
-- the destination, currency, level, content. p_numbers: version, amount, received, total, fee,
-- tax, created, expires. The content is hashed and not kept.
CREATE FUNCTION movement.put_quote(
    p_ids uuid[], p_texts text[], p_numbers bigint[], p_codes text[], p_amounts bigint[],
    p_payers text[])
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.quote (id, movement_type, definition_version, party, session_id, device,
        channel, source, destination, destination_party, currency, amount, received, total, fee,
        tax, charge_codes, charge_amounts, charge_payers, approval_level, content_hash,
        created_ms, expires_ms)
    VALUES (p_ids[1], p_texts[1], p_numbers[1]::integer, p_texts[2], p_ids[2], p_texts[3],
        p_texts[4], p_ids[3], p_ids[4], p_texts[5], p_texts[6], p_numbers[2], p_numbers[3],
        p_numbers[4], p_numbers[5], p_numbers[6], p_codes, p_amounts, p_payers, p_texts[7],
        sha256(convert_to(p_texts[8], 'UTF8')), p_numbers[7], p_numbers[8]);
$$;

-- Stores a movement as `received`, or nothing (MOV-003, MOV-010 to MOV-012). Outcomes: stored,
-- known (the first movement of this key), reused (the key with other content), expired (quote
-- unknown, used, too old or of somebody else), approval (not of exactly this quote, too weak or
-- used before), duplicate.
CREATE FUNCTION movement.receive(
    p_id uuid, p_reference text, p_principal text, p_key uuid, p_quote uuid, p_confirm boolean,
    p_note uuid, p_party text, p_session uuid, p_device text, p_channel text, p_approval uuid,
    p_approved bytea, p_plus boolean, p_now bigint, p_window bigint,
    OUT outcome text, OUT movement_id uuid, OUT duplicate_ms bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    q movement.quote%ROWTYPE;
    known movement.movement%ROWTYPE;
    hash bytea := sha256(convert_to(p_quote::text || ':' || p_confirm::text || ':'
        || coalesce(p_note::text, ''), 'UTF8'));
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('movement.key:' || p_principal || ':'
        || p_key::text, 0));
    SELECT * INTO known FROM movement.movement AS m
        WHERE m.principal = p_principal AND m.idempotency_key = p_key;
    IF FOUND THEN
        outcome := CASE WHEN known.request_hash = hash THEN 'known' ELSE 'reused' END;
        movement_id := known.id;
        RETURN;
    END IF;
    SELECT * INTO q FROM movement.quote AS x WHERE x.id = p_quote FOR UPDATE;
    IF NOT FOUND OR q.party <> p_party OR q.session_id <> p_session OR q.device <> p_device
        OR q.channel <> p_channel OR q.expires_ms <= p_now
        OR EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = p_quote)
    THEN
        outcome := 'expired';
        RETURN;
    END IF;
    IF p_approved IS DISTINCT FROM q.content_hash
        OR (q.approval_level = 'approve_plus' AND p_plus IS NOT TRUE) OR p_approval IS NULL
        OR EXISTS (SELECT FROM movement.movement AS m WHERE m.approval_id = p_approval)
    THEN
        outcome := 'approval';
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended('movement.same:' || q.source::text || ':'
        || q.destination::text || ':' || q.amount::text, 0));
    SELECT max(m.created_ms) INTO duplicate_ms FROM movement.movement AS m
        WHERE m.source = q.source AND m.destination = q.destination AND m.amount = q.amount
            AND m.created_ms > p_now - p_window;
    IF duplicate_ms IS NOT NULL AND p_confirm IS NOT TRUE THEN
        outcome := 'duplicate';
        RETURN;
    END IF;
    INSERT INTO movement.movement (id, reference, movement_type, definition_version, state,
        principal, idempotency_key, request_hash, quote_id, party, device, channel, source,
        destination, destination_party, currency, amount, received, total, fee, tax,
        charge_codes, charge_amounts, charge_payers, approval_id, approval_hash, note_ref,
        created_ms)
    VALUES (p_id, p_reference, q.movement_type, q.definition_version, 'received', p_principal,
        p_key, hash, q.id, q.party, q.device, q.channel, q.source, q.destination,
        q.destination_party, q.currency, q.amount, q.received, q.total, q.fee, q.tax,
        q.charge_codes, q.charge_amounts, q.charge_payers, p_approval, q.content_hash, p_note,
        p_now);
    outcome := 'stored';
    movement_id := p_id;
END;
$$;

-- Holds the movement until the transaction ends, so that one task at a time works on it
-- (MOV-060), and tells its state.
CREATE FUNCTION movement.lock_movement(p_ids uuid[]) RETURNS SETOF text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.state FROM movement.movement AS m WHERE m.id = ANY (p_ids) ORDER BY m.id
        FOR UPDATE;
$$;

-- One change of state; false if the movement is not in the state that the caller has seen.
CREATE FUNCTION movement.step(p_id uuid, p_from text, p_to text, p_reason text, p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.movement AS m SET state = p_to, reason = p_reason,
        etag = m.etag + 1,
        final_ms = CASE WHEN p_to IN ('completed', 'refused', 'failed', 'cancelled', 'expired')
            THEN p_now END
        WHERE m.id = p_id AND m.state = p_from;
    RETURN FOUND;
END;
$$;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.permitted(text, text),
    movement.put_quote(uuid[], text[], bigint[], text[], bigint[], text[]),
    movement.receive(uuid, text, text, uuid, uuid, boolean, uuid, text, uuid, text, text, uuid,
        bytea, boolean, bigint, bigint),
    movement.lock_movement(uuid[]), movement.step(uuid, text, text, text, bigint)
    TO movement_write;
