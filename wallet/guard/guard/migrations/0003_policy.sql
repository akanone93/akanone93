-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Proposals, signatures and objections of the policy. Versions rise without gaps, a loosening
-- version waits at least a day, and no version is changed or deleted.

ALTER TABLE guard.policy ADD COLUMN loosens boolean NOT NULL DEFAULT false;

CREATE TABLE guard.policy_proposal (
    signed             bytea PRIMARY KEY CHECK (octet_length(signed) = 32),
    content            text NOT NULL,
    statement          text NOT NULL,
    nonce              bytea NOT NULL CHECK (octet_length(nonce) = 32),
    credential         bytea NOT NULL,
    authenticator_data bytea NOT NULL,
    client_data_json   bytea NOT NULL,
    signature          bytea NOT NULL,
    at                 bigint NOT NULL
);

-- Who has signed a version: two different persons.
CREATE TABLE guard.policy_signature (
    version integer NOT NULL REFERENCES guard.policy (version),
    staff   text NOT NULL,
    PRIMARY KEY (version, staff)
);

CREATE TABLE guard.policy_objection (
    version integer PRIMARY KEY REFERENCES guard.policy (version),
    staff   text NOT NULL,
    reason  text NOT NULL CHECK (reason <> ''),
    at      bigint NOT NULL
);

CREATE FUNCTION guard.enter_policy() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF NEW.version <> (SELECT coalesce(max(version), 0) + 1 FROM guard.policy) THEN
        RAISE EXCEPTION 'guard: not the next policy';
    END IF;
    IF NEW.loosens AND NEW.effective_at < (SELECT last_at FROM guard.head) + 86400000 THEN
        RAISE EXCEPTION 'guard: a loosening waits';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER enter BEFORE INSERT ON guard.policy
    FOR EACH ROW EXECUTE FUNCTION guard.enter_policy();

-- An objection stops only what does not act yet.
CREATE FUNCTION guard.enter_objection() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM guard.policy p, guard.head h
        WHERE p.version = NEW.version AND p.loosens AND p.effective_at > h.last_at) THEN
        RAISE EXCEPTION 'guard: this policy acts';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER enter BEFORE INSERT ON guard.policy_objection
    FOR EACH ROW EXECUTE FUNCTION guard.enter_objection();

DO $$
DECLARE name text;
BEGIN
    FOREACH name IN ARRAY ARRAY['policy_proposal', 'policy_signature', 'policy_objection'] LOOP
        EXECUTE format('CREATE TRIGGER kept BEFORE UPDATE OR DELETE OR TRUNCATE ON guard.%I
            FOR EACH STATEMENT EXECUTE FUNCTION guard.refuse()', name);
        EXECUTE format('GRANT SELECT, INSERT ON guard.%I TO wallet_guard', name);
    END LOOP;
END
$$;
CREATE TRIGGER kept_as_it_is BEFORE UPDATE ON guard.policy
    FOR EACH STATEMENT EXECUTE FUNCTION guard.refuse();
CREATE TRIGGER changed AFTER INSERT ON guard.policy_objection
    FOR EACH STATEMENT EXECUTE FUNCTION guard.registers_changed();

REVOKE ALL ON FUNCTION guard.enter_policy(), guard.enter_objection() FROM PUBLIC;
GRANT INSERT ON guard.policy TO wallet_guard;
