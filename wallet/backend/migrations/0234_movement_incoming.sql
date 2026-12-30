-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Money received: one movement for each reference of a network (MOV-030 to MOV-034).

ALTER TABLE movement.quote DROP CONSTRAINT quote_channel_check,
    ADD CONSTRAINT quote_channel_check CHECK (channel IN ('app', 'system', 'network'));

CREATE TABLE movement.incoming (
    movement_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    connector text NOT NULL CHECK (connector ~ '^[a-z0-9_.-]{1,40}$'),
    network_ref text NOT NULL CHECK (network_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    receiver_hash bytea NOT NULL CHECK (octet_length(receiver_hash) = 32),
    statement_hash bytea NOT NULL UNIQUE CHECK (octet_length(statement_hash) = 32),
    decision text CHECK (decision IN ('credit', 'suspense', 'unclaimed', 'rejected')),
    why text CHECK (why IN ('receiver', 'closed', 'blocked', 'type', 'screening', 'limit')),
    cause_id uuid NOT NULL,
    CONSTRAINT incoming_why CHECK (why IS NULL OR decision IS DISTINCT FROM 'credit')
);
SELECT kit.keep('movement.incoming', 'state');
-- A reference in another spelling is the same reference.
CREATE UNIQUE INDEX incoming_once ON movement.incoming (connector, lower(network_ref));

-- A second report with other facts. It is kept and never booked.
CREATE TABLE movement.incoming_conflict (
    movement_id uuid NOT NULL REFERENCES movement.incoming (movement_id),
    statement_hash bytea NOT NULL CHECK (octet_length(statement_hash) = 32),
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, statement_hash)
);
SELECT kit.keep('movement.incoming_conflict', 'history');

CREATE FUNCTION movement.receive_payment(
    p_id uuid, p_source uuid, p_destination uuid, p_reference text, p_type text,
    p_connector text, p_ref text, p_to text, p_party text, p_currency text,
    p_amount bigint, p_signed text, p_now bigint,
    OUT outcome text, OUT movement_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_receiver bytea := sha256(convert_to(p_to, 'UTF8'));
    v_statement bytea := sha256(convert_to(p_signed, 'UTF8'));
BEGIN
    IF p_type NOT IN ('instant_in', 'remit_in', 'bank_transfer_in', 'return') THEN
        RAISE EXCEPTION 'not an incoming type' USING ERRCODE = 'check_violation';
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended('movement.incoming:' || p_connector || ':'
        || lower(p_ref), 0));
    SELECT i.movement_id,
            CASE WHEN i.receiver_hash = v_receiver AND m.currency = p_currency
                AND m.amount = p_amount AND m.movement_type = p_type
            THEN 'known' ELSE 'conflict' END
        INTO movement_id, outcome
        FROM movement.incoming AS i JOIN movement.movement AS m ON m.id = i.movement_id
        WHERE i.connector = p_connector AND lower(i.network_ref) = lower(p_ref);
    IF FOUND THEN
        IF outcome = 'conflict' THEN
            INSERT INTO movement.incoming_conflict (movement_id, statement_hash, at_ms)
                VALUES (movement_id, v_statement, p_now) ON CONFLICT DO NOTHING;
        END IF;
        RETURN;
    END IF;
    INSERT INTO movement.quote (id, movement_type, definition_version, party, session_id,
        device, channel, source, destination, destination_party, currency, amount, received,
        total, fee, tax, charge_codes, charge_amounts, charge_payers, approval_level,
        content_hash, created_ms, expires_ms)
    VALUES (p_source, p_type, 1, p_party, p_id, 'connectors', 'network', p_source,
        p_destination, p_party, p_currency, p_amount, p_amount, p_amount, 0, 0, '{}', '{}', '{}',
        'approve', v_statement, p_now, p_now + 1);
    INSERT INTO movement.movement (id, reference, movement_type, definition_version, state,
        principal, idempotency_key, request_hash, quote_id, party, device, channel, source,
        destination, destination_party, currency, amount, received, total, fee, tax,
        charge_codes, charge_amounts, charge_payers, approval_id, approval_hash, created_ms)
    VALUES (p_id, p_reference, p_type, 1, 'received', 'connector:' || p_connector, p_id,
        v_statement, p_source, p_party, 'connectors', 'network', p_source, p_destination,
        p_party, p_currency, p_amount, p_amount, p_amount, 0, 0, '{}', '{}', '{}', p_id,
        v_statement, p_now);
    INSERT INTO movement.incoming (movement_id, connector, network_ref, receiver_hash,
        statement_hash)
    VALUES (p_id, p_connector, p_ref, v_receiver, v_statement);
    movement_id := p_id;
    outcome := 'stored';
END;
$$;

-- What shall happen with the money. Only while nothing is booked.
CREATE FUNCTION movement.decide_incoming(p_id uuid, p_decision text, p_why text)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.incoming AS i SET decision = p_decision, why = p_why
        FROM movement.movement AS m
        WHERE i.movement_id = p_id AND m.id = p_id AND m.state IN ('received', 'checking');
    RETURN FOUND;
END;
$$;

-- Money received has nobody who confirmed it. Only a movement of a stored reference is excused,
-- never one by its channel alone.
CREATE OR REPLACE FUNCTION movement.guard_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'authorised' AND OLD.state <> 'authorised'
        AND NOT EXISTS (SELECT FROM movement.incoming AS i WHERE i.movement_id = NEW.id)
        AND movement.ended_of(NEW.id) IS NOT NULL
    THEN
        RAISE EXCEPTION 'a confirmer has ended, or it is not known'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.incoming, movement.incoming_conflict
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.receive_payment(uuid, uuid, uuid, text, text, text, text, text, text, text,
        bigint, text, bigint),
    movement.decide_incoming(uuid, text, text)
    TO movement_write;
