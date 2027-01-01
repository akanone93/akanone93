-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- An adult who acts for another adult (PTY-120 to PTY-127): rights from a closed list, a sum
-- for a calendar month, the payees that the owner has named, and always an end.

ALTER TABLE party.relation DROP CONSTRAINT relation_kind_check;
ALTER TABLE party.relation ADD CONSTRAINT relation_kind_check CHECK (kind IN ('owner_of',
    'director_of', 'operates_outlet', 'assistant_of', 'cashier_of', 'business_user_of',
    'guardian_of', 'joint_holder_of', 'member_of', 'nominee_of', 'super_agent_of',
    'trusted_person_of', 'helper_of'));
ALTER TABLE party.relation
    ADD COLUMN help_currency text CHECK (help_currency ~ '^[A-Z]{3}$'),
    ADD COLUMN help_most bigint CHECK (help_most > 0),
    ADD COLUMN help_payees text[] CHECK (cardinality(help_payees) <= 20);
COMMENT ON COLUMN party.relation.help_currency IS 'Currency of the sum that a helper may pay.';
COMMENT ON COLUMN party.relation.help_most IS
    'The most that a helper may pay in a calendar month, in minor units.';
COMMENT ON COLUMN party.relation.help_payees IS 'The payees that the owner has named.';

-- The rights of a helper are their own, so that no right of another kind is ever held by one
-- and none of theirs opens what was made for a guardian or a company.
ALTER TABLE party.relation ADD CONSTRAINT relation_helper CHECK (CASE
    WHEN kind = 'helper_of' THEN rights <@ ARRAY['help.view', 'help.pay', 'help.pay_named']
        AND 'help.view' = ANY (rights) AND valid_to IS NOT NULL AND to_party IS NOT NULL
        AND (rights && ARRAY['help.pay', 'help.pay_named']) = (help_most IS NOT NULL)
        AND (help_most IS NULL) = (help_currency IS NULL)
        AND ('help.pay_named' = ANY (rights)) <= (coalesce(cardinality(help_payees), 0) > 0)
        AND (help_most IS NOT NULL OR coalesce(cardinality(help_payees), 0) = 0)
    ELSE NOT rights && ARRAY['help.view', 'help.pay', 'help.pay_named']
        AND help_currency IS NULL AND help_most IS NULL AND help_payees IS NULL
    END);

-- What was agreed never changes: another sum, payee or end is another relation.
CREATE FUNCTION party.keep_help() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'the terms of a helper never change' USING ERRCODE = 'check_violation';
END;
$$;
CREATE TRIGGER relation_help BEFORE UPDATE ON party.relation FOR EACH ROW
    WHEN (OLD.kind = 'helper_of' AND (NEW.valid_to, NEW.help_currency, NEW.help_most,
        NEW.help_payees, NEW.valid_from) IS DISTINCT FROM (OLD.valid_to, OLD.help_currency,
        OLD.help_most, OLD.help_payees, OLD.valid_from))
    EXECUTE FUNCTION party.keep_help();
ALTER TABLE party.relation ENABLE ALWAYS TRIGGER relation_help;

-- As before, with the terms of a helper: the currency, the sum in minor units, the payees.
DROP FUNCTION party.add_relation(uuid, text, uuid, text, text, uuid, text[], text, text, bytea,
    text);
CREATE FUNCTION party.add_relation(
    p_id uuid, p_kind text, p_from uuid, p_from_ref text, p_to_ref text, p_to uuid, p_rights text[],
    p_valid_from text, p_valid_to text, p_evidence bytea, p_state text, p_help text[]) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_parties integer;
BEGIN
    IF p_kind = 'owner_of' THEN
        PERFORM pg_advisory_xact_lock(7392, 0);
    END IF;
    SELECT count(*) INTO found_parties FROM (SELECT p.id FROM party.party AS p
        WHERE p.id IN (p_from, p_to) AND p.state IN ('prospect', 'active', 'restricted')
        ORDER BY p.id FOR NO KEY UPDATE) AS locked;
    IF found_parties <> (CASE WHEN p_to IS NULL THEN 1 ELSE 2 END) THEN
        RETURN 'not_found';
    END IF;
    IF p_kind = 'owner_of' AND p_to IS NOT NULL AND EXISTS (
        WITH RECURSIVE owned (id) AS (
            SELECT p_to
            UNION
            SELECT r.to_party FROM party.relation AS r JOIN owned AS o ON r.from_party = o.id
                WHERE r.kind = 'owner_of' AND r.state <> 'ended' AND r.to_party IS NOT NULL
        )
        SELECT FROM owned WHERE owned.id = p_from)
    THEN
        RETURN 'cycle';
    END IF;
    INSERT INTO party.relation (id, kind, from_party, to_party, from_ref, to_ref, rights,
            valid_from, valid_to, evidence, state, proposed_at, help_currency, help_most,
            help_payees)
        SELECT p_id, p_kind, p_from, p_to, p_from_ref, p_to_ref, p_rights,
            p_valid_from::timestamptz, p_valid_to::timestamptz, p_evidence, p_state,
            p_valid_from::timestamptz, p_help[1], p_help[2]::bigint,
            CASE WHEN p_help IS NOT NULL THEN p_help[3:] END;
    RETURN 'done';
EXCEPTION WHEN unique_violation THEN
    RETURN 'double';
END;
$$;
REVOKE EXECUTE ON FUNCTION party.add_relation(uuid, text, uuid, text, text, uuid, text[], text,
    text, bytea, text, text[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.add_relation(uuid, text, uuid, text, text, uuid, text[], text,
    text, bytea, text, text[]) TO party_write;
