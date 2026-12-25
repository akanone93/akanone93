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
