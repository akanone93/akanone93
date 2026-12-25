-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Sign-in: access, phones and their keys (identity.md §3.1, §3.2, §4.4). The database refuses
-- every change of state that the document does not draw, whoever asks.

SELECT kit.add_module('identity');
SELECT kit.add_part('identity', '{identity}', '{}');

CREATE TABLE identity.access (
    party_id uuid PRIMARY KEY,
    state text NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'blocked', 'read_only', 'closed')),
    blocked_by text CHECK (blocked_by IN ('customer', 'staff', 'trust', 'party')),
    reason text CHECK (reason ~ '^[a-z][a-z0-9_]{0,63}$'),
    read_until timestamptz,
    cooling_off_until timestamptz,
    security_event text
        CHECK (security_event IN ('new_device', 'recovery', 'pin_changed', 'phone_changed')),
    security_event_at timestamptz,
    sim_checked_at timestamptz,
    sim_changed_at timestamptz,
    face_check_allowed boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CHECK (state <> 'blocked' OR blocked_by IS NOT NULL),
    CHECK (state <> 'read_only' OR read_until IS NOT NULL)
);
COMMENT ON TABLE identity.access IS 'One row for each person: may this person get in.';
SELECT kit.keep('identity.access', 'state');

CREATE TABLE identity.device (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    platform_device_id text CHECK (char_length(platform_device_id) <= 200),
    assurance smallint CHECK (assurance BETWEEN 0 AND 3),
    assurance_at timestamptz,
    name text CHECK (char_length(name) <= 40),
    model text CHECK (char_length(model) <= 40),
    system text CHECK (char_length(system) <= 40),
    state text NOT NULL DEFAULT 'registered'
        CHECK (state IN ('registered', 'trusted', 'limited', 'blocked', 'removed')),
    removed_reason text CHECK (removed_reason ~ '^[a-z][a-z0-9_]{0,63}$'),
    trust_basis text[] NOT NULL DEFAULT '{}' CHECK (trust_basis <@ ARRAY['pin', 'own_phone',
        'old_phone', 'branch', 'agent', 'linked', 'face', 'number', 'wait', 'review',
        'onboarding']),
    last_used_at timestamptz,
    last_place text CHECK (char_length(last_place) <= 100),
    registered_at timestamptz NOT NULL,
    trusted_at timestamptz,
    removed_at timestamptz,
    cause_id uuid NOT NULL,
    UNIQUE (id, party_id),
    CHECK ((state = 'removed') = (removed_at IS NOT NULL AND removed_reason IS NOT NULL)),
    CHECK (state IN ('registered', 'removed')
        OR (trusted_at IS NOT NULL AND cardinality(trust_basis) > 0))
);
COMMENT ON TABLE identity.device IS 'Phones of persons; one phone of two persons has two rows.';
CREATE INDEX device_by_party ON identity.device (party_id) WHERE state <> 'removed';
SELECT kit.keep('identity.device', 'state');

CREATE TABLE identity.device_key (
    thumbprint text PRIMARY KEY CHECK (thumbprint ~ '^[A-Za-z0-9_-]{43}$'),
    public_key bytea NOT NULL CHECK (octet_length(public_key) BETWEEN 33 AND 200),
    kind text NOT NULL CHECK (kind IN ('approval', 'phone')),
    device_id uuid NOT NULL,
    party_id uuid NOT NULL,
    hardware_proof bytea CHECK (octet_length(hardware_proof) <= 16384),
    enrolment bytea CHECK (octet_length(enrolment) <= 16384),
    guard_state text NOT NULL DEFAULT 'waiting'
        CHECK (guard_state IN ('waiting', 'entered', 'refused')),
    added_at timestamptz NOT NULL,
    ended_at timestamptz,
    end_reason text CHECK (end_reason ~ '^[a-z][a-z0-9_]{0,63}$'),
    cause_id uuid NOT NULL,
    FOREIGN KEY (device_id, party_id) REFERENCES identity.device (id, party_id),
    CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
    CHECK (kind = 'phone' OR hardware_proof IS NULL)
);
COMMENT ON TABLE identity.device_key IS 'Public keys of phones.';
CREATE UNIQUE INDEX device_key_one ON identity.device_key (device_id, kind)
    WHERE ended_at IS NULL;
SELECT kit.keep('identity.device_key', 'state');

-- What has ended, for the watchers. A position is the oldest transaction that was still open,
-- so that a later reading cannot miss an entry that became visible late.
CREATE TABLE identity.ended (
    no bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
    kind text NOT NULL CHECK (kind IN ('session', 'person', 'key')),
    subject text NOT NULL CHECK (subject ~ '^[A-Za-z0-9_-]{1,64}$'),
    reason text NOT NULL CHECK (reason ~ '^[a-z][a-z0-9_]{0,63}$'),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.ended IS 'Sessions, persons and keys that ended.';
CREATE INDEX ended_since ON identity.ended (xid);
SELECT kit.keep('identity.ended', 'history');

CREATE FUNCTION identity.guard_access() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'access begins open' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.party_id <> OLD.party_id OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('open', 'blocked'), ('blocked', 'open'),
            ('open', 'read_only'), ('blocked', 'read_only'), ('open', 'closed'),
            ('blocked', 'closed'), ('read_only', 'closed'), ('closed', 'open'))) THEN
        RAISE EXCEPTION 'state of access refused' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.access
    FOR EACH ROW EXECUTE FUNCTION identity.guard_access();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.guard_device() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    access_state text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT a.state INTO access_state FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF NEW.state <> 'registered' OR access_state IS NOT DISTINCT FROM 'closed' THEN
            RAISE EXCEPTION 'phone cannot be registered' USING ERRCODE = 'WC003';
        END IF;
        NEW.registered_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.state = 'removed'
        OR (NEW.id, NEW.party_id, NEW.registered_at)
            IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.registered_at)
        OR (NEW.state <> OLD.state AND NEW.state <> 'removed'
            AND (OLD.state, NEW.state) NOT IN (('registered', 'trusted'), ('trusted', 'limited'),
                ('limited', 'trusted'), ('trusted', 'blocked'), ('limited', 'blocked'),
                ('blocked', 'trusted'))) THEN
        RAISE EXCEPTION 'state of a phone refused' USING ERRCODE = 'WC003';
    END IF;
    -- Trust needs open access and a phone key with its hardware proof and enrolment.
    IF NEW.state = 'trusted' AND OLD.state IN ('registered', 'blocked') THEN
        SELECT a.state INTO access_state FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF access_state IS DISTINCT FROM 'open' OR NOT EXISTS (
            SELECT FROM identity.device_key AS k
            WHERE k.device_id = NEW.id AND k.kind = 'phone' AND k.ended_at IS NULL
                AND k.hardware_proof IS NOT NULL AND k.enrolment IS NOT NULL) THEN
            RAISE EXCEPTION 'phone cannot be trusted' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.device
    FOR EACH ROW EXECUTE FUNCTION identity.guard_device();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.guard_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    device_state text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT d.state INTO device_state FROM identity.device AS d
        WHERE d.id = NEW.device_id FOR SHARE;
        IF NEW.guard_state <> 'waiting' OR NEW.ended_at IS NOT NULL
            OR device_state IN ('blocked', 'removed') THEN
            RAISE EXCEPTION 'key cannot be added' USING ERRCODE = 'WC003';
        END IF;
        NEW.added_at := transaction_timestamp();
    ELSIF OLD.ended_at IS NOT NULL
        OR (NEW.thumbprint, NEW.public_key, NEW.kind, NEW.device_id, NEW.party_id,
            NEW.added_at, NEW.hardware_proof) IS DISTINCT FROM (OLD.thumbprint, OLD.public_key,
            OLD.kind, OLD.device_id, OLD.party_id, OLD.added_at, OLD.hardware_proof)
        OR (OLD.enrolment IS NOT NULL AND NEW.enrolment IS DISTINCT FROM OLD.enrolment)
        OR (NEW.guard_state <> OLD.guard_state AND OLD.guard_state <> 'waiting') THEN
        RAISE EXCEPTION 'key is fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.device_key
    FOR EACH ROW EXECUTE FUNCTION identity.guard_key();
ALTER TABLE identity.device_key ENABLE ALWAYS TRIGGER guard;

-- One answer for each key of a caller and an operation (contracts/types.md §6). The caller and
-- the content are keyed hashes, and the answer is sealed by the program.
CREATE TABLE identity.request (
    caller bytea NOT NULL CHECK (octet_length(caller) = 32),
    operation text NOT NULL CHECK (operation ~ '^identity[.][A-Z][A-Za-z]{0,59}$'),
    key uuid NOT NULL,
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    state text NOT NULL DEFAULT 'running' CHECK (state IN ('running', 'free', 'done')),
    -- The function decides what a repeat gets after the end.
    again boolean NOT NULL,
    turn integer NOT NULL DEFAULT 1,
    claimed_at timestamptz NOT NULL,
    first_at timestamptz NOT NULL,
    answer bytea CHECK (octet_length(answer) <= 65536),
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key),
    CHECK (answer IS NULL OR (state = 'done' AND NOT again)),
    -- These answers hold a token, a code or a content to sign, which are never stored.
    CHECK (answer IS NULL OR operation NOT IN ('identity.StartSignIn', 'identity.AddProof',
        'identity.CompleteSignIn', 'identity.GetChallenge', 'identity.SwitchRole',
        'identity.RegisterDevice', 'identity.PrepareApproval', 'identity.ScanWebCode',
        'identity.StartUssdSession', 'identity.VerifyUssdPin', 'identity.StartRecovery',
        'identity.StopRecovery', 'identity.CompleteRecovery', 'identity.RenewToken',
        'identity.CreatePayerCode', 'identity.RedeemPayerCode', 'identity.GetEvidence'))
);
COMMENT ON TABLE identity.request IS 'Keys of changes, each with its first answer.';
CREATE INDEX request_past ON identity.request (first_at);
SELECT kit.keep('identity.request', 'passing');

-- Whether a run that did not end may run again later. What gives access or the right to confirm
-- may not: it could undo a block or a removal of the time in between. Staff decide anew.
CREATE FUNCTION identity.may_run_late(p_operation text) RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_operation NOT IN ('identity.UnblockAccess', 'identity.SetConfirmer');
$$;
GRANT EXECUTE ON FUNCTION identity.may_run_late(text) TO identity_write;

CREATE FUNCTION identity.guard_request() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'running' OR NEW.turn <> 1 THEN
            RAISE EXCEPTION 'a key begins with its request' USING ERRCODE = 'WC003';
        END IF;
        NEW.first_at := transaction_timestamp();
        NEW.claimed_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' THEN
        IF OLD.first_at > transaction_timestamp() - interval '7 days' THEN
            RAISE EXCEPTION 'key is still kept' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF (NEW.caller, NEW.operation, NEW.key, NEW.content, NEW.again, NEW.first_at)
        IS DISTINCT FROM
        (OLD.caller, OLD.operation, OLD.key, OLD.content, OLD.again, OLD.first_at) THEN
        RAISE EXCEPTION 'key is bound' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'running' THEN
        -- Taken anew: after a refusal, where the function decides, or 30 s after a stop.
        IF NEW.turn <> OLD.turn + 1 OR NEW.answer IS NOT NULL OR NOT (OLD.state = 'free'
            OR (OLD.state = 'done' AND OLD.again) OR (OLD.state = 'running'
                AND identity.may_run_late(OLD.operation)
                AND OLD.claimed_at <= transaction_timestamp() - interval '30 seconds')) THEN
            RAISE EXCEPTION 'key is taken' USING ERRCODE = 'WC003';
        END IF;
        NEW.claimed_at := transaction_timestamp();
    ELSIF OLD.state <> 'running' OR NEW.turn <> OLD.turn
        OR NEW.claimed_at IS DISTINCT FROM OLD.claimed_at THEN
        RAISE EXCEPTION 'request has ended' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON identity.request
    FOR EACH ROW EXECUTE FUNCTION identity.guard_request();
ALTER TABLE identity.request ENABLE ALWAYS TRIGGER guard;

-- Takes the key for one run, or says what stands under it: `run`, `done`, `busy` or `reused`.
-- A second request at the same moment waits here for the first to commit its claim.
CREATE FUNCTION identity.claim_request(p_caller bytea, p_operation text, p_key uuid,
    p_content bytea, p_again boolean)
RETURNS TABLE (word text, turn integer, answer bytea)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held identity.request%ROWTYPE;
BEGIN
    INSERT INTO identity.request (caller, operation, key, content, again, claimed_at, first_at)
        VALUES (p_caller, p_operation, p_key, p_content, p_again, transaction_timestamp(),
            transaction_timestamp())
        ON CONFLICT DO NOTHING;
    IF FOUND THEN
        RETURN QUERY SELECT 'run'::text, 1, NULL::bytea;
        RETURN;
    END IF;
    SELECT * INTO held FROM identity.request AS r
        WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key FOR UPDATE;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'busy'::text, 0, NULL::bytea;
    ELSIF held.content <> p_content THEN
        RETURN QUERY SELECT 'reused'::text, 0, NULL::bytea;
    ELSIF held.state = 'free' OR (held.state = 'done' AND held.again) OR (held.state = 'running'
        AND identity.may_run_late(held.operation)
        AND held.claimed_at <= transaction_timestamp() - interval '30 seconds') THEN
        UPDATE identity.request AS r SET state = 'running', turn = held.turn + 1
            WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
        RETURN QUERY SELECT 'run'::text, held.turn + 1, NULL::bytea;
    ELSIF held.state = 'done' THEN
        RETURN QUERY SELECT 'done'::text, held.turn, held.answer;
    ELSE
        RETURN QUERY SELECT 'busy'::text, held.turn, NULL::bytea;
    END IF;
END;
$$;
GRANT EXECUTE ON FUNCTION identity.claim_request(bytea, text, uuid, bytea, boolean)
    TO identity_write;
