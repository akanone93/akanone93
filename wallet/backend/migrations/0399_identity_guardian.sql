-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The yes of the guardian of a child (identity.md §4.6, IDN-130): every phone, the first PIN and
-- a recovery of a child stand on a question to the guardian, answered on a phone of the guardian
-- within identity.requestLifetime, and used in the change that gives the child the means.

DO $$
DECLARE
    old record;
BEGIN
    FOR old IN SELECT conname FROM pg_constraint
        WHERE conrelid = 'identity.approval'::regclass AND contype = 'c'
            AND pg_get_constraintdef(oid) LIKE '%expires_at%'
    LOOP
        EXECUTE format('ALTER TABLE identity.approval DROP CONSTRAINT %I', old.conname);
    END LOOP;
END;
$$;
ALTER TABLE identity.approval ADD CONSTRAINT approval_lifetime CHECK (expires_at <= created_at
    + CASE WHEN subject = 'guardian' THEN interval '72 hours' ELSE interval '5 minutes' END);
ALTER TABLE identity.approval ADD CONSTRAINT approval_guardian CHECK (subject <> 'guardian'
    OR (kind = 'request' AND level = 'approve' AND content IS NOT NULL));

CREATE TABLE identity.guardian_question (
    approval_id uuid PRIMARY KEY REFERENCES identity.approval (id),
    child_id uuid NOT NULL REFERENCES identity.guardian (party_id),
    phone_key text NOT NULL CHECK (phone_key ~ '^[A-Za-z0-9_-]{43}$'),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.guardian_question IS 'For which child and phone a guardian is asked.';
CREATE INDEX guardian_question_by ON identity.guardian_question (child_id, phone_key);
SELECT kit.keep('identity.guardian_question', 'history');

CREATE FUNCTION identity.guard_guardian_question() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM identity.approval AS a
            JOIN identity.guardian AS g ON g.guardian_id = a.party_id
            WHERE a.id = NEW.approval_id AND a.subject = 'guardian'
                AND g.party_id = NEW.child_id) THEN
        RAISE EXCEPTION 'only the guardian is asked' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.guardian_question
    FOR EACH ROW EXECUTE FUNCTION identity.guard_guardian_question();
ALTER TABLE identity.guardian_question ENABLE ALWAYS TRIGGER guard;

-- The yes counts when it is used in this very transaction: by the guardian, whose access is
-- open, signed on a trusted phone of the guardian, over a question for the key of this phone.
CREATE FUNCTION identity.guardian_agreed(child uuid, phone uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (
        SELECT FROM identity.guardian AS g
        JOIN identity.guardian_question AS q ON q.child_id = g.party_id
        JOIN identity.approval AS a ON a.id = q.approval_id AND a.party_id = g.guardian_id
        JOIN identity.evidence AS e ON e.approval_id = a.id
        JOIN identity.access AS x ON x.party_id = g.guardian_id AND x.state = 'open'
        JOIN identity.device_key AS k ON k.thumbprint = q.phone_key AND k.kind = 'phone'
            AND k.party_id = g.party_id AND k.device_id = e.action_key
        WHERE g.party_id = child AND e.used_at = transaction_timestamp()
            AND a.expires_at > transaction_timestamp()
            AND (phone IS NULL OR k.device_id = phone)
            AND EXISTS (SELECT FROM identity.approval_proof AS p
                JOIN identity.device AS d ON d.id = p.device_id
                WHERE p.approval_id = a.id AND d.party_id = g.guardian_id
                    AND d.state = 'trusted'))
$$;
GRANT EXECUTE ON FUNCTION identity.guardian_agreed(uuid, uuid) TO identity_write, identity_read;

CREATE FUNCTION identity.guard_child_phone() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = NEW.party_id)
        AND (TG_OP = 'INSERT' OR NOT identity.guardian_agreed(NEW.party_id, NEW.id)) THEN
        RAISE EXCEPTION 'a guardian must confirm' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER guard_child ON identity.device;
CREATE TRIGGER guard_child BEFORE UPDATE OF state ON identity.device
    FOR EACH ROW WHEN (NEW.state = 'trusted' AND OLD.state = 'registered')
    EXECUTE FUNCTION identity.guard_child_phone();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER guard_child;
CREATE TRIGGER guard_child_begin BEFORE INSERT ON identity.device
    FOR EACH ROW WHEN (NEW.state <> 'registered')
    EXECUTE FUNCTION identity.guard_child_phone();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER guard_child_begin;

CREATE FUNCTION identity.guard_child_recovery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM identity.guardian AS g WHERE g.party_id = NEW.party_id)
        AND NOT identity.guardian_agreed(NEW.party_id, NULL) THEN
        RAISE EXCEPTION 'a guardian must confirm' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_child BEFORE UPDATE OF state ON identity.recovery
    FOR EACH ROW WHEN (NEW.state = 'completed' AND OLD.state <> 'completed')
    EXECUTE FUNCTION identity.guard_child_recovery();
ALTER TABLE identity.recovery ENABLE ALWAYS TRIGGER guard_child;

-- A question to a guardian waits for up to three days.
CREATE OR REPLACE FUNCTION identity.cancel_approvals() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO identity.approval_state (approval_id, state)
    SELECT a.id, 'cancelled' FROM identity.approval AS a
    WHERE a.party_id = NEW.party_id AND a.created_at > transaction_timestamp() - interval '72 hours'
        AND (SELECT s.state FROM identity.approval_state AS s WHERE s.approval_id = a.id
            ORDER BY s.no DESC LIMIT 1) IN ('review', 'open', 'partial', 'granted');
    RETURN NULL;
END;
$$;

-- A recovery of a child may wait and be reviewed like any other; it completes only with the yes
-- above.
CREATE OR REPLACE FUNCTION identity.guard_recovery() RETURNS trigger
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
