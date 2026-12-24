-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Consents, acceptance of terms and privacy requests (consent.md). What a record says never
-- changes and a state never goes back: the database holds that, whoever writes.

SELECT kit.add_module('consent');
SELECT kit.add_part('consent', '{consent}', '{}');

CREATE FUNCTION consent.instant(p timestamptz) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_char(p AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
$$;

CREATE TABLE consent.record (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^cns_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    given_by text NOT NULL CHECK (given_by ~ '^pty_[0-9a-z]{26}$'),
    purpose text NOT NULL CHECK (purpose IN ('terms', 'privacy_notice', 'marketing',
        'contacts_matching', 'bureau_request', 'partner_share', 'insights',
        'credit_assessment', 'location', 'biometric_check')),
    kind text NOT NULL GENERATED ALWAYS AS (CASE WHEN purpose IN ('terms', 'privacy_notice')
        THEN 'acceptance' ELSE 'consent' END) STORED,
    text_id text NOT NULL CHECK (text_id <> ''),
    text_version text NOT NULL CHECK (text_version <> ''),
    language text NOT NULL CHECK (language <> ''),
    method text NOT NULL CHECK (method IN ('approval', 'tick', 'agent_assisted')),
    proof bytea,
    proof_hash bytea UNIQUE,
    approval_id text UNIQUE,
    agent_id text,
    channel text NOT NULL CHECK (channel <> ''),
    device_id text,
    receiver text NOT NULL,
    scope text[] NOT NULL,
    given_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    expires_at timestamptz,
    state text NOT NULL DEFAULT 'given'
        CHECK (state IN ('given', 'withdrawn', 'expired', 'replaced')),
    ended_at timestamptz,
    end_reason text,
    last_used_at timestamptz,
    CHECK ((state = 'given') = (ended_at IS NULL)),
    CHECK (method <> 'approval' OR approval_id IS NOT NULL),
    CHECK (method <> 'agent_assisted' OR (agent_id IS NOT NULL AND proof_hash IS NOT NULL)),
    CHECK ((purpose IN ('bureau_request', 'partner_share', 'biometric_check')) = (receiver <> ''))
);
-- Never two in `given` for one person, purpose and receiver (CNS-011); also the index of Check.
CREATE UNIQUE INDEX record_given ON consent.record (party_id, purpose, receiver)
    WHERE state = 'given';
CREATE INDEX record_party ON consent.record (party_id, id);
CREATE INDEX record_receiver ON consent.record (receiver) WHERE state = 'given';
CREATE INDEX record_expiry ON consent.record (expires_at) WHERE state = 'given';
SELECT kit.keep('consent.record', 'state');

CREATE FUNCTION consent.guard_record() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'given' OR NEW.last_used_at IS NOT NULL
            OR abs(extract(epoch FROM NEW.given_at - clock_timestamp())) > 60 THEN
            RAISE EXCEPTION 'a record begins given, now' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (to_jsonb(NEW) - ARRAY['state', 'ended_at', 'end_reason', 'last_used_at', 'kind', 'cause_id'])
        <> (to_jsonb(OLD) - ARRAY['state', 'ended_at', 'end_reason', 'last_used_at', 'kind', 'cause_id'])
        OR (OLD.state <> 'given'
            AND (NEW.state, NEW.ended_at, NEW.end_reason)
                IS DISTINCT FROM (OLD.state, OLD.ended_at, OLD.end_reason)) THEN
        RAISE EXCEPTION 'a record keeps what it says' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.record
    FOR EACH ROW EXECUTE FUNCTION consent.guard_record();

CREATE FUNCTION consent.record_json(r consent.record) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', r.id, 'partyId', r.party_id,
        'givenBy', r.given_by, 'kind', 'CONSENT_KIND_' || upper(r.kind),
        'purpose', 'CONSENT_PURPOSE_' || upper(r.purpose), 'textId', r.text_id,
        'textVersion', r.text_version, 'language', r.language,
        'method', 'CONSENT_METHOD_' || upper(r.method), 'channel', r.channel,
        'deviceId', r.device_id, 'receiver', nullif(r.receiver, ''), 'scope', to_jsonb(r.scope),
        'givenAt', consent.instant(r.given_at), 'expiresAt', consent.instant(r.expires_at),
        'state', 'CONSENT_STATE_' || upper(CASE WHEN r.state = 'given'
            AND r.expires_at <= clock_timestamp() THEN 'expired' ELSE r.state END),
        'endedAt', consent.instant(r.ended_at), 'endReason', r.end_reason,
        'lastUsedAt', consent.instant(r.last_used_at)))::text;
$$;

-- A terms version that must be seen or accepted (consent.md §2.2).
CREATE TABLE consent.terms (
    cause_id uuid NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('terms', 'privacy_notice')),
    text_id text NOT NULL,
    text_version text NOT NULL,
    mode text NOT NULL CHECK (mode IN ('notice', 'must_accept')),
    effective_from timestamptz NOT NULL,
    accept_by timestamptz,
    PRIMARY KEY (purpose, text_id, text_version),
    CHECK ((mode = 'must_accept') = (accept_by IS NOT NULL))
);
SELECT kit.keep('consent.terms', 'history');

CREATE TABLE consent.use_attempt (
    cause_id uuid NOT NULL,
    record_id text NOT NULL REFERENCES consent.record,
    used_at timestamptz NOT NULL,
    recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (record_id, used_at)
);
SELECT kit.keep('consent.use_attempt', 'history');

-- Purposes that an accepted restriction or objection closes (CNS-049). Uses by contract cannot
-- be closed.
CREATE TABLE consent.restriction (
    cause_id uuid NOT NULL,
    party_id text NOT NULL,
    purpose text NOT NULL CHECK (purpose NOT IN ('terms', 'privacy_notice')),
    request_id uuid NOT NULL,
    PRIMARY KEY (party_id, purpose, request_id)
);
SELECT kit.keep('consent.restriction', 'history');

CREATE FUNCTION consent.expire(p_party text, p_purpose text, p_receiver text)
RETURNS SETOF consent.record
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.record SET state = 'expired', ended_at = expires_at, end_reason = 'expired'
    WHERE party_id = p_party AND purpose = p_purpose AND receiver = p_receiver
        AND state = 'given' AND expires_at <= clock_timestamp()
    RETURNING *;
$$;

-- Records due for expiry, ended in the order of their IDs.
CREATE FUNCTION consent.expire_due(p_limit integer) RETURNS SETOF text
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.record AS r
    SET state = 'expired', ended_at = r.expires_at, end_reason = 'expired'
    WHERE r.id IN (SELECT d.id FROM consent.record AS d
        WHERE d.state = 'given' AND d.expires_at <= clock_timestamp()
        ORDER BY d.id LIMIT p_limit FOR UPDATE SKIP LOCKED)
    RETURNING consent.record_json(r.*);
$$;

CREATE FUNCTION consent.give(
    p_id text, p_party text, p_given_by text, p_purpose text, p_text_id text, p_version text,
    p_language text, p_method text, p_proof bytea, p_proof_hash bytea, p_ref text, p_channel text, p_device text, p_receiver text, p_scope text[],
    p_lifetime_ms bigint,
    OUT outcome text, OUT record text, OUT expired text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := date_trunc('milliseconds', clock_timestamp());
    old consent.record;
    made consent.record;
    gone consent.record;
BEGIN
    PERFORM pg_advisory_xact_lock(7380,
        hashtext(p_party || ' ' || p_purpose || ' ' || p_receiver));
    SELECT * INTO gone FROM consent.expire(p_party, p_purpose, p_receiver);
    IF gone.id IS NOT NULL THEN
        expired := consent.record_json(gone);
    END IF;
    SELECT * INTO old FROM consent.record AS r WHERE r.party_id = p_party
        AND r.purpose = p_purpose AND r.receiver = p_receiver AND r.state = 'given' FOR UPDATE;
    IF old.id IS NOT NULL AND (old.given_by, old.text_id, old.text_version, old.language,
            old.method, old.scope)
        = (p_given_by, p_text_id, p_version, p_language, p_method, p_scope) THEN
        outcome := 'SAME';
        record := consent.record_json(old);
        RETURN;
    END IF;
    IF EXISTS (SELECT FROM consent.record AS r
        WHERE (p_method = 'approval' AND r.approval_id = p_ref) OR r.proof_hash = p_proof_hash) THEN
        outcome := 'USED';
        RETURN;
    END IF;
    UPDATE consent.record AS r SET state = 'replaced', ended_at = now_at, end_reason = 'replaced'
    WHERE r.id = old.id;
    INSERT INTO consent.record (id, party_id, given_by, purpose, text_id, text_version,
        language, method, proof, proof_hash, approval_id, agent_id, channel, device_id,
        receiver, scope, given_at, expires_at)
    VALUES (p_id, p_party, p_given_by, p_purpose, p_text_id, p_version, p_language, p_method,
        p_proof, p_proof_hash,
        CASE p_method WHEN 'approval' THEN p_ref END,
        CASE p_method WHEN 'agent_assisted' THEN p_ref END, p_channel, p_device, p_receiver, p_scope,
        now_at, now_at + p_lifetime_ms * interval '1 millisecond')
    RETURNING * INTO made;
    outcome := 'NEW';
    record := consent.record_json(made);
END;
$$;

-- Ends one record of one of these parties. NOT_FOUND also where it is somebody else's.
CREATE FUNCTION consent.withdraw(
    p_id text, p_parties text[], p_reason text, OUT outcome text, OUT record text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    old consent.record;
BEGIN
    SELECT * INTO old FROM consent.record AS r WHERE r.id = p_id
        AND (p_parties IS NULL OR r.party_id = ANY (p_parties)) FOR UPDATE;
    IF old.id IS NULL THEN
        outcome := 'NOT_FOUND';
    ELSIF old.kind = 'acceptance' THEN
        outcome := 'ACCEPTANCE';
    ELSIF old.state <> 'given' THEN
        outcome := 'ENDED';
        record := consent.record_json(old);
    ELSE
        UPDATE consent.record AS r SET state = 'withdrawn', end_reason = p_reason,
            ended_at = date_trunc('milliseconds', clock_timestamp())
        WHERE r.id = p_id RETURNING * INTO old;
        outcome := 'DONE';
        record := consent.record_json(old);
    END IF;
END;
$$;

-- CNS-025: every record of this receiver ends.
CREATE FUNCTION consent.end_receiver(p_receiver text) RETURNS SETOF text
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.record AS r SET state = 'withdrawn', end_reason = 'partner_removed',
        ended_at = date_trunc('milliseconds', clock_timestamp())
    WHERE r.id IN (SELECT d.id FROM consent.record AS d
        WHERE d.receiver = p_receiver AND d.state = 'given' ORDER BY d.id FOR UPDATE)
    RETURNING consent.record_json(r.*);
$$;

-- Privacy requests (consent.md §2.3, §3.2).
CREATE TABLE consent.request (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    requested_by text NOT NULL,
    type text NOT NULL CHECK (type IN
        ('copy', 'correction', 'deletion', 'restriction', 'objection', 'portability')),
    details bytea,
    purposes text[] NOT NULL,
    state text NOT NULL CHECK (state IN
        ('received', 'identity_confirmed', 'running', 'waiting', 'finished', 'refused')),
    state_since timestamptz NOT NULL,
    received_at timestamptz NOT NULL,
    deadline_at timestamptz NOT NULL CHECK (deadline_at > received_at),
    refusal_code text,
    reason bytea,
    reason_code text,
    file_ref text,
    file_expires_at timestamptz,
    file_deleted boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1,
    CHECK (state <> 'refused' OR refusal_code IS NOT NULL),
    CHECK (file_ref IS NULL OR (state = 'finished' AND file_expires_at IS NOT NULL))
);
CREATE UNIQUE INDEX request_open ON consent.request (party_id, type)
    WHERE state NOT IN ('finished', 'refused');
CREATE INDEX request_party ON consent.request (party_id, id);
CREATE INDEX request_unconfirmed ON consent.request (received_at) WHERE state = 'received';
CREATE INDEX request_files ON consent.request (file_expires_at)
    WHERE file_expires_at IS NOT NULL AND NOT file_deleted;
SELECT kit.keep('consent.request', 'state');

CREATE FUNCTION consent.guard_request() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('received', 'identity_confirmed') THEN
            RAISE EXCEPTION 'a request has not run yet' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.id, NEW.party_id, NEW.requested_by, NEW.type, NEW.purposes, NEW.details,
            NEW.received_at, NEW.deadline_at)
        IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.requested_by, OLD.type, OLD.purposes,
            OLD.details, OLD.received_at, OLD.deadline_at)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('received', 'identity_confirmed'), ('received', 'refused'),
            ('identity_confirmed', 'running'), ('identity_confirmed', 'refused'),
            ('running', 'waiting'), ('running', 'finished'), ('running', 'refused'),
            ('waiting', 'running'), ('waiting', 'refused')))
        OR (NEW.state = OLD.state AND OLD.state IN ('finished', 'refused')
            AND (NEW.file_ref, NEW.refusal_code) IS DISTINCT FROM (OLD.file_ref, OLD.refusal_code))
    THEN
        RAISE EXCEPTION 'a change that the request does not know' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.request
    FOR EACH ROW EXECUTE FUNCTION consent.guard_request();

CREATE FUNCTION consent.request_json(r consent.request) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', r.id, 'partyId', r.party_id,
        'requestedBy', r.requested_by, 'type', 'CONSENT_REQUEST_TYPE_' || upper(r.type),
        'purposes', (SELECT coalesce(jsonb_agg('CONSENT_PURPOSE_' || upper(p)), '[]')
            FROM unnest(r.purposes) AS p),
        'state', 'CONSENT_REQUEST_STATE_' || upper(r.state),
        'stateSince', consent.instant(r.state_since),
        'receivedAt', consent.instant(r.received_at),
        'deadlineAt', consent.instant(r.deadline_at), 'refusalCode', r.refusal_code,
        'fileRef', CASE WHEN r.file_expires_at > clock_timestamp() THEN r.file_ref END,
        'fileExpiresAt', consent.instant(r.file_expires_at), 'etag', r.version::text))::text;
$$;

-- OPEN with the ID of the request of this type that is open (CNS-042), or NEW.
CREATE FUNCTION consent.start_request(
    p_id uuid, p_party text, p_by text, p_type text, p_details bytea, p_purposes text[],
    p_confirmed boolean, p_deadline_ms bigint, OUT outcome text, OUT request_id text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := date_trunc('milliseconds', clock_timestamp());
BEGIN
    PERFORM pg_advisory_xact_lock(7381, hashtext(p_party || ' ' || p_type));
    SELECT r.id::text INTO request_id FROM consent.request AS r WHERE r.party_id = p_party
        AND r.type = p_type AND r.state NOT IN ('finished', 'refused');
    IF request_id IS NOT NULL THEN
        outcome := 'OPEN';
        RETURN;
    END IF;
    INSERT INTO consent.request (id, party_id, requested_by, type, details, purposes, state,
        state_since, received_at, deadline_at)
    VALUES (p_id, p_party, p_by, p_type, p_details, p_purposes,
        CASE WHEN p_confirmed THEN 'identity_confirmed' ELSE 'received' END,
        now_at, now_at, now_at + p_deadline_ms * interval '1 millisecond');
    outcome := 'NEW';
    request_id := p_id::text;
END;
$$;

-- The parts of a copy (consent.md §2.4).
CREATE TABLE consent.part (
    cause_id uuid NOT NULL,
    request_id uuid NOT NULL REFERENCES consent.request,
    module text NOT NULL CHECK (module ~ '^[a-z][a-z-]{0,39}$'),
    state text NOT NULL DEFAULT 'asked' CHECK (state IN ('asked', 'delivered', 'failed')),
    part_ref bytea,
    ref_hash bytea,
    PRIMARY KEY (request_id, module),
    CHECK ((state = 'delivered') = (part_ref IS NOT NULL))
);
SELECT kit.keep('consent.part', 'state');

CREATE FUNCTION consent.guard_part() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (TG_OP = 'INSERT' AND NEW.state <> 'asked') OR (TG_OP = 'UPDATE'
        AND (NEW.request_id <> OLD.request_id OR NEW.module <> OLD.module
            OR OLD.state = 'delivered')) THEN
        RAISE EXCEPTION 'a delivered part stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.part
    FOR EACH ROW EXECUTE FUNCTION consent.guard_part();

-- The first answer of every key.
CREATE TABLE consent.answer (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    -- A keyed hash of the request and the sealed answer: nothing personal stands here in clear.
    content bytea NOT NULL CHECK (length(content) = 32),
    answer bytea NOT NULL,
    answered_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
COMMENT ON TABLE consent.answer IS 'The first answer of every key.';
SELECT kit.keep('consent.answer', 'history');

-- Nobody else uses this key until the end of the transaction. Answers NEW, SAME with the first
-- answer, or KEY_REUSED.
CREATE FUNCTION consent.take_key(
    p_caller text, p_operation text, p_key uuid, p_content bytea,
    OUT outcome text, OUT first_answer bytea
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found consent.answer;
BEGIN
    PERFORM pg_advisory_xact_lock(7382, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM consent.answer AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION consent.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content bytea, p_answer bytea
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO consent.answer (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

REVOKE INSERT, UPDATE, DELETE ON consent.answer FROM consent_write;
GRANT EXECUTE ON FUNCTION consent.take_key(text, text, uuid, bytea),
    consent.keep_answer(text, text, uuid, bytea, bytea)
    TO consent_write;

-- Only the role of the module runs the functions; a reader needs those that write JSON.
GRANT EXECUTE ON FUNCTION consent.instant(timestamptz), consent.record_json(consent.record),
    consent.request_json(consent.request) TO consent_write, consent_read;
GRANT EXECUTE ON FUNCTION consent.expire(text, text, text), consent.expire_due(integer),
    consent.give(text, text, text, text, text, text, text, text, bytea, bytea, text, text, text,
        text, text[], bigint),
    consent.withdraw(text, text[], text), consent.end_receiver(text),
    consent.start_request(uuid, text, text, text, bytea, text[], boolean, bigint)
    TO consent_write;
