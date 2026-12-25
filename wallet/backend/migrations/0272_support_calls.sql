-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Calls and call-back requests (SUP-030..034). A code is kept as a keyed hash and used once;
-- every time that the database compares is its own.
-- Class of advisory locks: 7502 the calls and call-backs of one party.

CREATE TABLE support.call (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL,
    direction text NOT NULL CHECK (direction IN ('in', 'out')),
    topic text NOT NULL,
    code_hash bytea CHECK (octet_length(code_hash) = 32),
    code_until timestamptz,
    used_at timestamptz,
    staff_id text,
    open_until timestamptz,
    confirmation text NOT NULL DEFAULT 'none'
        CHECK (confirmation IN ('none', 'asked', 'confirmed', 'declined', 'expired')),
    confirmation_id uuid UNIQUE,
    confirm_until timestamptz,
    approval_id uuid,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    CHECK (direction = 'in' OR (staff_id IS NOT NULL AND open_until IS NOT NULL
        AND code_hash IS NULL AND code_until IS NULL)),
    CHECK ((confirmation = 'none') = (confirmation_id IS NULL)),
    CHECK (confirmation <> 'confirmed' OR approval_id IS NOT NULL));
CREATE UNIQUE INDEX call_code ON support.call (code_hash)
    WHERE code_hash IS NOT NULL AND used_at IS NULL;
CREATE INDEX call_party ON support.call (party_id, open_until);
CREATE INDEX call_asked ON support.call (confirm_until) WHERE confirmation = 'asked';
SELECT kit.keep('support.call', 'state');

CREATE FUNCTION support.guard_call() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_at timestamptz := transaction_timestamp();
    longest interval := interval '30 minutes';
BEGIN
    IF NEW.code_until > now_at + longest OR NEW.open_until > now_at + longest
        OR NEW.confirm_until > now_at + longest THEN
        RAISE EXCEPTION 'a call is open for half an hour at most' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.confirmation <> 'none' OR NEW.used_at IS NOT NULL
            OR (NEW.direction = 'in' AND (NEW.staff_id IS NOT NULL
                OR NEW.open_until IS NOT NULL)) THEN
            RAISE EXCEPTION 'a call begins unproven' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.party_id, NEW.direction, NEW.topic, NEW.created_at)
            IS DISTINCT FROM (OLD.party_id, OLD.direction, OLD.topic, OLD.created_at)
        OR (NEW.code_hash IS DISTINCT FROM OLD.code_hash AND NEW.code_hash IS NOT NULL)
        OR NEW.code_until IS DISTINCT FROM OLD.code_until
        OR (OLD.staff_id IS NOT NULL AND NEW.staff_id IS DISTINCT FROM OLD.staff_id)
        OR (OLD.used_at IS NOT NULL AND NEW.used_at IS DISTINCT FROM OLD.used_at)
        OR (OLD.open_until IS NOT NULL AND NEW.open_until IS DISTINCT FROM OLD.open_until) THEN
        RAISE EXCEPTION 'what a call is stays' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.used_at IS NULL AND NEW.used_at IS NOT NULL
        AND (OLD.code_hash IS NULL OR OLD.code_until <= now_at OR NEW.staff_id IS NULL) THEN
        RAISE EXCEPTION 'this code proves nobody' USING ERRCODE = 'WC003';
    END IF;
    -- Only a checked code opens a call that came in.
    IF NEW.direction = 'in' AND NEW.open_until IS NOT NULL AND NEW.used_at IS NULL THEN
        RAISE EXCEPTION 'this code proves nobody' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.confirmation, NEW.confirmation_id, NEW.confirm_until, NEW.approval_id)
        IS DISTINCT FROM
        (OLD.confirmation, OLD.confirmation_id, OLD.confirm_until, OLD.approval_id) THEN
        IF NEW.confirmation = 'asked' THEN
            IF NEW.open_until IS NULL OR NEW.open_until <= now_at OR NEW.confirm_until IS NULL
                OR OLD.confirmation = 'confirmed'
                OR (OLD.confirmation = 'asked' AND OLD.confirm_until > now_at) THEN
                RAISE EXCEPTION 'no confirmation can be asked' USING ERRCODE = 'WC003';
            END IF;
        ELSIF OLD.confirmation <> 'asked' OR NEW.confirmation_id <> OLD.confirmation_id
            OR NEW.confirm_until <> OLD.confirm_until
            OR NEW.confirmation = 'none'
            OR (NEW.confirmation IN ('confirmed', 'declined') AND OLD.confirm_until <= now_at)
            OR (NEW.confirmation = 'expired' AND OLD.confirm_until > now_at) THEN
            RAISE EXCEPTION 'a confirmation is answered once and in time'
                USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.call
    FOR EACH ROW EXECUTE FUNCTION support.guard_call();

-- One live code for each person, and none that another call has.
CREATE FUNCTION support.start_call(
    p_id uuid, p_party uuid, p_topic text, p_hash bytea, p_seconds bigint
) RETURNS timestamptz
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    until_at timestamptz := date_trunc('milliseconds', transaction_timestamp())
        + make_interval(secs => p_seconds);
BEGIN
    PERFORM pg_advisory_xact_lock(7502, hashtext(p_party::text));
    UPDATE support.call AS c SET code_hash = NULL
        WHERE c.party_id = p_party AND c.code_hash IS NOT NULL AND c.used_at IS NULL;
    UPDATE support.call AS c SET code_hash = NULL
        WHERE c.code_hash = p_hash AND c.used_at IS NULL
            AND c.code_until <= transaction_timestamp();
    IF EXISTS (SELECT 1 FROM support.call AS c WHERE c.code_hash = p_hash
            AND c.used_at IS NULL) THEN
        RETURN NULL;
    END IF;
    INSERT INTO support.call (id, party_id, direction, topic, code_hash, code_until)
    VALUES (p_id, p_party, 'in', p_topic, p_hash, until_at);
    RETURN until_at;
END;
$$;
GRANT EXECUTE ON FUNCTION support.start_call(uuid, uuid, text, bytea, bigint) TO support_write;

CREATE TABLE support.call_attempt (
    id uuid PRIMARY KEY,
    staff text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    alerted_at timestamptz,
    cause_id uuid NOT NULL);
CREATE INDEX call_attempt_staff ON support.call_attempt (staff, at);
CREATE INDEX call_attempt_new ON support.call_attempt (at) WHERE alerted_at IS NULL;
SELECT kit.keep('support.call_attempt', 'state');

CREATE TABLE support.callback (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL,
    wanted_from timestamptz NOT NULL,
    wanted_to timestamptz NOT NULL CHECK (wanted_to > wanted_from),
    topic text NOT NULL,
    state text NOT NULL DEFAULT 'requested'
        CHECK (state IN ('requested', 'done', 'missed', 'cancelled')),
    priority text NOT NULL DEFAULT 'normal' CHECK (priority IN ('normal', 'high')),
    queued_at timestamptz,
    cause_id uuid NOT NULL);
CREATE UNIQUE INDEX callback_open ON support.callback (party_id) WHERE state = 'requested';
CREATE INDEX callback_end ON support.callback (wanted_to) WHERE state = 'requested';
CREATE INDEX callback_unqueued ON support.callback (wanted_from)
    WHERE state = 'requested' AND queued_at IS NULL;
SELECT kit.keep('support.callback', 'state');

CREATE FUNCTION support.guard_callback() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (TG_OP = 'INSERT' AND NEW.state <> 'requested')
        OR (TG_OP = 'UPDATE' AND (NEW.state <> OLD.state AND OLD.state <> 'requested'
            OR (NEW.party_id, NEW.wanted_from, NEW.wanted_to)
                IS DISTINCT FROM (OLD.party_id, OLD.wanted_from, OLD.wanted_to))) THEN
        RAISE EXCEPTION 'a call back ends once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON support.callback
    FOR EACH ROW EXECUTE FUNCTION support.guard_callback();

-- A second open request replaces the first, also when two come at once.
CREATE FUNCTION support.request_callback(
    p_id uuid, p_party uuid, p_from timestamptz, p_to timestamptz, p_topic text
) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7502, hashtext(p_party::text));
    UPDATE support.callback AS c SET state = 'cancelled'
        WHERE c.party_id = p_party AND c.state = 'requested';
    INSERT INTO support.callback (id, party_id, wanted_from, wanted_to, topic)
    VALUES (p_id, p_party, p_from, p_to, p_topic);
END;
$$;
GRANT EXECUTE ON FUNCTION support.request_callback(uuid, uuid, timestamptz, timestamptz, text)
    TO support_write;
