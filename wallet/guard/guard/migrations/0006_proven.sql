-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Every change of a register that decides something is kept with its proof in one chain, whose
-- end the guard seals with its own key. The role writes no register but through functions. The
-- program reads the chain and believes no row that it does not prove.

CREATE TABLE guard.journal (
    n        bigint PRIMARY KEY CHECK (n > 0),
    register text NOT NULL CHECK (register !~ '\n'),
    name     text NOT NULL CHECK (name !~ '\n'),
    proof    bytea NOT NULL,
    hash     bytea NOT NULL CHECK (octet_length(hash) = 32)
);

CREATE TABLE guard.seal (
    one       boolean PRIMARY KEY DEFAULT true CHECK (one),
    n         bigint NOT NULL,
    signature bytea NOT NULL
);

CREATE FUNCTION guard.note(kind text, row_name text, evidence bytea) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
DECLARE last bigint; prev bytea;
BEGIN
    PERFORM 1 FROM guard.head FOR UPDATE;
    SELECT j.n, j.hash INTO last, prev FROM guard.journal j ORDER BY j.n DESC LIMIT 1;
    INSERT INTO guard.journal VALUES (coalesce(last, 0) + 1, kind, row_name, evidence,
        sha256(coalesce(prev, decode(repeat('00', 32), 'hex'))
            || convert_to(kind || chr(10) || row_name || chr(10), 'UTF8') || sha256(evidence)));
END
$$;

CREATE FUNCTION guard.put_seal(upto bigint, signed bytea) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO guard.seal AS s (n, signature) VALUES (upto, signed)
        ON CONFLICT (one) DO UPDATE SET n = excluded.n, signature = excluded.signature
        WHERE excluded.n > s.n
$$;

CREATE FUNCTION guard.put_key(thumb text, party text, sort text, public bytea, added bigint,
    held boolean, signed bytea, body text, screen text, pin text) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO guard.approval_key (thumbprint, party_id, kind, public_key, added_at, waiting,
        enrolment, content, shown, pin_proof)
        VALUES (thumb, party, sort, public, added, held, signed, body, screen, pin)
$$;

CREATE FUNCTION guard.wait_keys(since bigint) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ UPDATE guard.approval_key SET waiting = true WHERE added_at > since AND NOT waiting $$;

CREATE FUNCTION guard.put_ended_key(thumb text, ended_at bigint) RETURNS boolean
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    INSERT INTO guard.ended_key (thumbprint, at) VALUES (thumb, ended_at)
        ON CONFLICT (thumbprint) DO NOTHING;
    RETURN FOUND;
END
$$;

CREATE FUNCTION guard.put_quiet(party text, why text, happened bigint, begun bigint)
    RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    INSERT INTO guard.quiet (party_id, cause, event, since) VALUES (party, why, happened, begun)
        ON CONFLICT (party_id, cause, event) DO NOTHING;
    RETURN FOUND;
END
$$;

CREATE FUNCTION guard.put_ceremony(number bigint, list bytea) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ INSERT INTO guard.staff_ceremony (n, payload) VALUES (number, list) $$;

-- Keys of a ceremony come only before any single entry.
CREATE FUNCTION guard.put_staff_key(id bytea, who text, public bytea, since text, until text,
    acts bigint, ceremony boolean, over boolean) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF ceremony AND EXISTS (SELECT FROM guard.staff_credential WHERE NOT by_ceremony) THEN
        RAISE EXCEPTION 'guard: no further ceremony';
    END IF;
    INSERT INTO guard.staff_credential (credential, staff, public_key, first_day, last_day,
        acts_from, by_ceremony, ended)
        VALUES (id, who, public, since, until, acts, ceremony, over);
END
$$;

CREATE FUNCTION guard.end_staff_key(id bytea) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ UPDATE guard.staff_credential SET ended = true WHERE credential = id $$;

-- A right that is given waits at least a day.
CREATE FUNCTION guard.put_assigned(who text, sort text, what text, since text, until text,
    acts bigint, over boolean) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF NOT over AND acts < (SELECT last_at FROM guard.head) + 86400000 THEN
        RAISE EXCEPTION 'guard: a right waits';
    END IF;
    INSERT INTO guard.staff_assigned (staff, kind, name, first_day, last_day, acts_from, ended)
        VALUES (who, sort, what, since, until, acts, over);
END
$$;

CREATE FUNCTION guard.end_assigned(who text, sort text, what text) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    UPDATE guard.staff_assigned SET ended = true
        WHERE staff = who AND kind = sort AND name = what AND NOT ended
$$;

CREATE FUNCTION guard.put_gone(who text) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ INSERT INTO guard.staff_gone (staff) VALUES (who) $$;

CREATE FUNCTION guard.put_withdrawn(who text, sort text, what text, taken bigint) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO guard.staff_withdrawn (staff, kind, name, at) VALUES (who, sort, what, taken)
        ON CONFLICT DO NOTHING
$$;

CREATE FUNCTION guard.put_content(entry bytea) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ INSERT INTO guard.staff_content (hash) VALUES (entry) $$;

CREATE FUNCTION guard.put_proposal(named bytea, body text, stated text, salt bytea,
    id bytea, device bytea, browser bytea, sealed bytea, moment bigint) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO guard.policy_proposal (signed, content, statement, nonce, credential,
        authenticator_data, client_data_json, signature, at)
        VALUES (named, body, stated, salt, id, device, browser, sealed, moment)
        ON CONFLICT (signed) DO NOTHING
$$;

CREATE FUNCTION guard.put_objection(number integer, who text, why text, moment bigint)
    RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO guard.policy_objection (version, staff, reason, at)
        VALUES (number, who, why, moment)
$$;

CREATE TRIGGER kept BEFORE UPDATE OR DELETE OR TRUNCATE ON guard.journal
    FOR EACH STATEMENT EXECUTE FUNCTION guard.refuse();
CREATE TRIGGER changed AFTER INSERT ON guard.journal
    FOR EACH STATEMENT EXECUTE FUNCTION guard.registers_changed();

REVOKE INSERT, UPDATE ON guard.approval_key, guard.ended_key, guard.quiet, guard.staff_ceremony,
    guard.staff_credential, guard.staff_assigned, guard.staff_gone, guard.staff_withdrawn,
    guard.staff_content, guard.policy_proposal, guard.policy_signature, guard.policy_objection
    FROM wallet_guard;
REVOKE UPDATE (ended, waiting) ON guard.approval_key FROM wallet_guard;
REVOKE UPDATE (ended) ON guard.staff_credential, guard.staff_assigned FROM wallet_guard;
GRANT SELECT ON guard.journal, guard.seal TO wallet_guard;
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA guard FROM PUBLIC;
GRANT EXECUTE ON FUNCTION guard.note(text, text, bytea), guard.put_seal(bigint, bytea),
    guard.put_key(text, text, text, bytea, bigint, boolean, bytea, text, text, text),
    guard.wait_keys(bigint), guard.put_ended_key(text, bigint),
    guard.put_quiet(text, text, bigint, bigint), guard.put_ceremony(bigint, bytea),
    guard.put_staff_key(bytea, text, bytea, text, text, bigint, boolean, boolean),
    guard.end_staff_key(bytea),
    guard.put_assigned(text, text, text, text, text, bigint, boolean),
    guard.end_assigned(text, text, text), guard.put_gone(text),
    guard.put_withdrawn(text, text, text, bigint), guard.put_content(bytea),
    guard.put_proposal(bytea, text, text, bytea, bytea, bytea, bytea, bytea, bigint),
    guard.put_objection(integer, text, text, bigint) TO wallet_guard;
