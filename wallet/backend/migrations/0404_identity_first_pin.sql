-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The first PIN (identity.md §3.1, §4.4, IDN-014, IDN-130). Who is expected decides which
-- proofs the PIN service gets. A first PIN is marked before the PIN service is asked, so that a
-- stop between the two is finished by the same request. Never a PIN or an envelope: a hash.

CREATE TABLE identity.expected (
    party_id uuid PRIMARY KEY,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.expected IS 'Persons who have money before their first PIN.';
SELECT kit.keep('identity.expected', 'history');

CREATE TABLE identity.first_pin (
    session_id uuid PRIMARY KEY REFERENCES identity.session (id),
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    entries bytea NOT NULL CHECK (octet_length(entries) = 32),
    set_at timestamptz,
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.first_pin IS 'First PINs that were begun, by the sign-in.';
CREATE UNIQUE INDEX first_pin_once ON identity.first_pin (party_id) WHERE set_at IS NOT NULL;
CREATE INDEX first_pin_by_party ON identity.first_pin (party_id);
SELECT kit.keep('identity.first_pin', 'passing');

-- A first PIN is begun only by a running sign-in of a new phone, for a person who never had a
-- phone; what was set stays as it is.
CREATE FUNCTION identity.guard_first_pin() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        PERFORM FROM identity.session AS s
        WHERE s.id = NEW.session_id AND s.state = 'starting' AND s.path = 'new_device'
            AND transaction_timestamp() < s.expires_at FOR SHARE;
        IF NOT FOUND OR NEW.set_at IS NOT NULL OR EXISTS (SELECT FROM identity.device AS d
                WHERE d.party_id = NEW.party_id AND d.trusted_at IS NOT NULL) THEN
            RAISE EXCEPTION 'no first PIN can be set' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.set_at IS NOT NULL
        OR (NEW.session_id, NEW.party_id) IS DISTINCT FROM (OLD.session_id, OLD.party_id) THEN
        RAISE EXCEPTION 'a first PIN is fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.first_pin
    FOR EACH ROW EXECUTE FUNCTION identity.guard_first_pin();
ALTER TABLE identity.first_pin ENABLE ALWAYS TRIGGER guard;
