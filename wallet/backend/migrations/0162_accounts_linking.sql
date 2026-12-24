-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Accounts view: the link of a bank account (ACC-011 to ACC-013).

-- A source that is closed, or was closed for this party, takes no new link.
CREATE FUNCTION accounts.bank_closed(p_party text, p_ref text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM accounts.source AS s
            WHERE s.kind = 'bank_account' AND s.ref = p_ref AND s.reason_class = 'closed')
        OR EXISTS (SELECT FROM accounts.link AS l WHERE l.kind = 'bank_account'
            AND l.ref = p_ref AND l.party_id = p_party AND l.reason_class = 'closed');
$$;

-- A bank link begins only with its number and for a source that is not closed; which account it
-- is never changes afterwards.
CREATE FUNCTION accounts.guard_bank_link() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.kind = 'bank_account' AND (NEW.number_sealed IS NULL
                OR accounts.bank_closed(NEW.party_id, NEW.ref)) THEN
            RAISE EXCEPTION 'this bank account cannot be linked' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.ref_sealed IS DISTINCT FROM OLD.ref_sealed
        OR NEW.number_sealed IS DISTINCT FROM OLD.number_sealed THEN
        RAISE EXCEPTION 'the account of a link does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_bank BEFORE INSERT OR UPDATE ON accounts.link
    FOR EACH ROW EXECUTE FUNCTION accounts.guard_bank_link();

-- As in 0160, and with the sealed reference and number that a bank account needs.
CREATE OR REPLACE FUNCTION accounts.make_link(p jsonb, OUT link jsonb, OUT made boolean)
LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found uuid;
    known accounts.source;
BEGIN
    made := false;
    IF p->>'relation' IS NOT NULL THEN
        PERFORM pg_advisory_xact_lock(7316, hashtext('relation ' || (p->>'relation')));
        IF EXISTS (SELECT FROM accounts.ended_relation AS r
                WHERE r.relation_ref = p->>'relation') THEN
            RETURN;
        END IF;
    END IF;
    PERFORM pg_advisory_xact_lock(7316, hashtext((p->>'kind') || ' ' || (p->>'ref')));
    SELECT l.row_id INTO found FROM accounts.link AS l WHERE l.party_id = p->>'party'
        AND l.kind = p->>'kind' AND l.ref = p->>'ref' AND l.status <> 'removed';
    IF found IS NULL THEN
        IF EXISTS (SELECT FROM accounts.link AS l WHERE l.kind = p->>'kind' AND l.ref = p->>'ref'
                AND l.party_id = p->>'party' AND l.reason_class = 'closed') THEN
            RETURN;
        END IF;
        SELECT c.* INTO known FROM accounts.source AS c
            WHERE c.kind = p->>'kind' AND c.ref = p->>'ref';
        found := (p->>'row')::uuid;
        made := true;
        INSERT INTO accounts.link (row_id, party_id, id, kind, ref, ref_sealed, number_sealed,
            held_as, relation_ref, currency, status, reason_class, next_step, limited_at,
            position, complete_to)
        VALUES (found, p->>'party', p->>'id', p->>'kind', p->>'ref',
            decode(p->>'sealed', 'hex'), decode(p->>'number', 'hex'), p->>'held_as',
            p->>'relation', p->>'currency', coalesce(known.status, 'active'), known.reason_class,
            known.next_step, known.limited_at,
            (SELECT count(*) FROM accounts.link AS o WHERE o.party_id = p->>'party'),
            -- Nothing is known yet: the first list builds the index from the sources.
            timestamptz 'epoch');
    END IF;
    SELECT accounts.shown(l) INTO link FROM accounts.link AS l WHERE l.row_id = found;
END;
$$;

GRANT EXECUTE ON FUNCTION accounts.bank_closed(text, text) TO accounts_write, accounts_read;
