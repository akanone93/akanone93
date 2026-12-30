-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Declared relatives (STF-015), the notice before an unused right ends (STF-023) and the list of
-- a key ceremony (STF-060, STF-061).
CREATE TABLE staff.relative (
    cause_id uuid NOT NULL,
    person_id uuid NOT NULL REFERENCES staff.person,
    party_id uuid NOT NULL,
    declared_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    confirmed_by uuid REFERENCES staff.person,
    PRIMARY KEY (person_id, party_id)
);
SELECT kit.keep('staff.relative', 'state');

-- A declaration counts from the start and is never taken back or changed; another human who
-- administers access confirms it once.
CREATE FUNCTION staff.guard_relative() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.confirmed_by IS NOT NULL THEN
            RAISE EXCEPTION 'a declaration begins unconfirmed' USING ERRCODE = 'WC003';
        END IF;
        NEW.declared_at := transaction_timestamp();
    ELSIF OLD.confirmed_by IS NOT NULL OR NEW.confirmed_by IS NULL
        OR (NEW.person_id, NEW.party_id, NEW.declared_at)
            IS DISTINCT FROM (OLD.person_id, OLD.party_id, OLD.declared_at)
        OR staff.same_human(NEW.confirmed_by, NEW.person_id)
        OR NOT staff.holds(NEW.confirmed_by, ARRAY['wallet.staff.administer'],
            NULL, NULL, NULL, NULL) THEN
        RAISE EXCEPTION 'another access administrator confirms, once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON staff.relative
    FOR EACH ROW EXECUTE FUNCTION staff.guard_relative();

-- Whether one of these parties is the person as a customer, or a declared relative (STF-015).
CREATE OR REPLACE FUNCTION staff.own_record(p_parties uuid[], p_person uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM staff.person AS p
            WHERE p.id = p_person AND p.party_id = ANY (p_parties))
        OR EXISTS (SELECT FROM staff.relative AS r
            WHERE r.person_id = p_person AND r.party_id = ANY (p_parties));
$$;

-- STF-023: marks what has not been used for all but 14 days of its life, and says whose it is.
CREATE FUNCTION staff.notice_unused(p_days integer)
RETURNS TABLE (person uuid, right_of text, ends_at timestamptz)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE staff.assignment_right AS r SET noticed_at = transaction_timestamp()
        WHERE r.ended_at IS NULL AND r.noticed_at IS NULL
            AND r.last_used_at < transaction_timestamp()
                - make_interval(days => least(greatest(p_days, 30), 180) - 14)
    RETURNING r.person_id, r.right_name, greatest(transaction_timestamp() + interval '14 days',
        r.last_used_at + make_interval(days => least(greatest(p_days, 30), 180)));
$$;

-- The lists of key ceremonies that this cell has taken, one after the other.
CREATE TABLE staff.ceremony_list (
    cause_id uuid NOT NULL,
    number bigint PRIMARY KEY CHECK (number > 0),
    payload_hash bytea NOT NULL CHECK (octet_length(payload_hash) = 32),
    first_statement text NOT NULL,
    second_statement text NOT NULL,
    taken_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('staff.ceremony_list', 'history');
REVOKE INSERT ON staff.ceremony_list FROM staff_write;

-- The signatures are checked by the module; the database holds what it can see: the next number
-- after the last, the list before, four persons in two groups, and that no list of a ceremony
-- is taken while two access administrators remain.
CREATE FUNCTION staff.take_ceremony_list(p_number bigint, p_before bytea, p_hash bytea,
    p_first text, p_second text, p_persons uuid[], p_groups text[]) RETURNS text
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
    IF (SELECT count(*) FROM staff.person AS p WHERE p.state = 'active' AND staff.holds(p.id,
            ARRAY['wallet.staff.administer'], NULL, NULL, NULL, NULL)) >= 2 THEN
        RETURN 'administered';
    END IF;
    INSERT INTO staff.ceremony_list (number, payload_hash, first_statement, second_statement)
        VALUES (p_number, p_hash, p_first, p_second);
    RETURN 'ok';
END;
$$;

GRANT EXECUTE ON FUNCTION staff.notice_unused(integer),
    staff.take_ceremony_list(bigint, bytea, bytea, text, text, uuid[], text[]) TO staff_write;
