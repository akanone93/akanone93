-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Sign-in: sessions, proofs, codes by message and attempts (identity.md §3.4, §4.5). Times come
-- from the clock of the database. A block, a removal or the end of a key ends the sessions in
-- the same transaction.

CREATE TABLE identity.session (
    id uuid PRIMARY KEY,
    party_id uuid REFERENCES identity.access (party_id),
    device_id uuid,
    key text CHECK (key ~ '^[A-Za-z0-9_-]{1,64}$'),
    channel text NOT NULL CHECK (channel IN ('app', 'ussd', 'business', 'partner')),
    path text NOT NULL CHECK (path IN
        ('known_device', 'new_device', 'registration', 'recovery', 'web', 'external', 'ussd')),
    state text NOT NULL DEFAULT 'starting'
        CHECK (state IN ('starting', 'active', 'locked', 'ended')),
    end_reason text CHECK (end_reason IN ('signed_out', 'not_me', 'failed', 'expired',
        'replaced', 'role_switched', 'device_removed', 'pin_changed', 'recovery', 'blocked',
        'staff', 'risk', 'stop_order', 'relation_ended', 'party_status')),
    -- Sealed by the program; only while the sign-in runs.
    phone bytea CHECK (octet_length(phone) <= 256),
    way text CHECK (way IN ('none', 'pin', 'device', 'key', 'code')),
    signed_in_at timestamptz,
    sign_in_evidence bytea CHECK (octet_length(sign_in_evidence) <= 16384),
    role text NOT NULL DEFAULT 'customer' CHECK (role ~ '^[a-z][a-z_]{0,39}$'),
    acting_for uuid,
    place text CHECK (char_length(place) <= 100),
    token_no integer NOT NULL DEFAULT 0 CHECK (token_no >= 0),
    created_at timestamptz NOT NULL,
    last_token_at timestamptz,
    locked_at timestamptz,
    expires_at timestamptz NOT NULL,
    ended_at timestamptz,
    cause_id uuid NOT NULL,
    FOREIGN KEY (device_id, party_id) REFERENCES identity.device (id, party_id),
    CHECK (device_id IS NULL OR party_id IS NOT NULL),
    CHECK ((state = 'ended') = (end_reason IS NOT NULL)),
    CHECK ((state = 'ended') = (ended_at IS NOT NULL)),
    CHECK (phone IS NULL OR state = 'starting'),
    CHECK (state NOT IN ('active', 'locked') OR (party_id IS NOT NULL AND key IS NOT NULL
        AND way IS NOT NULL AND signed_in_at IS NOT NULL)),
    CHECK (state NOT IN ('active', 'locked') OR way = 'none' OR sign_in_evidence IS NOT NULL),
    CHECK (way <> 'none' OR channel = 'ussd'),
    CHECK (state NOT IN ('active', 'locked') OR channel <> 'app' OR device_id IS NOT NULL),
    CHECK (state <> 'locked' OR locked_at IS NOT NULL),
    CHECK (expires_at <= created_at + interval '91 days')
);
COMMENT ON TABLE identity.session IS 'Sign-ins and sessions.';
CREATE INDEX session_by_party ON identity.session (party_id) WHERE state <> 'ended';
CREATE INDEX session_by_device ON identity.session (device_id) WHERE state <> 'ended';
CREATE INDEX session_by_key ON identity.session (key) WHERE state <> 'ended';
CREATE UNIQUE INDEX session_evidence_once ON identity.session (sha256(sign_in_evidence));
SELECT kit.keep('identity.session', 'state');

CREATE TABLE identity.session_proof (
    -- A keyed hash of the proof: one proof counts for one sign-in only.
    proof_hash bytea PRIMARY KEY CHECK (octet_length(proof_hash) = 32),
    session_id uuid NOT NULL REFERENCES identity.session (id),
    kind text NOT NULL CHECK (kind IN ('pin', 'own_phone', 'old_phone', 'branch', 'agent',
        'linked', 'face', 'number', 'wait', 'review')),
    passed boolean NOT NULL,
    at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.session_proof IS 'Proofs handed in; never their values.';
CREATE INDEX session_proof_by_session ON identity.session_proof (session_id);
SELECT kit.keep('identity.session_proof', 'history');

CREATE TABLE identity.sms_code (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    session_id uuid NOT NULL REFERENCES identity.session (id),
    purpose text NOT NULL CHECK (purpose ~ '^[a-z][a-z_]{0,39}$'),
    number_hash bytea NOT NULL CHECK (octet_length(number_hash) = 32),
    code_hash bytea NOT NULL CHECK (octet_length(code_hash) = 32),
    tries smallint NOT NULL DEFAULT 0 CHECK (tries >= 0),
    max_tries smallint NOT NULL CHECK (max_tries BETWEEN 3 AND 5),
    made_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    voided_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK (tries <= max_tries),
    CHECK (expires_at > made_at AND expires_at <= made_at + interval '10 minutes')
);
COMMENT ON TABLE identity.sms_code IS 'Codes by message, as keyed hashes.';
CREATE UNIQUE INDEX sms_code_one ON identity.sms_code (session_id, purpose)
    WHERE used_at IS NULL AND voided_at IS NULL;
SELECT kit.keep('identity.sms_code', 'state');

CREATE TABLE identity.attempt (
    kind text NOT NULL CHECK (kind IN ('number', 'phone', 'address', 'cell')),
    key_hash bytea NOT NULL CHECK (octet_length(key_hash) = 32),
    window_at timestamptz NOT NULL,
    count integer NOT NULL DEFAULT 1 CHECK (count > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, key_hash, window_at)
);
COMMENT ON TABLE identity.attempt IS 'Attempts by keyed hash of number, phone and address.';
CREATE INDEX attempt_past ON identity.attempt (window_at);
SELECT kit.keep('identity.attempt', 'passing');

CREATE FUNCTION identity.guard_session() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    access_state text;
    device_state text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('starting', 'active') OR NEW.token_no <> 0 THEN
            RAISE EXCEPTION 'session cannot begin so' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
    ELSIF OLD.state = 'ended'
        OR (NEW.id, NEW.created_at, NEW.channel, NEW.path)
            IS DISTINCT FROM (OLD.id, OLD.created_at, OLD.channel, OLD.path)
        OR (NEW.state = 'starting' AND OLD.state <> 'starting')
        OR (NEW.state = 'locked' AND OLD.state = 'starting')
        OR (OLD.party_id IS NOT NULL AND NEW.party_id IS DISTINCT FROM OLD.party_id)
        OR (OLD.device_id IS NOT NULL AND NEW.device_id IS DISTINCT FROM OLD.device_id)
        OR (OLD.state <> 'starting' AND (NEW.key, NEW.signed_in_at, NEW.role, NEW.acting_for,
            NEW.expires_at, NEW.device_id) IS DISTINCT FROM (OLD.key, OLD.signed_in_at,
            OLD.role, OLD.acting_for, OLD.expires_at, OLD.device_id))
        -- Only a session on USSD gains a way later: once, by its PIN (IDN-111).
        OR (OLD.state <> 'starting'
            AND (NEW.way, NEW.sign_in_evidence) IS DISTINCT FROM (OLD.way, OLD.sign_in_evidence)
            AND NOT coalesce(OLD.channel = 'ussd' AND OLD.state = 'active' AND NEW.state = 'active'
                AND OLD.way = 'none' AND NEW.way = 'pin' AND NEW.sign_in_evidence IS NOT NULL
                AND transaction_timestamp() < OLD.expires_at, false)) THEN
        RAISE EXCEPTION 'session is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'UPDATE' THEN
        -- A token is the next one, and only an active session gets one.
        IF NEW.token_no <> OLD.token_no AND (NEW.token_no <> OLD.token_no + 1
            OR NEW.state <> 'active' OR OLD.state = 'locked'
            OR transaction_timestamp() >= OLD.expires_at) THEN
            RAISE EXCEPTION 'no next token' USING ERRCODE = 'WC003';
        END IF;
        -- A sign-in or a lock that outlived its time stays what it is.
        IF NEW.state = 'active' AND OLD.state <> 'active'
            AND transaction_timestamp() >= OLD.expires_at THEN
            RAISE EXCEPTION 'session is over' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.state = 'active' AND (TG_OP = 'INSERT' OR OLD.state <> 'active'
        OR NEW.token_no <> OLD.token_no OR NEW.way IS DISTINCT FROM OLD.way) THEN
        SELECT a.state INTO access_state FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF access_state IS NULL OR access_state NOT IN ('open', 'read_only') THEN
            RAISE EXCEPTION 'access is closed to this person' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.device_id IS NOT NULL THEN
            SELECT d.state INTO device_state FROM identity.device AS d
            WHERE d.id = NEW.device_id FOR SHARE;
            IF device_state IS NULL OR device_state NOT IN ('trusted', 'limited') THEN
                RAISE EXCEPTION 'phone is not trusted' USING ERRCODE = 'WC003';
            END IF;
        END IF;
        IF NEW.channel = 'app' AND NOT EXISTS (SELECT FROM identity.device_key AS k
            WHERE k.thumbprint = NEW.key AND k.device_id = NEW.device_id
                AND k.kind = 'phone' AND k.ended_at IS NULL) THEN
            RAISE EXCEPTION 'key is not that of the phone' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.session
    FOR EACH ROW EXECUTE FUNCTION identity.guard_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.guard_proof() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM identity.session AS s
    WHERE s.id = NEW.session_id AND s.state = 'starting'
        AND transaction_timestamp() < s.expires_at FOR SHARE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'no sign-in waits for this proof' USING ERRCODE = 'WC003';
    END IF;
    NEW.at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.session_proof
    FOR EACH ROW EXECUTE FUNCTION identity.guard_proof();
ALTER TABLE identity.session_proof ENABLE ALWAYS TRIGGER guard;

-- One change of a code is one try or its end. A right entry is a try too.
CREATE FUNCTION identity.guard_code() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.tries <> 0 OR NEW.used_at IS NOT NULL OR NEW.voided_at IS NOT NULL THEN
            RAISE EXCEPTION 'code begins unused' USING ERRCODE = 'WC003';
        END IF;
        NEW.made_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.used_at IS NOT NULL OR OLD.voided_at IS NOT NULL
        OR (NEW.id, NEW.session_id, NEW.purpose, NEW.number_hash, NEW.code_hash,
            NEW.max_tries, NEW.made_at, NEW.expires_at) IS DISTINCT FROM (OLD.id,
            OLD.session_id, OLD.purpose, OLD.number_hash, OLD.code_hash, OLD.max_tries,
            OLD.made_at, OLD.expires_at)
        OR (NEW.voided_at IS NULL AND (NEW.tries <> OLD.tries + 1
            OR transaction_timestamp() >= OLD.expires_at))
        OR (NEW.voided_at IS NOT NULL AND (NEW.tries, NEW.used_at)
            IS DISTINCT FROM (OLD.tries, OLD.used_at)) THEN
        RAISE EXCEPTION 'code is used up' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.sms_code
    FOR EACH ROW EXECUTE FUNCTION identity.guard_code();
ALTER TABLE identity.sms_code ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.guard_attempt() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.window_at > transaction_timestamp() - interval '30 days' THEN
            RAISE EXCEPTION 'attempt is still counted' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF (NEW.kind, NEW.key_hash, NEW.window_at) IS DISTINCT FROM
        (OLD.kind, OLD.key_hash, OLD.window_at) OR NEW.count <= OLD.count THEN
        RAISE EXCEPTION 'a count only grows' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE OR DELETE ON identity.attempt
    FOR EACH ROW EXECUTE FUNCTION identity.guard_attempt();
ALTER TABLE identity.attempt ENABLE ALWAYS TRIGGER guard;

-- What an end takes with it, in the same transaction.
CREATE FUNCTION identity.after_access() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    why text := CASE NEW.state WHEN 'blocked' THEN 'blocked' ELSE 'party_status' END;
BEGIN
    UPDATE identity.session SET state = 'ended', end_reason = why,
        ended_at = transaction_timestamp(), phone = NULL
    WHERE party_id = NEW.party_id AND state <> 'ended';
    IF NEW.state = 'closed' THEN
        UPDATE identity.device SET state = 'removed', removed_reason = 'access_closed',
            removed_at = transaction_timestamp()
        WHERE party_id = NEW.party_id AND state <> 'removed';
    END IF;
    INSERT INTO identity.ended (kind, subject, reason)
    VALUES ('person', NEW.party_id::text, why);
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_end AFTER UPDATE OF state ON identity.access
    FOR EACH ROW WHEN (NEW.state IN ('blocked', 'closed') AND NEW.state <> OLD.state)
    EXECUTE FUNCTION identity.after_access();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER after_end;

CREATE FUNCTION identity.after_device() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE identity.session SET state = 'ended',
        end_reason = CASE NEW.state WHEN 'blocked' THEN 'blocked' ELSE 'device_removed' END,
        ended_at = transaction_timestamp(), phone = NULL
    WHERE device_id = NEW.id AND state <> 'ended';
    IF NEW.state = 'removed' THEN
        UPDATE identity.device_key SET ended_at = transaction_timestamp(),
            end_reason = 'device_removed'
        WHERE device_id = NEW.id AND ended_at IS NULL;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_end AFTER UPDATE OF state ON identity.device
    FOR EACH ROW WHEN (NEW.state IN ('blocked', 'removed') AND NEW.state <> OLD.state)
    EXECUTE FUNCTION identity.after_device();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER after_end;

CREATE FUNCTION identity.after_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.ended_at IS NOT NULL AND OLD.ended_at IS NULL THEN
        UPDATE identity.session SET state = 'ended',
            end_reason = CASE NEW.end_reason WHEN 'device_removed' THEN 'device_removed'
                ELSE 'replaced' END,
            ended_at = transaction_timestamp(), phone = NULL
        WHERE key = NEW.thumbprint AND state <> 'ended';
        INSERT INTO identity.ended (kind, subject, reason)
        VALUES ('key', NEW.thumbprint, NEW.end_reason);
    END IF;
    -- A key that the guard refuses takes its phone with it.
    IF NEW.guard_state = 'refused' AND OLD.guard_state = 'waiting' THEN
        UPDATE identity.device SET state = 'removed', removed_reason = 'enrolment_refused',
            removed_at = transaction_timestamp()
        WHERE id = NEW.device_id AND state <> 'removed';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_end AFTER UPDATE ON identity.device_key
    FOR EACH ROW EXECUTE FUNCTION identity.after_key();
ALTER TABLE identity.device_key ENABLE ALWAYS TRIGGER after_end;

CREATE FUNCTION identity.after_session() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.ended (kind, subject, reason)
    VALUES ('session', NEW.id::text, NEW.end_reason);
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_end AFTER UPDATE OF state ON identity.session
    FOR EACH ROW WHEN (NEW.state = 'ended' AND OLD.state <> 'ended')
    EXECUTE FUNCTION identity.after_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER after_end;
