-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Account recovery (identity.md §3.7, §4.6): the states, the waiting time, who confirmed and who
-- decided are held here, whoever writes.

CREATE TABLE identity.recovery (
    -- The apr_ ID of the case.
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('forgotten_pin', 'lost_phone', 'lost_phone_and_number',
        'blocked_access')),
    state text NOT NULL DEFAULT 'proving' CHECK (state IN ('proving', 'waiting', 'review',
        'ready', 'completed', 'refused', 'stopped', 'expired')),
    end_reason text CHECK (end_reason IN ('person', 'staff', 'blocked', 'risk', 'review',
        'expired')),
    -- Empty until a good proof says who this is: a start tells nothing about any person.
    party_id uuid REFERENCES identity.access (party_id),
    session_id uuid UNIQUE REFERENCES identity.session (id),
    device_id uuid REFERENCES identity.device (id),
    -- Sealed by the program.
    new_phone bytea CHECK (octet_length(new_phone) <= 256),
    started_by uuid,
    needs_review boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    waiting_since timestamptz,
    wait_until timestamptz,
    completing_at timestamptz,
    completed_at timestamptz,
    -- The request to the PIN service, sealed, while the completion runs.
    sealed_set bytea CHECK (octet_length(sealed_set) <= 32768),
    ended_xid xid8,
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CHECK ((state IN ('refused', 'stopped', 'expired')) = (end_reason IS NOT NULL)),
    CHECK ((state = 'completed') = (completed_at IS NOT NULL)),
    CHECK ((wait_until IS NULL) = (waiting_since IS NULL)),
    CHECK (expires_at > created_at AND expires_at <= created_at + interval '30 days'),
    CHECK (state IN ('proving', 'refused', 'stopped', 'expired') OR party_id IS NOT NULL),
    CHECK (sealed_set IS NULL OR completing_at IS NOT NULL)
);
COMMENT ON TABLE identity.recovery IS 'Recoveries of access.';
CREATE UNIQUE INDEX recovery_open ON identity.recovery (party_id)
    WHERE state IN ('proving', 'waiting', 'review', 'ready');
CREATE INDEX recovery_party ON identity.recovery (party_id);
CREATE INDEX recovery_device ON identity.recovery (device_id);
CREATE INDEX recovery_untold ON identity.recovery (ended_xid) WHERE NOT told;
SELECT kit.keep('identity.recovery', 'state');

CREATE TABLE identity.recovery_confirmation (
    recovery_id uuid NOT NULL REFERENCES identity.recovery (id),
    kind text NOT NULL CHECK (kind IN ('branch', 'agent')),
    -- A member of staff for branch, the party of the agent for agent.
    confirmer uuid NOT NULL,
    second uuid,
    outlet uuid,
    document_kind text NOT NULL CHECK (document_kind ~ '^[a-z][a-z0-9_]{0,63}$'),
    evidence bytea CHECK (octet_length(evidence) BETWEEN 1 AND 16384),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (recovery_id, kind),
    CHECK ((kind = 'branch') = (second IS NOT NULL)),
    CHECK ((kind = 'agent') = (outlet IS NOT NULL AND evidence IS NOT NULL)),
    CHECK (second IS DISTINCT FROM confirmer),
    CHECK (expires_at > at AND expires_at <= at + interval '120 minutes')
);
COMMENT ON TABLE identity.recovery_confirmation IS 'Who saw the person.';
CREATE INDEX recovery_confirmation_by ON identity.recovery_confirmation (confirmer, at);
SELECT kit.keep('identity.recovery_confirmation', 'history');

CREATE TABLE identity.recovery_review (
    recovery_id uuid PRIMARY KEY REFERENCES identity.recovery (id),
    decider uuid NOT NULL,
    second uuid NOT NULL,
    allowed boolean NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    CHECK (second <> decider)
);
COMMENT ON TABLE identity.recovery_review IS 'Decisions of two members of staff.';
SELECT kit.keep('identity.recovery_review', 'history');

CREATE TABLE identity.person_code (
    recovery_id uuid PRIMARY KEY REFERENCES identity.recovery (id),
    scan_hash bytea NOT NULL UNIQUE CHECK (octet_length(scan_hash) = 32),
    digits_hash bytea NOT NULL UNIQUE CHECK (octet_length(digits_hash) = 32),
    made_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK (expires_at > made_at AND expires_at <= made_at + interval '120 minutes')
);
COMMENT ON TABLE identity.person_code IS 'Codes that a person shows, as keyed hashes.';
SELECT kit.keep('identity.person_code', 'state');

CREATE TABLE identity.confirmer (
    party_id uuid PRIMARY KEY,
    outlet_id uuid NOT NULL,
    state text NOT NULL CHECK (state IN ('active', 'ended')),
    since timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ended_at timestamptz,
    changed_by uuid NOT NULL,
    second uuid NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (second <> changed_by),
    CHECK ((state = 'ended') = (ended_at IS NOT NULL))
);
COMMENT ON TABLE identity.confirmer IS 'Agents who may confirm persons.';
SELECT kit.keep('identity.confirmer', 'state');

CREATE TABLE identity.guardian (
    party_id uuid PRIMARY KEY,
    guardian_id uuid NOT NULL,
    cause_id uuid NOT NULL,
    CHECK (guardian_id <> party_id)
);
COMMENT ON TABLE identity.guardian IS 'Children and the guardian who must agree.';
SELECT kit.keep('identity.guardian', 'history');

-- The sets of identity.md §4.6 that can be checked here, with what each still misses. A set with
-- the PIN, a registered phone or the old sign-in is not listed, so none of them completes.
CREATE FUNCTION identity.recovery_sets(p_recovery uuid)
RETURNS TABLE (no integer, kinds text[], missing text[])
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH r AS (SELECT * FROM identity.recovery WHERE id = p_recovery),
    sets (of_case, no, proof) AS (VALUES
        ('forgotten_pin', 1, 'branch'),
        ('lost_phone', 1, 'branch'), ('lost_phone', 1, 'number'),
        ('lost_phone', 2, 'branch'), ('lost_phone', 2, 'wait'),
        ('lost_phone', 3, 'agent'), ('lost_phone', 3, 'number'), ('lost_phone', 3, 'face'),
        ('lost_phone', 3, 'wait'),
        ('lost_phone_and_number', 1, 'branch'), ('lost_phone_and_number', 1, 'wait'),
        ('blocked_access', 1, 'branch')
    ),
    have (proof) AS (
        SELECT p.kind FROM r JOIN identity.session_proof AS p
            ON p.session_id = r.session_id AND p.passed AND p.kind IN ('number', 'face')
        UNION
        SELECT c.kind FROM r JOIN identity.recovery_confirmation AS c ON c.recovery_id = r.id
        WHERE c.expires_at > coalesce(r.waiting_since, transaction_timestamp())
            AND (c.kind <> 'agent' OR EXISTS (SELECT FROM identity.confirmer AS k
                WHERE k.party_id = c.confirmer AND k.state = 'active'))
        UNION
        SELECT 'wait' FROM r WHERE r.wait_until <= transaction_timestamp()
    )
    SELECT s.no, array_agg(s.proof ORDER BY s.proof),
        coalesce(array_agg(s.proof ORDER BY s.proof) FILTER (WHERE h.proof IS NULL), '{}')
    FROM r JOIN sets AS s ON s.of_case = r.kind LEFT JOIN have AS h ON h.proof = s.proof
    GROUP BY s.no ORDER BY s.no;
$$;
GRANT EXECUTE ON FUNCTION identity.recovery_sets(uuid) TO identity_write, identity_read;

CREATE FUNCTION identity.guard_recovery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of record;
    ends boolean := NEW.state IN ('completed', 'refused', 'stopped', 'expired');
    needed text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'proving' OR NEW.wait_until IS NOT NULL OR NEW.completing_at IS NOT NULL
            OR NEW.device_id IS NOT NULL OR NEW.needs_review OR NEW.told
            OR NEW.ended_xid IS NOT NULL THEN
            RAISE EXCEPTION 'a recovery begins proving' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
    ELSIF OLD.state IN ('completed', 'refused', 'stopped', 'expired') THEN
        IF to_jsonb(NEW) - '{told,new_phone,cause_id}'::text[]
                IS DISTINCT FROM to_jsonb(OLD) - '{told,new_phone,cause_id}'::text[]
            OR (NEW.new_phone IS NOT NULL AND NEW.new_phone IS DISTINCT FROM OLD.new_phone)
            OR (OLD.told AND NOT NEW.told) THEN
            RAISE EXCEPTION 'a recovery that ended is fixed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    ELSE
        IF (NEW.id, NEW.kind, NEW.session_id, NEW.started_by, NEW.created_at, NEW.expires_at)
                IS DISTINCT FROM (OLD.id, OLD.kind, OLD.session_id, OLD.started_by,
                    OLD.created_at, OLD.expires_at)
            OR (OLD.party_id IS NOT NULL AND NEW.party_id IS DISTINCT FROM OLD.party_id)
            OR (OLD.device_id IS NOT NULL AND NEW.device_id IS DISTINCT FROM OLD.device_id)
            OR (OLD.needs_review AND NOT NEW.needs_review) THEN
            RAISE EXCEPTION 'a recovery is fixed' USING ERRCODE = 'WC003';
        END IF;
        IF (NEW.wait_until, NEW.waiting_since) IS DISTINCT FROM (OLD.wait_until,
                OLD.waiting_since) AND NOT (OLD.wait_until IS NULL AND OLD.state = 'proving'
                AND NEW.state = 'waiting') THEN
            RAISE EXCEPTION 'the waiting time is fixed' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    -- Who it is: the access has to fit the case, and a block by others needs a decision.
    IF NEW.party_id IS NOT NULL AND (TG_OP = 'INSERT' OR OLD.party_id IS NULL) THEN
        SELECT a.state, a.blocked_by INTO of FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF of.state IS DISTINCT FROM
                (CASE NEW.kind WHEN 'blocked_access' THEN 'blocked' ELSE 'open' END) THEN
            RAISE EXCEPTION 'access does not fit the case' USING ERRCODE = 'WC003';
        END IF;
        NEW.needs_review := NEW.needs_review
            OR (NEW.kind = 'blocked_access' AND of.blocked_by <> 'customer');
    END IF;
    IF TG_OP = 'INSERT' THEN
        RETURN NEW;
    END IF;
    -- The completion starts once, only when ready and after the waiting time.
    IF NEW.completing_at IS DISTINCT FROM OLD.completing_at THEN
        IF NEW.completing_at IS NOT NULL THEN
            IF OLD.completing_at IS NOT NULL OR OLD.state <> 'ready' OR NEW.state <> 'ready'
                OR transaction_timestamp() >= OLD.expires_at
                OR coalesce(OLD.wait_until > transaction_timestamp(), false)
                OR NOT EXISTS (SELECT FROM identity.recovery_sets(NEW.id) AS s
                    WHERE s.missing = '{}') THEN
                RAISE EXCEPTION 'the recovery cannot be completed' USING ERRCODE = 'WC003';
            END IF;
            NEW.completing_at := transaction_timestamp();
        ELSIF NEW.state <> 'ready' THEN
            RAISE EXCEPTION 'a recovery is fixed' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.state = OLD.state THEN
        RETURN NEW;
    END IF;
    IF (OLD.state, NEW.state) NOT IN (('proving', 'waiting'), ('proving', 'review'),
            ('proving', 'ready'), ('proving', 'refused'), ('waiting', 'review'),
            ('waiting', 'ready'), ('waiting', 'refused'), ('review', 'ready'),
            ('review', 'refused'), ('ready', 'completed'), ('proving', 'stopped'),
            ('waiting', 'stopped'), ('review', 'stopped'), ('ready', 'stopped'),
            ('proving', 'expired'), ('waiting', 'expired'), ('review', 'expired'),
            ('ready', 'expired')) THEN
        RAISE EXCEPTION 'state of a recovery refused' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'expired' AND (transaction_timestamp() < OLD.expires_at
            OR OLD.completing_at IS NOT NULL) THEN
        RAISE EXCEPTION 'the recovery is not over' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'completed' THEN
        SELECT a.state INTO of FROM identity.access AS a
        WHERE a.party_id = NEW.party_id FOR SHARE;
        IF OLD.completing_at IS NULL OR of.state IS DISTINCT FROM 'open' THEN
            RAISE EXCEPTION 'the recovery cannot be completed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.state IN ('waiting', 'review', 'ready') THEN
        IF transaction_timestamp() >= OLD.expires_at THEN
            RAISE EXCEPTION 'the recovery is over' USING ERRCODE = 'WC003';
        END IF;
        IF EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = NEW.party_id) THEN
            RAISE EXCEPTION 'a guardian must confirm' USING ERRCODE = 'WC003';
        END IF;
        needed := CASE NEW.state WHEN 'waiting' THEN 'wait' END;
        IF NOT EXISTS (SELECT FROM identity.recovery_sets(NEW.id) AS s
                WHERE s.missing = CASE WHEN needed IS NULL THEN '{}'::text[]
                    ELSE ARRAY[needed] END) THEN
            RAISE EXCEPTION 'no set of proofs' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'waiting' THEN
            NEW.waiting_since := transaction_timestamp();
            IF NEW.wait_until IS NULL
                OR NEW.wait_until < transaction_timestamp() + interval '12 hours'
                OR NEW.wait_until > transaction_timestamp() + interval '14 days 1 hour' THEN
                RAISE EXCEPTION 'the waiting time is out of bounds' USING ERRCODE = 'WC003';
            END IF;
        ELSIF coalesce(OLD.wait_until > transaction_timestamp(), false) THEN
            RAISE EXCEPTION 'the waiting time runs' USING ERRCODE = 'WC003';
        ELSIF NEW.state = 'review' AND NOT NEW.needs_review THEN
            RAISE EXCEPTION 'nothing to decide' USING ERRCODE = 'WC003';
        ELSIF NEW.state = 'ready' AND NEW.needs_review AND NOT EXISTS (
                SELECT FROM identity.recovery_review AS v
                WHERE v.recovery_id = NEW.id AND v.allowed) THEN
            RAISE EXCEPTION 'two members of staff must allow it' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF ends THEN
        NEW.ended_xid := pg_current_xact_id();
        NEW.sealed_set := NULL;
        IF NEW.state <> 'completed' THEN
            NEW.new_phone := NULL;
        ELSE
            NEW.completed_at := transaction_timestamp();
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.recovery
    FOR EACH ROW EXECUTE FUNCTION identity.guard_recovery();
ALTER TABLE identity.recovery ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.after_recovery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id IS NOT NULL AND (TG_OP = 'INSERT' OR OLD.party_id IS NULL) THEN
        INSERT INTO identity.signal (kind, party_id, approval_id)
        VALUES ('recovery_started', NEW.party_id, NEW.id);
    END IF;
    IF TG_OP = 'INSERT' OR NEW.state = OLD.state
        OR NEW.state NOT IN ('completed', 'refused', 'stopped', 'expired') THEN
        RETURN NULL;
    END IF;
    IF NEW.party_id IS NOT NULL THEN
        INSERT INTO identity.signal (kind, party_id, approval_id)
        VALUES (CASE NEW.state WHEN 'completed' THEN 'recovery_completed'
            ELSE 'recovery_stopped' END, NEW.party_id, NEW.id);
    END IF;
    UPDATE identity.session SET state = 'ended', end_reason = 'recovery',
        ended_at = transaction_timestamp(), phone = NULL
    WHERE id = NEW.session_id AND state = 'starting';
    -- An objection against a recovery that has begun to wait, or whose new PIN may be set
    -- already, blocks the access at once.
    IF NEW.state = 'stopped'
        AND (NEW.waiting_since IS NOT NULL OR OLD.completing_at IS NOT NULL)
        AND NEW.end_reason IN ('person', 'staff') THEN
        UPDATE identity.access SET state = 'blocked', reason = 'objection',
            blocked_by = CASE NEW.end_reason WHEN 'staff' THEN 'staff' ELSE 'customer' END
        WHERE party_id = NEW.party_id AND state = 'open';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_end AFTER INSERT OR UPDATE ON identity.recovery
    FOR EACH ROW EXECUTE FUNCTION identity.after_recovery();
ALTER TABLE identity.recovery ENABLE ALWAYS TRIGGER after_end;

-- A block, a closing or a reading-only access stops a running recovery in the same change.
CREATE FUNCTION identity.stop_recoveries() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE identity.recovery SET state = 'stopped', end_reason = 'blocked'
    WHERE party_id = NEW.party_id AND state IN ('proving', 'waiting', 'review', 'ready');
    RETURN NULL;
END;
$$;
CREATE TRIGGER stop_recoveries AFTER UPDATE OF state ON identity.access
    FOR EACH ROW WHEN (NEW.state <> OLD.state AND NEW.state <> 'open')
    EXECUTE FUNCTION identity.stop_recoveries();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER stop_recoveries;

CREATE FUNCTION identity.guard_confirmation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of record;
BEGIN
    SELECT r.state, r.party_id, r.expires_at INTO of FROM identity.recovery AS r
    WHERE r.id = NEW.recovery_id FOR NO KEY UPDATE;
    IF of.state IS DISTINCT FROM 'proving' OR of.party_id IS NULL
        OR transaction_timestamp() >= of.expires_at THEN
        RAISE EXCEPTION 'no recovery waits for this' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.kind = 'agent' THEN
        IF NEW.confirmer = of.party_id THEN
            RAISE EXCEPTION 'nobody confirms the own person' USING ERRCODE = 'WC003';
        END IF;
        PERFORM pg_advisory_xact_lock(hashtextextended(NEW.confirmer::text, 2));
        IF NOT EXISTS (SELECT FROM identity.confirmer AS k WHERE k.party_id = NEW.confirmer
                AND k.outlet_id = NEW.outlet AND k.state = 'active') THEN
            RAISE EXCEPTION 'not a confirmer' USING ERRCODE = 'WC003';
        END IF;
        IF EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = of.party_id
                AND g.guardian_id = NEW.confirmer)
            OR EXISTS (SELECT FROM identity.recovery_confirmation AS c
                JOIN identity.recovery AS r ON r.id = c.recovery_id
                WHERE c.confirmer = NEW.confirmer AND r.party_id = of.party_id) THEN
            RAISE EXCEPTION 'this confirmer may not confirm this person' USING ERRCODE = 'WC003';
        END IF;
        -- The most that identity.agentConfirmationsPerDay can be; the program holds its value.
        IF (SELECT count(*) FROM identity.recovery_confirmation AS c
                WHERE c.confirmer = NEW.confirmer
                    AND c.at > transaction_timestamp() - interval '24 hours') >= 20 THEN
            RAISE EXCEPTION 'too many confirmations' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    NEW.at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.recovery_confirmation
    FOR EACH ROW EXECUTE FUNCTION identity.guard_confirmation();
ALTER TABLE identity.recovery_confirmation ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.guard_review() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of record;
BEGIN
    SELECT r.state, r.started_by INTO of FROM identity.recovery AS r
    WHERE r.id = NEW.recovery_id FOR NO KEY UPDATE;
    IF of.state IS DISTINCT FROM 'review' THEN
        RAISE EXCEPTION 'nothing to decide' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.decider = of.started_by OR NEW.second = of.started_by
        OR EXISTS (SELECT FROM identity.recovery_confirmation AS c
            WHERE c.recovery_id = NEW.recovery_id
                AND (c.confirmer IN (NEW.decider, NEW.second)
                    OR c.second IN (NEW.decider, NEW.second))) THEN
        RAISE EXCEPTION 'who started or confirmed does not decide' USING ERRCODE = 'WC003';
    END IF;
    NEW.at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.recovery_review
    FOR EACH ROW EXECUTE FUNCTION identity.guard_review();
ALTER TABLE identity.recovery_review ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.guard_person_code() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- A code is good once and in time; only a new code takes its place.
    IF ((NEW.scan_hash, NEW.digits_hash) IS NOT DISTINCT FROM (OLD.scan_hash, OLD.digits_hash)
            AND (OLD.used_at IS NOT NULL OR (NEW.made_at, NEW.expires_at)
                IS DISTINCT FROM (OLD.made_at, OLD.expires_at)))
        OR (NEW.used_at IS NOT NULL
            AND (OLD.used_at IS NOT NULL OR transaction_timestamp() >= OLD.expires_at)) THEN
        RAISE EXCEPTION 'the code is used up' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON identity.person_code
    FOR EACH ROW EXECUTE FUNCTION identity.guard_person_code();
ALTER TABLE identity.person_code ENABLE ALWAYS TRIGGER guard;

-- While a completion runs, the person is not served: no session, approval or code.
CREATE FUNCTION identity.completing(person uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM identity.recovery AS r
        WHERE r.party_id = person AND r.state = 'ready' AND r.completing_at IS NOT NULL);
$$;
GRANT EXECUTE ON FUNCTION identity.completing(uuid) TO identity_write, identity_read;

CREATE FUNCTION identity.guard_completing() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    person uuid;
BEGIN
    IF TG_TABLE_NAME = 'approval_state' THEN
        SELECT a.party_id INTO person FROM identity.approval AS a WHERE a.id = NEW.approval_id;
    ELSE
        person := NEW.party_id;
    END IF;
    IF identity.completing(person) THEN
        RAISE EXCEPTION 'a recovery is being completed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_completing BEFORE INSERT OR UPDATE ON identity.session
    FOR EACH ROW WHEN (NEW.state = 'active') EXECUTE FUNCTION identity.guard_completing();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_completing;
CREATE TRIGGER guard_completing BEFORE INSERT ON identity.approval_state
    FOR EACH ROW WHEN (NEW.state IN ('granted', 'used'))
    EXECUTE FUNCTION identity.guard_completing();
ALTER TABLE identity.approval_state ENABLE ALWAYS TRIGGER guard_completing;
CREATE TRIGGER guard_completing BEFORE INSERT OR UPDATE ON identity.payer_code
    FOR EACH ROW WHEN (NEW.state IN ('active', 'redeemed'))
    EXECUTE FUNCTION identity.guard_completing();
ALTER TABLE identity.payer_code ENABLE ALWAYS TRIGGER guard_completing;

-- A child gets no phone without the guardian, and no way to show that evidence is built.
CREATE FUNCTION identity.guard_child() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = NEW.party_id) THEN
        RAISE EXCEPTION 'a guardian must confirm' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_child BEFORE UPDATE OF state ON identity.device
    FOR EACH ROW WHEN (NEW.state = 'trusted' AND OLD.state = 'registered')
    EXECUTE FUNCTION identity.guard_child();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER guard_child;

-- Passkeys of the business portal and the one-time numbers that they sign (identity.md §2.8,
-- IDN-025). A passkey is added once by one approval, its counter only goes up, and a removed one
-- stays removed.
CREATE TABLE identity.passkey (
    id text PRIMARY KEY CHECK (id ~ '^[A-Za-z0-9_-]{1,64}$'),
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    thumbprint text NOT NULL CHECK (thumbprint ~ '^[A-Za-z0-9_-]{43}$'),
    -- Sealed by the program.
    name bytea NOT NULL CHECK (octet_length(name) <= 256),
    sign_count bigint NOT NULL CHECK (sign_count BETWEEN 0 AND 4294967295),
    approval_id uuid NOT NULL UNIQUE,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'removed')),
    added_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    used_at timestamptz,
    removed_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK ((state = 'removed') = (removed_at IS NOT NULL))
);
COMMENT ON TABLE identity.passkey IS 'Passkeys, which only open sessions of the portal.';
CREATE INDEX passkey_by_party ON identity.passkey (party_id, added_at, id)
    WHERE state = 'active';
SELECT kit.keep('identity.passkey', 'state');

CREATE FUNCTION identity.guard_passkey() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' OR NEW.used_at IS NOT NULL THEN
            RAISE EXCEPTION 'passkey begins unused' USING ERRCODE = 'WC003';
        END IF;
        NEW.added_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.state = 'removed'
        OR (NEW.id, NEW.party_id, NEW.public_key, NEW.thumbprint, NEW.name, NEW.approval_id,
            NEW.added_at) IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.public_key,
            OLD.thumbprint, OLD.name, OLD.approval_id, OLD.added_at) THEN
        RAISE EXCEPTION 'passkey is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'removed' THEN
        IF (NEW.sign_count, NEW.used_at) IS DISTINCT FROM (OLD.sign_count, OLD.used_at) THEN
            RAISE EXCEPTION 'passkey is fixed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.sign_count <= OLD.sign_count THEN
        RAISE EXCEPTION 'counter of a passkey did not go up' USING ERRCODE = 'WC003';
    ELSE
        NEW.used_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.passkey
    FOR EACH ROW EXECUTE FUNCTION identity.guard_passkey();
ALTER TABLE identity.passkey ENABLE ALWAYS TRIGGER guard;
CREATE TRIGGER guard_child BEFORE INSERT ON identity.passkey
    FOR EACH ROW EXECUTE FUNCTION identity.guard_child();
ALTER TABLE identity.passkey ENABLE ALWAYS TRIGGER guard_child;

-- A change of a passkey is noted; a removal ends the sessions that a passkey opened.
CREATE FUNCTION identity.after_passkey() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' OR (NEW.state = 'removed' AND OLD.state = 'active') THEN
        INSERT INTO identity.signal (kind, party_id, key)
        VALUES ('key_changed', NEW.party_id, NEW.thumbprint);
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.state = 'removed' AND OLD.state = 'active' THEN
        UPDATE identity.session SET state = 'ended', end_reason = 'device_removed',
            ended_at = transaction_timestamp(), phone = NULL
        WHERE party_id = NEW.party_id AND path = 'web' AND way = 'key' AND state <> 'ended';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_change AFTER INSERT OR UPDATE ON identity.passkey
    FOR EACH ROW EXECUTE FUNCTION identity.after_passkey();
ALTER TABLE identity.passkey ENABLE ALWAYS TRIGGER after_change;

CREATE FUNCTION identity.after_closed_passkeys() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE identity.passkey SET state = 'removed', removed_at = transaction_timestamp()
    WHERE party_id = NEW.party_id AND state = 'active';
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_closed AFTER UPDATE OF state ON identity.access
    FOR EACH ROW WHEN (NEW.state = 'closed' AND NEW.state <> OLD.state)
    EXECUTE FUNCTION identity.after_closed_passkeys();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER after_closed;

CREATE TABLE identity.challenge (
    -- A keyed hash of the one-time number.
    number_hash bytea PRIMARY KEY CHECK (octet_length(number_hash) = 32),
    session_id uuid NOT NULL REFERENCES identity.session (id),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    cause_id uuid NOT NULL,
    CHECK (expires_at <= created_at + interval '5 minutes')
);
COMMENT ON TABLE identity.challenge IS 'One-time numbers for passkeys, as keyed hashes.';
SELECT kit.keep('identity.challenge', 'state');

CREATE FUNCTION identity.guard_challenge() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.used_at IS NOT NULL THEN
            RAISE EXCEPTION 'number begins unused' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF OLD.used_at IS NOT NULL OR NEW.used_at IS NULL
        OR transaction_timestamp() >= OLD.expires_at
        OR (NEW.number_hash, NEW.session_id, NEW.created_at, NEW.expires_at)
            IS DISTINCT FROM (OLD.number_hash, OLD.session_id, OLD.created_at, OLD.expires_at) THEN
        RAISE EXCEPTION 'number is used up' USING ERRCODE = 'WC003';
    END IF;
    NEW.used_at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.challenge
    FOR EACH ROW EXECUTE FUNCTION identity.guard_challenge();
ALTER TABLE identity.challenge ENABLE ALWAYS TRIGGER guard;

-- The sign-in to the business portal (identity.md §4.8, IDN-090..092): the key that the browser
-- made, one code that is good for one scan, the number to choose and the yes of the phone.
CREATE TABLE identity.web_sign_in (
    session_id uuid PRIMARY KEY REFERENCES identity.session (id),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    thumbprint text NOT NULL CHECK (thumbprint ~ '^[A-Za-z0-9_-]{43}$'),
    code_hash bytea NOT NULL UNIQUE CHECK (octet_length(code_hash) = 32),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    code_expires_at timestamptz NOT NULL,
    party_id uuid REFERENCES identity.access (party_id),
    device_id uuid REFERENCES identity.device (id),
    approval_id uuid UNIQUE REFERENCES identity.approval (id),
    number smallint CHECK (number BETWEEN 10 AND 99),
    evidence bytea CHECK (octet_length(evidence) <= 16384),
    cause_id uuid NOT NULL,
    CHECK (code_expires_at <= created_at + interval '120 seconds'),
    CHECK (num_nulls(party_id, device_id, approval_id, number) IN (0, 4)),
    CHECK (evidence IS NULL OR party_id IS NOT NULL)
);
COMMENT ON TABLE identity.web_sign_in IS 'Sign-ins of a browser.';
SELECT kit.keep('identity.web_sign_in', 'state');

CREATE FUNCTION identity.guard_web_sign_in() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.party_id IS NOT NULL OR NEW.evidence IS NOT NULL THEN
            RAISE EXCEPTION 'code begins unscanned' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
        RETURN NEW;
    END IF;
    IF (NEW.session_id, NEW.public_key, NEW.thumbprint, NEW.code_hash, NEW.created_at,
            NEW.code_expires_at) IS DISTINCT FROM (OLD.session_id, OLD.public_key,
            OLD.thumbprint, OLD.code_hash, OLD.created_at, OLD.code_expires_at) THEN
        RAISE EXCEPTION 'sign-in of a browser is fixed' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.party_id, NEW.device_id, NEW.approval_id, NEW.number) IS DISTINCT FROM
            (OLD.party_id, OLD.device_id, OLD.approval_id, OLD.number)
        AND (OLD.party_id IS NOT NULL OR transaction_timestamp() >= OLD.code_expires_at) THEN
        RAISE EXCEPTION 'code is good for one scan' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.evidence IS DISTINCT FROM OLD.evidence AND (OLD.evidence IS NOT NULL
        OR (SELECT s.state FROM identity.approval_state AS s
            WHERE s.approval_id = NEW.approval_id ORDER BY s.no DESC LIMIT 1)
            IS DISTINCT FROM 'granted') THEN
        RAISE EXCEPTION 'no yes of the phone' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.web_sign_in
    FOR EACH ROW EXECUTE FUNCTION identity.guard_web_sign_in();
ALTER TABLE identity.web_sign_in ENABLE ALWAYS TRIGGER guard;

-- A session of a browser begins only with a passkey that signed a number of this sign-in, or with
-- the yes of the phone that scanned its code, and only for the key of the browser that began it.
CREATE FUNCTION identity.guard_web_session() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'active' THEN
        IF NEW.token_no <> OLD.token_no
            AND OLD.last_token_at < transaction_timestamp() - interval '30 minutes' THEN
            RAISE EXCEPTION 'session was idle too long' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.channel <> 'business' OR NEW.device_id IS NOT NULL
        OR NEW.expires_at > transaction_timestamp() + interval '24 hours'
        OR EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = NEW.party_id)
        OR NOT EXISTS (SELECT FROM identity.web_sign_in AS w
            WHERE w.session_id = NEW.id AND w.thumbprint = NEW.key AND (
                (NEW.way = 'code' AND w.party_id = NEW.party_id AND w.evidence IS NOT NULL)
                OR (NEW.way = 'key'
                    AND EXISTS (SELECT FROM identity.challenge AS c WHERE c.session_id = NEW.id
                        AND c.used_at = transaction_timestamp())
                    AND EXISTS (SELECT FROM identity.passkey AS p WHERE p.party_id = NEW.party_id
                        AND p.state = 'active' AND p.used_at = transaction_timestamp())))) THEN
        RAISE EXCEPTION 'no proof for this browser' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_web BEFORE UPDATE ON identity.session
    FOR EACH ROW WHEN (NEW.path = 'web' AND NEW.state = 'active')
    EXECUTE FUNCTION identity.guard_web_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_web;
CREATE FUNCTION identity.refuse_web_session() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'a browser session begins with a proof' USING ERRCODE = 'WC003';
END;
$$;
CREATE TRIGGER guard_web_begin BEFORE INSERT ON identity.session
    FOR EACH ROW WHEN (NEW.path = 'web' AND NEW.state <> 'starting')
    EXECUTE FUNCTION identity.refuse_web_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_web_begin;

-- Sessions on USSD (identity.md §4.10, IDN-110): begun by a number alone, one at a time for a
-- person, one for each session of the operator, and at most three minutes long.
ALTER TABLE identity.session ADD CONSTRAINT session_ussd CHECK (channel <> 'ussd'
    OR (path = 'ussd' AND device_id IS NULL AND way IN ('none', 'pin')
        AND expires_at <= created_at + interval '3 minutes'));
CREATE UNIQUE INDEX session_ussd_one ON identity.session (party_id)
    WHERE channel = 'ussd' AND state <> 'ended';
CREATE UNIQUE INDEX session_ussd_once ON identity.session (key) WHERE channel = 'ussd';

CREATE FUNCTION identity.guard_ussd_begin() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> 'active' OR NEW.way IS DISTINCT FROM 'none'
        OR NEW.sign_in_evidence IS NOT NULL THEN
        RAISE EXCEPTION 'a session on USSD begins without PIN' USING ERRCODE = 'WC003';
    END IF;
    IF EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = NEW.party_id) THEN
        RAISE EXCEPTION 'a guardian must confirm' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_ussd_begin BEFORE INSERT ON identity.session
    FOR EACH ROW WHEN (NEW.channel = 'ussd') EXECUTE FUNCTION identity.guard_ussd_begin();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_ussd_begin;

-- Signals that come with another row (identity.md §15, IDN-123).
CREATE FUNCTION identity.note_refused_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.signal (kind, party_id, ref)
    VALUES ('evidence_refused', NEW.party_id, NEW.request)
    ON CONFLICT (kind, ref) WHERE ref IS NOT NULL DO NOTHING;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER INSERT ON identity.approval_refused
    FOR EACH ROW EXECUTE FUNCTION identity.note_refused_approval();
ALTER TABLE identity.approval_refused ENABLE ALWAYS TRIGGER note;

CREATE FUNCTION identity.note_confirmation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.signal (kind, party_id, approval_id)
    SELECT 'person_confirmed', r.party_id, r.id FROM identity.recovery AS r
    WHERE r.id = NEW.recovery_id AND r.party_id IS NOT NULL;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER INSERT ON identity.recovery_confirmation
    FOR EACH ROW EXECUTE FUNCTION identity.note_confirmation();
ALTER TABLE identity.recovery_confirmation ENABLE ALWAYS TRIGGER note;

-- A person or the other phone has said no to a question (identity.md §3.5).
CREATE FUNCTION identity.note_no() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.signal (kind, party_id, approval_id)
    SELECT 'approval_refused', a.party_id, a.id FROM identity.approval AS a
    WHERE a.id = NEW.approval_id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER INSERT ON identity.approval_state
    FOR EACH ROW WHEN (NEW.state = 'refused') EXECUTE FUNCTION identity.note_no();
ALTER TABLE identity.approval_state ENABLE ALWAYS TRIGGER note;

CREATE FUNCTION identity.note_device_limit() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'limited' AND OLD.state <> 'limited' THEN
        INSERT INTO identity.signal (kind, party_id, device_id)
        VALUES ('device_limited', NEW.party_id, NEW.id);
    ELSIF NEW.state = 'removed' AND OLD.state <> 'removed'
        AND NEW.removed_reason = 'enrolment_refused' THEN
        INSERT INTO identity.signal (kind, party_id, device_id)
        VALUES ('enrolment_refused', NEW.party_id, NEW.id);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note_limit AFTER UPDATE OF state ON identity.device
    FOR EACH ROW EXECUTE FUNCTION identity.note_device_limit();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER note_limit;

CREATE INDEX confirmer_by_state ON identity.confirmer (state, party_id);

-- A sign-in that `risk` has challenged (identity.md §4.9, IDN-122): it opens only with a proof
-- other than the one that was shown first.
CREATE TABLE identity.risk_challenge (
    session_id uuid PRIMARY KEY REFERENCES identity.session (id),
    way text NOT NULL CHECK (way IN ('pin', 'device')),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.risk_challenge IS 'Sign-ins that need a second proof.';
SELECT kit.keep('identity.risk_challenge', 'history');

CREATE FUNCTION identity.guard_challenged() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'active' AND OLD.state = 'starting' AND EXISTS (
            SELECT FROM identity.risk_challenge AS c
            WHERE c.session_id = NEW.id AND c.way = NEW.way) THEN
        RAISE EXCEPTION 'another proof is needed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_challenged BEFORE UPDATE OF state ON identity.session
    FOR EACH ROW EXECUTE FUNCTION identity.guard_challenged();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_challenged;
