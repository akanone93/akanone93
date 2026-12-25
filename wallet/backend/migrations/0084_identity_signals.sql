-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Signals of sign-in, session and phone (identity.md §15). The database writes them with the
-- change itself, whoever makes it; the program tells them as events in the same transaction.
-- A signal holds IDs and codes only.

CREATE TABLE identity.signal (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
    kind text NOT NULL CHECK (kind IN ('signed_in', 'sign_in_failed', 'session_ended',
        'new_device', 'device_removed', 'device_blocked', 'key_changed', 'foreign_device',
        'cooling_off_started', 'access_blocked', 'access_unblocked')),
    party_id uuid NOT NULL,
    session_id uuid,
    device_id uuid,
    key text CHECK (key ~ '^[A-Za-z0-9_-]{43}$'),
    first boolean NOT NULL DEFAULT false,
    code text CHECK (code ~ '^WLT-[0-9]{4}$'),
    approval_id uuid,
    -- Keyed hash of the cause, so that a repeat notes nothing again.
    ref bytea CHECK (octet_length(ref) = 32),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.signal IS 'What happened to sign-ins, sessions, phones and access.';
CREATE INDEX signal_untold ON identity.signal (xid) WHERE NOT told;
CREATE INDEX signal_by_party ON identity.signal (party_id, id DESC);
CREATE UNIQUE INDEX signal_once ON identity.signal (kind, ref) WHERE ref IS NOT NULL;
SELECT kit.keep('identity.signal', 'state');

CREATE FUNCTION identity.guard_signal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.told OR to_jsonb(NEW) - '{told,cause_id}'::text[]
            IS DISTINCT FROM to_jsonb(OLD) - '{told,cause_id}'::text[] THEN
        RAISE EXCEPTION 'a signal is fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON identity.signal
    FOR EACH ROW EXECUTE FUNCTION identity.guard_signal();
ALTER TABLE identity.signal ENABLE ALWAYS TRIGGER guard;

CREATE FUNCTION identity.note_session() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id IS NOT NULL AND NEW.state <> OLD.state
        AND (NEW.state = 'ended' OR (NEW.state = 'active' AND OLD.state = 'starting')) THEN
        INSERT INTO identity.signal (kind, party_id, session_id, device_id)
        VALUES (CASE NEW.state WHEN 'ended' THEN 'session_ended' ELSE 'signed_in' END,
            NEW.party_id, NEW.id, NEW.device_id);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER UPDATE OF state ON identity.session
    FOR EACH ROW EXECUTE FUNCTION identity.note_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER note;

CREATE FUNCTION identity.note_device() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    what text := CASE
        WHEN NEW.state = 'removed' THEN 'device_removed'
        WHEN NEW.state = 'blocked' THEN 'device_blocked'
        WHEN NEW.state = 'trusted' AND OLD.state = 'registered' THEN 'new_device' END;
BEGIN
    IF what IS NOT NULL AND NEW.state <> OLD.state THEN
        INSERT INTO identity.signal (kind, party_id, device_id, first)
        VALUES (what, NEW.party_id, NEW.id, what = 'new_device' AND NOT EXISTS (
            SELECT FROM identity.device AS d WHERE d.party_id = NEW.party_id
                AND d.id <> NEW.id AND d.trusted_at IS NOT NULL));
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER UPDATE OF state ON identity.device
    FOR EACH ROW EXECUTE FUNCTION identity.note_device();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER note;

CREATE FUNCTION identity.note_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.kind = 'approval' AND (TG_OP = 'INSERT'
        OR (NEW.ended_at IS NOT NULL AND OLD.ended_at IS NULL)) THEN
        INSERT INTO identity.signal (kind, party_id, device_id, key)
        VALUES ('key_changed', NEW.party_id, NEW.device_id, NEW.thumbprint);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER INSERT OR UPDATE ON identity.device_key
    FOR EACH ROW EXECUTE FUNCTION identity.note_key();
ALTER TABLE identity.device_key ENABLE ALWAYS TRIGGER note;

CREATE FUNCTION identity.note_access() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND (NEW.state = 'blocked'
        OR (OLD.state = 'blocked' AND NEW.state = 'open')) THEN
        INSERT INTO identity.signal (kind, party_id)
        VALUES (CASE NEW.state WHEN 'blocked' THEN 'access_blocked'
            ELSE 'access_unblocked' END, NEW.party_id);
    END IF;
    IF NEW.cooling_off_until IS DISTINCT FROM OLD.cooling_off_until THEN
        INSERT INTO identity.signal (kind, party_id)
        VALUES ('cooling_off_started', NEW.party_id);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER UPDATE ON identity.access
    FOR EACH ROW EXECUTE FUNCTION identity.note_access();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER note;
