-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Relations and rights (PTY-060 to PTY-065) and reports of death by nominees (PTY-090).

CREATE TABLE party.relation (
    id uuid PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('owner_of', 'director_of', 'operates_outlet',
        'assistant_of', 'cashier_of', 'business_user_of', 'guardian_of', 'joint_holder_of',
        'member_of', 'nominee_of', 'super_agent_of', 'trusted_person_of')),
    from_party uuid NOT NULL REFERENCES party.party (id),
    to_party uuid REFERENCES party.party (id),
    from_ref text NOT NULL,
    to_ref text NOT NULL,
    rights text[] NOT NULL CHECK (cardinality(rights) <= 10),
    valid_from timestamptz NOT NULL,
    valid_to timestamptz,
    evidence bytea,
    state text NOT NULL CHECK (state IN ('proposed', 'active', 'suspended', 'ended')),
    end_reason text,
    notice_sent boolean NOT NULL DEFAULT false,
    proposed_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT relation_not_to_itself CHECK (from_ref <> to_ref
        AND from_party IS DISTINCT FROM to_party),
    CONSTRAINT relation_trusted CHECK (kind <> 'trusted_person_of'
        OR rights <@ ARRAY['confirm_payment'])
);
CREATE INDEX relation_by_from ON party.relation (from_party, to_ref);
CREATE INDEX relation_by_from_ref ON party.relation (from_ref, id);
CREATE INDEX relation_by_to_ref ON party.relation (to_ref, id);
CREATE INDEX relation_by_to ON party.relation (to_party);
CREATE INDEX relation_by_end ON party.relation (valid_to) WHERE state <> 'ended';
CREATE INDEX relation_proposed ON party.relation (proposed_at) WHERE state = 'proposed';
CREATE UNIQUE INDEX relation_one ON party.relation (kind, from_party, to_ref)
    WHERE state <> 'ended';
SELECT kit.keep('party.relation', 'state');

-- The ways of parties.md §3.2. What a relation is about never changes.
CREATE FUNCTION party.check_relation() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state NOT IN ('proposed', 'active') THEN
            RAISE EXCEPTION 'a relation begins proposed or active'
                USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.kind <> OLD.kind OR NEW.from_ref <> OLD.from_ref OR NEW.to_ref <> OLD.to_ref
        OR NEW.rights <> OLD.rights OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('proposed', 'active'), ('proposed', 'ended'),
            ('active', 'suspended'), ('suspended', 'active'), ('active', 'ended'),
            ('suspended', 'ended')))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER relation_ways BEFORE INSERT OR UPDATE ON party.relation
    FOR EACH ROW EXECUTE FUNCTION party.check_relation();
ALTER TABLE party.relation ENABLE ALWAYS TRIGGER relation_ways;

-- Outcomes: done, double, cycle, not_found. One ownership at a time, so that two cannot
-- close a cycle together.
CREATE FUNCTION party.add_relation(
    p_id uuid, p_kind text, p_from uuid, p_from_ref text, p_to_ref text, p_to uuid, p_rights text[],
    p_valid_from text, p_valid_to text, p_evidence bytea, p_state text) RETURNS text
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
            valid_from, valid_to, evidence, state, proposed_at)
        SELECT p_id, p_kind, p_from, p_to, p_from_ref, p_to_ref, p_rights,
            p_valid_from::timestamptz, p_valid_to::timestamptz, p_evidence, p_state,
            p_valid_from::timestamptz;
    RETURN 'done';
EXCEPTION WHEN unique_violation THEN
    RETURN 'double';
END;
$$;

CREATE FUNCTION party.move_relation(p_id uuid, p_from text, p_to text, p_reason text)
RETURNS boolean LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH moved AS (
        UPDATE party.relation SET state = p_to, end_reason = p_reason
            WHERE id = p_id AND state = ANY (string_to_array(p_from, ' ')) RETURNING id)
    SELECT EXISTS (SELECT FROM moved);
$$;

-- Ends what has lapsed or run out.
CREATE FUNCTION party.end_due(p_now text, p_lifetime bigint)
RETURNS TABLE (id uuid, kind text, from_ref text, to_ref text, reason text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.relation AS r SET state = 'ended', end_reason = CASE
            WHEN r.valid_to <= p_now::timestamptz AND r.kind = 'guardian_of' THEN 'majority'
            WHEN r.valid_to <= p_now::timestamptz THEN 'expired' ELSE 'lapsed' END
        WHERE r.id IN (SELECT d.id FROM party.relation AS d WHERE d.state <> 'ended'
            AND (d.valid_to <= p_now::timestamptz OR (d.state = 'proposed'
                AND d.proposed_at <= p_now::timestamptz - make_interval(secs => p_lifetime)))
            ORDER BY d.id LIMIT 100 FOR UPDATE)
        RETURNING r.id, r.kind, r.from_ref, r.to_ref, r.end_reason;
$$;

-- Ends every relation of a party; the nominees stay when the party died.
CREATE FUNCTION party.end_for_party(p_party uuid, p_reason text, p_keep_nominees boolean)
RETURNS TABLE (id uuid, kind text, from_ref text, to_ref text, reason text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.relation AS r SET evidence = NULL
        WHERE p_reason = 'erased' AND r.state = 'ended'
            AND (r.from_party = p_party OR r.to_party = p_party);
    UPDATE party.relation AS r SET state = 'ended', end_reason = p_reason,
            evidence = CASE WHEN p_reason = 'erased' THEN NULL ELSE r.evidence END
        WHERE r.state <> 'ended' AND (r.from_party = p_party OR r.to_party = p_party)
            AND NOT (p_keep_nominees AND r.kind = 'nominee_of')
        RETURNING r.id, r.kind, r.from_ref, r.to_ref, r.end_reason;
$$;

-- Marks each guardianship that ends within the days once.
CREATE FUNCTION party.guardian_notices(p_now text, p_days integer)
RETURNS TABLE (id uuid, ward uuid, ends_on text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.relation AS r SET notice_sent = true
        WHERE r.kind = 'guardian_of' AND r.state = 'active' AND NOT r.notice_sent
            AND r.valid_to <= p_now::timestamptz + make_interval(days => p_days)
            AND r.valid_to > p_now::timestamptz
        RETURNING r.id, r.to_party, to_char(r.valid_to, 'YYYY-MM-DD');
$$;

CREATE FUNCTION party.set_guardian_end(p_ward uuid, p_end text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE party.relation SET valid_to = p_end::timestamptz, notice_sent = false
        WHERE to_party = p_ward AND kind = 'guardian_of' AND state <> 'ended';
$$;

-- A report of a nominee. It changes no state (PTY-090).
CREATE TABLE party.death_report (
    party_id uuid NOT NULL REFERENCES party.party (id),
    nominee_id uuid NOT NULL REFERENCES party.party (id),
    documents bytea,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (party_id, nominee_id)
);
CREATE INDEX death_report_by_time ON party.death_report (at);
SELECT kit.keep('party.death_report', 'history');

-- Outcomes: the state of the party, or refused without an active nomination.
CREATE FUNCTION party.report_death(p_party uuid, p_nominee uuid, p_documents bytea)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held text;
BEGIN
    SELECT p.state INTO held FROM party.party AS p WHERE p.id = p_party FOR NO KEY UPDATE;
    IF NOT EXISTS (SELECT FROM party.relation AS r JOIN party.party AS n ON n.id = r.from_party
            WHERE r.kind = 'nominee_of' AND r.from_party = p_nominee AND r.to_party = p_party
                AND r.state = 'active' AND n.state = 'active')
    THEN
        RETURN 'refused';
    END IF;
    INSERT INTO party.death_report (party_id, nominee_id, documents)
        VALUES (p_party, p_nominee, p_documents)
        ON CONFLICT (party_id, nominee_id) DO NOTHING;
    RETURN held;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON party.relation, party.death_report FROM party_write;
REVOKE EXECUTE ON FUNCTION
    party.add_relation(uuid, text, uuid, text, text, uuid, text[], text, text, bytea, text),
    party.move_relation(uuid, text, text, text), party.end_due(text, bigint),
    party.end_for_party(uuid, text, boolean), party.guardian_notices(text, integer),
    party.set_guardian_end(uuid, text), party.report_death(uuid, uuid, bytea) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    party.add_relation(uuid, text, uuid, text, text, uuid, text[], text, text, bytea, text),
    party.move_relation(uuid, text, text, text), party.end_due(text, bigint),
    party.end_for_party(uuid, text, boolean), party.guardian_notices(text, integer),
    party.set_guardian_end(uuid, text), party.report_death(uuid, uuid, bytea) TO party_write;
