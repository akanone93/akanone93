-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Rights of staff: the known rights and the pairs that never meet, roles, assignments with an
-- end, the rights they give, and the quarterly confirmation (STF-020 to STF-027). Nothing here is
-- written by a plain statement of the role: every change goes through a function.

CREATE TABLE staff.known_right (
    cause_id uuid NOT NULL,
    name text PRIMARY KEY CHECK (name ~ '^wallet(\.[a-z_]+)+$'),
    groups text[] NOT NULL CHECK (cardinality(groups) > 0)
);
SELECT kit.keep('staff.known_right', 'history');

CREATE TABLE staff.conflict (
    cause_id uuid NOT NULL,
    first text NOT NULL REFERENCES staff.known_right,
    second text NOT NULL REFERENCES staff.known_right,
    PRIMARY KEY (first, second),
    CHECK (first <> second)
);
SELECT kit.keep('staff.conflict', 'history');

CREATE TABLE staff.role (
    cause_id uuid NOT NULL,
    code text PRIMARY KEY CHECK (code ~ '^[a-z][a-z_]{1,39}$'),
    rights text[] NOT NULL CHECK (cardinality(rights) BETWEEN 1 AND 100),
    version bigint NOT NULL DEFAULT 1,
    change_id uuid NOT NULL
);
SELECT kit.keep('staff.role', 'state');

-- An assignment names exactly the rights that were signed. It always has an end (STF-023).
CREATE TABLE staff.assignment (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    person_id uuid NOT NULL REFERENCES staff.person,
    role_code text NOT NULL REFERENCES staff.role,
    rights text[] NOT NULL CHECK (cardinality(rights) > 0),
    units text[] NOT NULL,
    places text[] NOT NULL,
    step_units bigint CHECK (step_units >= 0),
    step_currency text,
    from_date date NOT NULL,
    until_date date NOT NULL,
    change_id uuid NOT NULL UNIQUE,
    ended_at timestamptz,
    ended_by uuid,
    CHECK ((step_units IS NULL) = (step_currency IS NULL)),
    CHECK (until_date >= from_date AND until_date <= from_date + interval '12 months')
);
CREATE INDEX assignment_person ON staff.assignment (person_id, id);
CREATE INDEX assignment_role ON staff.assignment (role_code, person_id) WHERE ended_at IS NULL;
SELECT kit.keep('staff.assignment', 'state');

CREATE TABLE staff.assignment_right (
    cause_id uuid NOT NULL,
    assignment_id uuid NOT NULL REFERENCES staff.assignment,
    person_id uuid NOT NULL REFERENCES staff.person,
    right_name text NOT NULL REFERENCES staff.known_right,
    last_used_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    confirmed_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    noticed_at timestamptz,
    ended_at timestamptz,
    PRIMARY KEY (assignment_id, right_name)
);
CREATE INDEX right_held ON staff.assignment_right (person_id, right_name) WHERE ended_at IS NULL;
CREATE INDEX right_used ON staff.assignment_right (last_used_at) WHERE ended_at IS NULL;
CREATE INDEX right_confirmed ON staff.assignment_right (confirmed_at) WHERE ended_at IS NULL;
SELECT kit.keep('staff.assignment_right', 'state');

-- One number for each change of what counts. It only rises, so that an older list is seen.
CREATE TABLE staff.list_version (
    cause_id uuid NOT NULL,
    number bigint PRIMARY KEY,
    assignment_id uuid NOT NULL
);
SELECT kit.keep('staff.list_version', 'history');

CREATE TABLE staff.review (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    assignment_id uuid NOT NULL,
    right_name text NOT NULL,
    person_id uuid NOT NULL REFERENCES staff.person,
    unit text NOT NULL,
    due_at timestamptz NOT NULL,
    reviewer_id uuid REFERENCES staff.person,
    decision text CHECK (decision IN ('confirm', 'end')),
    decided_at timestamptz,
    FOREIGN KEY (assignment_id, right_name) REFERENCES staff.assignment_right,
    CHECK ((decision IS NULL) = (reviewer_id IS NULL) AND (decision IS NULL) = (decided_at IS NULL)),
    CHECK (reviewer_id <> person_id),
    CHECK (due_at <= transaction_timestamp() + interval '14 days' OR decision IS NOT NULL)
);
CREATE UNIQUE INDEX review_open ON staff.review (assignment_id, right_name) WHERE decision IS NULL;
CREATE INDEX review_unit ON staff.review (unit, id);
CREATE INDEX review_due ON staff.review (due_at) WHERE decision IS NULL;
SELECT kit.keep('staff.review', 'state');

CREATE INDEX person_party ON staff.person (party_id) WHERE party_id IS NOT NULL;
-- The 45 days without sign-in, as a job reads them.
CREATE INDEX person_idle ON staff.person ((greatest(last_signed_in_at, changed_at)))
    WHERE state = 'active';

REVOKE INSERT, UPDATE ON staff.known_right, staff.conflict, staff.role, staff.assignment,
    staff.assignment_right, staff.list_version, staff.review FROM staff_write;

-- Two accounts of one party are one human.
CREATE FUNCTION staff.same_human(p_one uuid, p_other uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_one = p_other OR coalesce((SELECT a.party_id = b.party_id FROM staff.person AS a,
        staff.person AS b WHERE a.id = p_one AND b.id = p_other), false);
$$;

-- Whether this person holds one of these rights now, here and up to this amount. A right
-- counts only while its role still names it (STF-020).
CREATE FUNCTION staff.holds(p_person uuid, p_rights text[], p_unit text, p_place text,
    p_units bigint, p_currency text
) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM staff.assignment_right AS r
        JOIN staff.assignment AS a ON a.id = r.assignment_id
        JOIN staff.role AS o ON o.code = a.role_code
        JOIN staff.person AS p ON p.id = r.person_id
        WHERE r.person_id = p_person AND r.right_name = ANY (p_rights) AND r.ended_at IS NULL
            AND a.ended_at IS NULL AND p.state = 'active' AND r.right_name = ANY (o.rights)
            AND a.from_date <= (transaction_timestamp() AT TIME ZONE 'UTC')::date
            AND a.until_date >= (transaction_timestamp() AT TIME ZONE 'UTC')::date
            AND (cardinality(a.units) = 0 OR coalesce(p_unit = ANY (a.units), false))
            AND (cardinality(a.places) = 0 OR coalesce(p_place = ANY (a.places), false))
            AND (a.step_units IS NULL OR p_units IS NULL
                OR (p_currency = a.step_currency AND p_units <= a.step_units)));
$$;

-- The same for a request that uses the right, which is noted once a day (STF-023).
CREATE FUNCTION staff.act(p_person uuid, p_rights text[]) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT staff.holds(p_person, p_rights, NULL, NULL, NULL, NULL) THEN
        RETURN false;
    END IF;
    -- A use also takes back a notice: the next time without use gets a notice of its own.
    UPDATE staff.assignment_right SET last_used_at = transaction_timestamp(), noticed_at = NULL
        WHERE person_id = p_person AND right_name = ANY (p_rights) AND ended_at IS NULL
            AND (noticed_at IS NOT NULL
                OR last_used_at < transaction_timestamp() - interval '1 day');
    RETURN true;
END;
$$;

-- Whether these rights would join two that never meet in one human (STF-022, STF-026), with
-- what the human holds already or will hold.
CREATE FUNCTION staff.conflicting(p_person uuid, p_rights text[]) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH human AS (
        SELECT p_person AS id
        UNION SELECT q.id FROM staff.person AS p JOIN staff.person AS q ON q.party_id = p.party_id
            WHERE p.id = p_person
    ), every AS (
        SELECT r.right_name AS name FROM human AS h
            JOIN staff.assignment_right AS r ON r.person_id = h.id AND r.ended_at IS NULL
            JOIN staff.assignment AS a ON a.id = r.assignment_id AND a.ended_at IS NULL
            WHERE a.until_date >= (transaction_timestamp() AT TIME ZONE 'UTC')::date
        UNION SELECT unnest(p_rights)
    )
    SELECT EXISTS (SELECT FROM every AS a JOIN staff.conflict AS c ON c.first = a.name
            JOIN every AS b ON b.name = c.second)
        OR (EXISTS (SELECT FROM every WHERE name IN ('wallet.staff.administer',
                'wallet.staff.rights'))
            AND EXISTS (SELECT FROM every WHERE name NOT IN ('wallet.staff.view',
                'wallet.staff.administer', 'wallet.staff.rights', 'wallet.staff.clients')));
$$;

-- The lock on every account of the human makes two assignments wait for each other.
CREATE FUNCTION staff.guard_right() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.assignment_id, NEW.person_id, NEW.right_name)
                <> (OLD.assignment_id, OLD.person_id, OLD.right_name)
            OR (OLD.ended_at IS NOT NULL AND NEW.ended_at IS DISTINCT FROM OLD.ended_at) THEN
            RAISE EXCEPTION 'a right only is used, confirmed and ends' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    PERFORM FROM staff.person AS p WHERE p.id = NEW.person_id OR p.party_id =
        (SELECT q.party_id FROM staff.person AS q WHERE q.id = NEW.person_id)
        ORDER BY p.id FOR UPDATE;
    IF NEW.ended_at IS NOT NULL OR NOT EXISTS (SELECT FROM staff.assignment AS a
        WHERE a.id = NEW.assignment_id AND a.person_id = NEW.person_id AND a.ended_at IS NULL
            AND NEW.right_name = ANY (a.rights)) THEN
        RAISE EXCEPTION 'a right comes from its assignment' USING ERRCODE = 'WC003';
    END IF;
    IF NOT EXISTS (SELECT FROM staff.person AS p JOIN staff.known_right AS k
        ON p.person_group = ANY (k.groups)
        WHERE p.id = NEW.person_id AND k.name = NEW.right_name) THEN
        RAISE EXCEPTION 'the right belongs to another group' USING ERRCODE = 'WC003';
    END IF;
    IF staff.conflicting(NEW.person_id, ARRAY[NEW.right_name]) THEN
        RAISE EXCEPTION 'two rights that may not meet' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_right BEFORE INSERT OR UPDATE ON staff.assignment_right
    FOR EACH ROW EXECUTE FUNCTION staff.guard_right();
ALTER TABLE staff.assignment_right ENABLE ALWAYS TRIGGER guard_right;

CREATE FUNCTION staff.guard_assignment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.ended_at IS NOT NULL
        OR to_jsonb(NEW) - '{cause_id,ended_at,ended_by}'::text[]
            <> to_jsonb(OLD) - '{cause_id,ended_at,ended_by}'::text[] THEN
        RAISE EXCEPTION 'an assignment only ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_assignment BEFORE UPDATE ON staff.assignment
    FOR EACH ROW EXECUTE FUNCTION staff.guard_assignment();
ALTER TABLE staff.assignment ENABLE ALWAYS TRIGGER guard_assignment;

CREATE FUNCTION staff.note_list() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    changed uuid;
BEGIN
    changed := CASE TG_TABLE_NAME WHEN 'assignment' THEN (to_jsonb(NEW) ->> 'id')::uuid
        ELSE (to_jsonb(NEW) ->> 'assignment_id')::uuid END;
    PERFORM pg_advisory_xact_lock(7372, 1);
    INSERT INTO staff.list_version (number, assignment_id)
        SELECT coalesce(max(v.number), 0) + 1, changed FROM staff.list_version AS v;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note_list AFTER INSERT OR UPDATE OF ended_at ON staff.assignment
    FOR EACH ROW EXECUTE FUNCTION staff.note_list();
ALTER TABLE staff.assignment ENABLE ALWAYS TRIGGER note_list;
CREATE TRIGGER note_list AFTER UPDATE OF ended_at ON staff.assignment_right
    FOR EACH ROW EXECUTE FUNCTION staff.note_list();
ALTER TABLE staff.assignment_right ENABLE ALWAYS TRIGGER note_list;

-- Ends an assignment at once (STF-021).
CREATE FUNCTION staff.end_assignment(p_id uuid, p_by uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT staff.act(p_by, ARRAY['wallet.staff.rights']) THEN
        RETURN 'right';
    END IF;
    UPDATE staff.assignment SET ended_at = transaction_timestamp(), ended_by = p_by
        WHERE id = p_id AND ended_at IS NULL;
    IF NOT FOUND THEN
        RETURN 'gone';
    END IF;
    UPDATE staff.assignment_right SET ended_at = transaction_timestamp()
        WHERE assignment_id = p_id AND ended_at IS NULL;
    RETURN 'ok';
END;
$$;

-- Whoever stops being active loses every assignment (STF-012).
CREATE FUNCTION staff.after_person_rights() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE staff.assignment SET ended_at = transaction_timestamp()
        WHERE person_id = NEW.id AND ended_at IS NULL;
    UPDATE staff.assignment_right SET ended_at = transaction_timestamp()
        WHERE person_id = NEW.id AND ended_at IS NULL;
    RETURN NULL;
END;
$$;
CREATE TRIGGER after_person_rights AFTER UPDATE OF state ON staff.person
    FOR EACH ROW WHEN (NEW.state IN ('suspended', 'left'))
    EXECUTE FUNCTION staff.after_person_rights();
ALTER TABLE staff.person ENABLE ALWAYS TRIGGER after_person_rights;

-- STF-023: notice 14 days before an unused right ends, then the end.
CREATE FUNCTION staff.end_unused(p_days integer) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    life integer := least(greatest(p_days, 30), 180);
    ended bigint;
BEGIN
    UPDATE staff.assignment_right SET noticed_at = transaction_timestamp()
        WHERE ended_at IS NULL AND noticed_at IS NULL
            AND last_used_at < transaction_timestamp() - make_interval(days => life - 14);
    UPDATE staff.assignment_right SET ended_at = transaction_timestamp()
        WHERE ended_at IS NULL
            AND last_used_at < transaction_timestamp() - make_interval(days => life)
            AND noticed_at <= transaction_timestamp() - interval '14 days';
    GET DIAGNOSTICS ended = ROW_COUNT;
    RETURN ended;
END;
$$;

-- STF-024: every quarter each right is asked for, and ends without a confirmation in 14 days.
CREATE FUNCTION staff.ask_reviews() RETURNS TABLE (unit text, asked bigint)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH made AS (
        INSERT INTO staff.review (id, assignment_id, right_name, person_id, unit, due_at)
        SELECT overlay(overlay(gen_random_uuid()::text PLACING '7' FROM 15) PLACING '8' FROM 20)::uuid,
            r.assignment_id, r.right_name, r.person_id, p.unit,
            transaction_timestamp() + interval '14 days'
        FROM staff.assignment_right AS r JOIN staff.person AS p ON p.id = r.person_id
        WHERE r.ended_at IS NULL AND r.confirmed_at < transaction_timestamp() - interval '3 months'
        ON CONFLICT (assignment_id, right_name) WHERE decision IS NULL DO NOTHING
        RETURNING review.unit
    )
    SELECT made.unit, count(*) FROM made GROUP BY made.unit;
$$;

CREATE FUNCTION staff.lapse_reviews() RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    ended bigint;
BEGIN
    UPDATE staff.assignment_right AS r SET ended_at = transaction_timestamp()
        FROM staff.review AS v WHERE v.decision IS NULL AND v.due_at < transaction_timestamp()
            AND r.assignment_id = v.assignment_id AND r.right_name = v.right_name
            AND r.ended_at IS NULL;
    GET DIAGNOSTICS ended = ROW_COUNT;
    RETURN ended;
END;
$$;

-- The head of the unit confirms or ends, never for the own self.
CREATE FUNCTION staff.decide_review(p_review uuid, p_by uuid, p_decision text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v staff.review;
BEGIN
    -- Whoever heads no unit learns nothing about reviews, also not which exist.
    IF NOT EXISTS (SELECT FROM staff.assignment_right AS r WHERE r.person_id = p_by
        AND r.right_name = 'wallet.staff.review' AND r.ended_at IS NULL) THEN
        RETURN 'right';
    END IF;
    SELECT r.* INTO v FROM staff.review AS r WHERE r.id = p_review FOR UPDATE;
    IF v.id IS NULL THEN
        RETURN 'gone';
    END IF;
    IF staff.same_human(p_by, v.person_id) THEN
        RETURN 'own';
    END IF;
    IF NOT staff.holds(p_by, ARRAY['wallet.staff.review'], v.unit, NULL, NULL, NULL)
        OR NOT EXISTS (SELECT FROM staff.person AS p WHERE p.id = p_by AND p.unit = v.unit) THEN
        RETURN 'right';
    END IF;
    IF v.decision IS NOT NULL OR v.due_at < transaction_timestamp() THEN
        RETURN 'over';
    END IF;
    UPDATE staff.review SET decision = p_decision, reviewer_id = p_by,
        decided_at = transaction_timestamp() WHERE id = p_review;
    UPDATE staff.assignment_right SET
        confirmed_at = CASE p_decision WHEN 'confirm' THEN transaction_timestamp()
            ELSE confirmed_at END,
        ended_at = CASE p_decision WHEN 'end' THEN transaction_timestamp() END
        WHERE assignment_id = v.assignment_id AND right_name = v.right_name AND ended_at IS NULL;
    RETURN 'ok';
END;
$$;

-- STF-010 and §3: 45 days without sign-in suspend, also when nobody tries.
CREATE FUNCTION staff.suspend_idle() RETURNS SETOF uuid
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE staff.person SET state = 'suspended' WHERE id IN (
        SELECT p.id FROM staff.person AS p WHERE p.state = 'active'
            AND greatest(p.last_signed_in_at, p.changed_at)
                < transaction_timestamp() - interval '45 days'
        ORDER BY p.id FOR UPDATE)
    RETURNING id;
$$;

-- Whether these two may release settings of this module: two humans who hold the right to prepare
-- or to approve them, at least one the right to approve (STF-020, STF-031).
CREATE FUNCTION staff.may_release(p_persons uuid[]) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(cardinality(p_persons) = 2
        AND NOT staff.same_human(p_persons[1], p_persons[2])
        AND (SELECT count(*) FILTER (WHERE staff.holds(x.id, ARRAY['wallet.config.edit',
                    'wallet.config.approve'], NULL, NULL, NULL, NULL)) = 2
                AND count(*) FILTER (WHERE staff.holds(x.id, ARRAY['wallet.config.approve'],
                    NULL, NULL, NULL, NULL)) >= 1
            FROM unnest(p_persons) AS x (id)), false);
$$;

GRANT EXECUTE ON FUNCTION staff.may_release(uuid[]),
    staff.same_human(uuid, uuid),
    staff.holds(uuid, text[], text, text, bigint, text), staff.conflicting(uuid, text[])
    TO staff_write, staff_read;
GRANT EXECUTE ON FUNCTION staff.act(uuid, text[]), staff.end_assignment(uuid, uuid),
    staff.end_unused(integer), staff.ask_reviews(), staff.lapse_reviews(),
    staff.decide_review(uuid, uuid, text), staff.suspend_idle()
    TO staff_write;
