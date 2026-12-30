-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Duplicate cases, merging and death (PTY-030 to PTY-035, PTY-090, PTY-091). A merge keeps
-- both rows, is written in the history of both and is undone by no function.

ALTER TABLE party.party ADD COLUMN died boolean NOT NULL DEFAULT false;

CREATE TABLE party.alias (
    alias_id uuid PRIMARY KEY REFERENCES party.party (id),
    surviving_id uuid NOT NULL REFERENCES party.party (id),
    merged_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL,
    CONSTRAINT alias_of_another CHECK (alias_id <> surviving_id)
);
CREATE INDEX alias_by_survivor ON party.alias (surviving_id);
SELECT kit.keep('party.alias', 'state');

CREATE TABLE party.duplicate_case (
    newer_id uuid NOT NULL REFERENCES party.party (id),
    older_id uuid NOT NULL REFERENCES party.party (id),
    signals text[] NOT NULL,
    state text NOT NULL CHECK (state IN ('open', 'distinct', 'merge_proposed', 'merged')),
    proposed_by text,
    proposed_alias uuid,
    decided_by text,
    reason text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (newer_id, older_id),
    CONSTRAINT case_of_two CHECK (newer_id <> older_id),
    CONSTRAINT case_proposed CHECK (state NOT IN ('merge_proposed', 'merged')
        OR num_nonnulls(proposed_by, proposed_alias) = 2),
    CONSTRAINT case_second_person CHECK (state <> 'merged'
        OR (decided_by IS NOT NULL AND decided_by <> proposed_by))
);
CREATE UNIQUE INDEX duplicate_case_pair ON party.duplicate_case
    (least(newer_id, older_id), greatest(newer_id, older_id));
CREATE INDEX duplicate_case_by_older ON party.duplicate_case (older_id);
SELECT kit.keep('party.duplicate_case', 'state');

CREATE FUNCTION party.check_case() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'a case begins open' USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.newer_id <> OLD.newer_id OR NEW.older_id <> OLD.older_id
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('open', 'distinct'),
            ('open', 'merge_proposed'), ('merge_proposed', 'merged'),
            ('merge_proposed', 'open')))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER case_ways BEFORE INSERT OR UPDATE ON party.duplicate_case
    FOR EACH ROW EXECUTE FUNCTION party.check_case();
ALTER TABLE party.duplicate_case ENABLE ALWAYS TRIGGER case_ways;

-- Whether an open case keeps the party at its level (PTY-032).
CREATE FUNCTION party.under_review(p_id uuid) RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM party.duplicate_case AS d WHERE d.newer_id = p_id
        AND d.state IN ('open', 'merge_proposed')
        AND NOT EXISTS (SELECT FROM party.alias AS a WHERE a.alias_id = d.older_id));
$$;

-- An alias only ever stays closed or is erased; the dead do not return; no level rises past
-- level1 under an open case.
CREATE FUNCTION party.check_merged() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND NEW.state <> 'erased'
        AND EXISTS (SELECT FROM party.alias AS a WHERE a.alias_id = NEW.id)
    THEN
        RAISE EXCEPTION 'an alias does not return' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.died AND (NOT NEW.died OR NEW.state IN ('prospect', 'active', 'restricted')) THEN
        RAISE EXCEPTION 'a death is not undone here' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.level <> OLD.level AND NEW.level IN ('level2', 'level3')
        AND party.under_review(NEW.id)
    THEN
        RAISE EXCEPTION 'a duplicate case is open' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER party_merged BEFORE UPDATE ON party.party
    FOR EACH ROW EXECUTE FUNCTION party.check_merged();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_merged;

CREATE FUNCTION party.refuse_on_alias() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM party.alias AS a WHERE a.alias_id = NEW.party_id) THEN
        RAISE EXCEPTION 'an alias gets nothing new' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER contact_not_on_alias BEFORE INSERT ON party.contact
    FOR EACH ROW EXECUTE FUNCTION party.refuse_on_alias();
ALTER TABLE party.contact ENABLE ALWAYS TRIGGER contact_not_on_alias;
CREATE TRIGGER number_not_on_alias BEFORE INSERT ON party.identity_number
    FOR EACH ROW EXECUTE FUNCTION party.refuse_on_alias();
ALTER TABLE party.identity_number ENABLE ALWAYS TRIGGER number_not_on_alias;

-- One step always suffices (PTY-035).
CREATE FUNCTION party.survivor(p_id uuid) RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((SELECT a.surviving_id FROM party.alias AS a WHERE a.alias_id = p_id),
        p_id);
$$;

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
        WHEN one.level = p_level THEN 'same'
        WHEN p_level IN ('level2', 'level3') AND party.under_review(p_id) THEN 'duplicate'
        ELSE 'done' END;
    IF outcome IN ('done', 'same') THEN
        UPDATE party.party SET level = p_level, checked_at = clock_timestamp(),
            etag = etag + CASE WHEN outcome = 'done' THEN 1 ELSE 0 END WHERE id = p_id;
    END IF;
END;
$$;

-- Opens a case for each other person with the same date of birth whose name parts contain
-- those of this one, or are contained in them. The lock makes two new parties see each other.
CREATE FUNCTION party.detect_duplicates(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    born bytea;
BEGIN
    SELECT p.dob_hash INTO born FROM party.party AS p WHERE p.id = p_id;
    IF born IS NULL THEN
        RETURN 'false';
    END IF;
    PERFORM pg_advisory_xact_lock(7392, hashtext(encode(born, 'hex')));
    INSERT INTO party.duplicate_case (newer_id, older_id, signals, state)
        SELECT p_id, p.id, '{name_birth}', 'open' FROM party.party AS p
        WHERE p.dob_hash = born AND p.id <> p_id AND p.state <> 'erased'
            AND NOT EXISTS (SELECT FROM party.alias AS a WHERE a.alias_id = p.id)
            AND EXISTS (SELECT FROM party.name_part AS n WHERE n.party_id = p.id)
            AND (NOT EXISTS (SELECT n.part_hash FROM party.name_part AS n
                    WHERE n.party_id = p_id EXCEPT SELECT m.part_hash
                    FROM party.name_part AS m WHERE m.party_id = p.id)
                OR NOT EXISTS (SELECT n.part_hash FROM party.name_part AS n
                    WHERE n.party_id = p.id EXCEPT SELECT m.part_hash
                    FROM party.name_part AS m WHERE m.party_id = p_id));
    RETURN CASE WHEN FOUND THEN 'true' ELSE 'false' END;
END;
$$;

-- Outcomes: distinct, open, state.
CREATE FUNCTION party.decide_duplicate(
    p_a uuid, p_b uuid, p_refuse boolean, p_actor text, p_reason text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    next text := CASE WHEN p_refuse THEN 'open' ELSE 'distinct' END;
BEGIN
    UPDATE party.duplicate_case SET state = next, decided_by = p_actor, reason = p_reason,
            proposed_by = NULL, proposed_alias = NULL
        WHERE least(newer_id, older_id) = least(p_a, p_b)
            AND greatest(newer_id, older_id) = greatest(p_a, p_b)
            AND state = CASE WHEN p_refuse THEN 'merge_proposed' ELSE 'open' END;
    RETURN CASE WHEN FOUND THEN next ELSE 'state' END;
END;
$$;

-- Outcomes: proposed, ready, same_person, conflict, state. A merge that meets another one of
-- the same party does not wait for it.
CREATE FUNCTION party.merge_step(p_alias uuid, p_surviving uuid, p_actor text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.duplicate_case%ROWTYPE;
    gone party.party%ROWTYPE;
    stays party.party%ROWTYPE;
BEGIN
    BEGIN
        PERFORM FROM party.party AS p WHERE p.id IN (p_alias, p_surviving)
            ORDER BY p.id FOR NO KEY UPDATE NOWAIT;
    EXCEPTION WHEN lock_not_available THEN
        RETURN 'conflict';
    END;
    IF EXISTS (SELECT FROM party.alias AS a WHERE a.alias_id IN (p_alias, p_surviving)) THEN
        RETURN 'conflict';
    END IF;
    SELECT p.* INTO gone FROM party.party AS p WHERE p.id = p_alias;
    SELECT p.* INTO stays FROM party.party AS p WHERE p.id = p_surviving;
    SELECT d.* INTO one FROM party.duplicate_case AS d
        WHERE least(d.newer_id, d.older_id) = least(p_alias, p_surviving)
            AND greatest(d.newer_id, d.older_id) = greatest(p_alias, p_surviving)
        FOR UPDATE;
    -- A block of the one that goes must hold on the one that stays.
    IF one.newer_id IS NULL OR one.state NOT IN ('open', 'merge_proposed')
        OR gone.state NOT IN ('prospect', 'active', 'restricted', 'closed')
        OR stays.state NOT IN ('prospect', 'active', 'restricted')
        OR gone.kind <> stays.kind OR gone.died OR stays.died
        OR (stays.state = 'prospect' AND EXISTS (SELECT FROM party.restriction AS r
            WHERE r.party_id = p_alias AND r.lifted_at IS NULL))
        OR EXISTS (SELECT FROM party.number_claim AS n
            WHERE (n.holder_id IN (p_alias, p_surviving)
                    OR n.claimant_id IN (p_alias, p_surviving))
                AND n.state IN ('waiting_holder', 'checking', 'waiting_decision'))
    THEN
        RETURN 'state';
    END IF;
    IF one.state = 'open' THEN
        UPDATE party.duplicate_case SET state = 'merge_proposed', proposed_by = p_actor,
            proposed_alias = p_alias, decided_by = NULL
            WHERE newer_id = one.newer_id AND older_id = one.older_id;
        RETURN 'proposed';
    END IF;
    IF one.proposed_by = p_actor THEN
        RETURN 'same_person';
    END IF;
    RETURN CASE WHEN one.proposed_alias = p_alias THEN 'ready' ELSE 'state' END;
END;
$$;

-- Moves what belongs to the alias, after merge_step answered ready in this transaction. The
-- values come sealed anew for the survivor. Outcomes: merged, state.
CREATE FUNCTION party.merge_execute(
    p_alias uuid, p_surviving uuid, p_actor text, p_reason text, p_old uuid[], p_new uuid[],
    p_values bytea[], p_registers text[], p_numbers bytea[]) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF party.merge_step(p_alias, p_surviving, p_actor) <> 'ready' THEN
        RETURN 'state';
    END IF;
    INSERT INTO party.history (party_id, field, old_value, source, actor)
        SELECT side, c.type, c.value, 'merge', p_actor FROM party.contact AS c,
            unnest(ARRAY[p_alias, p_surviving]) AS side
        WHERE c.id = ANY (p_old) AND c.party_id = p_alias;
    INSERT INTO party.contact (id, party_id, type, value, value_hash, state, is_primary)
        SELECT u.new_id, p_surviving, c.type, u.value, c.value_hash, 'pending', false
        FROM unnest(p_old, p_new, p_values) AS u (old_id, new_id, value)
        JOIN party.contact AS c ON c.id = u.old_id AND c.party_id = p_alias
            AND c.state IN ('pending', 'verified');
    UPDATE party.contact SET state = CASE state WHEN 'verified' THEN 'replaced'
            ELSE 'removed' END
        WHERE id = ANY (p_old) AND party_id = p_alias AND state IN ('pending', 'verified');
    -- A second verified phone stays unproven: it gives no access to the survivor.
    UPDATE party.contact AS n SET state = 'verified', method = o.method,
            verified_at = o.verified_at
        FROM unnest(p_old, p_new) AS u (old_id, new_id)
        JOIN party.contact AS o ON o.id = u.old_id AND o.state = 'replaced'
        WHERE n.id = u.new_id AND (n.type <> 'phone' OR (
            NOT EXISTS (SELECT FROM party.contact AS k WHERE k.party_id = p_surviving
                AND k.type = 'phone' AND k.state = 'verified')
            AND o.id = (SELECT c.id FROM party.contact AS c WHERE c.id = ANY (p_old)
                AND c.type = 'phone' AND c.state = 'replaced'
                ORDER BY c.is_primary DESC, c.id LIMIT 1)));
    UPDATE party.contact AS n SET is_primary = true
        FROM unnest(p_old, p_new) AS u (old_id, new_id)
        JOIN party.contact AS o ON o.id = u.old_id AND o.is_primary
        WHERE n.id = u.new_id AND NOT EXISTS (SELECT FROM party.contact AS k
            WHERE k.party_id = p_surviving AND k.type = o.type AND k.is_primary
                AND k.state IN ('pending', 'verified'));
    WITH gone AS (
        DELETE FROM party.identity_number AS n WHERE n.party_id = p_alias
            AND n.register = ANY (p_registers) RETURNING n.*
    ), noted AS (
        INSERT INTO party.history (party_id, field, old_value, source, actor)
        SELECT side, 'identity_number', g.number, 'merge', p_actor
        FROM gone AS g, unnest(ARRAY[p_alias, p_surviving]) AS side
    )
    INSERT INTO party.identity_number (party_id, register, number, number_hash, verified,
            source, verified_at)
        SELECT p_surviving, g.register, u.number, g.number_hash, g.verified, g.source,
            g.verified_at
        FROM gone AS g JOIN unnest(p_registers, p_numbers) AS u (register, number)
            ON u.register = g.register;
    INSERT INTO party.name_part (party_id, part_hash)
        SELECT p_surviving, n.part_hash FROM party.name_part AS n WHERE n.party_id = p_alias
        ON CONFLICT DO NOTHING;
    INSERT INTO party.restriction (party_id, source, reason_code, added_at)
        SELECT p_surviving, r.source, r.reason_code, r.added_at FROM party.restriction AS r
        WHERE r.party_id = p_alias AND r.lifted_at IS NULL
        ON CONFLICT (party_id, source, reason_code) WHERE lifted_at IS NULL DO NOTHING;
    UPDATE party.party AS s SET
            legal_hold = s.legal_hold OR a.legal_hold,
            state = CASE WHEN EXISTS (SELECT FROM party.restriction AS r
                WHERE r.party_id = p_surviving AND r.lifted_at IS NULL)
                THEN 'restricted' ELSE s.state END,
            etag = s.etag + 1
        FROM party.party AS a WHERE s.id = p_surviving AND a.id = p_alias;
    UPDATE party.party SET state = 'closed', etag = etag + 1
        WHERE id = p_alias AND state <> 'closed';
    UPDATE party.duplicate_case SET state = 'merged', decided_by = p_actor, reason = p_reason
        WHERE least(newer_id, older_id) = least(p_alias, p_surviving)
            AND greatest(newer_id, older_id) = greatest(p_alias, p_surviving);
    -- What was open against the alias now stands against the survivor.
    INSERT INTO party.duplicate_case (newer_id, older_id, signals, state)
        SELECT CASE WHEN d.newer_id = p_alias THEN p_surviving ELSE d.newer_id END,
            CASE WHEN d.older_id = p_alias THEN p_surviving ELSE d.older_id END,
            d.signals, 'open'
        FROM party.duplicate_case AS d WHERE (d.newer_id = p_alias OR d.older_id = p_alias)
            AND d.state IN ('open', 'merge_proposed')
        ON CONFLICT DO NOTHING;
    UPDATE party.alias SET surviving_id = p_surviving WHERE surviving_id = p_alias;
    INSERT INTO party.alias (alias_id, surviving_id) VALUES (p_alias, p_surviving);
    RETURN 'merged';
END;
$$;

-- Outcomes: done, same, state, not_found.
CREATE FUNCTION party.record_death(p_id uuid, p_actor text, p_documents bytea,
    OUT outcome text, OUT old_state text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    SELECT p.state INTO old_state FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    outcome := CASE WHEN old_state IS NULL OR old_state = 'erased' THEN 'not_found'
        WHEN old_state = 'deceased' THEN 'same'
        WHEN old_state = 'prospect' THEN 'state' ELSE 'done' END;
    old_state := coalesce(old_state, '');
    IF outcome = 'done' THEN
        UPDATE party.party SET state = 'deceased', died = true, etag = etag + 1
            WHERE id = p_id;
        INSERT INTO party.history (party_id, field, old_value, source, actor)
            VALUES (p_id, 'death_document', p_documents, 'staff', p_actor);
    END IF;
END;
$$;

-- The aliases of a person are erased with them.
CREATE OR REPLACE FUNCTION party.erase(p_id uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.party%ROWTYPE;
    ids uuid[];
BEGIN
    SELECT p.* INTO one FROM party.party AS p WHERE p.id = p_id FOR NO KEY UPDATE;
    IF one.id IS NULL OR one.state = 'erased' THEN
        RETURN 'not_found';
    END IF;
    ids := p_id || ARRAY(SELECT a.alias_id FROM party.alias AS a
        WHERE a.surviving_id = p_id);
    IF one.state NOT IN ('closed', 'prospect') OR EXISTS (SELECT FROM party.party AS p
            WHERE p.id = ANY (ids) AND p.legal_hold) THEN
        RETURN 'not_allowed';
    END IF;
    DELETE FROM party.name WHERE party_id = ANY (ids);
    DELETE FROM party.name_part WHERE party_id = ANY (ids);
    DELETE FROM party.organisation WHERE party_id = ANY (ids);
    DELETE FROM party.contact WHERE party_id = ANY (ids);
    DELETE FROM party.identity_number WHERE party_id = ANY (ids);
    DELETE FROM party.restriction WHERE party_id = ANY (ids);
    DELETE FROM party.history WHERE party_id = ANY (ids);
    DELETE FROM party.phone_change WHERE party_id = ANY (ids);
    DELETE FROM party.number_claim WHERE holder_id = ANY (ids) OR claimant_id = ANY (ids);
    UPDATE party.party SET state = 'erased', contact_key = NULL, protected_key = NULL,
        residence = NULL, dob = NULL, gender = NULL, dob_hash = NULL, birth_precision = NULL,
        language = NULL, segment = NULL, findable = false, etag = etag + 1
        WHERE id = ANY (ids) AND state <> 'erased';
    RETURN 'erased';
END;
$$;

-- The dead return by no change of state; the answer is that of the states.
ALTER FUNCTION party.set_status(uuid, text, text, text, text) RENAME TO set_status_of_living;
CREATE FUNCTION party.set_status(
    p_id uuid, p_state text, p_source text, p_reason text, p_actor text,
    OUT outcome text, OUT old_state text, OUT new_state text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    SELECT p.state INTO old_state FROM party.party AS p WHERE p.id = p_id AND p.died
        AND p.state <> 'erased' AND p_state IN ('active', 'restricted') FOR NO KEY UPDATE;
    IF FOUND THEN
        outcome := 'state';
        new_state := old_state;
        RETURN;
    END IF;
    SELECT f.outcome, f.old_state, f.new_state INTO outcome, old_state, new_state
        FROM party.set_status_of_living(p_id, p_state, p_source, p_reason, p_actor) AS f;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON party.alias, party.duplicate_case FROM party_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA party FROM PUBLIC;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA party TO party_write;
REVOKE EXECUTE ON FUNCTION party.set_status_of_living(uuid, text, text, text, text)
    FROM party_write;
GRANT EXECUTE ON FUNCTION party.survivor(uuid) TO party_read;
