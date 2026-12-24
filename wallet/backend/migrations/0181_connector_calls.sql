-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The call log (connectors.md §2.3, §2.4). One row per intention: no instruction and no permit
-- stands in two calls, no movement has two calls with money that can still pay, and a call that
-- has left never returns to the queue except as §3.4 draws it. No content of a request is kept.

CREATE FUNCTION connector.at(ms bigint) RETURNS timestamptz
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_timestamp(ms::numeric / 1000);
$$;
GRANT EXECUTE ON FUNCTION connector.at(bigint) TO connector_write, connector_read;

CREATE FUNCTION connector.ms(p timestamptz) RETURNS bigint
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT round(extract(epoch FROM p) * 1000)::bigint;
$$;
GRANT EXECUTE ON FUNCTION connector.ms(timestamptz) TO connector_write, connector_read;

CREATE TABLE connector.call (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    connector_id text NOT NULL REFERENCES connector.registration,
    operation text NOT NULL,
    mode text NOT NULL CHECK (mode IN ('stored', 'direct')),
    request_key uuid NOT NULL,
    request_number bigint NOT NULL,
    owner text NOT NULL CHECK (owner <> ''),
    owner_ref text,
    movement_id text CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    subject text,
    value boolean NOT NULL,
    purpose text,
    instruction_id text UNIQUE,
    permit_id text UNIQUE,
    instruction_hash bytea CHECK (octet_length(instruction_hash) = 32),
    permit_hash bytea CHECK (octet_length(permit_hash) = 32),
    exit text,
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    state text NOT NULL CHECK (state IN ('waiting', 'sending', 'accepted', 'unknown', 'done',
        'refused', 'not_executed', 'given_up')),
    class text CHECK (class IN ('done', 'refused', 'accepted', 'not_sent', 'unknown', 'busy')),
    detail text,
    external_ref text CHECK (length(external_ref) <= 64),
    external_code text CHECK (length(external_code) <= 35),
    reason text,
    statement text CHECK (length(statement) <= 8192),
    send_before timestamptz,
    expected_by timestamptz,
    next_attempt_at timestamptz,
    next_enquiry_at timestamptz,
    finished_at timestamptz,
    handed_over_at timestamptz,
    result_evidence text
        CHECK (result_evidence IN ('answer', 'enquiry', 'callback', 'file', 'staff')),
    attempts integer NOT NULL DEFAULT 0,
    enquiries integer NOT NULL DEFAULT 0,
    hand_overs integer NOT NULL DEFAULT 0,
    first_sent_at timestamptz,
    last_sent_at timestamptz,
    was_accepted boolean NOT NULL DEFAULT false,
    contradiction text CHECK (contradiction IN ('done', 'refused')),
    contradiction_told boolean NOT NULL DEFAULT false,
    alerted boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL,
    UNIQUE (connector_id, request_key),
    UNIQUE (connector_id, request_number),
    -- Money leaves only as a stored call, with no purpose; every other request has one.
    CHECK (NOT value OR mode = 'stored'),
    CHECK (value = (purpose IS NULL)),
    CHECK (NOT value OR state IN ('waiting', 'not_executed')
        OR (instruction_id IS NOT NULL AND permit_id IS NOT NULL)),
    CHECK (mode = 'stored' OR state <> 'waiting'),
    CHECK ((state IN ('done', 'refused', 'not_executed', 'given_up')) = (finished_at IS NOT NULL)),
    CHECK (NOT value OR state <> 'given_up'),
    -- A result with money stands on the program's statement, or on evidence of staff (CNX-023).
    CHECK (NOT value OR state NOT IN ('done', 'refused') OR statement IS NOT NULL
        OR coalesce(result_evidence IN ('file', 'staff'), false))
);
CREATE UNIQUE INDEX call_movement ON connector.call (movement_id)
    WHERE value AND state IN ('waiting', 'sending', 'accepted', 'unknown', 'done');
CREATE INDEX call_waiting ON connector.call (next_attempt_at) WHERE state = 'waiting';
CREATE INDEX call_sending ON connector.call (last_sent_at) WHERE state = 'sending';
CREATE INDEX call_enquiry ON connector.call (next_enquiry_at) WHERE state IN ('accepted', 'unknown');
CREATE INDEX call_over ON connector.call (next_attempt_at)
    WHERE (finished_at IS NOT NULL AND handed_over_at IS NULL)
        OR (contradiction IS NOT NULL AND NOT contradiction_told);
CREATE INDEX call_listed ON connector.call (connector_id, created_at);

CREATE FUNCTION connector.guard_call() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('waiting', 'sending') THEN
            RAISE EXCEPTION 'a call begins waiting or sending' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.connector_id, NEW.operation, NEW.mode, NEW.request_key, NEW.request_number,
            NEW.owner, NEW.value, NEW.content_hash, NEW.send_before)
        IS DISTINCT FROM (OLD.id, OLD.connector_id, OLD.operation, OLD.mode, OLD.request_key,
            OLD.request_number, OLD.owner, OLD.value, OLD.content_hash, OLD.send_before)
        OR NEW.movement_id IS DISTINCT FROM OLD.movement_id
        OR (OLD.instruction_id IS NOT NULL
            AND (NEW.instruction_id, NEW.permit_id, NEW.instruction_hash, NEW.permit_hash)
            IS DISTINCT FROM
                (OLD.instruction_id, OLD.permit_id, OLD.instruction_hash, OLD.permit_hash)) THEN
        RAISE EXCEPTION 'what a call asks never changes' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
        ('waiting', 'sending'), ('waiting', 'not_executed'), ('sending', 'waiting'),
        ('sending', 'done'), ('sending', 'refused'), ('sending', 'accepted'),
        ('sending', 'unknown'), ('sending', 'not_executed'), ('accepted', 'done'),
        ('accepted', 'refused'), ('accepted', 'unknown'), ('accepted', 'given_up'),
        ('unknown', 'accepted'), ('unknown', 'done'), ('unknown', 'refused'),
        ('unknown', 'not_executed'), ('unknown', 'given_up')) THEN
        RAISE EXCEPTION 'this change of a call is not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON connector.call
    FOR EACH ROW EXECUTE FUNCTION connector.guard_call();
SELECT kit.keep('connector.call', 'state');

CREATE TABLE connector.attempt (
    cause_id uuid NOT NULL,
    -- The call, or for a reading an ID of its own.
    call_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    operation text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('request', 'enquiry', 'read', 'probe')),
    number integer NOT NULL CHECK (number > 0),
    purpose text,
    sent_at timestamptz NOT NULL,
    answered_at timestamptz,
    class text,
    detail text,
    external_code text CHECK (length(external_code) <= 35),
    failed boolean NOT NULL DEFAULT false,
    version text NOT NULL,
    document_id text NOT NULL,
    UNIQUE (call_id, kind, number)
);
CREATE INDEX attempt_counted ON connector.attempt (connector_id, operation, answered_at)
    WHERE answered_at IS NOT NULL;
SELECT kit.keep('connector.attempt', 'state');

-- The call as the interface shows it.
CREATE FUNCTION connector.call_json(p_id uuid, p_attempts boolean) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', c.id, 'connectorId', c.connector_id,
        'operation', c.operation, 'mode', 'CONNECTOR_CALL_MODE_' || upper(c.mode),
        'requestKey', c.request_key, 'requestNumber', c.request_number::text, 'owner', c.owner,
        'ownerRef', c.owner_ref, 'movementId', c.movement_id, 'subject', c.subject,
        'instructionId', c.instruction_id, 'permitId', c.permit_id,
        'contentHash', encode(c.content_hash, 'hex'),
        'state', 'CONNECTOR_CALL_STATE_' || upper(c.state),
        'class', 'CONNECTOR_ANSWER_CLASS_' || upper(c.class),
        'detail', 'CONNECTOR_DETAIL_' || upper(c.detail),
        'externalRef', c.external_ref, 'externalCode', c.external_code, 'reason', c.reason,
        'statement', translate(encode(convert_to(c.statement, 'UTF8'), 'base64'), E'\n', ''),
        'sendBefore', connector.instant(c.send_before),
        'expectedBy', connector.instant(c.expected_by),
        'nextEnquiryAt', connector.instant(c.next_enquiry_at),
        'finishedAt', connector.instant(c.finished_at),
        'handedOverAt', connector.instant(c.handed_over_at),
        'resultEvidence', 'CONNECTOR_EVIDENCE_' || upper(c.result_evidence),
        'attempts', CASE WHEN p_attempts THEN (SELECT coalesce(jsonb_agg(jsonb_strip_nulls(
                jsonb_build_object('kind', 'CONNECTOR_ATTEMPT_KIND_' || upper(a.kind),
                    'number', a.number, 'purpose', a.purpose,
                    'sentAt', connector.instant(a.sent_at),
                    'answeredAt', connector.instant(a.answered_at),
                    'class', 'CONNECTOR_ANSWER_CLASS_' || upper(a.class),
                    'detail', 'CONNECTOR_DETAIL_' || upper(a.detail),
                    'version', a.version, 'documentId', a.document_id))
                ORDER BY a.sent_at, a.number), '[]')
            FROM connector.attempt AS a WHERE a.call_id = c.id) END))::text
    FROM connector.call AS c WHERE c.id = p_id;
$$;
GRANT EXECUTE ON FUNCTION connector.call_json(uuid, boolean) TO connector_write, connector_read;
