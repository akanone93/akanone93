-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Emergency access (STF-040 to STF-042) and the tools that use the sign-in. An emergency access
-- is no right: no function that asks for a right reads it (STF-041).

CREATE TABLE staff.procedure (cause_id uuid NOT NULL, name text PRIMARY KEY);
SELECT kit.keep('staff.procedure', 'history');

-- The ID is that of the change whose two approvals carry the access.
CREATE TABLE staff.emergency (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY REFERENCES staff.change,
    person_id uuid NOT NULL REFERENCES staff.person,
    requested_by uuid NOT NULL REFERENCES staff.person,
    cell_id uuid NOT NULL,
    procedure text NOT NULL REFERENCES staff.procedure,
    -- The reason, sealed for this row; its keyed hash stands in the signed text.
    reason_sealed bytea NOT NULL,
    reason_hash bytea NOT NULL CHECK (octet_length(reason_hash) = 32),
    life_seconds integer NOT NULL CHECK (life_seconds BETWEEN 900 AND 14400),
    from_at timestamptz,
    until_at timestamptz,
    result text CHECK (result IN ('in_order', 'finding')),
    checked_by uuid REFERENCES staff.person,
    checked_with uuid REFERENCES staff.person,
    ended_told boolean NOT NULL DEFAULT false,
    version bigint NOT NULL DEFAULT 1,
    CHECK ((from_at IS NULL) = (until_at IS NULL)),
    CHECK (until_at > from_at
        AND until_at <= from_at + make_interval(secs => life_seconds)),
    CHECK ((result IS NULL) = (checked_by IS NULL) AND (result IS NULL) = (checked_with IS NULL)),
    CHECK (checked_by <> checked_with AND person_id NOT IN (checked_by, checked_with)
        AND requested_by NOT IN (checked_by, checked_with))
);
CREATE INDEX emergency_person ON staff.emergency (person_id, id);
CREATE INDEX emergency_requester ON staff.emergency (requested_by, id);
CREATE INDEX emergency_over ON staff.emergency (until_at) WHERE NOT ended_told;
SELECT kit.keep('staff.emergency', 'state');

-- What this module records of an access, one row for each step, never changed (STF-040). The
-- steps on a machine stand in the chains of the machine and of walletctl.
CREATE TABLE staff.emergency_step (
    cause_id uuid NOT NULL,
    emergency_id uuid NOT NULL REFERENCES staff.emergency,
    step text NOT NULL CHECK (step IN ('requested', 'started', 'checked', 'ended')),
    outcome text NOT NULL CHECK (outcome IN ('ok', 'in_order', 'finding')),
    at timestamptz NOT NULL,
    PRIMARY KEY (emergency_id, step)
);
SELECT kit.keep('staff.emergency_step', 'history');

CREATE TABLE staff.client (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    name text NOT NULL UNIQUE CHECK (name ~ '^[a-z][a-z0-9_]{1,39}$'),
    redirect_addresses text[] NOT NULL CHECK (cardinality(redirect_addresses) BETWEEN 1 AND 10),
    groups text[] NOT NULL CHECK (cardinality(groups) > 0
        AND groups <@ ARRAY['cell', 'guard', 'safety', 'release']),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    version bigint NOT NULL DEFAULT 1,
    change_id uuid NOT NULL
);
SELECT kit.keep('staff.client', 'state');

REVOKE INSERT, UPDATE ON staff.procedure, staff.emergency, staff.emergency_step, staff.client
    FROM staff_write;

CREATE FUNCTION staff.guard_emergency() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.from_at IS NOT NULL OR NEW.result IS NOT NULL THEN
            RAISE EXCEPTION 'an access begins requested' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.person_id, NEW.requested_by, NEW.cell_id, NEW.procedure, NEW.life_seconds,
            NEW.reason_sealed, NEW.reason_hash)
            <> (OLD.id, OLD.person_id, OLD.requested_by, OLD.cell_id, OLD.procedure,
                OLD.life_seconds, OLD.reason_sealed, OLD.reason_hash)
        OR (OLD.from_at IS NOT NULL
            AND (NEW.from_at, NEW.until_at) IS DISTINCT FROM (OLD.from_at, OLD.until_at))
        OR (OLD.result IS NOT NULL AND (NEW.result, NEW.checked_by, NEW.checked_with)
            IS DISTINCT FROM (OLD.result, OLD.checked_by, OLD.checked_with)) THEN
        RAISE EXCEPTION 'an access cannot change so' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.from_at IS NULL AND NEW.from_at IS NOT NULL AND NOT EXISTS (
        SELECT FROM staff.change AS c WHERE c.id = NEW.id AND c.state = 'applied') THEN
        RAISE EXCEPTION 'an access starts after two approvals' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_emergency BEFORE INSERT OR UPDATE ON staff.emergency
    FOR EACH ROW EXECUTE FUNCTION staff.guard_emergency();
ALTER TABLE staff.emergency ENABLE ALWAYS TRIGGER guard_emergency;

CREATE FUNCTION staff.note_emergency_step() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        INSERT INTO staff.emergency_step (emergency_id, step, outcome, at)
            VALUES (NEW.id, 'requested', 'ok', transaction_timestamp());
        RETURN NULL;
    END IF;
    IF OLD.from_at IS NULL AND NEW.from_at IS NOT NULL THEN
        INSERT INTO staff.emergency_step (emergency_id, step, outcome, at)
            VALUES (NEW.id, 'started', 'ok', NEW.from_at);
    END IF;
    IF OLD.result IS NULL AND NEW.result IS NOT NULL THEN
        INSERT INTO staff.emergency_step (emergency_id, step, outcome, at)
            VALUES (NEW.id, 'checked', NEW.result, transaction_timestamp());
    END IF;
    IF NEW.ended_told AND NOT OLD.ended_told THEN
        INSERT INTO staff.emergency_step (emergency_id, step, outcome, at)
            VALUES (NEW.id, 'ended', 'ok', NEW.until_at);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note_emergency_step AFTER INSERT OR UPDATE ON staff.emergency
    FOR EACH ROW EXECUTE FUNCTION staff.note_emergency_step();
ALTER TABLE staff.emergency ENABLE ALWAYS TRIGGER note_emergency_step;

-- The text whose digest the approvers sign.
CREATE FUNCTION staff.emergency_text(p_person uuid, p_cell uuid, p_procedure text,
    p_reason_hash bytea, p_life integer
) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.signed_text(jsonb_build_array('emergency', p_person, p_cell, p_procedure,
        encode(p_reason_hash, 'hex'), p_life));
$$;

-- Whether this person may ask: the procedure is delivered and no earlier access of the person is
-- open or unchecked. Holds the person until the end of the transaction.
CREATE FUNCTION staff.may_request(p_person uuid, p_procedure text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM staff.person AS p WHERE p.id = p_person AND p.state = 'active' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'inactive';
    END IF;
    IF NOT EXISTS (SELECT FROM staff.procedure AS x WHERE x.name = p_procedure) THEN
        RETURN 'unknown';
    END IF;
    IF EXISTS (SELECT FROM staff.emergency AS e JOIN staff.change AS c ON c.id = e.id
        WHERE e.person_id = p_person AND e.result IS NULL AND (e.from_at IS NOT NULL
            OR (c.state IN ('waiting', 'approved') AND c.expires_at > transaction_timestamp())))
    THEN
        RETURN 'unchecked';
    END IF;
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.add_emergency(p_id uuid, p_person uuid, p_by uuid, p_cell uuid,
    p_procedure text, p_reason_sealed bytea, p_reason_hash bytea, p_life integer
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found text;
BEGIN
    found := staff.may_request(p_person, p_procedure);
    IF found <> 'ok' THEN
        RETURN found;
    END IF;
    IF NOT EXISTS (SELECT FROM staff.change AS c WHERE c.id = p_id AND c.prepared_by = p_by
        AND c.op = 'staff.ApproveEmergency' AND c.digest = sha256(convert_to(
            staff.emergency_text(p_person, p_cell, p_procedure, p_reason_hash, p_life),
            'UTF8'))) THEN
        RETURN 'differs';
    END IF;
    INSERT INTO staff.emergency (id, person_id, requested_by, cell_id, procedure, reason_sealed,
        reason_hash, life_seconds)
    VALUES (p_id, p_person, p_by, p_cell, p_procedure, p_reason_sealed, p_reason_hash, p_life);
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.start_emergency(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e staff.emergency;
    found record;
BEGIN
    SELECT x.* INTO e FROM staff.emergency AS x WHERE x.id = p_id FOR UPDATE;
    IF e.id IS NULL THEN
        RETURN 'gone';
    END IF;
    IF e.from_at IS NOT NULL THEN
        RETURN 'over';
    END IF;
    SELECT * INTO found FROM staff.consume('staff.ApproveEmergency', p_id::text,
        sha256(convert_to(staff.emergency_text(e.person_id, e.cell_id, e.procedure, e.reason_hash,
            e.life_seconds), 'UTF8')));
    IF found.word <> 'ok' THEN
        RETURN found.word;
    END IF;
    UPDATE staff.emergency SET from_at = transaction_timestamp(),
        until_at = transaction_timestamp() + make_interval(secs => life_seconds),
        version = version + 1 WHERE id = p_id;
    RETURN 'ok';
END;
$$;

-- What walletctl and recovery ask. A refused check ends the use at once.
CREATE FUNCTION staff.emergency_active(p_person uuid, p_procedure text, p_cell uuid)
RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM staff.emergency AS e
        JOIN staff.person AS p ON p.id = e.person_id AND p.state = 'active'
        WHERE e.person_id = p_person AND e.procedure = p_procedure AND e.cell_id = p_cell
            AND e.from_at <= transaction_timestamp() AND e.until_at > transaction_timestamp()
            AND e.result IS DISTINCT FROM 'finding');
$$;

CREATE FUNCTION staff.check_emergency(p_id uuid, p_by uuid, p_with uuid, p_result text)
RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    e staff.emergency;
BEGIN
    SELECT x.* INTO e FROM staff.emergency AS x WHERE x.id = p_id FOR UPDATE;
    IF e.id IS NULL OR e.from_at IS NULL THEN
        RETURN 'gone';
    END IF;
    IF staff.same_human(p_by, e.person_id) OR staff.same_human(p_with, e.person_id)
        OR staff.same_human(p_by, e.requested_by) OR staff.same_human(p_with, e.requested_by)
        OR staff.same_human(p_by, p_with) THEN
        RETURN 'own';
    END IF;
    IF NOT staff.act(p_by, ARRAY['wallet.staff.emergency_approve'])
        OR NOT staff.act(p_with, ARRAY['wallet.staff.emergency_approve']) THEN
        RETURN 'right';
    END IF;
    -- "In order" is said only of an access that is over; a finding at any time.
    IF e.result IS NOT NULL
        OR (p_result <> 'finding' AND e.until_at > transaction_timestamp()) THEN
        RETURN 'over';
    END IF;
    UPDATE staff.emergency SET result = p_result, checked_by = p_by, checked_with = p_with,
        version = version + 1 WHERE id = p_id;
    RETURN 'ok';
END;
$$;

CREATE FUNCTION staff.end_emergencies() RETURNS SETOF uuid
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE staff.emergency SET ended_told = true
        WHERE NOT ended_told AND until_at <= transaction_timestamp()
    RETURNING id;
$$;

-- Exact addresses over TLS: no pattern, no query, no fragment, no name of a user (STF-050).
CREATE FUNCTION staff.client_text(p_id uuid, p_name text, p_addresses text[], p_groups text[],
    p_key bytea
) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.signed_text(jsonb_build_array('client', p_id, p_name, to_jsonb(p_addresses),
        to_jsonb(p_groups), encode(p_key, 'hex')));
$$;

CREATE FUNCTION staff.put_client(p_id uuid, p_name text, p_addresses text[], p_groups text[],
    p_key bytea, p_ref text
) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found record;
BEGIN
    IF EXISTS (SELECT FROM unnest(p_addresses) AS a WHERE a !~
        '^https://[a-z0-9]([a-z0-9.-]*[a-z0-9])?(:[0-9]{1,5})?(/[A-Za-z0-9._~/-]*)?$') THEN
        RETURN 'address';
    END IF;
    IF EXISTS (SELECT FROM staff.client AS x WHERE x.name = p_name AND x.id <> p_id) THEN
        RETURN 'taken';
    END IF;
    SELECT * INTO found FROM staff.consume('staff.PutClient', p_ref, sha256(convert_to(
        staff.client_text(p_id, p_name, p_addresses, p_groups, p_key), 'UTF8')));
    IF found.word <> 'ok' THEN
        RETURN found.word;
    END IF;
    INSERT INTO staff.client AS x (id, name, redirect_addresses, groups, public_key, change_id)
    VALUES (p_id, p_name, p_addresses, p_groups, p_key, found.change_id)
    ON CONFLICT (id) DO UPDATE SET name = excluded.name,
        redirect_addresses = excluded.redirect_addresses, groups = excluded.groups,
        public_key = excluded.public_key, version = x.version + 1, change_id = excluded.change_id;
    RETURN 'ok';
END;
$$;

GRANT EXECUTE ON FUNCTION staff.emergency_text(uuid, uuid, text, bytea, integer),
    staff.client_text(uuid, text, text[], text[], bytea),
    staff.emergency_active(uuid, text, uuid)
    TO staff_write, staff_read;
GRANT EXECUTE ON FUNCTION staff.may_request(uuid, text),
    staff.add_emergency(uuid, uuid, uuid, uuid, text, bytea, bytea, integer), staff.start_emergency(uuid),
    staff.check_emergency(uuid, uuid, uuid, text), staff.end_emergencies(),
    staff.put_client(uuid, text, text[], text[], bytea, text)
    TO staff_write;

-- recovery.md §6.
INSERT INTO staff.procedure (name) VALUES ('part.replace'), ('part.rollback'), ('key.replace'),
    ('credential.replace'), ('cell.prepare'), ('cell.restore'), ('cell.replay'),
    ('cell.compare'), ('cell.level'), ('books.undo'), ('people.inform'), ('day.repeat');
