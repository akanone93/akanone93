-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Staff access: persons, security keys and sessions, and what the database itself refuses.

SELECT kit.add_module('staff');
SELECT kit.add_part('staff', '{staff}', '{}');

-- Persons (STF-010, STF-014). Name and contacts are sealed by the module.
CREATE TABLE staff.person (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    name_sealed bytea NOT NULL,
    work_email_sealed bytea NOT NULL,
    work_phone_sealed bytea NOT NULL,
    unit text NOT NULL,
    place text NOT NULL,
    person_group text NOT NULL CHECK (person_group IN ('cell', 'guard', 'safety', 'release')),
    directory_ref text,
    party_id uuid,
    state text NOT NULL CHECK (state IN ('invited', 'active', 'suspended', 'left')),
    -- The two access administrators who signed the invitation.
    invited_by uuid NOT NULL,
    invited_with uuid NOT NULL,
    version bigint NOT NULL DEFAULT 1,
    changed_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    last_signed_in_at timestamptz,
    CHECK (invited_by <> invited_with AND id NOT IN (invited_by, invited_with))
);
CREATE UNIQUE INDEX person_directory ON staff.person (directory_ref)
    WHERE directory_ref IS NOT NULL;
CREATE INDEX person_unit ON staff.person (unit, id);
CREATE INDEX person_state ON staff.person (state, id);
SELECT kit.keep('staff.person', 'state');

-- Security keys. No role writes one: a key enters only through the functions below.
CREATE TABLE staff.credential (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    person_id uuid NOT NULL REFERENCES staff.person,
    credential_id bytea NOT NULL UNIQUE CHECK (octet_length(credential_id) BETWEEN 1 AND 1023),
    public_key bytea NOT NULL UNIQUE CHECK (octet_length(public_key) = 65),
    thumbprint bytea NOT NULL CHECK (octet_length(thumbprint) = 32),
    model text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('security_key', 'device')),
    state text NOT NULL CHECK (state IN ('active', 'ended')),
    approved_by uuid NOT NULL,
    last_used_at timestamptz,
    CHECK (approved_by <> person_id)
);
CREATE INDEX credential_person ON staff.credential (person_id);
CREATE INDEX credential_thumbprint ON staff.credential (thumbprint);
SELECT kit.keep('staff.credential', 'state');
REVOKE INSERT, UPDATE ON staff.credential FROM staff_write;

-- Sessions (STF-002, STF-003). The life is the widest that the document allows; a setting
-- only shortens it.
CREATE TABLE staff.session (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    person_id uuid NOT NULL REFERENCES staff.person,
    credential_id uuid NOT NULL REFERENCES staff.credential,
    browser_key bytea NOT NULL CHECK (octet_length(browser_key) = 32),
    network text NOT NULL,
    started_at timestamptz NOT NULL,
    last_seen_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    ended_at timestamptz,
    CHECK (ends_at > started_at AND ends_at <= started_at + interval '12 hours')
);
CREATE INDEX session_open_person ON staff.session (person_id) WHERE ended_at IS NULL;
CREATE INDEX session_open_credential ON staff.session (credential_id) WHERE ended_at IS NULL;
CREATE INDEX session_open_browser ON staff.session (browser_key) WHERE ended_at IS NULL;
SELECT kit.keep('staff.session', 'state');

-- One challenge of a sign-in, which is answered once.
CREATE TABLE staff.ceremony (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    challenge bytea NOT NULL UNIQUE CHECK (octet_length(challenge) = 32),
    browser_key bytea NOT NULL CHECK (octet_length(browser_key) = 65),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    CHECK (expires_at <= created_at + interval '5 minutes')
);
SELECT kit.keep('staff.ceremony', 'state');

-- Refused sign-ins (STF-006).
CREATE TABLE staff.refusal (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    person_id uuid,
    reason text NOT NULL CHECK (reason ~ '^[A-Z_]{1,40}$'),
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX refusal_person ON staff.refusal (person_id, at);
SELECT kit.keep('staff.refusal', 'history');

-- The versions of the settings that were accepted with their signatures. A number only rises,
-- so that an older version never returns.
CREATE TABLE staff.setting (
    cause_id uuid NOT NULL,
    number bigint PRIMARY KEY CHECK (number > 0),
    body text NOT NULL
);
SELECT kit.keep('staff.setting', 'history');

-- What the staff directory proposes (STF-013); it gives nothing.
CREATE TABLE staff.proposal (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('person', 'role')),
    directory_ref text NOT NULL,
    UNIQUE (kind, directory_ref)
);
SELECT kit.keep('staff.proposal', 'history');

CREATE FUNCTION staff.guard_setting() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7370, 1);
    IF NEW.number <= coalesce((SELECT max(s.number) FROM staff.setting AS s), 0) THEN
        RAISE EXCEPTION 'an older version never returns' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_setting BEFORE INSERT ON staff.setting
    FOR EACH ROW EXECUTE FUNCTION staff.guard_setting();
ALTER TABLE staff.setting ENABLE ALWAYS TRIGGER guard_setting;

CREATE FUNCTION staff.guard_person() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'invited' THEN
            RAISE EXCEPTION 'a person begins invited' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.person_group, NEW.invited_by, NEW.invited_with)
            IS DISTINCT FROM (OLD.id, OLD.person_group, OLD.invited_by, OLD.invited_with)
        OR OLD.state = 'left' OR NEW.version < OLD.version THEN
        RAISE EXCEPTION 'the person cannot change so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state THEN
        IF (OLD.state, NEW.state) NOT IN (('invited', 'active'), ('invited', 'left'),
            ('active', 'suspended'), ('active', 'left'), ('suspended', 'active'),
            ('suspended', 'left')) THEN
            RAISE EXCEPTION 'no such step of a person' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'active' AND (SELECT count(*) FROM staff.credential AS c
            WHERE c.person_id = NEW.id AND c.state = 'active') < 2 THEN
            RAISE EXCEPTION 'an active person has two keys' USING ERRCODE = 'WC003';
        END IF;
        NEW.version := OLD.version + 1;
        NEW.changed_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_person BEFORE INSERT OR UPDATE ON staff.person
    FOR EACH ROW EXECUTE FUNCTION staff.guard_person();
ALTER TABLE staff.person ENABLE ALWAYS TRIGGER guard_person;

-- Whoever stops being active loses every session in the same transaction; whoever has left
-- loses every key.
CREATE FUNCTION staff.after_person() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE staff.session SET ended_at = transaction_timestamp()
        WHERE person_id = NEW.id AND ended_at IS NULL;
    IF NEW.state = 'left' THEN
        UPDATE staff.credential SET state = 'ended' WHERE person_id = NEW.id AND state = 'active';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_person AFTER UPDATE OF state ON staff.person
    FOR EACH ROW WHEN (NEW.state <> 'active') EXECUTE FUNCTION staff.after_person();
ALTER TABLE staff.person ENABLE ALWAYS TRIGGER after_person;

CREATE FUNCTION staff.guard_credential() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' AND NEW.state = 'active' THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'UPDATE' AND OLD.state = 'active'
        AND (NEW.id, NEW.person_id, NEW.credential_id, NEW.public_key, NEW.thumbprint, NEW.model,
             NEW.kind, NEW.approved_by)
            = (OLD.id, OLD.person_id, OLD.credential_id, OLD.public_key, OLD.thumbprint, OLD.model,
             OLD.kind, OLD.approved_by) THEN
        IF NEW.state = 'ended' THEN
            UPDATE staff.session SET ended_at = transaction_timestamp()
                WHERE credential_id = OLD.id AND ended_at IS NULL;
        END IF;
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a key only begins active, is used and ends' USING ERRCODE = 'WC003';
END;
$$;
CREATE TRIGGER guard_credential BEFORE INSERT OR UPDATE ON staff.credential
    FOR EACH ROW EXECUTE FUNCTION staff.guard_credential();
ALTER TABLE staff.credential ENABLE ALWAYS TRIGGER guard_credential;

-- The lock on the person makes a suspension and a new session wait for each other.
CREATE FUNCTION staff.guard_session() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    holder text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT p.state INTO holder FROM staff.person AS p WHERE p.id = NEW.person_id FOR UPDATE;
        IF holder IS DISTINCT FROM 'active' OR NEW.ended_at IS NOT NULL OR NOT EXISTS (
            SELECT FROM staff.credential AS c WHERE c.id = NEW.credential_id
                AND c.person_id = NEW.person_id AND c.state = 'active') THEN
            RAISE EXCEPTION 'no session without an active person and key' USING ERRCODE = 'WC003';
        END IF;
        -- The widest `staff.sessionsMax`.
        IF (SELECT count(*) FROM staff.session AS s WHERE s.person_id = NEW.person_id
                AND s.ended_at IS NULL AND s.ends_at > transaction_timestamp()) >= 5 THEN
            RAISE EXCEPTION 'too many sessions' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.ended_at IS NOT NULL
        OR (NEW.id, NEW.person_id, NEW.credential_id, NEW.browser_key, NEW.started_at,
            NEW.ends_at) <> (OLD.id, OLD.person_id, OLD.credential_id, OLD.browser_key,
            OLD.started_at, OLD.ends_at) THEN
        RAISE EXCEPTION 'a session only is seen and ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_session BEFORE INSERT OR UPDATE ON staff.session
    FOR EACH ROW EXECUTE FUNCTION staff.guard_session();
ALTER TABLE staff.session ENABLE ALWAYS TRIGGER guard_session;

-- Whether this person is an access administrator who may still act. The right itself is checked
-- by the request layer against the signed lists.
CREATE FUNCTION staff.is_active(p_person uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM staff.person AS p WHERE p.id = p_person AND p.state = 'active');
$$;

-- One of the first two keys of an invited person who never had one (STF-010).
CREATE FUNCTION staff.enrol(p_person uuid, p_by uuid, p_with uuid, p_id uuid,
    p_credential bytea, p_public bytea, p_thumbprint bytea, p_model text, p_kind text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    holder text;
BEGIN
    SELECT p.state INTO holder FROM staff.person AS p WHERE p.id = p_person FOR UPDATE;
    IF p_by = p_with OR p_person IN (p_by, p_with)
        OR NOT staff.is_active(p_by) OR NOT staff.is_active(p_with) THEN
        RETURN 'signers';
    END IF;
    IF holder IS DISTINCT FROM 'invited'
        OR (SELECT count(*) FROM staff.credential AS c WHERE c.person_id = p_person) >= 2 THEN
        RETURN 'state';
    END IF;
    IF EXISTS (SELECT FROM staff.credential AS c
        WHERE c.credential_id = p_credential OR c.public_key = p_public) THEN
        RETURN 'taken';
    END IF;
    INSERT INTO staff.credential (id, person_id, credential_id, public_key, thumbprint,
        model, kind, state, approved_by)
    VALUES (p_id, p_person, p_credential, p_public, p_thumbprint, p_model, p_kind,
        'active', p_by);
    RETURN 'ok';
END;
$$;

-- A further key of an active person, approved by an administrator who is somebody else
-- (STF-011). The signature of the person's own key is checked by the module and, for the lists,
-- by every part that reads them.
CREATE FUNCTION staff.add_key(p_person uuid, p_admin uuid, p_id uuid, p_credential bytea,
    p_public bytea, p_thumbprint bytea, p_model text, p_kind text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    holder text;
BEGIN
    SELECT p.state INTO holder FROM staff.person AS p WHERE p.id = p_person FOR UPDATE;
    IF p_admin = p_person OR NOT staff.is_active(p_admin) THEN
        RETURN 'signers';
    END IF;
    IF holder IS DISTINCT FROM 'active' OR NOT EXISTS (SELECT FROM staff.credential AS c
        WHERE c.person_id = p_person AND c.state = 'active') THEN
        RETURN 'state';
    END IF;
    IF EXISTS (SELECT FROM staff.credential AS c
        WHERE c.credential_id = p_credential OR c.public_key = p_public) THEN
        RETURN 'taken';
    END IF;
    INSERT INTO staff.credential (id, person_id, credential_id, public_key, thumbprint,
        model, kind, state, approved_by)
    VALUES (p_id, p_person, p_credential, p_public, p_thumbprint, p_model, p_kind,
        'active', p_admin);
    UPDATE staff.person SET version = version + 1 WHERE id = p_person;
    RETURN 'ok';
END;
$$;

-- Ends a key; an active person keeps two (WLT-2761).
CREATE FUNCTION staff.end_key(p_key uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    holder uuid;
    standing text;
BEGIN
    SELECT c.person_id INTO holder FROM staff.credential AS c WHERE c.id = p_key;
    SELECT p.state INTO standing FROM staff.person AS p WHERE p.id = holder FOR UPDATE;
    IF NOT EXISTS (SELECT FROM staff.credential AS c WHERE c.id = p_key AND c.state = 'active')
    THEN
        RETURN 'gone';
    END IF;
    IF standing = 'active' AND (SELECT count(*) FROM staff.credential AS c
        WHERE c.person_id = holder AND c.state = 'active') <= 2 THEN
        RETURN 'two';
    END IF;
    UPDATE staff.credential SET state = 'ended' WHERE id = p_key;
    UPDATE staff.person SET version = version + 1 WHERE id = holder;
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.use_key(p_key uuid) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE staff.credential SET last_used_at = transaction_timestamp()
        WHERE id = p_key AND state = 'active';
$$;

GRANT EXECUTE ON FUNCTION
    staff.enrol(uuid, uuid, uuid, uuid, bytea, bytea, bytea, text, text),
    staff.add_key(uuid, uuid, uuid, bytea, bytea, bytea, text, text),
    staff.end_key(uuid), staff.use_key(uuid)
    TO staff_write;

-- One answer for each key of a caller and an operation; the answer is sealed by the module,
-- because it can hold personal values. Class of advisory locks: 7371.
CREATE TABLE staff.request (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    answer bytea NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('staff.request', 'history');
REVOKE INSERT, UPDATE, DELETE ON staff.request FROM staff_write;

CREATE FUNCTION staff.take_key(p_caller text, p_operation text, p_key uuid, p_content bytea,
    OUT outcome text, OUT first_answer bytea
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found staff.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM staff.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;

CREATE FUNCTION staff.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content bytea, p_answer bytea
) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO staff.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer)
    RETURNING 'DONE';
$$;

GRANT EXECUTE ON FUNCTION staff.take_key(text, text, uuid, bytea),
    staff.keep_answer(text, text, uuid, bytea, bytea)
    TO staff_write;
