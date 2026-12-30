-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Phone numbers (PTY-020 to PTY-025): changes with a waiting time and claims of numbers that a
-- network has given to somebody else. The clock of every waiting time is that of the database,
-- and each has a floor here, so that a caller cannot shorten it to nothing.

ALTER TABLE party.party ADD COLUMN checked_at timestamptz;

CREATE TABLE party.phone_change (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES party.party (id),
    new_value bytea NOT NULL,
    new_hash bytea NOT NULL CHECK (length(new_hash) = 32),
    state text NOT NULL CHECK (state IN ('requested', 'cooling_off', 'completed', 'cancelled')),
    proof_at timestamptz,
    effective_at timestamptz,
    cause_id uuid NOT NULL,
    CONSTRAINT phone_change_proven CHECK (state IN ('requested', 'cancelled')
        OR (proof_at IS NOT NULL AND effective_at >= proof_at + interval '1 hour'))
);
CREATE UNIQUE INDEX phone_change_open ON party.phone_change (party_id)
    WHERE state IN ('requested', 'cooling_off');
CREATE INDEX phone_change_by_party ON party.phone_change (party_id);
CREATE INDEX phone_change_due ON party.phone_change (effective_at) WHERE state = 'cooling_off';
SELECT kit.keep('party.phone_change', 'passing');

CREATE TABLE party.number_claim (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    number_hash bytea NOT NULL CHECK (length(number_hash) = 32),
    holder_id uuid NOT NULL REFERENCES party.party (id),
    claimant_id uuid NOT NULL REFERENCES party.party (id),
    value bytea NOT NULL,
    state text NOT NULL CHECK (state IN ('waiting_holder', 'kept', 'checking',
        'waiting_decision', 'transferred', 'rejected', 'expired')),
    opened_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    deadline_at timestamptz NOT NULL,
    decision text,
    decided_by text,
    reason text,
    cause_id uuid NOT NULL,
    CONSTRAINT claim_of_another CHECK (holder_id <> claimant_id),
    CONSTRAINT claim_decided CHECK (state NOT IN ('transferred', 'rejected')
        OR num_nonnulls(decision, decided_by, reason) = 3)
);
CREATE UNIQUE INDEX number_claim_open ON party.number_claim (number_hash)
    WHERE state IN ('waiting_holder', 'checking', 'waiting_decision');
CREATE UNIQUE INDEX number_claim_one_each ON party.number_claim (claimant_id)
    WHERE state IN ('waiting_holder', 'checking', 'waiting_decision');
CREATE INDEX number_claim_by_holder ON party.number_claim (holder_id, claimant_id);
CREATE INDEX number_claim_by_claimant ON party.number_claim (claimant_id);
CREATE INDEX number_claim_due ON party.number_claim (state, deadline_at)
    WHERE state IN ('waiting_holder', 'checking');
SELECT kit.keep('party.number_claim', 'passing');

CREATE FUNCTION party.check_claim() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'waiting_holder' THEN
            RAISE EXCEPTION 'a claim begins with the holder' USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.holder_id <> OLD.holder_id OR NEW.claimant_id <> OLD.claimant_id
        OR NEW.number_hash <> OLD.number_hash OR NEW.opened_at <> OLD.opened_at
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('waiting_holder', 'kept'), ('waiting_holder', 'checking'),
            ('checking', 'waiting_decision'), ('checking', 'expired'),
            ('waiting_decision', 'transferred'), ('waiting_decision', 'rejected')))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER claim_ways BEFORE INSERT OR UPDATE ON party.number_claim
    FOR EACH ROW EXECUTE FUNCTION party.check_claim();
ALTER TABLE party.number_claim ENABLE ALWAYS TRIGGER claim_ways;

CREATE FUNCTION party.check_phone_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id <> OLD.party_id OR NEW.new_hash <> OLD.new_hash
        OR (OLD.state = 'cooling_off' AND NEW.effective_at IS DISTINCT FROM OLD.effective_at
)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('requested', 'cooling_off'), ('requested', 'cancelled'),
            ('cooling_off', 'completed'), ('cooling_off', 'cancelled')))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER phone_change_ways BEFORE UPDATE ON party.phone_change
    FOR EACH ROW EXECUTE FUNCTION party.check_phone_change();
ALTER TABLE party.phone_change ENABLE ALWAYS TRIGGER phone_change_ways;

-- A block of the party is a security event: it ends an open change of number.
CREATE FUNCTION party.cancel_changes_of_blocked() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND NEW.state NOT IN ('prospect', 'active') THEN
        UPDATE party.phone_change SET state = 'cancelled'
            WHERE party_id = NEW.id AND state IN ('requested', 'cooling_off');
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER party_blocks AFTER UPDATE OF state ON party.party
    FOR EACH ROW EXECUTE FUNCTION party.cancel_changes_of_blocked();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_blocks;

CREATE OR REPLACE FUNCTION party.lock_party(
    p_id uuid, OUT state text, OUT level text, OUT contact_key bytea, OUT protected_key bytea)
RETURNS SETOF record LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT p.state, p.level, p.contact_key, p.protected_key FROM party.party AS p
        WHERE p.id = p_id FOR NO KEY UPDATE;
$$;

-- Every call of onboarding is the result of an identity check, also when the level stays.
CREATE OR REPLACE FUNCTION party.set_level(
    p_id uuid, p_level text, OUT outcome text, OUT old_level text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.party%ROWTYPE;
BEGIN
    SELECT p.* INTO one FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    old_level := coalesce(one.level, '');
    outcome := CASE WHEN one.id IS NULL OR one.state = 'erased' THEN 'not_found'
        WHEN one.state NOT IN ('prospect', 'active', 'restricted') THEN 'state'
        WHEN one.level = p_level THEN 'same' ELSE 'done' END;
    IF outcome IN ('done', 'same') THEN
        UPDATE party.party SET level = p_level, checked_at = clock_timestamp(),
            etag = etag + CASE WHEN outcome = 'done' THEN 1 ELSE 0 END WHERE id = p_id;
    END IF;
END;
$$;

-- One change of a number at a time, also between different parties.
CREATE FUNCTION party.lock_number(p_hash bytea) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT pg_advisory_xact_lock(7391, hashtext(encode(p_hash, 'hex')));
$$;

-- The number of a closed party is free for the next one (PTY-020).
CREATE FUNCTION party.free_of_closed(p_hash bytea, p_id uuid) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.contact AS c SET state = 'replaced' FROM party.party AS h
        WHERE c.value_hash = p_hash AND c.type = 'phone' AND c.state = 'verified'
            AND h.id = c.party_id AND h.state = 'closed' AND c.party_id <> p_id;
$$;

-- Outcomes: done, taken, primary, state, not_found. A party that has a verified phone gets
-- another only by a change with its waiting time.
CREATE OR REPLACE FUNCTION party.add_contact(
    p_contact uuid, p_id uuid, p_type text, p_value bytea, p_hash bytea, p_method text,
    p_primary boolean) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held text;
    phone boolean := p_type = 'phone' AND p_method IS NOT NULL;
BEGIN
    SELECT p.state INTO held FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    IF held IS NULL OR held = 'erased' THEN
        RETURN 'not_found';
    END IF;
    IF held NOT IN ('prospect', 'active') THEN
        RETURN 'state';
    END IF;
    IF phone THEN
        PERFORM party.lock_number(p_hash);
        IF EXISTS (SELECT FROM party.contact AS c WHERE c.party_id = p_id
                AND c.type = 'phone' AND c.state = 'verified') THEN
            RETURN 'state';
        END IF;
        PERFORM party.free_of_closed(p_hash, p_id);
        IF EXISTS (SELECT FROM party.contact AS c WHERE c.value_hash = p_hash
                AND c.type = 'phone' AND c.state = 'verified') THEN
            RETURN 'taken';
        END IF;
    END IF;
    INSERT INTO party.contact (id, party_id, type, value, value_hash, state, method,
            verified_at, is_primary)
        VALUES (p_contact, p_id, p_type, p_value, p_hash,
            CASE WHEN p_method IS NULL THEN 'pending' ELSE 'verified' END, p_method,
            CASE WHEN p_method IS NOT NULL THEN clock_timestamp() END, p_primary);
    INSERT INTO party.history (party_id, field, actor) VALUES (p_id, p_type, 'system');
    RETURN 'done';
EXCEPTION WHEN unique_violation THEN
    RETURN 'primary';
END;
$$;

-- Outcomes: opened, same, busy, free, state.
CREATE FUNCTION party.open_claim(
    p_claimant uuid, p_hash bytea, p_value bytea, p_wait bigint,
    OUT outcome text, OUT holder uuid, OUT claim_state text, OUT deadline text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.number_claim%ROWTYPE;
BEGIN
    PERFORM FROM party.party AS p WHERE p.id = p_claimant
        AND p.state IN ('prospect', 'active') FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        outcome := 'state';
        RETURN;
    END IF;
    PERFORM party.lock_number(p_hash);
    SELECT c.party_id INTO holder FROM party.contact AS c
        JOIN party.party AS h ON h.id = c.party_id
        WHERE c.value_hash = p_hash AND c.type = 'phone' AND c.state = 'verified'
            AND h.state <> 'closed' AND c.party_id <> p_claimant;
    IF holder IS NULL THEN
        outcome := 'free';
        RETURN;
    END IF;
    SELECT n.* INTO one FROM party.number_claim AS n WHERE (n.number_hash = p_hash
            OR n.claimant_id = p_claimant)
        AND n.state IN ('waiting_holder', 'checking', 'waiting_decision') LIMIT 1;
    IF one.id IS NULL THEN
        INSERT INTO party.number_claim AS n (number_hash, holder_id, claimant_id, value,
                state, deadline_at)
            VALUES (p_hash, holder, p_claimant, p_value, 'waiting_holder',
                clock_timestamp() + make_interval(secs => greatest(p_wait, 259200)))
            RETURNING n.* INTO one;
        outcome := 'opened';
    ELSIF one.claimant_id = p_claimant AND one.number_hash = p_hash THEN
        outcome := 'same';
    ELSE
        outcome := 'busy';
        RETURN;
    END IF;
    claim_state := one.state;
    deadline := to_char(one.deadline_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
END;
$$;

-- Outcomes: kept, checking, late, none.
CREATE FUNCTION party.confirm_claim(
    p_holder uuid, p_claimant uuid, p_still boolean, p_check bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.number_claim%ROWTYPE;
BEGIN
    SELECT n.* INTO one FROM party.number_claim AS n WHERE n.holder_id = p_holder
        AND n.claimant_id = p_claimant AND n.state = 'waiting_holder' FOR UPDATE;
    IF one.id IS NULL THEN
        RETURN 'none';
    END IF;
    IF p_still AND one.deadline_at <= clock_timestamp() THEN
        RETURN 'late';
    END IF;
    IF p_still THEN
        UPDATE party.number_claim SET state = 'kept' WHERE id = one.id;
        RETURN 'kept';
    END IF;
    UPDATE party.number_claim SET state = 'checking', deadline_at =
        clock_timestamp() + make_interval(secs => greatest(p_check, 604800)) WHERE id = one.id;
    RETURN 'checking';
END;
$$;

-- Moves every claim whose time or check has come. The check counts only if onboarding made it
-- after the claim was opened and within its lifetime.
CREATE FUNCTION party.advance_claims(p_check bigint) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.number_claim SET state = 'checking', deadline_at =
            deadline_at + make_interval(secs => greatest(p_check, 604800))
        WHERE state = 'waiting_holder' AND deadline_at <= clock_timestamp();
    UPDATE party.number_claim AS n SET state = 'waiting_decision' FROM party.party AS p
        WHERE n.state = 'checking' AND p.id = n.claimant_id AND p.level <> 'level0'
            AND p.state IN ('prospect', 'active') AND p.checked_at > n.opened_at
            AND p.checked_at <= n.deadline_at;
    UPDATE party.number_claim SET state = 'expired'
        WHERE state = 'checking' AND deadline_at <= clock_timestamp();
$$;

-- Outcomes: transferred, rejected, state, taken.
CREATE FUNCTION party.decide_claim(
    p_holder uuid, p_claimant uuid, p_transfer boolean, p_contact uuid, p_value bytea,
    p_actor text, p_reason text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.number_claim%ROWTYPE;
    claimant text;
BEGIN
    PERFORM FROM party.party AS p WHERE p.id IN (p_holder, p_claimant)
        ORDER BY p.id FOR NO KEY UPDATE;
    SELECT n.* INTO one FROM party.number_claim AS n WHERE n.holder_id = p_holder
        AND n.claimant_id = p_claimant AND n.state = 'waiting_decision' FOR UPDATE;
    IF one.id IS NULL THEN
        RETURN 'state';
    END IF;
    IF NOT p_transfer THEN
        UPDATE party.number_claim SET state = 'rejected', decision = 'reject',
            decided_by = p_actor, reason = p_reason WHERE id = one.id;
        RETURN 'rejected';
    END IF;
    SELECT p.state INTO claimant FROM party.party AS p WHERE p.id = p_claimant;
    IF claimant NOT IN ('prospect', 'active') THEN
        RETURN 'state';
    END IF;
    PERFORM party.lock_number(one.number_hash);
    IF EXISTS (SELECT FROM party.contact AS c WHERE c.value_hash = one.number_hash
            AND c.type = 'phone' AND c.state = 'verified' AND c.party_id <> p_holder) THEN
        RETURN 'taken';
    END IF;
    INSERT INTO party.history (party_id, field, old_value, source, actor)
        SELECT c.party_id, 'phone', c.value, 'number_claim', p_actor FROM party.contact AS c
        WHERE c.type = 'phone' AND c.state = 'verified' AND (c.party_id = p_claimant
            OR (c.party_id = p_holder AND c.value_hash = one.number_hash));
    UPDATE party.contact SET state = 'replaced' WHERE type = 'phone' AND state = 'verified'
        AND (party_id = p_claimant
            OR (party_id = p_holder AND value_hash = one.number_hash));
    UPDATE party.contact SET is_primary = false
        WHERE party_id = p_claimant AND type = 'phone' AND is_primary;
    INSERT INTO party.contact (id, party_id, type, value, value_hash, state, method,
            verified_at, is_primary)
        VALUES (p_contact, p_claimant, 'phone', p_value, one.number_hash, 'verified',
            'staff_document', clock_timestamp(), true);
    UPDATE party.number_claim SET state = 'transferred', decision = 'transfer',
        decided_by = p_actor, reason = p_reason WHERE id = one.id;
    RETURN 'transferred';
END;
$$;

-- Outcomes: done, open, same, taken, state, not_found.
CREATE FUNCTION party.request_change(
    p_id uuid, p_change uuid, p_value bytea, p_hash bytea, p_wait bigint,
    OUT outcome text, OUT effective text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held text;
    until timestamptz;
BEGIN
    SELECT p.state INTO held FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    IF held IS NULL OR held = 'erased' THEN
        outcome := 'not_found';
        RETURN;
    END IF;
    IF held NOT IN ('prospect', 'active') THEN
        outcome := 'state';
        RETURN;
    END IF;
    SELECT c.effective_at INTO until FROM party.phone_change AS c
        WHERE c.party_id = p_id AND c.state IN ('requested', 'cooling_off');
    IF FOUND THEN
        outcome := 'open';
    ELSE
        PERFORM party.lock_number(p_hash);
        PERFORM party.free_of_closed(p_hash, p_id);
        SELECT CASE WHEN c.party_id = p_id THEN 'same' ELSE 'taken' END INTO outcome
            FROM party.contact AS c WHERE c.value_hash = p_hash AND c.type = 'phone'
                AND c.state = 'verified';
        IF outcome IS NOT NULL THEN
            RETURN;
        END IF;
        until := clock_timestamp() + make_interval(secs => greatest(p_wait, 3600));
        INSERT INTO party.phone_change (id, party_id, new_value, new_hash, state)
            VALUES (p_change, p_id, p_value, p_hash, 'requested');
        UPDATE party.phone_change SET state = 'cooling_off', proof_at = until
                - make_interval(secs => greatest(p_wait, 3600)), effective_at = until
            WHERE id = p_change;
        outcome := 'done';
    END IF;
    effective := to_char(until AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
END;
$$;

-- Outcomes: done, none.
CREATE FUNCTION party.cancel_change(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    UPDATE party.phone_change SET state = 'cancelled'
        WHERE party_id = p_id AND state IN ('requested', 'cooling_off');
    RETURN CASE WHEN FOUND THEN 'done' ELSE 'none' END;
END;
$$;

-- Outcomes: completed, cancelled, none. Nothing happens before the time has passed.
CREATE FUNCTION party.complete_change(p_change uuid, p_contact uuid, p_value bytea)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.phone_change%ROWTYPE;
    held text;
BEGIN
    SELECT p.state INTO held FROM party.party AS p
        WHERE p.id = (SELECT c.party_id FROM party.phone_change AS c WHERE c.id = p_change)
        FOR NO KEY UPDATE;
    SELECT c.* INTO one FROM party.phone_change AS c WHERE c.id = p_change
        AND c.state = 'cooling_off' AND c.effective_at <= clock_timestamp() FOR UPDATE;
    IF one.id IS NULL THEN
        RETURN 'none';
    END IF;
    PERFORM party.lock_number(one.new_hash);
    PERFORM party.free_of_closed(one.new_hash, one.party_id);
    IF held NOT IN ('prospect', 'active') OR EXISTS (SELECT FROM party.contact AS c
            WHERE c.value_hash = one.new_hash AND c.type = 'phone' AND c.state = 'verified')
    THEN
        UPDATE party.phone_change SET state = 'cancelled' WHERE id = p_change;
        RETURN 'cancelled';
    END IF;
    INSERT INTO party.history (party_id, field, old_value, source, actor)
        SELECT c.party_id, 'phone', c.value, 'phone_change', 'system' FROM party.contact AS c
        WHERE c.party_id = one.party_id AND c.type = 'phone' AND c.state = 'verified';
    UPDATE party.contact SET state = 'replaced'
        WHERE party_id = one.party_id AND type = 'phone' AND state = 'verified';
    UPDATE party.contact SET is_primary = false
        WHERE party_id = one.party_id AND type = 'phone' AND is_primary;
    INSERT INTO party.contact (id, party_id, type, value, value_hash, state, method,
            verified_at, is_primary)
        VALUES (p_contact, one.party_id, 'phone', p_value, one.new_hash, 'verified', 'otp',
            clock_timestamp(), true);
    UPDATE party.phone_change SET state = 'completed' WHERE id = p_change;
    RETURN 'completed';
END;
$$;

CREATE OR REPLACE FUNCTION party.erase(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.party%ROWTYPE;
BEGIN
    SELECT p.* INTO one FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    IF one.id IS NULL OR one.state = 'erased' THEN
        RETURN 'not_found';
    END IF;
    IF one.state NOT IN ('closed', 'prospect') OR one.legal_hold THEN
        RETURN 'not_allowed';
    END IF;
    DELETE FROM party.name WHERE party_id = p_id;
    DELETE FROM party.name_part WHERE party_id = p_id;
    DELETE FROM party.organisation WHERE party_id = p_id;
    DELETE FROM party.contact WHERE party_id = p_id;
    DELETE FROM party.identity_number WHERE party_id = p_id;
    DELETE FROM party.restriction WHERE party_id = p_id;
    DELETE FROM party.history WHERE party_id = p_id;
    DELETE FROM party.phone_change WHERE party_id = p_id;
    DELETE FROM party.number_claim WHERE holder_id = p_id OR claimant_id = p_id;
    UPDATE party.party SET state = 'erased', contact_key = NULL, protected_key = NULL,
        residence = NULL, dob = NULL, gender = NULL, dob_hash = NULL, birth_precision = NULL,
        language = NULL, segment = NULL, findable = false, etag = etag + 1 WHERE id = p_id;
    RETURN 'erased';
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON party.phone_change, party.number_claim FROM party_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA party FROM PUBLIC;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA party TO party_write;
