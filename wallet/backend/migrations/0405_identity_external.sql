-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The bank's own sign-in (identity.md §2.8, IDN-035, IDN-036). A code of the bank counts once,
-- a sign-in takes one code, and it becomes a session only for the person who is linked to the
-- subject that the bank has named. Only keyed hashes of state, nonce, code and subject.

CREATE TABLE identity.external_link (
    issuer text NOT NULL CHECK (char_length(issuer) <= 2000),
    subject_hash bytea NOT NULL CHECK (octet_length(subject_hash) = 32),
    party_id uuid NOT NULL REFERENCES identity.access (party_id),
    cause_id uuid NOT NULL,
    PRIMARY KEY (issuer, subject_hash)
);
COMMENT ON TABLE identity.external_link IS 'Persons at the bank''s own sign-in.';
CREATE INDEX external_link_by_party ON identity.external_link (party_id);
SELECT kit.keep('identity.external_link', 'history');

CREATE TABLE identity.external_sign_in (
    session_id uuid PRIMARY KEY REFERENCES identity.session (id),
    state_hash bytea NOT NULL CHECK (octet_length(state_hash) = 32),
    nonce_hash bytea NOT NULL CHECK (octet_length(nonce_hash) = 32),
    challenge text NOT NULL CHECK (challenge ~ '^[A-Za-z0-9_-]{43}$'),
    subject_hash bytea CHECK (octet_length(subject_hash) = 32),
    party_id uuid REFERENCES identity.access (party_id),
    evidence bytea CHECK (octet_length(evidence) = 32),
    cause_id uuid NOT NULL,
    CHECK ((party_id IS NULL) = (evidence IS NULL)),
    CHECK ((party_id IS NULL) = (subject_hash IS NULL))
);
COMMENT ON TABLE identity.external_sign_in IS 'Sign-ins that go to the bank.';
SELECT kit.keep('identity.external_sign_in', 'state');

CREATE TABLE identity.external_code (
    hash bytea PRIMARY KEY CHECK (octet_length(hash) = 32),
    session_id uuid NOT NULL UNIQUE REFERENCES identity.external_sign_in (session_id),
    cause_id uuid NOT NULL
);
COMMENT ON TABLE identity.external_code IS 'Codes of the bank that were handed in.';
SELECT kit.keep('identity.external_code', 'history');

-- The answer of the bank is noted once, for a person who is linked to its subject.
CREATE FUNCTION identity.guard_external() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.party_id IS NOT NULL THEN
            RAISE EXCEPTION 'the bank has not answered yet' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.party_id IS NOT NULL
        OR (NEW.session_id, NEW.state_hash, NEW.nonce_hash, NEW.challenge)
            IS DISTINCT FROM (OLD.session_id, OLD.state_hash, OLD.nonce_hash, OLD.challenge)
        OR (NEW.party_id IS NOT NULL AND NOT EXISTS (SELECT FROM identity.external_link AS l
            WHERE l.party_id = NEW.party_id AND l.subject_hash = NEW.subject_hash)) THEN
        RAISE EXCEPTION 'answer of the bank refused' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON identity.external_sign_in
    FOR EACH ROW EXECUTE FUNCTION identity.guard_external();
ALTER TABLE identity.external_sign_in ENABLE ALWAYS TRIGGER guard;

-- A sign-in at the bank is one of a browser (IDN-092) and holds to all of its rules; its proof
-- is the answer of the bank for the linked person, and no passkey or code takes its place.
CREATE OR REPLACE FUNCTION identity.guard_web_session() RETURNS trigger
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
                (NEW.path = 'web' AND NEW.way = 'code' AND w.party_id = NEW.party_id
                    AND w.evidence IS NOT NULL)
                OR (NEW.path = 'web' AND NEW.way = 'key'
                    AND EXISTS (SELECT FROM identity.challenge AS c WHERE c.session_id = NEW.id
                        AND c.used_at = transaction_timestamp())
                    AND EXISTS (SELECT FROM identity.passkey AS p WHERE p.party_id = NEW.party_id
                        AND p.state = 'active' AND p.used_at = transaction_timestamp()))
                OR (NEW.path = 'external' AND NEW.way = 'code'
                    AND EXISTS (SELECT FROM identity.external_sign_in AS e
                        WHERE e.session_id = NEW.id AND e.party_id = NEW.party_id)))) THEN
        RAISE EXCEPTION 'no proof for this browser' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER guard_web ON identity.session;
CREATE TRIGGER guard_web BEFORE UPDATE ON identity.session
    FOR EACH ROW WHEN (NEW.path IN ('web', 'external') AND NEW.state = 'active')
    EXECUTE FUNCTION identity.guard_web_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_web;
DROP TRIGGER guard_web_begin ON identity.session;
CREATE TRIGGER guard_web_begin BEFORE INSERT ON identity.session
    FOR EACH ROW WHEN (NEW.path IN ('web', 'external') AND NEW.state <> 'starting')
    EXECUTE FUNCTION identity.refuse_web_session();
ALTER TABLE identity.session ENABLE ALWAYS TRIGGER guard_web_begin;
