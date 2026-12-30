-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The mark that more care is needed (PTY-109, PTY-110). What helps and how the person wishes to
-- be reached are sealed with the key of the person; the database knows only that a mark exists,
-- who entered it and when it ends. A mark that was removed leaves no copy.

CREATE TABLE party.care (
    party_id uuid PRIMARY KEY REFERENCES party.party (id),
    sealed bytea NOT NULL CHECK (length(sealed) BETWEEN 1 AND 1000),
    by_staff boolean NOT NULL,
    evidence bytea,
    ends_on date NOT NULL,
    set_on date NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT care_of_staff_with_consent CHECK (by_staff = (evidence IS NOT NULL)),
    CONSTRAINT care_ends CHECK (ends_on >= set_on AND ends_on - set_on <= 1095)
);
CREATE INDEX care_by_end ON party.care (ends_on);
SELECT kit.keep('party.care', 'passing');

-- Only a living person that is not erased has a mark.
CREATE FUNCTION party.set_care(p_party uuid, p_sealed bytea, p_staff boolean, p_evidence bytea,
    p_ends date, p_day date) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM party.party AS p WHERE p.id = p_party AND p.kind = 'person'
        AND p.state IN ('prospect', 'active', 'restricted') FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    INSERT INTO party.care (party_id, sealed, by_staff, evidence, ends_on, set_on)
        VALUES (p_party, p_sealed, p_staff, p_evidence, p_ends, p_day)
        ON CONFLICT (party_id) DO UPDATE SET sealed = EXCLUDED.sealed,
            by_staff = EXCLUDED.by_staff, evidence = EXCLUDED.evidence,
            ends_on = EXCLUDED.ends_on, set_on = EXCLUDED.set_on;
    RETURN true;
END;
$$;

CREATE FUNCTION party.end_care(p_party uuid) RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH gone AS (DELETE FROM party.care AS c WHERE c.party_id = p_party RETURNING c.party_id)
    SELECT EXISTS (SELECT 1 FROM gone);
$$;

CREATE FUNCTION party.drop_care(p_day date) RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT c.party_id FROM party.care AS c WHERE c.ends_on < p_day
            ORDER BY c.ends_on LIMIT 1000 FOR UPDATE SKIP LOCKED),
    gone AS (DELETE FROM party.care AS c USING due WHERE c.party_id = due.party_id
        RETURNING c.party_id)
    SELECT count(*) FROM gone;
$$;

-- An erased or deceased person has no mark, and one that was merged away neither.
CREATE FUNCTION party.clear_care() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    DELETE FROM party.care WHERE party_id = NEW.id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER party_clear_care AFTER UPDATE ON party.party
    FOR EACH ROW WHEN (NEW.state NOT IN ('prospect', 'active', 'restricted'))
    EXECUTE FUNCTION party.clear_care();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_clear_care;

REVOKE INSERT, UPDATE, DELETE ON party.care FROM party_write;
REVOKE EXECUTE ON FUNCTION party.set_care(uuid, bytea, boolean, bytea, date, date),
    party.end_care(uuid), party.drop_care(date), party.clear_care() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.set_care(uuid, bytea, boolean, bytea, date, date),
    party.end_care(uuid), party.drop_care(date) TO party_write;
