-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Blocking, roles, the change of the number and of the PIN (identity.md §3.1, IDN-056,
-- IDN-060..062, IDN-075, IDN-076, IDN-079, IDN-009).

ALTER TABLE identity.signal DROP CONSTRAINT signal_kind_check;
ALTER TABLE identity.signal ADD CONSTRAINT signal_kind_check CHECK (kind IN ('signed_in',
    'sign_in_failed', 'role_changed', 'session_ended', 'new_device', 'device_removed',
    'device_blocked', 'device_limited', 'key_changed', 'pin_changed', 'pin_locked',
    'sim_changed', 'sim_check_missing', 'cooling_off_started', 'person_confirmed',
    'recovery_started', 'recovery_stopped', 'recovery_completed', 'approval_refused',
    'payer_code_made', 'payer_code_refused', 'access_blocked', 'access_unblocked',
    'envelope_refused', 'foreign_device', 'evidence_refused', 'enrolment_refused',
    'recovery_proof_refused', 'token_rate_reached'));

-- A change of the role opens a new session on the evidence of the same sign-in: the evidence
-- stands once for each sign-in, and each session is followed once.
ALTER TABLE identity.session ADD COLUMN switched_from uuid REFERENCES identity.session (id);
ALTER TABLE identity.session ALTER COLUMN acting_for TYPE text;
ALTER TABLE identity.session ADD CONSTRAINT session_acting CHECK (
    (acting_for IS NULL OR (switched_from IS NOT NULL
        AND acting_for ~ '^[a-z]{3}_[0-9a-z]{26}$'))
    AND (role = 'customer' OR (role IN ('agent', 'merchant', 'business')
        AND acting_for IS NOT NULL)));
DROP INDEX identity.session_evidence_once;
CREATE UNIQUE INDEX session_evidence_once ON identity.session (sha256(sign_in_evidence))
    WHERE switched_from IS NULL;
CREATE UNIQUE INDEX session_switch_once ON identity.session (switched_from)
    WHERE switched_from IS NOT NULL;
CREATE INDEX session_by_acting ON identity.session (acting_for) WHERE state <> 'ended';

CREATE FUNCTION identity.guard_switch() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF NEW.switched_from IS DISTINCT FROM OLD.switched_from THEN
            RAISE EXCEPTION 'session is fixed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.switched_from IS NOT NULL AND NOT EXISTS (
        SELECT FROM identity.session AS o WHERE o.id = NEW.switched_from
            AND o.state = 'ended' AND o.end_reason = 'role_switched'
            AND (o.party_id, o.device_id, o.key, o.way, o.signed_in_at, o.sign_in_evidence,
                o.channel, o.path) IS NOT DISTINCT FROM (NEW.party_id, NEW.device_id, NEW.key,
                NEW.way, NEW.signed_in_at, NEW.sign_in_evidence, NEW.channel, NEW.path)
            AND NEW.expires_at <= o.expires_at) THEN
        RAISE EXCEPTION 'no sign-in to switch from' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_switch BEFORE INSERT OR UPDATE ON identity.session
    FOR EACH ROW EXECUTE FUNCTION identity.guard_switch();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_switch;

-- Nothing is asked for confirmation while the access is not open.
CREATE FUNCTION identity.guard_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    access_state text;
BEGIN
    SELECT a.state INTO access_state FROM identity.access AS a
    WHERE a.party_id = NEW.party_id FOR SHARE;
    IF access_state IS DISTINCT FROM 'open' THEN
        RAISE EXCEPTION 'access is closed to this person' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.approval
    FOR EACH ROW EXECUTE FUNCTION identity.guard_approval();
ALTER TABLE identity.approval ENABLE ALWAYS TRIGGER guard;

-- The other phone of a second proof is not one that was trusted while the cooling-off runs.
CREATE FUNCTION identity.fresh_phone(phone uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM identity.device AS d
        JOIN identity.access AS a ON a.party_id = d.party_id
        WHERE d.id = phone AND a.cooling_off_until > transaction_timestamp()
            AND d.trusted_at >= a.security_event_at);
$$;
GRANT EXECUTE ON FUNCTION identity.fresh_phone(uuid) TO identity_write;

CREATE FUNCTION identity.guard_question() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.asked_device IS NOT NULL AND identity.fresh_phone(NEW.asked_device) THEN
        RAISE EXCEPTION 'a new phone is not the other phone' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_fresh BEFORE INSERT ON identity.question
    FOR EACH ROW EXECUTE FUNCTION identity.guard_question();
ALTER TABLE identity.question ENABLE ALWAYS TRIGGER guard_fresh;

CREATE TABLE identity.phone_change (
    action_key uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    number_hash bytea NOT NULL CHECK (octet_length(number_hash) = 32),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.phone_change IS 'Changes of the phone number that were handed over.';
CREATE INDEX phone_change_by_party ON identity.phone_change (party_id);
SELECT kit.keep('identity.phone_change', 'history');

CREATE FUNCTION identity.guard_phone_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of record;
BEGIN
    SELECT a.state, a.cooling_off_until INTO of FROM identity.access AS a
    WHERE a.party_id = NEW.party_id FOR NO KEY UPDATE;
    IF of.state IS DISTINCT FROM 'open' OR of.cooling_off_until > transaction_timestamp() THEN
        RAISE EXCEPTION 'the number cannot change now' USING ERRCODE = 'WC003';
    END IF;
    NEW.at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON identity.phone_change
    FOR EACH ROW EXECUTE FUNCTION identity.guard_phone_change();
ALTER TABLE identity.phone_change ENABLE ALWAYS TRIGGER guard;

-- Counts and notes a change in one step; the lock on the access makes two at once one by one.
CREATE FUNCTION identity.note_phone_change(person uuid, key uuid, number bytea, most integer,
    proven boolean)
RETURNS text LANGUAGE plpgsql VOLATILE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    of record;
    noted record;
BEGIN
    SELECT a.state, a.cooling_off_until INTO of FROM identity.access AS a
    WHERE a.party_id = person FOR NO KEY UPDATE;
    SELECT p.party_id, p.number_hash INTO noted FROM identity.phone_change AS p
    WHERE p.action_key = key;
    IF FOUND THEN
        RETURN CASE WHEN noted.party_id = person AND noted.number_hash = number
            THEN 'repeat' ELSE 'reused' END;
    END IF;
    IF NOT proven THEN
        RETURN 'unproven';
    END IF;
    IF of.state IS DISTINCT FROM 'open' THEN
        RETURN 'blocked';
    END IF;
    IF of.cooling_off_until > transaction_timestamp() THEN
        RETURN 'cooling';
    END IF;
    IF (SELECT count(*) FROM identity.phone_change AS p WHERE p.party_id = person) >= most THEN
        RETURN 'limit';
    END IF;
    INSERT INTO identity.phone_change (action_key, party_id, number_hash)
    VALUES (key, person, number);
    UPDATE identity.access SET security_event = 'phone_changed',
        security_event_at = transaction_timestamp() WHERE party_id = person;
    RETURN 'noted';
END;
$$;
GRANT EXECUTE ON FUNCTION identity.note_phone_change(uuid, uuid, bytea, integer, boolean)
    TO identity_write;
