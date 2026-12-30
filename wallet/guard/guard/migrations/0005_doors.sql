-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The registers that add a power are written through functions only, and a permit stands only
-- beside what backs it. A signature cannot be checked here: the program checks it.

-- A call that does not end in time is a refusal.
ALTER ROLE wallet_guard SET lock_timeout = '2s';
ALTER ROLE wallet_guard SET statement_timeout = '3s';
ALTER ROLE wallet_guard SET idle_in_transaction_session_timeout = '5s';

CREATE INDEX consent_item_permit ON guard.consent_item (n);
CREATE INDEX consent_item_part ON guard.consent_item (part);
CREATE INDEX statement_used_part ON guard.statement_used (part);
ALTER TABLE guard.counter ADD COLUMN n bigint;
CREATE INDEX counter_permit ON guard.counter (n);
GRANT UPDATE (n) ON guard.counter TO wallet_guard;

-- At the end of the transaction a permit has its consent (its own, that of the other permit of
-- the same part, or a statement used for the part) and has been counted.
CREATE FUNCTION guard.backed() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM guard.consent_item i WHERE i.n = NEW.n)
        AND NOT EXISTS (SELECT FROM guard.consent_item i JOIN guard.permit p ON p.n = i.n
            WHERE i.part = NEW.part AND p.n <> NEW.n AND p.amount = NEW.amount
                AND p.currency = NEW.currency
                AND (NEW.replaces IS NOT NULL OR p.posting <> NEW.posting))
        AND NOT EXISTS (SELECT FROM guard.statement_used s WHERE s.part = NEW.part) THEN
        RAISE EXCEPTION 'guard: a permit without consent';
    END IF;
    IF NOT EXISTS (SELECT FROM guard.counter c WHERE c.n = NEW.n AND c.scope = 'sign') THEN
        RAISE EXCEPTION 'guard: a permit that is not counted';
    END IF;
    RETURN NULL;
END
$$;
CREATE CONSTRAINT TRIGGER backed AFTER INSERT ON guard.permit
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW WHEN (NEW.result = 'granted') EXECUTE FUNCTION guard.backed();

-- Whether this person is in the copy of the staff register with one of these rights.
CREATE FUNCTION guard.staff_holds(who text, rights text[]) RETURNS boolean
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog
AS $$
    SELECT EXISTS (SELECT FROM guard.staff_credential c WHERE c.staff = who AND NOT c.ended)
        AND NOT EXISTS (SELECT FROM guard.staff_gone g WHERE g.staff = who)
        AND EXISTS (SELECT FROM guard.staff_assigned a WHERE a.staff = who
            AND a.kind = 'permission' AND a.name = ANY(rights) AND NOT a.ended)
$$;

CREATE FUNCTION guard.put_policy(next integer, body text, hash bytea, effective bigint,
    looser boolean, first text, second text) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF first = second OR hash <> sha256(convert_to(body, 'UTF8'))
        OR NOT guard.staff_holds(first, '{wallet.guard.policy}')
        OR NOT guard.staff_holds(second, '{wallet.guard.policy}') THEN
        RAISE EXCEPTION 'guard: a policy needs two administrators';
    END IF;
    INSERT INTO guard.policy (version, content, digest, effective_at, loosens)
        VALUES (next, body, hash, effective, looser);
    INSERT INTO guard.policy_signature (version, staff) VALUES (next, first), (next, second);
END
$$;

-- An order without staff signatures: it takes away and never lifts.
CREATE FUNCTION guard.put_stop(number bigint, signed text, reach text, kind text, service text,
    ends bigint) RETURNS boolean
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF kind = 'lift' THEN
        RAISE EXCEPTION 'guard: a lift needs two staff';
    END IF;
    INSERT INTO guard.stop (n, statement, scope, restriction, level, until)
        VALUES (number, signed, reach, kind, service, ends) ON CONFLICT (n) DO NOTHING;
    RETURN FOUND;
END
$$;

CREATE FUNCTION guard.lift_stop(number bigint, signed text, reach text, service text,
    first text, second text) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF first = second OR NOT guard.staff_holds(first, '{wallet.watch.lift}')
        OR NOT guard.staff_holds(second, '{wallet.watch.lift}') THEN
        RAISE EXCEPTION 'guard: a lift needs two staff';
    END IF;
    INSERT INTO guard.stop (n, statement, scope, restriction, level, until)
        VALUES (number, signed, reach, 'lift', service, NULL);
END
$$;

-- Approving needs two staff, ending one. The answer says whether a row was written.
CREATE FUNCTION guard.put_release(release text, spoken text[], stop boolean, first text,
    second text) RETURNS boolean
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF stop THEN
        IF NOT guard.staff_holds(first,
            '{wallet.config.approve,wallet.config.activate,wallet.config.emergency}') THEN
            RAISE EXCEPTION 'guard: ending a release needs staff';
        END IF;
        INSERT INTO guard.release AS r (digest, languages, ended) VALUES (release, spoken, true)
            ON CONFLICT (digest) DO UPDATE SET ended = true WHERE NOT r.ended;
        RETURN FOUND;
    END IF;
    IF first = second
        OR NOT guard.staff_holds(first, '{wallet.config.edit,wallet.config.approve}')
        OR NOT guard.staff_holds(second, '{wallet.config.approve}') THEN
        RAISE EXCEPTION 'guard: a release needs two staff';
    END IF;
    INSERT INTO guard.release (digest, languages) VALUES (release, spoken)
        ON CONFLICT (digest) DO NOTHING;
    RETURN FOUND;
END
$$;

-- A cover contains only permits that the guard has stored.
CREATE FUNCTION guard.put_cover(line text, holder text, unit text, free bigint, batch_no bigint,
    contained bigint) RETURNS void
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF contained > (SELECT n FROM guard.head) THEN
        RAISE EXCEPTION 'guard: a cover of permits that were never given';
    END IF;
    INSERT INTO guard.cover AS c (account, owner, currency, available, batch, permits_contained)
        VALUES (line, holder, unit, free, batch_no, contained)
        ON CONFLICT (account) DO UPDATE SET owner = excluded.owner, currency = excluded.currency,
            available = excluded.available, batch = excluded.batch,
            permits_contained = excluded.permits_contained
        WHERE excluded.batch > c.batch AND excluded.permits_contained >= c.permits_contained;
END
$$;

CREATE FUNCTION guard.heard(sent bigint, got bigint) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO guard.watch AS w (at, received) VALUES (sent, got)
        ON CONFLICT (one) DO UPDATE SET at = excluded.at, received = excluded.received
        WHERE excluded.at > w.at
$$;

REVOKE INSERT, UPDATE ON guard.policy, guard.policy_signature, guard.stop, guard.release,
    guard.cover, guard.watch FROM wallet_guard;
REVOKE UPDATE (ended) ON guard.release FROM wallet_guard;
REVOKE UPDATE (at, received) ON guard.watch FROM wallet_guard;
REVOKE UPDATE (owner, currency, available, batch, permits_contained) ON guard.cover
    FROM wallet_guard;
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA guard FROM PUBLIC;
GRANT EXECUTE ON FUNCTION guard.put_policy(integer, text, bytea, bigint, boolean, text, text),
    guard.put_stop(bigint, text, text, text, text, bigint),
    guard.lift_stop(bigint, text, text, text, text, text),
    guard.put_release(text, text[], boolean, text, text),
    guard.put_cover(text, text, text, bigint, bigint, bigint),
    guard.heard(bigint, bigint) TO wallet_guard;
