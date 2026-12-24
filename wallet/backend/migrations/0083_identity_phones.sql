-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A new phone (identity.md §4.5, §4.6): it waits with its sign-in until the proofs and the PIN
-- are there, and only then becomes a phone of a person. No person gets more than five phones
-- and no cooling-off is ever shortened, whoever asks.

CREATE TABLE identity.pending_phone (
    session_id uuid PRIMARY KEY REFERENCES identity.session (id),
    device_id uuid NOT NULL UNIQUE,
    phone_key bytea NOT NULL CHECK (octet_length(phone_key) BETWEEN 33 AND 200),
    hardware_proof bytea NOT NULL CHECK (octet_length(hardware_proof) BETWEEN 1 AND 16384),
    approval_key bytea CHECK (octet_length(approval_key) BETWEEN 33 AND 200),
    name text NOT NULL CHECK (char_length(name) <= 40),
    model text NOT NULL CHECK (char_length(model) <= 40),
    system text NOT NULL CHECK (char_length(system) <= 40),
    content text NOT NULL CHECK (octet_length(content) <= 8192),
    face_proof bytea CHECK (octet_length(face_proof) <= 16384),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.pending_phone IS 'Phones of sign-ins that are not finished.';
SELECT kit.keep('identity.pending_phone', 'passing');

CREATE FUNCTION identity.guard_pending() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM FROM identity.session AS s
        WHERE s.id = NEW.session_id AND s.state = 'starting' AND s.path = 'new_device'
            AND transaction_timestamp() < s.expires_at FOR SHARE;
        IF NOT FOUND OR NEW.face_proof IS NOT NULL THEN
            RAISE EXCEPTION 'no sign-in waits for a phone' USING ERRCODE = 'WC003';
        END IF;
    ELSIF to_jsonb(NEW) - '{face_proof,cause_id}'::text[]
            IS DISTINCT FROM to_jsonb(OLD) - '{face_proof,cause_id}'::text[]
        OR OLD.face_proof IS NOT NULL THEN
        RAISE EXCEPTION 'a waiting phone is fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.pending_phone
    FOR EACH ROW EXECUTE FUNCTION identity.guard_pending();
ALTER TABLE identity.pending_phone ENABLE ALWAYS TRIGGER guard;

-- The setting `identity.maxDevices` is at most this. The row of the access is held, so that
-- two phones cannot be trusted past the limit at the same moment.
CREATE FUNCTION identity.guard_phone_count() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM identity.access AS a WHERE a.party_id = NEW.party_id FOR NO KEY UPDATE;
    IF (SELECT count(*) FROM identity.device AS d WHERE d.party_id = NEW.party_id
            AND d.id <> NEW.id AND d.state IN ('trusted', 'limited', 'blocked')) >= 5 THEN
        RAISE EXCEPTION 'too many phones' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_count BEFORE UPDATE OF state ON identity.device
    FOR EACH ROW WHEN (NEW.state = 'trusted' AND OLD.state = 'registered')
    EXECUTE FUNCTION identity.guard_phone_count();
ALTER TABLE identity.device ENABLE ALWAYS TRIGGER guard_count;

CREATE FUNCTION identity.guard_cooling_off() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.cooling_off_until IS NULL OR NEW.cooling_off_until < OLD.cooling_off_until THEN
        RAISE EXCEPTION 'a cooling-off is not shortened' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_cooling_off BEFORE UPDATE OF cooling_off_until ON identity.access
    FOR EACH ROW WHEN (OLD.cooling_off_until IS NOT NULL)
    EXECUTE FUNCTION identity.guard_cooling_off();
ALTER TABLE identity.access ENABLE ALWAYS TRIGGER guard_cooling_off;

CREATE INDEX session_by_device_used ON identity.session (device_id, last_token_at);
