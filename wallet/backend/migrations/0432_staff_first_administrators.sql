-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The first access administrators of a cell are the persons on the signed list of the key
-- ceremony (STF-060, STF-061, W-0026 point 3). They and their keys are entered with the list.
-- No assignment is made for them: their two rights follow from the key, until two persons have
-- held the right by assignments.

-- The signed list names no inviter and no approver, and the database keeps what came so.
ALTER TABLE staff.person ADD COLUMN by_ceremony boolean NOT NULL DEFAULT false;
ALTER TABLE staff.person ALTER COLUMN invited_by DROP NOT NULL;
ALTER TABLE staff.person ALTER COLUMN invited_with DROP NOT NULL;
ALTER TABLE staff.person ADD CONSTRAINT person_invited_or_ceremony
    CHECK ((invited_by IS NULL) = by_ceremony AND (invited_with IS NULL) = by_ceremony);

-- A key of a ceremony counts within the days that the list names.
ALTER TABLE staff.credential ADD COLUMN by_ceremony boolean NOT NULL DEFAULT false;
ALTER TABLE staff.credential ADD COLUMN first_day date;
ALTER TABLE staff.credential ADD COLUMN last_day date;
ALTER TABLE staff.credential ALTER COLUMN approved_by DROP NOT NULL;
ALTER TABLE staff.credential ADD CONSTRAINT credential_approved_or_ceremony
    CHECK ((approved_by IS NULL) = by_ceremony AND (first_day IS NOT NULL) = by_ceremony
        AND (last_day IS NOT NULL) = by_ceremony);

-- As before; only a next list of a ceremony gives an active key of a ceremony new days.
CREATE OR REPLACE FUNCTION staff.guard_credential() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' AND NEW.state = 'active' THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'UPDATE' AND OLD.state = 'active'
        AND ROW(NEW.id, NEW.person_id, NEW.credential_id, NEW.public_key, NEW.thumbprint,
                NEW.model, NEW.kind, NEW.approved_by, NEW.by_ceremony)
            IS NOT DISTINCT FROM ROW(OLD.id, OLD.person_id, OLD.credential_id, OLD.public_key,
                OLD.thumbprint, OLD.model, OLD.kind, OLD.approved_by, OLD.by_ceremony)
        AND (ROW(NEW.first_day, NEW.last_day) IS NOT DISTINCT FROM ROW(OLD.first_day, OLD.last_day)
            OR EXISTS (SELECT FROM staff.ceremony_list AS l
                WHERE l.taken_at = transaction_timestamp())) THEN
        IF NEW.state = 'ended' THEN
            UPDATE staff.session SET ended_at = transaction_timestamp()
                WHERE credential_id = OLD.id AND ended_at IS NULL;
        END IF;
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a key only begins active, is used and ends' USING ERRCODE = 'WC003';
END;
$$;

-- Whether this person holds one of these rights by an assignment, now, here and up to this
-- amount. A right counts only while its role still names it (STF-020).
CREATE FUNCTION staff.assigned(p_person uuid, p_rights text[], p_unit text, p_place text,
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

-- Whether this person has this right by the key ceremony: an active person with a live key of a
-- ceremony, for the two rights of access administration only, while fewer than two persons have
-- held that right by an assignment in effect, ended ones counted; never whoever has lost it.
CREATE FUNCTION staff.stands_in(p_person uuid, p_right text) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT p_right IN ('wallet.staff.administer', 'wallet.staff.rights')
        AND EXISTS (SELECT FROM staff.person AS p
            WHERE p.id = p_person AND p.state = 'active')
        AND EXISTS (SELECT FROM staff.credential AS c
            WHERE c.person_id = p_person AND c.by_ceremony AND c.state = 'active'
                AND (transaction_timestamp() AT TIME ZONE 'UTC')::date
                    BETWEEN c.first_day AND c.last_day)
        AND (SELECT count(DISTINCT r.person_id) FROM staff.assignment_right AS r
            JOIN staff.assignment AS a ON a.id = r.assignment_id
            WHERE r.right_name = p_right
                AND a.from_date <= (transaction_timestamp() AT TIME ZONE 'UTC')::date) < 2
        AND NOT EXISTS (SELECT FROM staff.assignment_right AS r
            JOIN staff.assignment AS a ON a.id = r.assignment_id
            JOIN staff.role AS o ON o.code = a.role_code
            WHERE r.right_name = p_right AND staff.same_human(r.person_id, p_person)
                AND (r.ended_at IS NOT NULL OR a.ended_at IS NOT NULL
                    OR a.until_date < (transaction_timestamp() AT TIME ZONE 'UTC')::date
                    OR NOT p_right = ANY (o.rights)));
$$;

-- The one answer to whether a person has a right: every check of the module asks here.
CREATE OR REPLACE FUNCTION staff.holds(p_person uuid, p_rights text[], p_unit text,
    p_place text, p_units bigint, p_currency text
) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT staff.assigned(p_person, p_rights, p_unit, p_place, p_units, p_currency)
        OR EXISTS (SELECT FROM unnest(p_rights) AS x (name)
            WHERE staff.stands_in(p_person, x.name));
$$;

-- As before, with the rights of the ceremony among what the human holds: whoever stands in
-- takes no right that may not meet them.
CREATE OR REPLACE FUNCTION staff.conflicting(p_person uuid, p_rights text[]) RETURNS boolean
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
        UNION SELECT x.name FROM human AS h
            CROSS JOIN (VALUES ('wallet.staff.administer'), ('wallet.staff.rights')) AS x (name)
            WHERE staff.stands_in(h.id, x.name)
        UNION SELECT unnest(p_rights)
    )
    SELECT EXISTS (SELECT FROM every AS a JOIN staff.conflict AS c ON c.first = a.name
            JOIN every AS b ON b.name = c.second)
        OR (EXISTS (SELECT FROM every WHERE name IN ('wallet.staff.administer',
                'wallet.staff.rights'))
            AND EXISTS (SELECT FROM every WHERE name NOT IN ('wallet.staff.view',
                'wallet.staff.administer', 'wallet.staff.rights', 'wallet.staff.clients')));
$$;

-- The renewal of STF-061 counts access administrators by assignments, not who stands in.
CREATE OR REPLACE FUNCTION staff.take_ceremony_list(p_number bigint, p_before bytea,
    p_hash bytea, p_first text, p_second text, p_persons uuid[], p_groups text[]) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    last staff.ceremony_list;
BEGIN
    PERFORM pg_advisory_xact_lock(7391, 0);
    SELECT * INTO last FROM staff.ceremony_list ORDER BY number DESC LIMIT 1;
    IF p_number IS DISTINCT FROM coalesce(last.number, 0) + 1
        OR p_before IS DISTINCT FROM last.payload_hash THEN
        RETURN 'next';
    END IF;
    IF (SELECT count(DISTINCT x.person) FROM unnest(p_persons) AS x (person)) < 4
        OR (SELECT count(DISTINCT x.word) FROM unnest(p_groups) AS x (word)) < 2 THEN
        RETURN 'few';
    END IF;
    IF (SELECT count(*) FROM staff.person AS p WHERE p.state = 'active' AND staff.assigned(p.id,
            ARRAY['wallet.staff.administer'], NULL, NULL, NULL, NULL)) >= 2 THEN
        RETURN 'administered';
    END IF;
    INSERT INTO staff.ceremony_list (number, payload_hash, first_statement, second_statement)
        VALUES (p_number, p_hash, p_first, p_second);
    RETURN 'ok';
END;
$$;

-- One person of the list that is taken in this transaction. A person who is known stays as is.
CREATE FUNCTION staff.ceremony_person(p_person uuid, p_group text, p_name bytea, p_email bytea,
    p_phone bytea) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM staff.ceremony_list AS l
        WHERE l.taken_at = transaction_timestamp()) THEN
        RETURN 'list';
    END IF;
    IF EXISTS (SELECT FROM staff.person AS p WHERE p.id = p_person) THEN
        RETURN 'known';
    END IF;
    -- What the signed list does not say is not invented.
    INSERT INTO staff.person (id, name_sealed, work_email_sealed, work_phone_sealed, unit, place,
        person_group, state, by_ceremony)
    VALUES (p_person, p_name, p_email, p_phone, 'unknown', 'unknown', p_group, 'invited', true);
    RETURN 'new';
END;
$$;

-- One key of the list that is taken in this transaction. Who has left gets none, and a key
-- that has ended never returns.
CREATE FUNCTION staff.ceremony_key(p_person uuid, p_id uuid, p_credential bytea, p_public bytea,
    p_thumbprint bytea, p_model text, p_first date, p_last date) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    holder text;
    held staff.credential;
BEGIN
    IF NOT EXISTS (SELECT FROM staff.ceremony_list AS l
        WHERE l.taken_at = transaction_timestamp()) THEN
        RETURN 'list';
    END IF;
    SELECT p.state INTO holder FROM staff.person AS p WHERE p.id = p_person FOR UPDATE;
    IF holder IS NULL THEN
        RETURN 'list';
    END IF;
    IF holder = 'left' THEN
        RETURN 'kept';
    END IF;
    SELECT c.* INTO held FROM staff.credential AS c
        WHERE c.credential_id = p_credential OR c.public_key = p_public LIMIT 1;
    IF held.id IS NOT NULL THEN
        IF held.person_id <> p_person OR held.credential_id <> p_credential
            OR held.public_key <> p_public THEN
            RETURN 'taken';
        END IF;
        IF held.by_ceremony AND held.state = 'active' THEN
            UPDATE staff.credential SET first_day = p_first, last_day = p_last
                WHERE id = held.id;
        END IF;
        RETURN 'kept';
    END IF;
    INSERT INTO staff.credential (id, person_id, credential_id, public_key, thumbprint, model,
        kind, state, by_ceremony, first_day, last_day)
    VALUES (p_id, p_person, p_credential, p_public, p_thumbprint, p_model, 'security_key',
        'active', true, p_first, p_last);
    UPDATE staff.person SET version = version + 1 WHERE id = p_person;
    RETURN 'new';
END;
$$;

-- An invited person of the list can act at once; the database asks for two keys.
CREATE FUNCTION staff.ceremony_activate(p_person uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM staff.ceremony_list AS l
        WHERE l.taken_at = transaction_timestamp()) THEN
        RETURN 'list';
    END IF;
    UPDATE staff.person SET state = 'active' WHERE id = p_person AND state = 'invited';
    RETURN CASE WHEN FOUND THEN 'new' ELSE 'kept' END;
END;
$$;

GRANT EXECUTE ON FUNCTION staff.stands_in(uuid, text) TO staff_write, staff_read;
GRANT EXECUTE ON FUNCTION staff.ceremony_person(uuid, text, bytea, bytea, bytea),
    staff.ceremony_key(uuid, uuid, bytea, bytea, bytea, text, date, date),
    staff.ceremony_activate(uuid)
    TO staff_write;
